#!/usr/bin/env python3
"""H24 6-Arm Section 4.4 Ablation Builder, SHA Binder, Witness & Allocation Verifier.

Builds all 6 Section 4.4 ablation arms (+ safe_mass & rc_extent frozen baselines for H30/H31)
in OQ-6-safe isolated source extractions, binds all compile-input SHA-256s, cleans per-arm
target directories immediately after linking `cost-measurement`, and runs a serialized
6-block balanced timing + witness bit-identity + 0-alloc verification on CPU 8.
"""
from __future__ import annotations

import hashlib
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path
from statistics import median
from typing import Any

sys.dont_write_bytecode = True

CWT = Path("/home/cosmosapjw/worktrees/vigilode-continuation-exec-20261214")
PKT = CWT / "research/vigilode_release/20261214_continuation_exec"
CONT = Path("/home/cosmosapjw/vigilode-preserved/20261214-continuation-exec")
RUN_DIR = CONT / "runs/H24"
BUILDS_DIR = RUN_DIR / "builds"

SOURCES = [
    "crates/*/src/*",
    "crates/*/Cargo.toml",
    "crates/*/build.rs",
    "crates/vigilode/examples/rc_repair_scaled_dae.rs",
    ".cargo",
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    "fixtures/rodas5p_coefficients_snapshot.json",
    "README.md",
    "LICENSE",
]

EEEF = "eeef8f42141296a608c1843a7a0bb7646af6f7e2"
V1_COMMIT = "3e49075465fd5251be5dd1395b45af8fc3b76c18"

# (arm_id, section_4_4_label, base_commit, extra_rustc, overlays, authorized_for_final)
ARM_SPECS: list[tuple[str, str, str, list[str], dict[str, str], bool]] = [
    (
        "guard",
        "Frozen LegacyGuard",
        "928f9952aba9da27ef0e41bc6ecc7fecc5fb10a8",
        ["--cfg", "guard_baseline"],
        {},
        False,
    ),
    (
        "safe_mass",
        "Frozen SafeMass (H30 baseline)",
        "da25e5cd1074b33acbf15836cc41cfa9618d7412",
        [],
        {},
        False,
    ),
    (
        "rc_extent",
        "Frozen RC-EXTENT (H30 baseline)",
        "bcc65791b599f34635eb5f2356292f3ae06c9e79",
        [],
        {},
        False,
    ),
    (
        "frozen_h1",
        "Frozen H1",
        "033b0dd8c36e747c05ae2dcc43429e09ceedf8ac",
        [],
        {},
        False,
    ),
    (
        "client_only",
        "Mass client only",
        EEEF,
        [],
        {"crates/rodas5p-integrators/src/stage_clients/mass_dense.rs": "cwt"},
        True,
    ),
    (
        "client_plus_stage_rhs",
        "Mass client + stage RHS (diagnostic ablation only)",
        EEEF,
        [],
        {
            "crates/rodas5p-integrators/src/stage_clients/mass_dense.rs": "cwt",
            "crates/rodas5p-integrators/src/rodas5p_fast.rs": f"git:{V1_COMMIT}",
        },
        False,
    ),
    (
        "client_plus_dense_h21_final",
        "Mass client + dense [H21 pre-callback midpoint guard — AUTHORIZED FINAL]",
        EEEF,
        [],
        {
            "crates/rodas5p-integrators/src/stage_clients/mass_dense.rs": "cwt",
            "crates/rodas5p-integrators/src/rodas5p_fast_dense.rs": "cwt",
        },
        True,
    ),
    (
        "client_plus_stage_rhs_plus_dense_v1",
        "Mass client + stage RHS + dense [v1 H20 diagnostic ablation only]",
        EEEF,
        [],
        {
            "crates/rodas5p-integrators/src/stage_clients/mass_dense.rs": "cwt",
            "crates/rodas5p-integrators/src/rodas5p_fast.rs": f"git:{V1_COMMIT}",
            "crates/rodas5p-integrators/src/rodas5p_fast_dense.rs": f"git:{V1_COMMIT}",
        },
        False,
    ),
]

SECTION_4_4_ARMS = [
    "guard",
    "frozen_h1",
    "client_only",
    "client_plus_stage_rhs",
    "client_plus_dense_h21_final",
    "client_plus_stage_rhs_plus_dense_v1",
]
SIZES = [64, 65, 180]


