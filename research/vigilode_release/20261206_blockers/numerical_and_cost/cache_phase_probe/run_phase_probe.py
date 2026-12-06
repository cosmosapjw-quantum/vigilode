#!/usr/bin/env python3
"""Execute the predeclared PROBE_PLAN.json serially as sole timing owner
(1 warmup + 7 AB/BA blocks x 3 reps + 2 GlobalAlloc runs + smoke verification)."""
from __future__ import annotations

import json
import os
import pathlib
import subprocess
import sys
import time

WT = pathlib.Path("/home/cosmosapjw/worktrees/vigilode-release-blockers-20261206")
PRESERVED_TARGET = pathlib.Path(
    "/home/cosmosapjw/vigilode-preserved/20261206-release-blockers/target"
)
PROBE_DIR = WT / "research/vigilode_release/20261206_blockers/numerical_and_cost/cache_phase_probe"
RAW_DIR = PROBE_DIR / "raw"
PLAN_PATH = PROBE_DIR / "PROBE_PLAN.json"
PROBE_BIN = PRESERVED_TARGET / "measurement/examples/frg_dense_cache_phase_probe"


def run_one(argv: list[str], budget_s: float) -> dict[str, object]:
    env = os.environ.copy()
    env.update(
        {
            "CARGO_TARGET_DIR": str(PRESERVED_TARGET),
            "CARGO_BUILD_JOBS": "2",
            "RUST_TEST_THREADS": "1",
            "RAYON_NUM_THREADS": "1",
            "OMP_NUM_THREADS": "1",
            "OPENBLAS_NUM_THREADS": "1",
            "MKL_NUM_THREADS": "1",
            "CARGO_NET_OFFLINE": "true",
        }
    )
    t0 = time.monotonic()
    res = subprocess.run(
        argv, cwd=str(WT), env=env, capture_output=True, text=True, timeout=budget_s, check=False
    )
    wall = time.monotonic() - t0
    if res.returncode != 0:
        raise RuntimeError(f"command failed ({res.returncode}): {argv}\nstderr={res.stderr}")
    return {"argv": argv, "exit_code": res.returncode, "wall_seconds": round(wall, 6)}


def main() -> int:
    if not PROBE_BIN.exists():
        print(f"ERROR: missing {PROBE_BIN}; compile --profile measurement first", file=sys.stderr)
        return 2
    plan = json.loads(PLAN_PATH.read_text())
    sched = plan["batching_and_schedule"]
    n_blocks = int(sched["independent_blocks"])
    n_reps = int(sched["technical_repetitions_per_block"])
    batch_k = int(sched["batch_k"])
    cap = float(plan["resource_caps"]["single_invocation_budget_seconds"])

    RAW_DIR.mkdir(parents=True, exist_ok=True)
    t_campaign = time.monotonic()
    runs = []

    # 0. Smoke check
    runs.append(
        {
            "stage": "smoke",
            **run_one(
                [str(PROBE_BIN), "--mode", "smoke", "--out", str(RAW_DIR / "smoke.json")], cap
            ),
        }
    )

    # 1. Warmup block (block 0, discarded from statistics)
    for arm in ["recompute_baseline", "dense_row_cache"]:
        runs.append(
            {
                "stage": f"warmup_{arm}",
                **run_one(
                    [
                        str(PROBE_BIN),
                        "--mode",
                        "timing",
                        "--arm",
                        arm,
                        "--block",
                        "0",
                        "--reps",
                        "1",
                        "--batch-k",
                        str(batch_k),
                        "--out",
                        str(RAW_DIR / f"warmup_{arm}.json"),
                    ],
                    cap,
                ),
            }
        )

    # 2. 7 independent AB/BA alternating blocks
    for b in range(1, n_blocks + 1):
        order = (
            ["recompute_baseline", "dense_row_cache"]
            if b % 2 == 1
            else ["dense_row_cache", "recompute_baseline"]
        )
        for arm in order:
            out_path = RAW_DIR / f"block{b:02d}_{arm}.json"
            runs.append(
                {
                    "stage": f"block{b:02d}_{arm}",
                    **run_one(
                        [
                            str(PROBE_BIN),
                            "--mode",
                            "timing",
                            "--arm",
                            arm,
                            "--block",
                            str(b),
                            "--reps",
                            str(n_reps),
                            "--batch-k",
                            str(batch_k),
                            "--out",
                            str(out_path),
                        ],
                        cap,
                    ),
                }
            )

    # 3. 2 separate GlobalAlloc runs
    for arm in ["recompute_baseline", "dense_row_cache"]:
        out_path = RAW_DIR / f"alloc_{arm}.json"
        runs.append(
            {
                "stage": f"alloc_{arm}",
                **run_one(
                    [
                        str(PROBE_BIN),
                        "--mode",
                        "alloc",
                        "--arm",
                        arm,
                        "--out",
                        str(out_path),
                    ],
                    cap,
                ),
            }
        )

    campaign_wall = round(time.monotonic() - t_campaign, 6)
    manifest = {
        "schema": "vigilode.frg-cache-phase-probe-campaign.v1",
        "campaign_wall_seconds": campaign_wall,
        "total_invocations": len(runs),
        "runs": runs,
    }
    (RAW_DIR / "CAMPAIGN_RECEIPT.json").write_text(json.dumps(manifest, indent=2) + "\n")
    print(f"PHASE_PROBE_CAMPAIGN_DONE wall={campaign_wall}s runs={len(runs)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
