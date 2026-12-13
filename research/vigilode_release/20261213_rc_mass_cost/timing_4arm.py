#!/usr/bin/env python3
"""Four-build Williams 12-block C8 timing harness for VIGILODE-RC-MASS-COST.

Compares four clean, un-instrumented `--profile measurement` binaries on one
logical CPU:
  0. guard      (928f9952a, compiled with --cfg guard_baseline)
  1. safe_mass  (da25e5cd1)
  2. rc_extent  (bcc65791b)
  3. final      (current candidate)

Design: 12 blocks x 3 cyclic dimensions (64, 65, 180) x 4 Williams positions x
3 repetitions per cell = 432 runs. Reports median across the 12 blocks of the
paired ratios of 3-rep cell medians (`final/guard`, `final/safe_mass`,
`final/rc_extent`, `rc_extent/guard`, `safe_mass/guard`), separating direct and
observed steady allocations (mandatory 0 req / 0 B) from full setup allocations.
"""

from __future__ import annotations

import gzip
import hashlib
import json
import os
import subprocess
import sys
from pathlib import Path
from statistics import median


WILLIAMS_4 = [
    [0, 1, 3, 2],
    [1, 2, 0, 3],
    [2, 3, 1, 0],
    [3, 0, 2, 1],
]
NAMES = ["guard", "safe_mass", "rc_extent", "final"]
SIZES = [64, 65, 180]


