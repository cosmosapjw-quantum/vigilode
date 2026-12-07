#!/usr/bin/env python3
"""CLI entrypoint for the VIGILODE-ADV-BENCH-20261206 Fortran runner.

Orchestrates cleanly-linked native Fortran binaries (zero symbol collision,
zero COMMON block cross-talk, CLOCK_MONOTONIC timing strictly inside compiled
Fortran/C around solver setup + integration + output):
  - build/bin_dvode  : dvode_mf10, dvode_mf21, dvode_mf22, dvode_mf24, dvode_mf25, dvode_mf21_iopt0
  - build/bin_radau5 : radau5_dense, radau5_band, radau5_mass
  - build/bin_rodas  : rodas_dense, rodas_band, rodas_mass
  - build/bin_rkc    : fortran_irkc, fortran_pirock
  - build/bin_parity : exact RHS/Jacobian/mass/split parity verification
"""

from __future__ import annotations

import argparse
import array
import json
import math
import os
import statistics
import struct
import subprocess
import sys
import time
import uuid
from pathlib import Path
from typing import Any

SCRIPT_DIR = Path(__file__).resolve().parent
BUILD_DIR = SCRIPT_DIR / "build"

REQ_MAGIC = 0x564F4445  # 1448035397
RES_MAGIC = 0x52455331  # 1380275009
PAR_MAGIC = 0x50415231  # 1346458161

# Must match adv_cases_mod in fortran_cases.f90
CID_A1_ROBERTSON = 1
CID_A2_HIRES = 2
CID_A3_OREGON = 3
CID_VDP = 4
CID_A7_POLLUT = 5
CID_A8_E5 = 6
CID_A9_BURST = 7
CID_A10_KREISS = 8
CID_B1_PROTHERO = 9
CID_B34_QUERY = 10
CID_C12_IMEX6 = 11
CID_C3_BURGERS = 12
CID_C456_BRUSS2D = 13
CID_D6_FISHER = 14
CID_D7_ADR2D = 15
CID_E1_ROB_DAE = 16
CID_E2_AKZO_DAE = 17
CID_E3_TRANS_DAE = 18
CID_E4_OSC_EVT = 19
CID_E5_GRAZING = 20
CID_MOL_CSC = 21

MOL_REAC_MAP = {
    "linear_forced": 1,
    "allen_cahn": 2,
    "gray_scott_interleaved": 3,
    "sphere_linear": 4,
}

MODE_MAP = {
    "parity": 1,
    "solve": 2,
    "reuse": 3,
    "cold": 4,
    "alloc": 5,
}

TERMINAL_MAP = {
    1: "COMPLETE_OK",
    2: "KRYLOV_EXHAUSTED",
    3: "STEP_LIMIT_EXCEEDED",
    4: "STAGNATION",
    5: "ACCURACY_REJECTED",
    6: "TIMEOUT_INCOMPLETE",
}

# arm_name -> (binary_name, arm_code, league, family)
ARM_SPECS: dict[str, tuple[str, int, str, str]] = {
    "dvode_mf10":       ("bin_dvode",  1,  "L1_blackbox",   "dvode"),
    "dvode_mf21":       ("bin_dvode",  2,  "L1_blackbox",   "dvode"),
    "dvode_mf22":       ("bin_dvode",  3,  "L1_blackbox",   "dvode"),
    "dvode_mf24":       ("bin_dvode",  4,  "L2_structured", "dvode"),
    "dvode_mf25":       ("bin_dvode",  5,  "L2_structured", "dvode"),
    "dvode_mf21_iopt0": ("bin_dvode",  6,  "L1_blackbox",   "dvode"),
    "radau5_dense":     ("bin_radau5", 7,  "L1_blackbox",   "radau5"),
    "radau5_band":      ("bin_radau5", 8,  "L2_structured", "radau5"),
    "radau5_mass":      ("bin_radau5", 9,  "L1_blackbox",   "radau5"),
    "rodas_dense":      ("bin_rodas",  10, "L1_blackbox",   "rodas"),
    "rodas_band":       ("bin_rodas",  11, "L2_structured", "rodas"),
    "rodas_mass":       ("bin_rodas",  12, "L1_blackbox",   "rodas"),
    "fortran_irkc":     ("bin_rkc",    13, "L2_structured", "irkc"),
    "fortran_pirock":   ("bin_rkc",    14, "L2_structured", "pirock"),
}

