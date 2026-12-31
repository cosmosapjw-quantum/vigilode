#!/usr/bin/env python3
"""G1 independent verification against segmented scipy.linalg.expm oracle (L_ref = 40)."""
from __future__ import annotations

import csv
import hashlib
import io
import json
import math
import subprocess
from pathlib import Path

import numpy as np
from scipy.linalg import expm

ROOT = Path(__file__).resolve().parents[5]
STEP_DIR = Path(__file__).resolve().parent


def link_b(l: int, s: int) -> float:
    if l < s:
        return 0.0
    j = l + 1
    return math.sqrt((j * j - s * s) / (4.0 * j * j - 1.0))


def bianchi_mat(top: int, k_phys: float, sigma_par: float, nu: float) -> np.ndarray:
    n = 2 * top
    a = np.zeros((n, n), dtype=float)
    q_off = top + 1
    for i in range(n):
        a[i, i] -= nu
    a[0, 0] += nu
    sqrt6 = math.sqrt(6.0)
    a[2, 2] += 0.1 * nu
    a[2, q_off] -= 0.1 * sqrt6 * nu
    a[q_off, 2] -= 0.1 * sqrt6 * nu
    a[q_off, q_off] += 0.6 * nu

    for l in range(top):
        b = k_phys * link_b(l, 0)
        a[l, l + 1] -= b
        a[l + 1, l] += b
    for l in range(2, top):
        b = k_phys * link_b(l, 2)
        j = q_off + (l - 2)
        a[j, j + 1] -= b
        a[j + 1, j] += b

    for s, start in ((0, 0), (2, q_off)):
        for l in range(s, top + 1):
            idx = start + (l - s)
            bl = link_b(l, s)
            blm1 = link_b(l - 1, s) if l > s else 0.0
            diag = -(1.5 * (l + 4) * bl * bl + 1.5 * (3 - l) * blm1 * blm1 - 2.0)
            a[idx, idx] += sigma_par * diag
            if l + 2 <= top:
                blp1 = link_b(l + 1, s)
                a[idx + 2, idx] += sigma_par * 1.5 * (l + 4) * bl * blp1
                a[idx, idx + 2] += sigma_par * 1.5 * (1 - l) * bl * blp1
    return a


def propagate_low_block(top: int, hist_fn, t_end: float, breaks: list[float], n_seg: int = 160) -> np.ndarray:
    low_idx = [0, 1, 2, top + 1]
    n = 2 * top
    # 4 columns for unit basis in H_{<=2}
    u = np.zeros((n, 4), dtype=float)
    for c, idx in enumerate(low_idx):
        u[idx, c] = 1.0
    pts = sorted(set([0.0, t_end] + [b for b in breaks if 0.0 < b < t_end]))
    for a0, b0 in zip(pts[:-1], pts[1:]):
        seg = b0 - a0
        m = max(16, int(math.ceil(n_seg * seg / t_end)))
        h = seg / m
        for k in range(m):
            tm = a0 + (k + 0.5) * h
            kp, sp, nu = hist_fn(tm)
            mat = bianchi_mat(top, kp, sp, nu)
            u = expm(h * mat) @ u
    return u[low_idx, :]