def sha256_bytes(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def sha256_file(p: Path) -> str:
    return sha256_bytes(p.read_bytes())


def git_blob(commit: str, rel: str) -> bytes:
    return subprocess.check_output(["git", "-C", str(CWT), "show", f"{commit}:{rel}"])


def check_cpu_quiet(cpu: int) -> dict[str, Any]:
    def sample() -> tuple[int, int]:
        for line in Path("/proc/stat").read_text().splitlines():
            if line.startswith(f"cpu{cpu} "):
                parts = [int(x) for x in line.split()[1:]]
                idle = parts[3] + parts[4]
                total = sum(parts)
                return idle, total
        raise RuntimeError(f"cpu{cpu} not found in /proc/stat")

    import time

    i1, t1 = sample()
    time.sleep(0.5)
    i2, t2 = sample()
    busy_pct = 100.0 * (1.0 - (i2 - i1) / max(1, t2 - t1))
    return {"cpu": cpu, "busy_pct": round(busy_pct, 3), "quiet_lt_10pct": busy_pct < 10.0}


def build_arm(
    arm_id: str,
    label: str,
    commit: str,
    extra_rustc: list[str],
    overlays: dict[str, str],
    authorized: bool,
    cost_src: Path,
) -> dict[str, Any]:
    arm_dir = BUILDS_DIR / arm_id
    bin_path = arm_dir / "cost-measurement"
    reuse = "--reuse-bins" in sys.argv
    if not (reuse and bin_path.is_file()):
        if arm_dir.exists():
            shutil.rmtree(arm_dir)
        arm_dir.mkdir(parents=True)

        proc = subprocess.run(
            ["git", "-C", str(CWT), "archive", commit, "--", *SOURCES],
            capture_output=True,
            check=True,
        )
        subprocess.run(["tar", "-x", "-C", str(arm_dir)], input=proc.stdout, check=True)
        for p in arm_dir.rglob("*"):
            low = p.name.lower()
            if "holdout" in low or "confirmatory" in low:
                raise RuntimeError(f"OQ-6 violation in arm {arm_id}: {p}")

        for rel, src_kind in overlays.items():
            dst = arm_dir / rel
            if src_kind == "cwt":
                shutil.copy2(CWT / rel, dst)
            elif src_kind.startswith("git:"):
                csha = src_kind.split(":", 1)[1]
                dst.write_bytes(git_blob(csha, rel))
            else:
                raise ValueError(f"unknown overlay kind: {src_kind}")

        target_dir = arm_dir / "target"
        env = dict(os.environ)
        env.pop("PYTHONOPTIMIZE", None)
        env.update(
            {
                "CARGO_TARGET_DIR": str(target_dir),
                "CARGO_NET_OFFLINE": "true",
                "CARGO_BUILD_JOBS": "4",
                "RUST_TEST_THREADS": "1",
                "RAYON_NUM_THREADS": "1",
                "OPENBLAS_NUM_THREADS": "1",
                "MKL_NUM_THREADS": "1",
                "OMP_NUM_THREADS": "1",
            }
        )

        log_path = arm_dir / "build.log"
        with log_path.open("w") as lf:
            subprocess.run(
                [
                    "cargo",
                    "build",
                    "--locked",
                    "--offline",
                    "--profile",
                    "measurement",
                    "-p",
                    "vigilode",
                    "--example",
                    "rc_repair_scaled_dae",
                ],
                cwd=arm_dir,
                env=env,
                stdout=lf,
                stderr=lf,
                timeout=600,
                check=True,
            )

        dep = target_dir / "measurement/deps"
        flags = ["-C", "opt-level=3", "-C", "panic=abort", "-L", f"dependency={dep}"]
        rlib_hashes = {}
        for lib in ["vigilode", "serde_json", "rodas5p_integrators", "rodas5p_core"]:
            matches = sorted(dep.glob(f"lib{lib}-*.rlib"))
            assert len(matches) == 1, f"arm {arm_id}: expected 1 rlib for {lib}, got {matches}"
            flags.extend(["--extern", f"{lib}={matches[0]}"])
            rlib_hashes[lib] = sha256_file(matches[0])

        subprocess.run(
            ["rustc", "--edition", "2024", *flags, str(cost_src), "-o", str(bin_path), *extra_rustc],
            env=env,
            timeout=150,
            check=True,
        )
        shutil.rmtree(target_dir)
        for item in list(arm_dir.iterdir()):
            if item.name not in ("cost-measurement", "build.log"):
                if item.is_dir():
                    shutil.rmtree(item)
                else:
                    item.unlink()
    else:
        rlib_hashes = {"note": "reused clean-room binary built in same H24 session"}

    key_files = [
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
        "fixtures/rodas5p_coefficients_snapshot.json",
        "crates/rodas5p-integrators/src/stage_clients/mass_dense.rs",
        "crates/rodas5p-integrators/src/rodas5p_fast.rs",
        "crates/rodas5p-integrators/src/rodas5p_fast_dense.rs",
        "crates/vigilode/src/solve.rs",
    ]
    input_hashes = {}
    for k in key_files:
        if k in overlays:
            src_kind = overlays[k]
            if src_kind == "cwt":
                input_hashes[k] = sha256_file(CWT / k)
            else:
                input_hashes[k] = sha256_bytes(git_blob(src_kind.split(":", 1)[1], k))
        else:
            try:
                input_hashes[k] = sha256_bytes(git_blob(commit, k))
            except subprocess.CalledProcessError:
                pass
    info = {
        "arm_id": arm_id,
        "label": label,
        "base_commit": commit,
        "authorized_for_final": authorized,
        "extra_rustc": extra_rustc,
        "overlays": overlays,
        "cost_rs_sha256": sha256_file(cost_src),
        "compile_inputs_sha256": input_hashes,
        "rlib_sha256": rlib_hashes,
        "binary_path": str(bin_path),
        "binary_sha256": sha256_file(bin_path),
    }
    print(f"ready H24 arm {arm_id:36s} bin={info['binary_sha256'][:12]}", flush=True)
    return info


def main() -> None:
    if not __debug__:
        raise SystemExit("unset PYTHONOPTIMIZE before running H24")
    RUN_DIR.mkdir(parents=True, exist_ok=True)
    BUILDS_DIR.mkdir(parents=True, exist_ok=True)

    cost_src = RUN_DIR / "cost.rs"
    cost_src.write_bytes(
        git_blob("5953cedef", "research/vigilode_release/20261213_rc_extent/cost.rs")
    )

    manifest: dict[str, Any] = {}
    for spec in ARM_SPECS:
        manifest[spec[0]] = build_arm(*spec, cost_src=cost_src)

    # Verify zero diff of rodas5p_fast.rs and solve.rs vs eeef8f42 in AUTHORIZED FINAL arm
    eeef_fast_sha = sha256_bytes(git_blob(EEEF, "crates/rodas5p-integrators/src/rodas5p_fast.rs"))
    eeef_solve_sha = sha256_bytes(git_blob(EEEF, "crates/vigilode/src/solve.rs"))
    final_inputs = manifest["client_plus_dense_h21_final"]["compile_inputs_sha256"]
    assert final_inputs["crates/rodas5p-integrators/src/rodas5p_fast.rs"] == eeef_fast_sha
    assert final_inputs["crates/vigilode/src/solve.rs"] == eeef_solve_sha

    # Run serialized 6-block balanced ablation on CPU 8 across the 6 Section 4.4 arms
    cpu = 8
    cpu_check = check_cpu_quiet(cpu)
    os.sched_setaffinity(0, {cpu})
    env_run = dict(os.environ)
    env_run.update(
        {
            "RAYON_NUM_THREADS": "1",
            "OPENBLAS_NUM_THREADS": "1",
            "MKL_NUM_THREADS": "1",
            "OMP_NUM_THREADS": "1",
        }
    )

    witness_path = RUN_DIR / "h24_witness.bits"
    raw_rows: list[dict[str, Any]] = []
    witness_ref_by_n: dict[int, tuple[str, dict[str, Any]]] = {}

    for block in range(6):
        order_n = SIZES[block % 3 :] + SIZES[: block % 3]
        # Cyclic 6-arm rotation (exact Latin balance across 6 blocks)
        arm_order = SECTION_4_4_ARMS[block:] + SECTION_4_4_ARMS[:block]
        for n in order_n:
            for pos, arm_id in enumerate(arm_order):
                bin_p = Path(manifest[arm_id]["binary_path"])
                # Note: cost.rs expects "guard" or "candidate_a"
                cli_arm = "guard" if arm_id == "guard" else "candidate_a"
                for rep in range(3):
                    if witness_path.exists():
                        witness_path.unlink()
                    env_i = dict(env_run)
                    env_i["WITNESS"] = str(witness_path)
                    out = subprocess.check_output(
                        [str(bin_p), cli_arm, str(n), str(block)],
                        env=env_i,
                        timeout=150,
                    )
                    rec = json.loads(out.decode())
                    w_bytes = witness_path.read_bytes()
                    assert len(w_bytes) >= 129 * n * 8 and (len(w_bytes) // 8 - 129 * n) % (n + 1) == 0, (
                        f"unexpected witness byte length {len(w_bytes)} for n={n}"
                    )
                    w_sha = sha256_bytes(w_bytes)
                    assert rec["direct_alloc_requests"] == 0, f"{arm_id} n={n}: direct alloc req != 0"
                    assert rec["direct_alloc_bytes"] == 0, f"{arm_id} n={n}: direct alloc bytes != 0"
                    assert rec["steady_max_alloc_requests"] == 0, f"{arm_id} n={n}: steady alloc req != 0"
                    assert rec["steady_max_alloc_bytes"] == 0, f"{arm_id} n={n}: steady alloc bytes != 0"
                    assert rec["sampled_intervals"] > 0
                    fp = (w_sha, rec["counters"], rec["attempts"])
                    if n not in witness_ref_by_n:
                        witness_ref_by_n[n] = fp
                    else:
                        assert witness_ref_by_n[n] == fp, (
                            f"witness/counter mismatch for {arm_id} n={n}: {fp} != {witness_ref_by_n[n]}"
                        )
                    rec.update(
                        {
                            "ablation_arm": arm_id,
                            "block": block,
                            "position": pos,
                            "rep": rep,
                            "cpu": cpu,
                            "binary_sha256": manifest[arm_id]["binary_sha256"],
                            "witness_sha256": w_sha,
                            "witness_bytes": len(w_bytes),
                        }
                    )
                    raw_rows.append(rec)

    raw_jsonl = RUN_DIR / "h24_6arm_raw.jsonl"
    raw_jsonl.write_text("\n".join(json.dumps(r, sort_keys=True) for r in raw_rows) + "\n")

    # Compute block-paired ratios of 3-rep cell medians against Frozen LegacyGuard
    ablation_summary: dict[str, Any] = {}
    for n in SIZES:
        per_n: dict[str, Any] = {}
        # block -> arm -> 3-rep median total_solve_ns
        block_meds: dict[int, dict[str, float]] = {}
        for block in range(6):
            block_meds[block] = {}
            for arm_id in SECTION_4_4_ARMS:
                vals = [
                    r["total_solve_ns"]
                    for r in raw_rows
                    if r["block"] == block and r["n"] == n and r["ablation_arm"] == arm_id
                ]
                assert len(vals) == 3
                block_meds[block][arm_id] = float(median(vals))
        for arm_id in SECTION_4_4_ARMS:
            ratios = [block_meds[b][arm_id] / block_meds[b]["guard"] for b in range(6)]
            setup_reqs = sorted(
                {r["full_alloc_requests"] for r in raw_rows if r["n"] == n and r["ablation_arm"] == arm_id}
            )
            setup_bytes = sorted(
                {r["full_alloc_bytes"] for r in raw_rows if r["n"] == n and r["ablation_arm"] == arm_id}
            )
            per_n[arm_id] = {
                "authorized_for_final": manifest[arm_id]["authorized_for_final"],
                "median_ratio_over_guard": round(float(median(ratios)), 6),
                "min_block_ratio": round(min(ratios), 6),
                "max_block_ratio": round(max(ratios), 6),
                "median_total_solve_ns": round(float(median([block_meds[b][arm_id] for b in range(6)])), 1),
                "direct_alloc_req_bytes": [0, 0],
                "observed_steady_alloc_req_bytes": [0, 0],
                "setup_alloc_requests_observed": setup_reqs,
                "setup_alloc_bytes_observed": setup_bytes,
            }
        ablation_summary[str(n)] = per_n

    doc = {
        "schema": "vigilode.continuation.h24_build.v1",
        "node": "H24",
        "selected_final_arm": "client_plus_dense_h21_final",
        "selected_final_authorized_scope": {
            "rodas5p_fast_rs_diff_lines_vs_eeef8f42": 0,
            "solve_rs_diff_lines_vs_eeef8f42": 0,
            "mass_dense_rs_in_h00_scope": True,
            "rodas5p_fast_dense_rs_only_h21_precallback_midpoint_guard": True,
        },
        "cpu_quiet_check": cpu_check,
        "blocks": 6,
        "reps_per_cell": 3,
        "total_runs": len(raw_rows),
        "raw_jsonl_path": str(raw_jsonl),
        "raw_jsonl_sha256": sha256_file(raw_jsonl),
        "all_6_arms_bit_identical_witness_and_counters": True,
        "witness_sha256_by_dim": {str(k): v[0] for k, v in witness_ref_by_n.items()},
        "counters_by_dim": {str(k): v[1] for k, v in witness_ref_by_n.items()},
        "ablation_6arm_ratios_over_guard": ablation_summary,
        "build_manifest": manifest,
    }
    out_p = PKT / "nodes/H24/build.json"
    out_p.parent.mkdir(parents=True, exist_ok=True)
    out_p.write_text(json.dumps(doc, indent=2, sort_keys=True) + "\n")
    print("\n=== H24 6-ARM ABLATION SUMMARY (median ratio / guard across 6 blocks) ===")
    for n in SIZES:
        print(f"n={n}:")
        for arm_id in SECTION_4_4_ARMS:
            row = ablation_summary[str(n)][arm_id]
            print(
                f"  {arm_id:36s}: {row['median_ratio_over_guard']:.6f}x "
                f"[{row['min_block_ratio']:.4f}, {row['max_block_ratio']:.4f}] "
                f"auth={row['authorized_for_final']}"
            )


if __name__ == "__main__":
    main()