RKC_SUPPORTED_KINDS = {
    CID_B34_QUERY,
    CID_C12_IMEX6,
    CID_C3_BURGERS,
    CID_C456_BRUSS2D,
    CID_D6_FISHER,
    CID_D7_ADR2D,
    CID_MOL_CSC,
}

DAE_KINDS = {CID_E1_ROB_DAE, CID_E2_AKZO_DAE, CID_E3_TRANS_DAE}

BANDED_KINDS = {
    CID_B34_QUERY,
    CID_C12_IMEX6,
    CID_C456_BRUSS2D,
    CID_D6_FISHER,
    CID_D7_ADR2D,
    CID_MOL_CSC,
}


def resolve_case_kind(case_id: str, case_obj: dict[str, Any]) -> tuple[int, list[float], int, int, int, int]:
    """Return (case_kind, params[16], nx, ny, ml, mu) for a spec_fixtures.json case."""
    params = [0.0] * 16
    p = case_obj.get("params") or {}
    nx = int(case_obj.get("nx") or 0)
    ny = int(case_obj.get("ny") or 0)
    ml = int(case_obj["ml"]) if case_obj.get("ml") is not None else -1
    mu = int(case_obj["mu"]) if case_obj.get("mu") is not None else -1

    if case_id == "A1_robertson_1e11":
        return CID_A1_ROBERTSON, params, nx, ny, ml, mu
    if case_id == "A2_hires":
        return CID_A2_HIRES, params, nx, ny, ml, mu
    if case_id == "A3_oregonator":
        return CID_A3_OREGON, params, nx, ny, ml, mu
    if case_id in ("A4_vdp_mu10", "A5_vdp_mu1000", "A6_vdp_mu1e6", "B2_midpoint_bubble_vdp50"):
        params[0] = float(p["mu"])
        return CID_VDP, params, nx, ny, ml, mu
    if case_id == "A7_pollution20":
        return CID_A7_POLLUT, params, nx, ny, ml, mu
    if case_id == "A8_e5_ultrascale":
        return CID_A8_E5, params, nx, ny, ml, mu
    if case_id == "A9_regime_burst_oscillator":
        centers = p["centers"]
        params[0] = float(p["amp"])
        params[1] = float(p["width"])
        params[2] = float(centers[0])
        params[3] = float(centers[1])
        params[4] = float(centers[2])
        params[5] = float(p["kick"])
        params[6] = float(p["omega_kick"])
        return CID_A9_BURST, params, nx, ny, ml, mu
    if case_id == "A10_kreiss_nonnormal_zerocross":
        params[0] = float(p["shear"])
        params[1] = float(p["omega"])
        params[2] = float(p["cubic"])
        return CID_A10_KREISS, params, nx, ny, ml, mu
    if case_id == "B1_midpoint_bubble_prothero":
        params[0] = float(p["lambda"])
        return CID_B1_PROTHERO, params, nx, ny, ml, mu
    if case_id.startswith("B3_query_density_") or case_id.startswith("B4_query_density_"):
        params[0] = float(p["diff"])
        params[1] = float(p["react"])
        return CID_B34_QUERY, params, nx, ny, 1, 1
    if case_id in ("C1_imex6_noncommuting_band_n256", "C2_imex6_noncommuting_band_n1024"):
        params[0] = float(p["d0"])
        params[1] = float(p["d1"])
        params[2] = float(p["adv"])
        params[3] = float(p["react"])
        params[4] = float(p["thresh"])
        return CID_C12_IMEX6, params, nx, ny, 1, 1
    if case_id == "C3_periodic_burgers_react_n256":
        params[0] = float(p["nu"])
        params[1] = float(p["react"])
        return CID_C3_BURGERS, params, nx, ny, -1, -1
    if case_id.startswith("C4_brusselator_") or case_id.startswith("C5_brusselator_") or case_id.startswith("C6_brusselator_"):
        params[0] = float(p["a"])
        params[1] = float(p["b"])
        params[2] = float(p["alpha"])
        return CID_C456_BRUSS2D, params, nx, ny, 2 * nx, 2 * nx
    if case_id.startswith("D6_c5_fisher_kpp_"):
        return CID_D6_FISHER, params, nx, ny, 1, 1
    if case_id == "D7_adr_2d_mf_n4096":
        params[0] = float(p["dx_diff"])
        params[1] = float(p["dy_diff"])
        params[2] = float(p["ax"])
        params[3] = float(p["ay"])
        params[4] = float(p["react"])
        return CID_D7_ADR2D, params, nx, ny, nx, nx
    if case_id == "E1_robertson_dae":
        return CID_E1_ROB_DAE, params, nx, ny, -1, -1
    if case_id == "E2_akzo_nobel_dae":
        return CID_E2_AKZO_DAE, params, nx, ny, -1, -1
    if case_id == "E3_transistor_amplifier_dae":
        return CID_E3_TRANS_DAE, params, nx, ny, -1, -1
    if case_id == "E4_high_freq_oscillator_events":
        params[0] = float(p["omega"])
        params[1] = float(p["zeta"])
        return CID_E4_OSC_EVT, params, nx, ny, -1, -1
    if case_id == "E5_grazing_double_root_events":
        params[0] = float(p["omega"])
        return CID_E5_GRAZING, params, nx, ny, -1, -1

    raise ValueError(f"Unsupported fixture case_id: {case_id}")