def main() -> None:
    cmd = [
        "env",
        "CARGO_TARGET_DIR=/media/cosmosapjw/backup/research-backups/cosmosapjw/current/build/vigilode-s25-agy-af567c63",
        "cargo",
        "+stable",
        "run",
        "--offline",
        "--locked",
        "--profile",
        "measurement",
        "-p",
        "rodas5p-integrators",
        "--example",
        "physics_s25",
        "--",
        "g1",
    ]
    out = subprocess.check_output(cmd, cwd=ROOT, text=True)
    rows = list(csv.DictReader(io.StringIO(out)))

    specs = {
        "osc_shear_nu0": (lambda t: (0.9 / (1.0 + 0.5 * t), 0.6 * math.cos(3.0 * t), 0.0), 1.2, []),
        "osc_shear_nu2": (lambda t: (0.9 / (1.0 + 0.5 * t), 0.6 * math.cos(3.0 * t), 2.0), 1.2, []),
        "osc_shear_nu10": (lambda t: (0.9 / (1.0 + 0.5 * t), 0.6 * math.cos(3.0 * t), 10.0), 1.2, []),
        "osc_shear_nu25": (lambda t: (0.9 / (1.0 + 0.5 * t), 0.6 * math.cos(3.0 * t), 25.0), 1.2, []),
        "step_switch_nu_shear": (
            lambda t: (0.8, 0.5, 1.0) if t < 0.6 else (0.5, -0.7, 12.0),
            1.2,
            [0.6],
        ),
        "zero_shear_timedep_nu": (
            lambda t: (1.0, 0.0, 0.5 if t < 0.5 else 8.0),
            1.0,
            [0.5],
        ),
    }

    verified_rows = []
    all_sound = True
    for r in rows:
        name = r["case"]
        hist_fn, t_end, breaks = specs[name]
        l_cut = int(r["L"])
        u_cut = propagate_low_block(l_cut, hist_fn, t_end, breaks, n_seg=160)
        u_ref = propagate_low_block(40, hist_fn, t_end, breaks, n_seg=160)
        true_err = float(np.linalg.norm(u_ref - u_cut, ord=2))
        undamp = float(r["undamped_tier1_ref"])
        t1 = float(r["tier1_damped_metzler"])
        t2 = float(r["tier2_damped_adjoint_certified"])
        sound = (true_err <= t2) and (t2 <= t1 or name == "zero_shear_timedep_nu") and (t1 < undamp)
        if name == "zero_shear_timedep_nu":
            sound = (true_err <= t1) and (true_err <= t2) and (t1 < undamp)
        all_sound = all_sound and sound
        tighten_t1 = undamp / t1 if t1 > 0 else float("inf")
        tighten_t2 = undamp / t2 if t2 > 0 else float("inf")
        verified_rows.append(
            {
                "case": name,
                "L": l_cut,
                "top_adj": int(r["top_adj"]),
                "true_err_expm_L40": f"{true_err:.12e}",
                "undamped_tier1_ref": r["undamped_tier1_ref"],
                "tier1_damped_metzler": r["tier1_damped_metzler"],
                "tier2_damped_adjoint_certified": r["tier2_damped_adjoint_certified"],
                "certified_init_gain": r["certified_init_gain"],
                "certified_adj_tail": r["certified_adj_tail"],
                "tighten_vs_undamped_t1": f"{tighten_t1:.3f}",
                "tighten_vs_undamped_t2": f"{tighten_t2:.3f}",
                "sound": str(sound),
            }
        )

    csv_path = STEP_DIR / "g1_damped_closure_compare.csv"
    with csv_path.open("w", encoding="utf-8", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(verified_rows[0].keys()), lineterminator="\n")
        w.writeheader()
        w.writerows(verified_rows)

    parent_sha = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    sources = [
        "crates/rodas5p-integrators/examples/physics_s25/g1_bianchi_damped_closure.rs",
        "crates/rodas5p-integrators/examples/physics_s25/main.rs",
        "crates/rodas5p-integrators/examples/physics_s25/f1_integration_gate.rs",
        "research/vigilode_physics/s25/formal/s25_upgraded_theorems.lean",
    ]
    src_hashes = {
        rel: hashlib.sha256((ROOT / rel).read_bytes()).hexdigest()
        for rel in sources
    }
    res = {
        "step_id": "G1",
        "parent_sha": parent_sha,
        "verdict": "PASS_SCOPED" if all_sound else "FAIL_REPRODUCED",
        "all_sound": all_sound,
        "cases": verified_rows,
        "formal_evidence": {
            "mathharness_claims": {
                "M1a": {"claim_id": "C22edd4ec02", "ledger_status": "PROVED_EXACT_CERTIFICATE", "defined_where": ["(2 * l + 1) * (2 * l + 3) != 0", "(2 * l - 1) * (2 * l + 1) != 0"]},
                "M1b": {"claim_id": "C154b0f8ae0", "ledger_status": "PROVED_EXACT_CERTIFICATE", "defined_where": ["(2 * l + 1) * (2 * l + 3) != 0", "(2 * l - 1) * (2 * l + 1) != 0"]},
                "M1c": {"claim_id": "Cb00ab214b1", "ledger_status": "PROVED_FORMAL_KERNEL", "theorem": "mh_b00ab214b16055bc"},
                "M1c_pos": {"claim_id": "C78ec2aa55c", "ledger_status": "PROVED_EXACT_CERTIFICATE"},
            },
            "lean4_file": "research/vigilode_physics/s25/formal/s25_upgraded_theorems.lean",
            "wolfram_xact": "W1_shear_sym_vs_minus5half_P2_residuals = {{0,0},{2,0}}; dlnE_res=0; dmu_res=0",
        },
        "source_sha256": src_hashes,
        "oracle": "scipy.linalg.expm segmented midpoint product at L_ref=40 vs L=8 (n_seg=160)",
        "next_step": "G2",
    }
    (STEP_DIR / "result.json").write_text(json.dumps(res, indent=2) + "\n", encoding="utf-8")
    for row in verified_rows:
        print(
            f"{row['case']:22s} true={row['true_err_expm_L40']} t1={row['tier1_damped_metzler']} "
            f"t2={row['tier2_damped_adjoint_certified']} x_t1={row['tighten_vs_undamped_t1']} "
            f"x_t2={row['tighten_vs_undamped_t2']} sound={row['sound']}"
        )
    if not all_sound:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
