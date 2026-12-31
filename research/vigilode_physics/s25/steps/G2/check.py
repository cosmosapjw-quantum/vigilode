#!/usr/bin/env python3
"""G2 verification: isolated temporal orders (RK2/RK3/SSP-RK(10,4)) and 18-row joint sphere suite."""
from __future__ import annotations

import csv
import hashlib
import io
import json
import math
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[5]
STEP_DIR = Path(__file__).resolve().parent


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
        "g2",
    ]
    out = subprocess.check_output(cmd, cwd=ROOT, text=True)
    rows = list(csv.DictReader(io.StringIO(out)))

    temp_rows = [r for r in rows if r["kind"] == "temporal_iso"]
    joint_rows = [r for r in rows if r["kind"] == "joint_suite"]

    # Temporal orders using actual step counts: log(e1/e2) / log(steps2/steps1)
    temp_orders = {}
    for scheme in ("ssp_rk2", "ssp_rk3", "ssp_rk104"):
        sr = [r for r in temp_rows if r["scheme"] == scheme]
        orders = []
        for a, b in zip(sr[:-1], sr[1:]):
            s1, s2 = int(a["steps"]), int(b["steps"])
            e1, e2 = float(a["all_linf_err"]), float(b["all_linf_err"])
            orders.append(math.log(e1 / e2) / math.log(s2 / s1))
        temp_orders[scheme] = orders

    # Joint space-time interior orders
    joint_orders = {}
    for fam in ("smooth_pos", "rotated_smooth"):
        fr = sorted([r for r in joint_rows if r["family"] == fam], key=lambda x: int(x["nt"]))
        pairs = {}
        for a, b in zip(fr[:-1], fr[1:]):
            e1, e2 = float(a["interior_linf_err"]), float(b["interior_linf_err"])
            pairs[f"{a['nt']}->{b['nt']}"] = math.log2(e1 / e2)
        joint_orders[fam] = pairs

    all_nonneg = all(float(r["min_val"]) >= 0.0 for r in rows)
    all_mass_ok = all(abs(float(r["mass_drift"])) < 1e-12 for r in rows)
    smooth_zero_lim = all(
        float(r["limiter_active_ratio"]) == 0.0
        for r in joint_rows
        if r["family"] in ("constant", "smooth_pos", "rotated_smooth")
    )
    ok = (
        all_nonneg
        and all_mass_ok
        and smooth_zero_lim
        and temp_orders["ssp_rk104"][-1] > 3.85
        and joint_orders["smooth_pos"]["32->64"] > 3.9
        and joint_orders["rotated_smooth"]["32->64"] > 3.9
    )

    with (STEP_DIR / "g2_temporal_iso.csv").open("w", encoding="utf-8", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(temp_rows[0].keys()), lineterminator="\n")
        w.writeheader()
        w.writerows(temp_rows)
    with (STEP_DIR / "g2_joint_suite.csv").open("w", encoding="utf-8", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(joint_rows[0].keys()), lineterminator="\n")
        w.writeheader()
        w.writerows(joint_rows)

    parent_sha = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    sources = [
        "crates/rodas5p-integrators/examples/physics_s25/g2_sphere_fct_rk4.rs",
        "crates/rodas5p-integrators/examples/physics_s25/main.rs",
        "crates/rodas5p-integrators/examples/physics_s25/f1_integration_gate.rs",
    ]
    src_hashes = {rel: hashlib.sha256((ROOT / rel).read_bytes()).hexdigest() for rel in sources}

    res = {
        "step_id": "G2",
        "parent_sha": parent_sha,
        "verdict": "PASS_SCOPED" if ok else "FAIL_REPRODUCED",
        "all_nonneg": all_nonneg,
        "all_mass_ok": all_mass_ok,
        "smooth_zero_limiter": smooth_zero_lim,
        "max_abs_mass_drift": max(abs(float(r["mass_drift"])) for r in rows),
        "temporal_orders": temp_orders,
        "joint_interior_orders": joint_orders,
        "joint_row_count": len(joint_rows),
        "formal_evidence": {
            "mathharness_claims": {
                "M2a": {"claim_id": "C215340cb4c", "ledger_status": "PROVED_FORMAL_KERNEL", "theorem": "mh_215340cb4c5c3202"},
                "M2b": {"claim_id": "C57356e8fd3", "ledger_status": "PROVED_FORMAL_KERNEL", "theorem": "mh_57356e8fd345a6b3"},
            },
            "lean4_theorems": [
                "stencil_fourth_moment_barrier",
                "fct_pairwise_mass_conservation",
                "fct_donor_step_nonneg",
                "ssp_rk104_weights_convex",
                "ssp_rk104_butcher_trees_order4_exact",
            ],
            "wolfram_w2": "W2_SSPRK104_8_trees = {1, 1/2, 1/3, 1/6, 1/4, 1/8, 1/12, 1/24} (True)",
        },
        "source_sha256": src_hashes,
        "next_step": "G3",
    }
    (STEP_DIR / "result.json").write_text(json.dumps(res, indent=2) + "\n", encoding="utf-8")
    print("temporal_orders:", {k: [round(x, 3) for x in v] for k, v in temp_orders.items()})
    print("joint_interior_orders:", {k: {p: round(x, 3) for p, x in v.items()} for k, v in joint_orders.items()})
    print(f"all_nonneg={all_nonneg} all_mass_ok={all_mass_ok} smooth_zero_lim={smooth_zero_lim} ok={ok}")
    if not ok:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