def load_mol_case(mol_dir: Path, mol_id: str) -> dict[str, Any]:
    meta_path = mol_dir / f"{mol_id}.json"
    if not meta_path.exists():
        raise FileNotFoundError(f"MOL operator metadata not found: {meta_path}")
    meta = json.loads(meta_path.read_text())
    n = int(meta["n"])
    nnz = int(meta["nnz"])

    def read_f64(path: Path, count: int) -> list[float]:
        raw = path.read_bytes()
        arr = array.array("d")
        arr.frombytes(raw)
        if sys.byteorder != "little":
            arr.byteswap()
        if len(arr) != count:
            raise ValueError(f"{path}: expected {count} f64, got {len(arr)}")
        return list(arr)

    def read_i64(path: Path, count: int) -> list[int]:
        raw = path.read_bytes()
        arr = array.array("q")
        arr.frombytes(raw)
        if sys.byteorder != "little":
            arr.byteswap()
        if len(arr) != count:
            raise ValueError(f"{path}: expected {count} i64, got {len(arr)}")
        return list(arr)

    col_ptrs = read_i64(mol_dir / f"{mol_id}.col_ptrs.i64", n + 1)
    row_idx = read_i64(mol_dir / f"{mol_id}.row_idx.i64", nnz)
    values = read_f64(mol_dir / f"{mol_id}.values.f64", nnz)
    y0 = read_f64(mol_dir / f"{mol_id}.y0.f64", n)
    probe_y_path = mol_dir / f"{mol_id}.probe_y.f64"
    probe_v_path = mol_dir / f"{mol_id}.probe_v.f64"
    probe_y = read_f64(probe_y_path, n) if probe_y_path.exists() else list(y0)
    probe_v = read_f64(probe_v_path, n) if probe_v_path.exists() else [1.0 / math.sqrt(n)] * n
    has_forcing = bool(meta.get("has_forcing", False))
    forcing = read_f64(mol_dir / f"{mol_id}.forcing.f64", n) if has_forcing else []

    reac_str = meta["reaction_kind"]
    if reac_str not in MOL_REAC_MAP:
        raise ValueError(f"Unknown MOL reaction_kind: {reac_str}")

    p = meta.get("params") or {}
    params = [0.0] * 16
    params[0] = float(p.get("feed", 0.0))
    params[1] = float(p.get("kill", 0.0))
    params[2] = float(p.get("rho_estimate", 0.0))

    return {
        "id": mol_id,
        "is_mol": True,
        "case_kind": CID_MOL_CSC,
        "n": n,
        "nx": 0,
        "ny": 0,
        "ml": -1,
        "mu": -1,
        "nnz": nnz,
        "mol_reac_kind": MOL_REAC_MAP[reac_str],
        "has_forcing": 1 if has_forcing else 0,
        "t0": float(meta["t0"]),
        "t1": float(meta["t1"]),
        "t_eval": [float(x) for x in meta["t_eval"]],
        "y0": y0,
        "probe_t": float(meta.get("probe_t", meta["t0"])),
        "probe_y": probe_y,
        "probe_v": probe_v,
        "params_vec": params,
        "reuse_b_vals": [],
        "atol_factor": float(meta.get("atol_factor", 1.0e-2)),
        "atol_floor": float(meta.get("atol_floor", 1.0e-12)),
        "wall_cap_s": float(meta.get("wall_cap_s", 60.0)),
        "col_ptrs": col_ptrs,
        "row_idx": row_idx,
        "values": values,
        "forcing": forcing,
    }


