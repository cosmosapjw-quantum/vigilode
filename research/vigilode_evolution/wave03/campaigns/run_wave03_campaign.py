#!/usr/bin/env python3
"""Finite-capped, checkpointed C8 native + diagnostic campaign runner for VIGILODE-EVO-v1.0 wave03.

Executes against clean Commit 1 EXEC_SHA (--profile measurement binaries):
  1. Train error-only calibration on half-decade 11-rtol grid (NC2, NL2, PR2, IMEX-5, IMEX-6).
  2. Calibration freeze (C8_CALIBRATION_FREEZE.json) using exact match_curves (ratio <= 1.25).
  3. Deduplicated paired full-cost timing (3 warmups + 15 alternating AB/BA blocks, fresh & reuse,
     10,000-draw bootstrap seed=20261204) + separate callbacks & CountingAllocator parity audits
     for official seed pairs FIRST, then ablations & cross controls.
  4. Diagnostic split sweep (H03, H05, H06, H07, H08, H09, H10) + H08@1e-6 paired blocks
     (strictly diagnostic / not_fresh_holdout / eligible_learning=false).
"""
from __future__ import annotations

import datetime
import hashlib
import json
import math
import os
import pathlib
import platform
import random
import statistics
import struct
import subprocess
import sys
import time

ROOT = pathlib.Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / "tools/mathharness_vigilode"))
from mathharness_vigilode.evidence import match_curves  # noqa: E402

CAMP_DIR = pathlib.Path(__file__).resolve().parent
CKPT_PATH = CAMP_DIR / "paired_checkpoint.jsonl"
CAL_CKPT_PATH = CAMP_DIR / "calibration_checkpoint.jsonl"

TRAIN_CASES = ["NC2", "NL2", "PR2", "IMEX-5", "IMEX-6"]
DIAG_CASES = ["H03", "H05", "H06", "H07", "H08", "H09", "H10"]
ALL_ARMS = [
    "dd-seed",
    "dd-08",
    "dd-off",
    "ps-seed",
    "ps-03",
    "ps-12",
    "rl-seed",
    "rl-04",
    "rl-02",
    "ss-seed",
    "rodas-mf",
]
RTOLS = [1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7, 3e-8, 1e-8, 3e-9, 1e-9]
TARGETS = [1e-4, 1e-6, 1e-8]

OFFICIAL_SEED_PAIRS = [
    ("dd-08", "dd-seed"),
    ("ps-03", "ps-seed"),
    ("rl-04", "rl-seed"),
]
ABLATION_AND_CROSS_PAIRS = [
    ("dd-08", "dd-off"),
    ("dd-08", "rodas-mf"),
    ("ps-03", "ps-12"),
    ("ps-03", "ss-seed"),
    ("ps-03", "rodas-mf"),
    ("rl-04", "rl-02"),
    ("rl-04", "rodas-mf"),
]

THREAD_ENV = {
    "OMP_NUM_THREADS": "1",
    "OPENBLAS_NUM_THREADS": "1",
    "MKL_NUM_THREADS": "1",
    "RAYON_NUM_THREADS": "1",
    "NUMEXPR_NUM_THREADS": "1",
    "VECLIB_MAXIMUM_THREADS": "1",
}
PER_NATIVE_TIMEOUT_S = 120
PER_NATIVE_MEM_BYTES = 8589934592  # 8 GiB
NON_SEED_SOFT_WALL_CAP_S = 5400.0
WAVE_WALL_CAP_S = 6600.0  # leaves >= 600s margin under 7200s wave cap for 16-job external bench
BOOTSTRAP_DRAWS = 10000
BOOTSTRAP_SEED = 20261204
WARMUP_BLOCKS = 3
MEASURED_BLOCKS = 15

KST = datetime.timezone(datetime.timedelta(hours=9))