def write_gz_bytes(path: Path, data: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("wb") as raw_f:
        with gzip.GzipFile(filename="", mode="wb", fileobj=raw_f, mtime=0) as gz:
            gz.write(data)


def main() -> None:
    if len(sys.argv) != 3:
        raise SystemExit("usage: timing_4arm.py <builds_dir> <packet_dir>")
    builds_dir = Path(sys.argv[1]).resolve()
    packet_dir = Path(sys.argv[2]).resolve()
    raw_dir = packet_dir / "raw"
    raw_dir.mkdir(parents=True, exist_ok=True)

    bins = [builds_dir / name / "cost-measurement" for name in NAMES]
    for b in bins:
        if not b.is_file():
            raise SystemExit(f"missing measurement binary: {b}")

    affinity = sorted(os.sched_getaffinity(0))
    cpu = affinity[len(affinity) // 3]
    os.sched_setaffinity(0, {cpu})

    env_base = dict(os.environ)
    env_base.update(
        {
            "RAYON_NUM_THREADS": "1",
            "OPENBLAS_NUM_THREADS": "1",
            "MKL_NUM_THREADS": "1",
            "OMP_NUM_THREADS": "1",
        }
    )

    witness_path = builds_dir / "timing_4arm.bits"
    fingerprints: dict[int, tuple[str, dict, int]] = {}
    witness_bytes: dict[int, bytes] = {}
    rows: list[dict] = []

    for block in range(12):
        order_n = SIZES[block % 3 :] + SIZES[: block % 3]
        for n in order_n:
            for pos, arm_idx in enumerate(WILLIAMS_4[block % 4]):
                arm_name = NAMES[arm_idx]
                for rep in range(3):
                    witness_path.unlink(missing_ok=True)
                    env = dict(env_base)
                    env["WITNESS"] = str(witness_path)
                    out = subprocess.check_output(
                        [str(bins[arm_idx]), arm_name, str(n), str(block)],
                        env=env,
                        timeout=150,
                    )
                    rec = json.loads(out)
                    raw = witness_path.read_bytes()
                    assert len(raw) >= 129 * n * 8 and (len(raw) // 8 - 129 * n) % (n + 1) == 0, (
                        f"unexpected witness byte length {len(raw)} for n={n}"
                    )
                    digest = hashlib.sha256(raw).hexdigest()
                    ref = fingerprints.setdefault(n, (digest, rec["counters"], rec["attempts"]))
                    assert ref == (digest, rec["counters"], rec["attempts"]), (
                        f"trajectory/counter mismatch n={n} arm={arm_name} rep={rep}: "
                        f"ref={ref} got={(digest, rec['counters'], rec['attempts'])}"
                    )
                    for alloc_key in (
                        "direct_alloc_requests",
                        "direct_alloc_bytes",
                        "steady_max_alloc_requests",
                        "steady_max_alloc_bytes",
                    ):
                        assert rec[alloc_key] == 0, f"nonzero {alloc_key}={rec[alloc_key]} at {arm_name} n={n}"
                    assert rec["sampled_intervals"] > 0
                    rec.update(
                        witness=digest,
                        position=pos,
                        rep=rep,
                        cpu=cpu,
                        load1=os.getloadavg()[0],
                    )
                    rows.append(rec)
                    if n not in witness_bytes:
                        witness_bytes[n] = raw
        print(f"block {block} done", flush=True)

    witness_path.unlink(missing_ok=True)

    # Save raw JSONL and witnesses with deterministic gzip mtime=0
    jsonl_payload = "".join(json.dumps(r, sort_keys=True) + "\n" for r in rows).encode("utf-8")
    write_gz_bytes(raw_dir / "final-timing.jsonl.gz", jsonl_payload)
    witness_sha: dict[str, str] = {}
    for n in SIZES:
        wb = witness_bytes[n]
        write_gz_bytes(raw_dir / f"witness-{n}.bits.gz", wb)
        witness_sha[str(n)] = hashlib.sha256(wb).hexdigest()

    # Compute Williams cell medians (median of 3 reps) and paired block ratio medians
    summary_dims: dict[str, dict] = {}
    speed_target_all_under_120 = True
    for n in SIZES:
        cell_total: dict[tuple[int, str], float] = {}
        cell_factor: dict[tuple[int, str], float] = {}
        cell_solve8: dict[tuple[int, str], float] = {}
        for block in range(12):
            for arm in NAMES:
                cell = [r for r in rows if r["n"] == n and r["block"] == block and r["arm"] == arm]
                assert len(cell) == 3
                cell_total[(block, arm)] = float(median(r["total_solve_ns"] for r in cell))
                cell_factor[(block, arm)] = float(median(r["factor_ns_per_call"] for r in cell))
                cell_solve8[(block, arm)] = float(median(r["solve_ns_per_8stages"] for r in cell))

        def block_ratio_stats(num_arm: str, den_arm: str, table: dict[tuple[int, str], float]) -> dict:
            ratios = [table[(b, num_arm)] / table[(b, den_arm)] for b in range(12)]
            return {
                "median": float(median(ratios)),
                "min": float(min(ratios)),
                "max": float(max(ratios)),
                "per_block": [round(x, 6) for x in ratios],
            }

        fg = block_ratio_stats("final", "guard", cell_total)
        if not (fg["median"] < 1.20):
            speed_target_all_under_120 = False

        alloc_by_arm = {}
        for arm in NAMES:
            arm_rows = [r for r in rows if r["n"] == n and r["arm"] == arm]
            alloc_by_arm[arm] = {
                "direct_alloc_requests": sorted({r["direct_alloc_requests"] for r in arm_rows}),
                "direct_alloc_bytes": sorted({r["direct_alloc_bytes"] for r in arm_rows}),
                "steady_max_alloc_requests": sorted({r["steady_max_alloc_requests"] for r in arm_rows}),
                "steady_max_alloc_bytes": sorted({r["steady_max_alloc_bytes"] for r in arm_rows}),
                "full_alloc_requests_median": float(median(r["full_alloc_requests"] for r in arm_rows)),
                "full_alloc_bytes_median": float(median(r["full_alloc_bytes"] for r in arm_rows)),
                "peak_rss_kb_median": float(median(r["peak_rss_kb"] for r in arm_rows)),
                "total_solve_ns_median": float(median(cell_total[(b, arm)] for b in range(12))),
                "factor_ns_per_call_median": float(median(cell_factor[(b, arm)] for b in range(12))),
                "solve_ns_per_8stages_median": float(median(cell_solve8[(b, arm)] for b in range(12))),
            }

        summary_dims[str(n)] = {
            "witness_sha256": witness_sha[str(n)],
            "counters": fingerprints[n][1],
            "attempts": fingerprints[n][2],
            "total_solve_ratio": {
                "final_over_guard": fg,
                "final_over_safe_mass": block_ratio_stats("final", "safe_mass", cell_total),
                "final_over_rc_extent": block_ratio_stats("final", "rc_extent", cell_total),
                "rc_extent_over_guard": block_ratio_stats("rc_extent", "guard", cell_total),
                "safe_mass_over_guard": block_ratio_stats("safe_mass", "guard", cell_total),
            },
            "direct_factor_ratio": {
                "final_over_guard": block_ratio_stats("final", "guard", cell_factor),
                "final_over_rc_extent": block_ratio_stats("final", "rc_extent", cell_factor),
            },
            "direct_solve8_ratio": {
                "final_over_guard": block_ratio_stats("final", "guard", cell_solve8),
                "final_over_rc_extent": block_ratio_stats("final", "rc_extent", cell_solve8),
            },
            "arms": alloc_by_arm,
        }

    summary = {
        "design": "4-build Williams 12-block x 3 cyclic dims x 3 reps = 432 runs",
        "cpu": cpu,
        "arms": NAMES,
        "dims": SIZES,
        "row_count": len(rows),
        "speed_target_threshold": 1.20,
        "speed_target_met_all_dims": speed_target_all_under_120,
        "per_dim": summary_dims,
    }
    (packet_dir / "C8_SUMMARY.json").write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n")
    print(json.dumps({
        "row_count": len(rows),
        "speed_target_met_all_dims": speed_target_all_under_120,
        "final_over_guard": {str(n): round(summary_dims[str(n)]["total_solve_ratio"]["final_over_guard"]["median"], 4) for n in SIZES},
        "rc_extent_over_guard": {str(n): round(summary_dims[str(n)]["total_solve_ratio"]["rc_extent_over_guard"]["median"], 4) for n in SIZES},
        "final_over_rc_extent": {str(n): round(summary_dims[str(n)]["total_solve_ratio"]["final_over_rc_extent"]["median"], 4) for n in SIZES},
    }, indent=2))


if __name__ == "__main__":
    main()