def load_case(fixtures_path: Path | None, case_id: str, mol_dir: Path | None) -> dict[str, Any]:
    if mol_dir is not None and (mol_dir / f"{case_id}.json").exists():
        return load_mol_case(mol_dir, case_id)

    if fixtures_path is None:
        raise ValueError("--fixtures is required unless --mol-dir contains <case_id>.json")
    data = json.loads(fixtures_path.read_text())
    cases = {c["id"]: c for c in data["cases"]}
    if case_id not in cases:
        raise KeyError(f"Case '{case_id}' not found in {fixtures_path}")
    c = cases[case_id]
    if c.get("kind") == "mol_v2_r2_factorial":
        raise ValueError(
            f"Case '{case_id}' is a Suite D factorial parent entry; pass a concrete exported "
            f"MOL operator id (e.g. D1_r1_8x8x8) together with --mol-dir"
        )
    case_kind, params_vec, nx, ny, ml, mu = resolve_case_kind(case_id, c)
    p = c.get("params") or {}
    reuse_seq = [float(x) for x in p.get("b_reuse_seq", [])]
    return {
        "id": case_id,
        "is_mol": False,
        "case_kind": case_kind,
        "n": int(c["n"]),
        "nx": nx,
        "ny": ny,
        "ml": ml,
        "mu": mu,
        "nnz": 0,
        "mol_reac_kind": 0,
        "has_forcing": 0,
        "t0": float(c["t0"]),
        "t1": float(c["t1"]),
        "t_eval": [float(x) for x in c["t_eval"]],
        "y0": [float(x) for x in c["y0"]],
        "probe_t": float(c["probe_t"]),
        "probe_y": [float(x) for x in c["probe_y"]],
        "probe_v": [float(x) for x in c["probe_v"]],
        "params_vec": params_vec,
        "reuse_b_vals": reuse_seq,
        "atol_factor": float(c.get("atol_factor", 1.0e-2)),
        "atol_floor": float(c.get("atol_floor", 1.0e-12)),
        "wall_cap_s": float(c.get("wall_cap_s", 15.0)),
        "col_ptrs": [],
        "row_idx": [],
        "values": [],
        "forcing": [],
    }


def write_req_bin(
    path: Path,
    case: dict[str, Any],
    arm_code: int,
    mode_code: int,
    rtol: float,
    atol: float,
    warmups: int,
    repeats: int,
    wall_cap: float,
) -> None:
    def pack_f64(vals: list[float]) -> bytes:
        a = array.array("d", vals)
        if sys.byteorder != "little":
            a.byteswap()
        return a.tobytes()

    def pack_i64(vals: list[int]) -> bytes:
        a = array.array("q", vals)
        if sys.byteorder != "little":
            a.byteswap()
        return a.tobytes()

    reuse_vals = case["reuse_b_vals"] if mode_code == MODE_MAP["reuse"] else []
    header_i32 = struct.pack(
        "<15i",
        REQ_MAGIC,
        case["case_kind"],
        arm_code,
        mode_code,
        case["n"],
        case["nx"],
        case["ny"],
        case["ml"],
        case["mu"],
        len(case["t_eval"]),
        warmups,
        repeats,
        len(reuse_vals),
        case["mol_reac_kind"],
        case["has_forcing"],
    )
    header_i64 = struct.pack("<q", case["nnz"])
    scalars = struct.pack(
        "<6d",
        case["t0"],
        case["t1"],
        rtol,
        atol,
        wall_cap,
        case["probe_t"],
    )
    chunks = [
        header_i32,
        header_i64,
        scalars,
        pack_f64(case["params_vec"]),
        pack_f64(case["y0"]),
        pack_f64(case["t_eval"]),
        pack_f64(case["probe_y"]),
        pack_f64(case["probe_v"]),
    ]
    if reuse_vals:
        chunks.append(pack_f64(reuse_vals))
    if case["case_kind"] == CID_MOL_CSC:
        chunks.append(pack_i64(case["col_ptrs"]))
        if case["nnz"] > 0:
            chunks.append(pack_i64(case["row_idx"]))
            chunks.append(pack_f64(case["values"]))
        if case["has_forcing"]:
            chunks.append(pack_f64(case["forcing"]))
    path.write_bytes(b"".join(chunks))