def sha256_file(path: pathlib.Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def vector_sha256(times: list[float], states: list[list[float]]) -> str:
    h = hashlib.sha256()
    h.update(struct.pack("<QQ", len(times), len(states[0]) if states else 0))
    for t in times:
        h.update(struct.pack("<d", float(t)))
    for row in states:
        for v in row:
            h.update(struct.pack("<d", float(v)))
    return h.hexdigest()


def rel_l2(a: list[float], b: list[float]) -> float:
    num = math.sqrt(sum((x - y) * (x - y) for x, y in zip(a, b)))
    den = max(math.sqrt(sum(y * y for y in b)), 1e-30)
    return num / den


def bootstrap_speedup_ci(
    log_ratios: list[float],
    seed: int = BOOTSTRAP_SEED,
    draws: int = BOOTSTRAP_DRAWS,
) -> list[float]:
    rng = random.Random(seed)
    n = len(log_ratios)
    meds = []
    for _ in range(draws):
        sample = [log_ratios[rng.randrange(n)] for _ in range(n)]
        meds.append(statistics.median(sample))
    meds.sort()
    return [math.exp(meds[int(0.025 * draws)]), math.exp(meds[int(0.975 * draws)])]


def load_references() -> dict:
    h2 = json.loads((ROOT / "research/vigilode_rdi/H2/REFERENCES.json").read_text())["cases"]
    h0 = json.loads((ROOT / "research/vigilode_rdi/H0/REFERENCES.json").read_text())["cases"]
    v2 = json.loads((ROOT / "research/vigilode_rdi/V2/REFERENCES.json").read_text())["cases"]
    refs = {}
    for c in ["NC2", "NL2", "PR2"]:
        refs[c] = {
            "states": h2[c]["reference"],
            "proxy": float(h2[c]["proxy"]),
            "source": "research/vigilode_rdi/H2/REFERENCES.json",
        }
    for c in ["IMEX-5", "IMEX-6"]:
        refs[c] = {
            "states": h0[c]["reference"],
            "proxy": float(h0[c]["proxy"]),
            "source": "research/vigilode_rdi/H0/REFERENCES.json",
        }
    for c in DIAG_CASES:
        refs[c] = {
            "states": v2[c]["states"],
            "proxy": float(v2[c]["reference_proxy"]),
            "source": "research/vigilode_rdi/V2/REFERENCES.json",
        }
    return refs


def append_jsonl(path: pathlib.Path, obj: dict) -> None:
    with path.open("a", encoding="utf-8") as f:
        f.write(json.dumps(obj, ensure_ascii=False, allow_nan=False) + "\n")
        f.flush()
        os.fsync(f.fileno())


def load_jsonl_map(path: pathlib.Path, key_fn) -> dict:
    out = {}
    if not path.is_file():
        return out
    with path.open("r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line:
                continue
            obj = json.loads(line)
            out[key_fn(obj)] = obj
    return out


class Runner:
    def __init__(self, refs: dict):
        self.refs = refs
        self.bins = {
            "plain": ROOT / "target/measurement/examples/rdi_evo_wave03",
            "callbacks": ROOT / "target/measurement/examples/rdi_evo_wave03",
            "allocation": ROOT / "target/measurement/examples/rdi_evo_wave03_alloc",
        }
        for k, p in self.bins.items():
            if not p.is_file():
                raise FileNotFoundError(f"missing measurement binary ({k}): {p}")
        self.env = os.environ.copy()
        self.env.update(THREAD_ENV)
        self.wall_start = time.monotonic()
        self.counts = {
            "total_invocations": 0,
            "success": 0,
            "unsupported": 0,
            "incomplete": 0,
            "timeout": 0,
            "error": 0,
        }

    def elapsed(self) -> float:
        return time.monotonic() - self.wall_start

    def invoke(
        self,
        case: str,
        arm: str,
        mode: str,
        lifecycle: str,
        rtol: float,
    ) -> dict:
        if self.elapsed() > WAVE_WALL_CAP_S:
            raise RuntimeError(f"hit conservative wave wall cap {WAVE_WALL_CAP_S}s")
        self.counts["total_invocations"] += 1
        cmd = [
            "taskset",
            "-c",
            "0",
            "prlimit",
            f"--as={PER_NATIVE_MEM_BYTES}",
            str(self.bins[mode]),
            "run",
            case,
            arm,
            mode,
            lifecycle,
            f"{rtol:.6g}",
        ]
        t0 = time.monotonic()
        try:
            proc = subprocess.run(
                cmd,
                cwd=str(ROOT),
                env=self.env,
                capture_output=True,
                text=True,
                timeout=PER_NATIVE_TIMEOUT_S,
            )
            wall_s = time.monotonic() - t0
        except subprocess.TimeoutExpired:
            self.counts["timeout"] += 1
            return {
                "status": "timeout",
                "case": case,
                "arm": arm,
                "mode": mode,
                "lifecycle": lifecycle,
                "rtol": rtol,
                "wall_s": time.monotonic() - t0,
            }
        if proc.returncode != 0:
            self.counts["error"] += 1
            return {
                "status": "error",
                "case": case,
                "arm": arm,
                "mode": mode,
                "lifecycle": lifecycle,
                "rtol": rtol,
                "returncode": proc.returncode,
                "stderr": proc.stderr[-400:],
                "wall_s": wall_s,
            }
        doc = json.loads(proc.stdout)
        st = doc["status"]
        if st == "unsupported":
            self.counts["unsupported"] += 1
            return {
                "status": "unsupported",
                "reason": doc.get("reason", ""),
                "case": case,
                "arm": arm,
                "mode": mode,
                "lifecycle": lifecycle,
                "rtol": rtol,
                "wall_s": wall_s,
            }
        meas = doc["measured"]
        nat = meas["native"]
        states = meas["states"]
        times = meas["actual_output_times"]
        ref_info = self.refs[case]
        ref_states = ref_info["states"]
        proxy = ref_info["proxy"]
        err = None
        if st == "success" and len(states) == len(ref_states):
            err = max(rel_l2(s, r) for s, r in zip(states, ref_states))
            if not math.isfinite(err):
                err = None
                st = "incomplete"
        if st == "success":
            self.counts["success"] += 1
        else:
            self.counts["incomplete"] += 1
        return {
            "status": st,
            "case": case,
            "split": doc["split"],
            "arm": arm,
            "mode": mode,
            "lifecycle": lifecycle,
            "rtol": rtol,
            "atol": doc["atol"],
            "n": doc["n"],
            "T": doc["T"],
            "solver_seconds": float(doc["phases"]["solver_seconds"]),
            "setup_seconds": float(doc["phases"]["caller_setup"]["seconds"]),
            "integration_seconds": float(meas["phases"]["integration_api"]["seconds"]),
            "output_seconds": float(meas["phases"]["post_output"]["seconds"]),
            "error": err,
            "reference_proxy": proxy,
            "error_upper": (err + proxy) if err is not None else None,
            "error_lower": max(0.0, err - proxy) if err is not None else None,
            "vector_sha256": vector_sha256(times, states),
            "output_points": len(times),
            "attempts": nat["attempts"],
            "accepted": nat["accepted"],
            "rejected": nat["rejected"],
            "message": nat["message"],
            "work": nat["work"],
            "extra": nat.get("extra"),
            "rust_allocation_setup": doc["phases"]["caller_setup"]["rust_allocation"],
            "rust_allocation_integration": meas["phases"]["integration_api"]["rust_allocation"],
            "callback_audit": meas["callback_audit"],
            "contract_metadata": doc["contract_metadata"],
            "wall_s": wall_s,
        }


def run_calibration(runner: Runner) -> dict:
    cached = load_jsonl_map(CAL_CKPT_PATH, lambda r: (r["case"], r["arm"], f"{r['rtol']:.6g}"))
    grid: dict[str, dict[str, list[dict]]] = {c: {} for c in TRAIN_CASES}
    for case in TRAIN_CASES:
        for arm in ALL_ARMS:
            rows = []
            consec_incomplete = 0
            unsupported_reason = None
            for rtol in RTOLS:
                key = (case, arm, f"{rtol:.6g}")
                if key in cached:
                    rec = cached[key]
                elif unsupported_reason is not None:
                    rec = {
                        "status": "unsupported",
                        "reason": unsupported_reason,
                        "case": case,
                        "arm": arm,
                        "mode": "plain",
                        "lifecycle": "fresh",
                        "rtol": rtol,
                        "dedup_from_first_rtol": True,
                    }
                    append_jsonl(CAL_CKPT_PATH, rec)
                elif consec_incomplete >= 2 and arm in ("ps-seed", "ps-03", "ps-12"):
                    rec = {
                        "status": "incomplete",
                        "reason": "skipped_after_2_consecutive_max_attempts_on_coarser_rtol",
                        "case": case,
                        "arm": arm,
                        "mode": "plain",
                        "lifecycle": "fresh",
                        "rtol": rtol,
                    }
                    append_jsonl(CAL_CKPT_PATH, rec)
                else:
                    rec = runner.invoke(case, arm, "plain", "fresh", rtol)
                    append_jsonl(CAL_CKPT_PATH, rec)
                if rec["status"] == "unsupported":
                    unsupported_reason = rec.get("reason", "unsupported")
                elif rec["status"] == "incomplete" and rec.get("attempts", 0) >= 10000:
                    consec_incomplete += 1
                else:
                    consec_incomplete = 0
                rows.append(rec)
            grid[case][arm] = rows
            ok_cnt = sum(1 for r in rows if r["status"] == "success")
            print(
                f"[CAL] {case:6s} {arm:10s}: ok={ok_cnt}/11 elapsed={runner.elapsed():.1f}s",
                flush=True,
            )
    return grid


def freeze_calibration(grid: dict, exec_sha: str) -> dict:
    all_pairs = OFFICIAL_SEED_PAIRS + ABLATION_AND_CROSS_PAIRS
    matches = []
    for case in TRAIN_CASES:
        proxy = None
        for r in grid[case]["ss-seed"]:
            if r.get("reference_proxy") is not None:
                proxy = r["reference_proxy"]
                break
        for cand_arm, base_arm in all_pairs:
            cand_pts = [
                {
                    "rtol": r["rtol"],
                    "error": r["error"],
                    "accepted": r["accepted"],
                    "solver_seconds": r["solver_seconds"],
                }
                for r in grid[case][cand_arm]
                if r["status"] == "success" and r.get("error") is not None
            ]
            base_pts = [
                {
                    "rtol": r["rtol"],
                    "error": r["error"],
                    "accepted": r["accepted"],
                    "solver_seconds": r["solver_seconds"],
                }
                for r in grid[case][base_arm]
                if r["status"] == "success" and r.get("error") is not None
            ]
            cand_unsup = all(r["status"] == "unsupported" for r in grid[case][cand_arm])
            base_unsup = all(r["status"] == "unsupported" for r in grid[case][base_arm])
            for target in TARGETS:
                if cand_unsup or base_unsup:
                    matches.append({
                        "case": case,
                        "candidate_arm": cand_arm,
                        "baseline_arm": base_arm,
                        "official_seed_pair": (cand_arm, base_arm) in OFFICIAL_SEED_PAIRS,
                        "target": target,
                        "status": "UNSUPPORTED",
                        "reason": "candidate_or_baseline_out_of_domain",
                    })
                    continue
                if not cand_pts or not base_pts or proxy is None:
                    matches.append({
                        "case": case,
                        "candidate_arm": cand_arm,
                        "baseline_arm": base_arm,
                        "official_seed_pair": (cand_arm, base_arm) in OFFICIAL_SEED_PAIRS,
                        "target": target,
                        "status": "NO_MATCH",
                        "reason": "insufficient_converged_calibration_points",
                    })
                    continue
                c_curve = [
                    {"id": f"{p['rtol']:.6g}", "status": "success", "error": p["error"], "proxy": proxy}
                    for p in cand_pts
                ]
                b_curve = [
                    {"id": f"{p['rtol']:.6g}", "status": "success", "error": p["error"], "proxy": proxy}
                    for p in base_pts
                ]
                m = match_curves(c_curve, b_curve, target=target, ratio_limit=1.25)
                if m["status"] == "MATCHED":
                    c_rtol = float(m["candidate"])
                    b_rtol = float(m["baseline"])
                    c_err = next(p["error"] for p in cand_pts if f"{p['rtol']:.6g}" == m["candidate"])
                    b_err = next(p["error"] for p in base_pts if f"{p['rtol']:.6g}" == m["baseline"])
                    matches.append({
                        "case": case,
                        "candidate_arm": cand_arm,
                        "baseline_arm": base_arm,
                        "official_seed_pair": (cand_arm, base_arm) in OFFICIAL_SEED_PAIRS,
                        "target": target,
                        "status": "MATCHED",
                        "cand_rtol": c_rtol,
                        "base_rtol": b_rtol,
                        "cand_error": c_err,
                        "base_error": b_err,
                        "reference_proxy": proxy,
                        "error_ratio_upper": m["error_ratio_upper"],
                    })
                else:
                    matches.append({
                        "case": case,
                        "candidate_arm": cand_arm,
                        "baseline_arm": base_arm,
                        "official_seed_pair": (cand_arm, base_arm) in OFFICIAL_SEED_PAIRS,
                        "target": target,
                        "status": m["status"],
                        "reason": "no_pair_within_1.25_ratio",
                    })
    freeze = {
        "schema": "vigilode-evo-wave03-c8-calibration-freeze-v1",
        "frozen_at_kst": datetime.datetime.now(KST).isoformat(),
        "exec_sha": exec_sha,
        "rtol_grid": RTOLS,
        "targets": TARGETS,
        "official_seed_pairs": [list(p) for p in OFFICIAL_SEED_PAIRS],
        "ablation_and_cross_pairs": [list(p) for p in ABLATION_AND_CROSS_PAIRS],
        "calibration_summary": {
            c: {
                a: [
                    {
                        "rtol": r["rtol"],
                        "status": r["status"],
                        "error": r.get("error"),
                        "accepted": r.get("accepted"),
                        "rejected": r.get("rejected"),
                        "solver_seconds": r.get("solver_seconds"),
                        "reason": r.get("reason"),
                    }
                    for r in grid[c][a]
                ]
                for a in ALL_ARMS
            }
            for c in TRAIN_CASES
        },
        "matches": matches,
    }
    out_path = CAMP_DIR / "C8_CALIBRATION_FREEZE.json"
    out_path.write_text(json.dumps(freeze, indent=2, ensure_ascii=False, allow_nan=False) + "\n")
    matched_cnt = sum(1 for m in matches if m["status"] == "MATCHED")
    seed_matched_cnt = sum(
        1 for m in matches if m["status"] == "MATCHED" and m["official_seed_pair"]
    )
    print(
        f"[FREEZE] wrote {out_path} (total matched={matched_cnt}/{len(matches)}, "
        f"official_seed_matched={seed_matched_cnt})",
        flush=True,
    )
    return freeze


def run_paired_cell(
    runner: Runner,
    case: str,
    cand_arm: str,
    base_arm: str,
    cand_rtol: float,
    base_rtol: float,
    lifecycle: str,
    targets: list[float],
    official_seed_pair: bool,
    split: str = "train",
) -> dict:
    for w in range(WARMUP_BLOCKS):
        if w % 2 == 0:
            runner.invoke(case, cand_arm, "plain", lifecycle, cand_rtol)
            runner.invoke(case, base_arm, "plain", lifecycle, base_rtol)
        else:
            runner.invoke(case, base_arm, "plain", lifecycle, base_rtol)
            runner.invoke(case, cand_arm, "plain", lifecycle, cand_rtol)

    paired_times = []
    log_ratios = []
    cand_ref_run = None
    base_ref_run = None
    for b in range(MEASURED_BLOCKS):
        if b % 2 == 0:
            rc = runner.invoke(case, cand_arm, "plain", lifecycle, cand_rtol)
            rb = runner.invoke(case, base_arm, "plain", lifecycle, base_rtol)
        else:
            rb = runner.invoke(case, base_arm, "plain", lifecycle, base_rtol)
            rc = runner.invoke(case, cand_arm, "plain", lifecycle, cand_rtol)
        if rc["status"] != "success" or rb["status"] != "success":
            return {
                "cell_id": f"{split}:{case}:{cand_arm}:{base_arm}:{cand_rtol:.6g}:{base_rtol:.6g}:{lifecycle}",
                "split": split,
                "case": case,
                "candidate_arm": cand_arm,
                "baseline_arm": base_arm,
                "cand_rtol": cand_rtol,
                "base_rtol": base_rtol,
                "lifecycle": lifecycle,
                "targets": targets,
                "official_seed_pair": official_seed_pair,
                "status": "FAILED_PAIR_BLOCK",
                "cand_status": rc["status"],
                "base_status": rb["status"],
            }
        tc = rc["solver_seconds"]
        tb = rb["solver_seconds"]
        paired_times.append({"baseline": tb, "candidate": tc})
        log_ratios.append(math.log(tb / tc))
        if cand_ref_run is None:
            cand_ref_run = rc
            base_ref_run = rb

    rc_cb = runner.invoke(case, cand_arm, "callbacks", lifecycle, cand_rtol)
    rb_cb = runner.invoke(case, base_arm, "callbacks", lifecycle, base_rtol)
    rc_al = runner.invoke(case, cand_arm, "allocation", lifecycle, cand_rtol)
    rb_al = runner.invoke(case, base_arm, "allocation", lifecycle, base_rtol)

    parity_ok = (
        rc_cb["status"] == "success"
        and rb_cb["status"] == "success"
        and rc_al["status"] == "success"
        and rb_al["status"] == "success"
        and rc_cb["vector_sha256"] == cand_ref_run["vector_sha256"]
        and rc_al["vector_sha256"] == cand_ref_run["vector_sha256"]
        and rb_cb["vector_sha256"] == base_ref_run["vector_sha256"]
        and rb_al["vector_sha256"] == base_ref_run["vector_sha256"]
        and rc_cb["work"] == cand_ref_run["work"]
        and rc_al["work"] == cand_ref_run["work"]
        and rb_cb["work"] == base_ref_run["work"]
        and rb_al["work"] == base_ref_run["work"]
    )

    med_log = statistics.median(log_ratios)
    med_speedup = math.exp(med_log)
    ci_95 = bootstrap_speedup_ci(log_ratios)
    proxy = cand_ref_run["reference_proxy"]
    c_up = cand_ref_run["error_upper"]
    b_up = base_ref_run["error_upper"]
    c_lo = max(cand_ref_run["error_lower"], 1e-30)
    b_lo = max(base_ref_run["error_lower"], 1e-30)
    ratio_up = max(c_up, b_up) / min(c_lo, b_lo)

    return {
        "cell_id": f"{split}:{case}:{cand_arm}:{base_arm}:{cand_rtol:.6g}:{base_rtol:.6g}:{lifecycle}",
        "split": split,
        "case": case,
        "candidate_arm": cand_arm,
        "baseline_arm": base_arm,
        "cand_rtol": cand_rtol,
        "base_rtol": base_rtol,
        "lifecycle": lifecycle,
        "targets": targets,
        "official_seed_pair": official_seed_pair,
        "status": "MATCHED",
        "n_pairs": len(paired_times),
        "median_speedup": med_speedup,
        "median_log_speedup": med_log,
        "min_log_speedup": min(log_ratios),
        "max_log_speedup": max(log_ratios),
        "bootstrap_ci_95": ci_95,
        "cand_median_seconds": statistics.median(p["candidate"] for p in paired_times),
        "base_median_seconds": statistics.median(p["baseline"] for p in paired_times),
        "paired_times": paired_times,
        "cand_error": cand_ref_run["error"],
        "base_error": base_ref_run["error"],
        "cand_error_upper": c_up,
        "base_error_upper": b_up,
        "reference_proxy": proxy,
        "error_ratio_upper": ratio_up,
        "cand_work": cand_ref_run["work"],
        "base_work": base_ref_run["work"],
        "cand_accepted": cand_ref_run["accepted"],
        "cand_rejected": cand_ref_run["rejected"],
        "base_accepted": base_ref_run["accepted"],
        "base_rejected": base_ref_run["rejected"],
        "cand_extra": cand_ref_run["extra"],
        "base_extra": base_ref_run["extra"],
        "cand_alloc_setup": rc_al.get("rust_allocation_setup"),
        "cand_alloc_integration": rc_al.get("rust_allocation_integration"),
        "base_alloc_setup": rb_al.get("rust_allocation_setup"),
        "base_alloc_integration": rb_al.get("rust_allocation_integration"),
        "cand_callback_audit": rc_cb.get("callback_audit"),
        "base_callback_audit": rb_cb.get("callback_audit"),
        "parity_ok": parity_ok,
        "timing_authority": "diagnostic_only",
    }


def main() -> None:
    exec_sha = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=str(ROOT), text=True).strip()
    refs = load_references()
    runner = Runner(refs)

    # 1. Calibration + Freeze
    grid = run_calibration(runner)
    freeze = freeze_calibration(grid, exec_sha)

    # 2. Deduplicate unique (case, cand_arm, base_arm, cand_rtol, base_rtol) cells across targets
    dedup_cells: dict[tuple, dict] = {}
    for m in freeze["matches"]:
        if m["status"] != "MATCHED":
            continue
        k = (m["case"], m["candidate_arm"], m["baseline_arm"], m["cand_rtol"], m["base_rtol"])
        if k not in dedup_cells:
            dedup_cells[k] = {
                "case": m["case"],
                "candidate_arm": m["candidate_arm"],
                "baseline_arm": m["baseline_arm"],
                "cand_rtol": m["cand_rtol"],
                "base_rtol": m["base_rtol"],
                "official_seed_pair": m["official_seed_pair"],
                "targets": [m["target"]],
            }
        else:
            dedup_cells[k]["targets"].append(m["target"])

    def cell_priority(item):
        c = item[1]
        pair = (c["candidate_arm"], c["baseline_arm"])
        if c["official_seed_pair"]:
            grp = 0
        elif pair in (("dd-08", "dd-off"), ("rl-04", "rl-02"), ("ps-03", "ps-12")):
            grp = 1
        else:
            grp = 2
        return (grp, TRAIN_CASES.index(c["case"]), pair, -c["cand_rtol"])

    ordered_cells = sorted(dedup_cells.items(), key=cell_priority)
    print(
        f"[PAIRED] {len(ordered_cells)} unique train cells x 2 lifecycles = "
        f"{2 * len(ordered_cells)} timed cells",
        flush=True,
    )

    cal_summary = freeze["calibration_summary"]

    def cal_lookup(case_name: str, arm_name: str, rtol_val: float) -> dict:
        for row in cal_summary[case_name][arm_name]:
            if abs(row["rtol"] - rtol_val) < 1e-15:
                return row
        return {}

    done_ckpt = load_jsonl_map(CKPT_PATH, lambda r: r["cell_id"])
    train_paired_results = []
    for _, spec in ordered_cells:
        for lifecycle in ("fresh", "reuse"):
            cid = (
                f"train:{spec['case']}:{spec['candidate_arm']}:{spec['baseline_arm']}:"
                f"{spec['cand_rtol']:.6g}:{spec['base_rtol']:.6g}:{lifecycle}"
            )
            c_row = cal_lookup(spec["case"], spec["candidate_arm"], spec["cand_rtol"])
            b_row = cal_lookup(spec["case"], spec["baseline_arm"], spec["base_rtol"])
            c_s = float(c_row.get("solver_seconds") or 0.0)
            b_s = float(b_row.get("solver_seconds") or 0.0)
            if cid in done_ckpt:
                rec = done_ckpt[cid]
            elif (
                not spec["official_seed_pair"]
                and (
                    (
                        spec["case"] == "IMEX-5"
                        and spec["candidate_arm"] in ("ps-03", "ps-12")
                        and max(c_s, b_s) >= 5.0
                    )
                    or runner.elapsed() > NON_SEED_SOFT_WALL_CAP_S
                )
            ):
                rec = {
                    "cell_id": cid,
                    "split": "train",
                    "case": spec["case"],
                    "candidate_arm": spec["candidate_arm"],
                    "baseline_arm": spec["baseline_arm"],
                    "cand_rtol": spec["cand_rtol"],
                    "base_rtol": spec["base_rtol"],
                    "lifecycle": lifecycle,
                    "targets": spec["targets"],
                    "official_seed_pair": False,
                    "status": "SKIPPED_WALL_CAP_CALIBRATION_DOMINATED",
                    "reason": (
                        f"Non-seed cross-control cell guarded to preserve <7200s wave wall cap "
                        f"(cal seconds cand={c_s:.3f}s, base={b_s:.3f}s, elapsed={runner.elapsed():.1f}s)."
                    ),
                    "cand_cal_seconds": c_s,
                    "base_cal_seconds": b_s,
                    "cand_cal_error": c_row.get("error"),
                    "base_cal_error": b_row.get("error"),
                    "timing_authority": "diagnostic_only",
                }
                append_jsonl(CKPT_PATH, rec)
            else:
                rec = run_paired_cell(
                    runner,
                    spec["case"],
                    spec["candidate_arm"],
                    spec["baseline_arm"],
                    spec["cand_rtol"],
                    spec["base_rtol"],
                    lifecycle,
                    spec["targets"],
                    spec["official_seed_pair"],
                    split="train",
                )
                append_jsonl(CKPT_PATH, rec)
            train_paired_results.append(rec)
            sp = rec.get("median_speedup")
            sp_s = f"{sp:.3f}x" if sp is not None else rec["status"]
            print(
                f"[PAIR] {spec['case']:6s} {spec['candidate_arm']:6s} vs {spec['baseline_arm']:10s} "
                f"({lifecycle:5s} rtol={spec['cand_rtol']:.0e}/{spec['base_rtol']:.0e}) -> {sp_s} "
                f"parity={rec.get('parity_ok')} elapsed={runner.elapsed():.1f}s",
                flush=True,
            )

    # 3. Diagnostic split sweep (H03..H10; strictly diagnostic / not_fresh_holdout / eligible_learning=false)
    diag_arms = list(ALL_ARMS)
    diag_rtols = [1e-4, 1e-6, 1e-8]
    diag_sweep = []
    diag_ckpt_path = CAMP_DIR / "diag_checkpoint.jsonl"
    diag_done = load_jsonl_map(diag_ckpt_path, lambda r: (r["case"], r["arm"], f"{r['rtol']:.6g}"))
    for case in DIAG_CASES:
        for arm in diag_arms:
            unsup_reason = None
            consec_inc = 0
            for rtol in diag_rtols:
                key = (case, arm, f"{rtol:.6g}")
                if key in diag_done:
                    rec = diag_done[key]
                elif unsup_reason is not None:
                    rec = {
                        "status": "unsupported",
                        "reason": unsup_reason,
                        "case": case,
                        "split": "diagnostic",
                        "arm": arm,
                        "rtol": rtol,
                    }
                    append_jsonl(diag_ckpt_path, rec)
                elif consec_inc >= 2 and arm in ("ps-seed", "ps-03", "ps-12"):
                    rec = {
                        "status": "incomplete",
                        "reason": "skipped_after_2_consecutive_max_attempts_on_coarser_rtol",
                        "case": case,
                        "split": "diagnostic",
                        "arm": arm,
                        "rtol": rtol,
                    }
                    append_jsonl(diag_ckpt_path, rec)
                else:
                    rec = runner.invoke(case, arm, "plain", "fresh", rtol)
                    append_jsonl(diag_ckpt_path, rec)
                if rec["status"] == "unsupported":
                    unsup_reason = rec.get("reason", "unsupported")
                elif rec["status"] == "incomplete" and rec.get("attempts", 0) >= 10000:
                    consec_inc += 1
                else:
                    consec_inc = 0
                diag_sweep.append({
                    "case": case,
                    "split": "diagnostic",
                    "not_fresh_holdout": case == "H08",
                    "eligible_learning": False,
                    "arm": arm,
                    "rtol": rtol,
                    "status": rec["status"],
                    "reason": rec.get("reason"),
                    "error": rec.get("error"),
                    "accepted": rec.get("accepted"),
                    "rejected": rec.get("rejected"),
                    "solver_seconds": rec.get("solver_seconds"),
                    "work": rec.get("work"),
                    "extra": rec.get("extra"),
                })
        print(f"[DIAG] {case} sweep complete elapsed={runner.elapsed():.1f}s", flush=True)

    # 4. H08 diagnostic paired 15-block timing at target 1e-6 (not_fresh_holdout)
    h08_cal = {}
    h08_cal_arms = [
        "dd-seed",
        "dd-08",
        "dd-off",
        "ps-seed",
        "ps-03",
        "ps-12",
        "rl-seed",
        "rl-04",
        "rl-02",
        "ss-seed",
    ]
    for arm in h08_cal_arms:
        pts = []
        for rtol in [1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7, 3e-8, 1e-8]:
            key = ("H08", arm, f"{rtol:.6g}")
            if key in diag_done:
                rec = diag_done[key]
            else:
                rec = runner.invoke("H08", arm, "plain", "fresh", rtol)
                append_jsonl(diag_ckpt_path, rec)
            if rec["status"] == "success" and rec.get("error") is not None:
                pts.append((rtol, rec["error"]))
        h08_cal[arm] = pts

    h08_proxy = refs["H08"]["proxy"]
    h08_paired = []
    for cand_arm, base_arm in [
        ("dd-08", "dd-seed"),
        ("dd-08", "dd-off"),
        ("ps-03", "ps-seed"),
        ("ps-03", "ps-12"),
        ("ps-03", "ss-seed"),
        ("rl-04", "rl-seed"),
        ("rl-04", "rl-02"),
    ]:
        c_curve = [
            {"id": f"{r:.6g}", "status": "success", "error": e, "proxy": h08_proxy}
            for r, e in h08_cal[cand_arm]
        ]
        b_curve = [
            {"id": f"{r:.6g}", "status": "success", "error": e, "proxy": h08_proxy}
            for r, e in h08_cal[base_arm]
        ]
        m = match_curves(c_curve, b_curve, target=1e-6, ratio_limit=1.25)
        if m["status"] != "MATCHED":
            h08_paired.append({
                "case": "H08",
                "split": "diagnostic",
                "not_fresh_holdout": True,
                "eligible_learning": False,
                "candidate_arm": cand_arm,
                "baseline_arm": base_arm,
                "target": 1e-6,
                "status": m["status"],
                "reason": "no_pair_within_1.25_ratio",
            })
            continue
        c_rtol = float(m["candidate"])
        b_rtol = float(m["baseline"])
        for lifecycle in ("fresh", "reuse"):
            cid = f"diagnostic:H08:{cand_arm}:{base_arm}:{c_rtol:.6g}:{b_rtol:.6g}:{lifecycle}"
            if cid in done_ckpt:
                rec = done_ckpt[cid]
            else:
                rec = run_paired_cell(
                    runner,
                    "H08",
                    cand_arm,
                    base_arm,
                    c_rtol,
                    b_rtol,
                    lifecycle,
                    [1e-6],
                    False,
                    split="diagnostic",
                )
                rec["not_fresh_holdout"] = True
                rec["eligible_learning"] = False
                append_jsonl(CKPT_PATH, rec)
            h08_paired.append(rec)
            print(
                f"[H08-PAIR] {cand_arm:6s} vs {base_arm:10s} ({lifecycle:5s}) -> "
                f"{rec.get('median_speedup', 0.0):.3f}x parity={rec.get('parity_ok')} "
                f"elapsed={runner.elapsed():.1f}s",
                flush=True,
            )

    cpuinfo = pathlib.Path("/proc/cpuinfo").read_bytes() if pathlib.Path("/proc/cpuinfo").is_file() else b""
    summary = {
        "schema": "vigilode-evo-wave03-c8-campaign-summary-v1",
        "generated_at_kst": datetime.datetime.now(KST).isoformat(),
        "exec_sha": exec_sha,
        "timing_authority": "diagnostic_only",
        "original_G0_achieved": False,
        "production_default_changed": False,
        "fresh_holdout_executed": False,
        "host": {
            "hostname": platform.node(),
            "platform": platform.platform(),
            "core": 0,
            "threads": 1,
            "shared_host": True,
            "cpuinfo_sha256": hashlib.sha256(cpuinfo).hexdigest(),
        },
        "binaries": {
            "plain": {
                "path": "target/measurement/examples/rdi_evo_wave03",
                "sha256": sha256_file(runner.bins["plain"]),
            },
            "allocation": {
                "path": "target/measurement/examples/rdi_evo_wave03_alloc",
                "sha256": sha256_file(runner.bins["allocation"]),
            },
        },
        "invocation_counts": runner.counts,
        "campaign_wall_seconds": runner.elapsed(),
        "skipped_non_seed_cells": [
            r["cell_id"]
            for r in train_paired_results
            if r.get("status") == "SKIPPED_WALL_CAP_CALIBRATION_DOMINATED"
        ],
        "train_paired_cells": train_paired_results,
        "diagnostic_sweep": diag_sweep,
        "diagnostic_h08_paired_1e6": h08_paired,
    }
    out_summary = CAMP_DIR / "C8_CAMPAIGN_SUMMARY.json"
    out_summary.write_text(json.dumps(summary, indent=2, ensure_ascii=False, allow_nan=False) + "\n")
    print(
        f"[DONE] wrote {out_summary} ({out_summary.stat().st_size / 1024:.1f} KiB) "
        f"in {runner.elapsed():.1f}s",
        flush=True,
    )


if __name__ == "__main__":
    main()