def clean_float(x: float) -> float | None:
    return x if math.isfinite(x) else None


def read_par_bin(path: Path) -> dict[str, Any]:
    buf = path.read_bytes()
    off = 0
    magic, n, has_band, has_rkc, has_pirock = struct.unpack_from("<5i", buf, off)
    off += 20
    if magic != PAR_MAGIC:
        raise RuntimeError(f"Invalid parity result magic: {magic:#x}")
    jac_fd_err, band_err, rkc_err, pirock_err = struct.unpack_from("<4d", buf, off)
    off += 32

    def take_f64(cnt: int) -> list[float]:
        nonlocal off
        a = array.array("d")
        a.frombytes(buf[off : off + 8 * cnt])
        if sys.byteorder != "little":
            a.byteswap()
        off += 8 * cnt
        return list(a)

    f0 = take_f64(n)
    f_probe = take_f64(n)
    jv_probe = take_f64(n)
    dfdt_probe = take_f64(n)
    mv_probe = take_f64(n)
    return {
        "n": n,
        "f0": f0,
        "f_probe": f_probe,
        "jv_probe": jv_probe,
        "dfdt_probe": dfdt_probe,
        "mv_probe": mv_probe,
        "self_check": {
            "jac_vs_central_fd_rel_err": jac_fd_err,
            "has_band_check": bool(has_band),
            "band_vs_dense_rel_err": band_err if has_band else None,
            "has_rkc_check": bool(has_rkc),
            "rkc_split_rel_err": rkc_err if has_rkc else None,
            "has_pirock_check": bool(has_pirock),
            "pirock_split_rel_err": pirock_err if has_pirock else None,
        },
    }


def read_res_bin(path: Path, arm: str, family: str) -> dict[str, Any]:
    buf = path.read_bytes()
    off = 0
    hdr = struct.unpack_from("<12i", buf, off)
    off += 48
    (
        magic,
        terminal_code,
        reached_t_end,
        solver_flag,
        n,
        n_eval,
        nw,
        nt,
        dense_interp,
        alloc_preload_ok,
        alloc_pos_ctrl_ok,
        reproducible_repeats,
    ) = hdr
    if magic != RES_MAGIC:
        raise RuntimeError(f"Invalid solve result magic: {magic:#x}")

    i64s = struct.unpack_from("<14q", buf, off)
    off += 14 * 8
    (
        accepted_steps,
        rejected_steps,
        rhs_evals,
        jac_evals,
        jvp_evals,
        factorizations,
        linear_solves,
        linear_iters,
        output_clipped_steps,
        alloc_calls,
        alloc_bytes,
        extra_i1,
        extra_i2,
        extra_i3,
    ) = i64s

    t_reached, attempt_wall_s, workspace_reuse_s, repeat_max_diff = struct.unpack_from("<4d", buf, off)
    off += 32

    def take_f64(cnt: int) -> list[float]:
        nonlocal off
        if cnt <= 0:
            return []
        a = array.array("d")
        a.frombytes(buf[off : off + 8 * cnt])
        if sys.byteorder != "little":
            a.byteswap()
        off += 8 * cnt
        return list(a)

    warmup_times = take_f64(nw)
    timed_times = take_f64(nt)
    flat_states = take_f64(n * n_eval)

    # Fortran states(n, n_eval) is column-major -> n_eval contiguous chunks of length n
    states: list[list[float | None]] = []
    for k in range(n_eval):
        row = flat_states[k * n : (k + 1) * n]
        states.append([clean_float(v) for v in row])

    extra_diag: dict[str, Any] = {}
    if family == "dvode":
        extra_diag = {"lenrw_used": extra_i1, "ncfn": extra_i2, "leniw_used": extra_i3, "itask": 5, "observer_policy": "itask5_tcrit_plus_dvindy"}
    elif family in ("radau5", "rodas"):
        extra_diag = {"nstep": extra_i1}
    elif family == "irkc":
        extra_diag = {"nfi": extra_i1, "maxm": extra_i2, "nsteps": extra_i3}
    elif family == "pirock":
        extra_diag = {"adv_evals": extra_i1, "reac_evals": extra_i2, "max_stages": extra_i3}

    terminal_state = TERMINAL_MAP.get(terminal_code, "STAGNATION")
    ok = (terminal_state == "COMPLETE_OK") and bool(reached_t_end)
    warm_single = statistics.median(timed_times) if (ok and timed_times) else None
    ws_reuse = workspace_reuse_s if (ok and workspace_reuse_s >= 0.0) else None

    return {
        "terminal_state": terminal_state,
        "reached_t_end": bool(reached_t_end),
        "t_reached": clean_float(t_reached),
        "warm_single_solve_seconds": warm_single,
        "timed_samples_seconds": timed_times if ok else [],
        "warmup_wall_seconds": warmup_times,
        "workspace_reuse_solve_seconds": ws_reuse,
        "states": states,
        "work": {
            "accepted_steps": accepted_steps,
            "rejected_steps": rejected_steps,
            "rhs_evals": rhs_evals,
            "jac_evals": jac_evals,
            "jvp_evals": jvp_evals,
            "factorizations": factorizations,
            "linear_solves": linear_solves,
            "linear_iters": linear_iters,
            "output_clipped_steps": output_clipped_steps,
        },
        "alloc_calls": alloc_calls if alloc_calls >= 0 else None,
        "alloc_bytes": alloc_bytes if alloc_bytes >= 0 else None,
        "diagnostics": {
            "solver_flag": solver_flag,
            "dense_interpolant": bool(dense_interp),
            "attempt_wall_seconds": clean_float(attempt_wall_s),
            "reproducible_repeats": bool(reproducible_repeats),
            "repeat_max_diff": clean_float(repeat_max_diff),
            "alloc_preload_ok": bool(alloc_preload_ok),
            "alloc_pos_ctrl_ok": bool(alloc_pos_ctrl_ok),
            "isa_target": "native_x86_64",
            "compiler_flags": "-O3 -march=native -fno-fast-math -ffp-contract=off",
            **extra_diag,
        },
    }


def validate_arm_case_compat(arm: str, case: dict[str, Any]) -> None:
    ck = case["case_kind"]
    if arm in ("radau5_mass", "rodas_mass"):
        if ck not in DAE_KINDS:
            raise ValueError(f"Arm '{arm}' is for Suite E mass-matrix DAEs only (got {case['id']})")
        return
    if ck in DAE_KINDS:
        raise ValueError(f"DAE case '{case['id']}' requires mass-matrix arm (radau5_mass or rodas_mass), got '{arm}'")
    if arm in ("dvode_mf24", "dvode_mf25", "radau5_band", "rodas_band"):
        if ck not in BANDED_KINDS:
            raise ValueError(f"Banded arm '{arm}' requires banded case (got {case['id']})")
    if arm in ("fortran_irkc", "fortran_pirock"):
        if ck not in RKC_SUPPORTED_KINDS:
            raise ValueError(f"RKC arm '{arm}' is for diffusion-reaction PDEs only (got {case['id']})")


def run_one_parity(case: dict[str, Any]) -> dict[str, Any]:
    bin_path = BUILD_DIR / "bin_parity"
    if not bin_path.exists():
        raise FileNotFoundError(f"Missing built binary: {bin_path} (run build.sh first)")
    tag = f".tmp_par_{os.getpid()}_{uuid.uuid4().hex[:8]}"
    req_path = BUILD_DIR / f"{tag}.req"
    par_path = BUILD_DIR / f"{tag}.par"
    try:
        write_req_bin(req_path, case, 0, MODE_MAP["parity"], 1e-6, 1e-8, 0, 1, case["wall_cap_s"])
        subprocess.run([str(bin_path), str(req_path), str(par_path)], check=True)
        par = read_par_bin(par_path)
    finally:
        for p in (req_path, par_path):
            if p.exists():
                p.unlink()
    return {
        "language": "fortran",
        "mode": "parity",
        "case_id": case["id"],
        "n": case["n"],
        "t0": case["t0"],
        "probe_t": case["probe_t"],
        "terminal_state": "COMPLETE_OK",
        **par,
    }


def run_one_model_cost(case: dict[str, Any]) -> dict[str, Any]:
    bin_path = BUILD_DIR / "bin_model_cost"
    if not bin_path.exists():
        raise FileNotFoundError(f"Missing built binary: {bin_path} (run build.sh first)")
    tag = f".tmp_mc_{os.getpid()}_{uuid.uuid4().hex[:8]}"
    req_path = BUILD_DIR / f"{tag}.req"
    try:
        write_req_bin(req_path, case, 0, MODE_MAP["parity"], 1e-6, 1e-8, 0, 1, case["wall_cap_s"])
        proc = subprocess.run([str(bin_path), str(req_path)], check=True, capture_output=True, text=True)
        row = json.loads(proc.stdout.strip())
    finally:
        if req_path.exists():
            req_path.unlink()
    row["case_id"] = case["id"]
    return row


def run_solve(args: argparse.Namespace) -> dict[str, Any]:
    if not args.arm:
        raise ValueError("--arm is required for modes solve|reuse|cold|alloc")
    if args.arm not in ARM_SPECS:
        raise ValueError(f"Unknown arm '{args.arm}'. Supported: {sorted(ARM_SPECS)}")

    bin_name, arm_code, league, family = ARM_SPECS[args.arm]
    bin_path = BUILD_DIR / bin_name
    if not bin_path.exists():
        raise FileNotFoundError(f"Missing built binary: {bin_path} (run build.sh first)")

    fixtures_path = Path(args.fixtures) if args.fixtures else None
    mol_dir = Path(args.mol_dir) if args.mol_dir else None
    case = load_case(fixtures_path, args.case, mol_dir)
    validate_arm_case_compat(args.arm, case)

    rtol = float(args.rtol)
    atol = max(case["atol_floor"], rtol * case["atol_factor"])
    wall_cap = float(args.wall_cap) if args.wall_cap is not None else case["wall_cap_s"]
    mode_code = MODE_MAP[args.mode]
    warmups = 0 if args.mode in ("cold", "alloc") else int(args.warmups)
    repeats = 1 if args.mode in ("cold", "alloc") else int(args.repeats)

    tag = f".tmp_run_{os.getpid()}_{uuid.uuid4().hex[:8]}"
    req_path = BUILD_DIR / f"{tag}.req"
    res_path = BUILD_DIR / f"{tag}.res"
    cold_proc_s: float | None = None

    env = os.environ.copy()
    if args.mode == "alloc":
        preload_so = BUILD_DIR / "libmalloc_counter.so"
        if not preload_so.exists():
            raise FileNotFoundError(f"Missing preload library: {preload_so}")
        env["LD_PRELOAD"] = str(preload_so)

    try:
        write_req_bin(req_path, case, arm_code, mode_code, rtol, atol, warmups, repeats, wall_cap)
        t0_proc = time.monotonic()
        proc = subprocess.run(
            [str(bin_path), str(req_path), str(res_path)],
            env=env,
            capture_output=True,
            text=True,
            timeout=max(30.0, wall_cap * max(2, warmups + repeats + 2) + 15.0),
        )
        t1_proc = time.monotonic()
        if proc.returncode != 0:
            raise RuntimeError(
                f"{bin_name} exited with rc={proc.returncode}\n"
                f"stdout: {proc.stdout}\nstderr: {proc.stderr}"
            )
        if args.mode == "cold":
            cold_proc_s = t1_proc - t0_proc
        parsed = read_res_bin(res_path, args.arm, family)
    finally:
        for p in (req_path, res_path):
            if p.exists():
                p.unlink()

    if args.mode == "alloc":
        if not parsed["diagnostics"]["alloc_preload_ok"] or not parsed["diagnostics"]["alloc_pos_ctrl_ok"]:
            raise RuntimeError("Allocation audit LD_PRELOAD positive control failed!")

    out: dict[str, Any] = {
        "arm": args.arm,
        "language": "fortran",
        "league": league,
        "case_id": case["id"],
        "rtol": rtol,
        "atol": atol,
        "terminal_state": parsed["terminal_state"],
        "reached_t_end": parsed["reached_t_end"],
        "t_reached": parsed["t_reached"],
        "warm_single_solve_seconds": parsed["warm_single_solve_seconds"] if args.mode != "cold" else None,
        "timed_samples_seconds": parsed["timed_samples_seconds"],
        "warmup_wall_seconds": parsed["warmup_wall_seconds"],
        "cold_process_seconds": cold_proc_s if (args.mode == "cold" and parsed["terminal_state"] == "COMPLETE_OK") else None,
        "workspace_reuse_solve_seconds": parsed["workspace_reuse_solve_seconds"],
        "states": parsed["states"],
        "work": parsed["work"],
        "alloc_calls": parsed["alloc_calls"],
        "alloc_bytes": parsed["alloc_bytes"],
        "events": None,
        "diagnostics": {
            "mode": args.mode,
            "native_binary": str(bin_path),
            "wall_cap_s": wall_cap,
            **parsed["diagnostics"],
        },
    }
    return out


def main() -> None:
    ap = argparse.ArgumentParser(description="VIGILODE-ADV-BENCH-20261206 Fortran Runner")
    ap.add_argument("--fixtures", type=str, default=None, help="Path to spec_fixtures.json")
    ap.add_argument("--mode", type=str, required=True, choices=["parity", "model_cost", "solve", "reuse", "cold", "alloc"])
    ap.add_argument("--case", type=str, required=True, help="Case id (or 'all' in parity mode)")
    ap.add_argument("--arm", type=str, default=None, help="Solver arm id")
    ap.add_argument("--rtol", type=float, default=1.0e-6, help="Relative tolerance")
    ap.add_argument("--repeats", type=int, default=7, help="Number of retained timed repeats")
    ap.add_argument("--warmups", type=int, default=2, help="Number of warmup solves before timed repeats")
    ap.add_argument("--wall-cap", type=float, default=None, help="Wall clock cap in seconds")
    ap.add_argument("--mol-dir", type=str, default=None, help="Suite D exported mol_operators directory")
    ap.add_argument("--out", type=str, default=None, help="Output JSON file path")
    args = ap.parse_args()

    if args.mode == "model_cost":
        fixtures_path = Path(args.fixtures) if args.fixtures else None
        mol_dir = Path(args.mol_dir) if args.mol_dir else None
        if args.case == "all":
            if fixtures_path is None:
                raise ValueError("--fixtures is required when --case all")
            data = json.loads(fixtures_path.read_text())
            results = []
            for c in data["cases"]:
                if c.get("kind") == "mol_v2_r2_factorial":
                    continue
                case = load_case(fixtures_path, c["id"], mol_dir)
                results.append(run_one_model_cost(case))
            payload = {"language": "fortran", "mode": "model_cost", "cases": results}
        else:
            case = load_case(fixtures_path, args.case, mol_dir)
            payload = {"language": "fortran", "mode": "model_cost", "cases": [run_one_model_cost(case)]}
    elif args.mode == "parity":
        fixtures_path = Path(args.fixtures) if args.fixtures else None
        mol_dir = Path(args.mol_dir) if args.mol_dir else None
        if args.case == "all":
            if fixtures_path is None:
                raise ValueError("--fixtures is required when --case all")
            data = json.loads(fixtures_path.read_text())
            results = []
            for c in data["cases"]:
                if c.get("kind") == "mol_v2_r2_factorial":
                    continue
                case = load_case(fixtures_path, c["id"], mol_dir)
                results.append(run_one_parity(case))
            payload: Any = {"language": "fortran", "mode": "parity", "cases": results}
        else:
            case = load_case(fixtures_path, args.case, mol_dir)
            payload = run_one_parity(case)
    else:
        payload = run_solve(args)

    text = json.dumps(payload, indent=2, allow_nan=False) + "\n"
    if args.out:
        out_p = Path(args.out)
        out_p.parent.mkdir(parents=True, exist_ok=True)
        out_p.write_text(text)
    else:
        sys.stdout.write(text)


if __name__ == "__main__":
    main()
