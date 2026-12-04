#!/usr/bin/env python3
"""Finite-capped, checkpointed C8 native + diagnostic campaign runner for VIGILODE-EVO-v1.0 wave05.

Executes against clean Commit 1 EXEC_SHA (--profile measurement binaries):
  1. Train error-only calibration on half-decade 11-rtol grid (NC2, NL2, PR2, IMEX-5, IMEX-6).
  2. Calibration freeze (C8_CALIBRATION_FREEZE.json) using exact match_curves (ratio <= 1.25).
  3. Deduplicated paired full-cost timing (1 warmup + 15 alternating AB/BA blocks, fresh & reuse,
     10,000-draw bootstrap seed=20261204) + separate callbacks & CountingAllocator parity audits
     for official seed pairs FIRST, then ablations & cross controls.
  4. Diagnostic split sweep (H03, H05, H06, H07, H08, H09, H10) + H07@1e-6 & H08@1e-6 paired blocks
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
import resource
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
    "cc-02",
    "cc-seed",
    "cc-02-cofactor",
    "dd-04",
    "dd-seed",
    "dd-08",
    "dd-off",
    "gc-06",
    "gc-seed",
    "rodas-mf",
]
RTOLS = [1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7, 3e-8, 1e-8, 3e-9, 1e-9]
TARGETS = [1e-4, 1e-6, 1e-8]

OFFICIAL_SEED_PAIRS = [
    ("cc-02", "cc-seed"),
    ("dd-04", "dd-seed"),
    ("gc-06", "gc-seed"),
]
ABLATION_AND_CROSS_PAIRS = [
    ("cc-02", "cc-02-cofactor"),
    ("cc-02", "rodas-mf"),
    ("dd-04", "dd-08"),
    ("dd-04", "dd-off"),
    ("dd-04", "rodas-mf"),
    ("gc-06", "rodas-mf"),
]

THREAD_ENV = {
    "OMP_NUM_THREADS": "1",
    "OPENBLAS_NUM_THREADS": "1",
    "MKL_NUM_THREADS": "1",
    "RAYON_NUM_THREADS": "1",
    "NUMEXPR_NUM_THREADS": "1",
    "VECLIB_MAXIMUM_THREADS": "1",
}
PER_NATIVE_TIMEOUT_S = 45
PER_NATIVE_MEM_BYTES = 8589934592  # 8 GiB
NON_SEED_SOFT_WALL_CAP_S = 4800.0
WAVE_WALL_CAP_S = 6600.0
BOOTSTRAP_DRAWS = 10000
BOOTSTRAP_SEED = 20261204
WARMUP_BLOCKS = 1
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
    if not path.exists():
        return out
    for ln in path.read_text(encoding="utf-8").splitlines():
        if not ln.strip():
            continue
        row = json.loads(ln)
        out[key_fn(row)] = row
    return out


def set_mem_limit() -> None:
    resource.setrlimit(resource.RLIMIT_AS, (PER_NATIVE_MEM_BYTES, PER_NATIVE_MEM_BYTES))


class Runner:
    def __init__(self, refs: dict):
        self.refs = refs
        self.plain_bin = ROOT / "target/measurement/examples/rdi_evo_wave05"
        self.alloc_bin = ROOT / "target/measurement/examples/rdi_evo_wave05_alloc"
        assert self.plain_bin.is_file(), f"missing {self.plain_bin}"
        assert self.alloc_bin.is_file(), f"missing {self.alloc_bin}"
        self.env = {**os.environ, **THREAD_ENV}
        self.t0 = time.monotonic()
        self.counts = {"invocations": 0, "success": 0, "unsupported": 0, "incomplete": 0, "timeout": 0, "error": 0}

    def elapsed(self) -> float:
        return time.monotonic() - self.t0

    def invoke(self, case: str, arm: str, mode: str, lifecycle: str, rtol: float) -> dict:
        self.counts["invocations"] += 1
        bin_path = self.alloc_bin if mode == "allocation" else self.plain_bin
        cmd = [str(bin_path), "run", case, arm, mode, lifecycle, f"{rtol:.16g}"]
        t_start = time.monotonic()
        try:
            proc = subprocess.run(
                cmd,
                cwd=str(ROOT),
                env=self.env,
                capture_output=True,
                text=True,
                timeout=PER_NATIVE_TIMEOUT_S,
                preexec_fn=set_mem_limit,
            )
        except subprocess.TimeoutExpired:
            self.counts["timeout"] += 1
            return {
                "status": "timeout",
                "case": case,
                "arm": arm,
                "mode": mode,
                "lifecycle": lifecycle,
                "rtol": rtol,
                "wall_s": time.monotonic() - t_start,
            }
        wall_s = time.monotonic() - t_start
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
            "arm_implementation_metadata": doc.get("arm_implementation_metadata"),
            "wall_s": wall_s,
        }


def run_calibration(runner: Runner) -> dict:
    cached = load_jsonl_map(CAL_CKPT_PATH, lambda r: (r["case"], r["arm"], f"{r['rtol']:.6g}"))
    grid: dict[str, dict[str, list[dict]]] = {c: {} for c in TRAIN_CASES}
    for case in TRAIN_CASES:
        for arm in ALL_ARMS:
            rows = []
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
                else:
                    rec = runner.invoke(case, arm, "plain", "fresh", rtol)
                    append_jsonl(CAL_CKPT_PATH, rec)
                if rec["status"] == "unsupported":
                    unsupported_reason = rec.get("reason", "unsupported")
                rows.append(rec)
            grid[case][arm] = rows
            ok_cnt = sum(1 for r in rows if r["status"] == "success")
            print(
                f"[CAL] {case:6s} {arm:14s}: ok={ok_cnt}/11 elapsed={runner.elapsed():.1f}s",
                flush=True,
            )
    return grid


def freeze_calibration(grid: dict, exec_sha: str) -> dict:
    all_pairs = OFFICIAL_SEED_PAIRS + ABLATION_AND_CROSS_PAIRS
    matches = []
    for case in TRAIN_CASES:
        proxy = None
        for r in grid[case]["cc-seed"]:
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
        "schema": "vigilode-evo-wave05-c8-calibration-freeze-v1",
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
        "cand_contract_metadata": cand_ref_run.get("contract_metadata"),
        "base_contract_metadata": base_ref_run.get("contract_metadata"),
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
        grp = 0 if c["official_seed_pair"] else 1
        return (grp, TRAIN_CASES.index(c["case"]), pair, -c["cand_rtol"])

    ordered_cells = sorted(dedup_cells.items(), key=cell_priority)
    print(
        f"[PAIRED] {len(ordered_cells)} unique train cells x 2 lifecycles = "
        f"{2 * len(ordered_cells)} timed cells",
        flush=True,
    )

    done_ckpt = load_jsonl_map(CKPT_PATH, lambda r: r["cell_id"])
    train_paired_results = []
    for _, spec in ordered_cells:
        for lifecycle in ("fresh", "reuse"):
            cid = (
                f"train:{spec['case']}:{spec['candidate_arm']}:{spec['baseline_arm']}:"
                f"{spec['cand_rtol']:.6g}:{spec['base_rtol']:.6g}:{lifecycle}"
            )
            if cid in done_ckpt:
                rec = done_ckpt[cid]
            elif not spec["official_seed_pair"] and runner.elapsed() > NON_SEED_SOFT_WALL_CAP_S:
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
                    "status": "SKIPPED_WALL_CAP",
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
                f"[PAIR] {spec['case']:6s} {spec['candidate_arm']:6s} vs {spec['baseline_arm']:14s} "
                f"({lifecycle:5s} rtol={spec['cand_rtol']:.0e}/{spec['base_rtol']:.0e}) -> {sp_s} "
                f"parity={rec.get('parity_ok')} elapsed={runner.elapsed():.1f}s",
                flush=True,
            )

    # 3. Diagnostic split sweep (H03..H10; strictly diagnostic / not_fresh_holdout / eligible_learning=false)
    diag_rtols = [1e-4, 1e-6, 1e-8]
    diag_sweep = []
    diag_ckpt_path = CAMP_DIR / "diag_checkpoint.jsonl"
    diag_done = load_jsonl_map(diag_ckpt_path, lambda r: (r["case"], r["arm"], f"{r['rtol']:.6g}"))
    for case in DIAG_CASES:
        for arm in ALL_ARMS:
            unsup_reason = None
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
                else:
                    rec = runner.invoke(case, arm, "plain", "fresh", rtol)
                    append_jsonl(diag_ckpt_path, rec)
                if rec["status"] == "unsupported":
                    unsup_reason = rec.get("reason", "unsupported")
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

    # 4. Diagnostic 15-block paired comparison on H07 (1D periodic) & H08 (2D periodic 28x36) at target 1e-6
    diag_paired = []
    diag_pair_specs = [
        ("H07", [("cc-02", "cc-seed"), ("dd-04", "dd-seed"), ("gc-06", "gc-seed")]),
        ("H08", [("cc-02", "cc-seed"), ("dd-04", "dd-seed"), ("gc-06", "gc-seed")]),
    ]
    for dcase, pairs in diag_pair_specs:
        dproxy = refs[dcase]["proxy"]
        d_arms = sorted({a for p in pairs for a in p})
        d_cal = {}
        for arm in d_arms:
            pts = []
            for rtol in [1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7, 3e-8, 1e-8]:
                key = (dcase, arm, f"{rtol:.6g}")
                if key in diag_done:
                    rec = diag_done[key]
                else:
                    rec = runner.invoke(dcase, arm, "plain", "fresh", rtol)
                    append_jsonl(diag_ckpt_path, rec)
                if rec["status"] == "success" and rec.get("error") is not None:
                    pts.append((rtol, rec["error"]))
            d_cal[arm] = pts
        for cand_arm, base_arm in pairs:
            c_curve = [{"id": f"{r:.6g}", "status": "success", "error": e, "proxy": dproxy} for r, e in d_cal[cand_arm]]
            b_curve = [{"id": f"{r:.6g}", "status": "success", "error": e, "proxy": dproxy} for r, e in d_cal[base_arm]]
            m = match_curves(c_curve, b_curve, target=1e-6, ratio_limit=1.25)
            if m["status"] != "MATCHED":
                diag_paired.append({
                    "case": dcase,
                    "split": "diagnostic",
                    "not_fresh_holdout": dcase == "H08",
                    "eligible_learning": False,
                    "candidate_arm": cand_arm,
                    "baseline_arm": base_arm,
                    "target": 1e-6,
                    "status": m["status"],
                })
                continue
            cr = float(m["candidate"])
            br = float(m["baseline"])
            for lc in ("fresh", "reuse"):
                cid = f"diagnostic:{dcase}:{cand_arm}:{base_arm}:{cr:.6g}:{br:.6g}:{lc}"
                if cid in done_ckpt:
                    rec = done_ckpt[cid]
                elif runner.elapsed() > WAVE_WALL_CAP_S:
                    rec = {"cell_id": cid, "status": "SKIPPED_WALL_CAP"}
                else:
                    rec = run_paired_cell(
                        runner, dcase, cand_arm, base_arm, cr, br, lc, [1e-6], False, split="diagnostic"
                    )
                    rec["not_fresh_holdout"] = dcase == "H08"
                    rec["eligible_learning"] = False
                    append_jsonl(CKPT_PATH, rec)
                diag_paired.append(rec)
                sp = rec.get("median_speedup")
                print(
                    f"[DIAG-PAIR] {dcase} {cand_arm} vs {base_arm} ({lc}) -> "
                    f"{f'{sp:.3f}x' if sp is not None else rec['status']} parity={rec.get('parity_ok')} "
                    f"elapsed={runner.elapsed():.1f}s",
                    flush=True,
                )

    summary = {
        "schema": "vigilode-evo-wave05-c8-campaign-summary-v1",
        "completed_at_kst": datetime.datetime.now(KST).isoformat(),
        "exec_sha": exec_sha,
        "host": {
            "platform": platform.platform(),
            "machine": platform.machine(),
            "python": sys.version.split()[0],
            "threads": 1,
        },
        "binaries": {
            "plain": {
                "path": "target/measurement/examples/rdi_evo_wave05",
                "sha256": sha256_file(runner.plain_bin),
            },
            "alloc": {
                "path": "target/measurement/examples/rdi_evo_wave05_alloc",
                "sha256": sha256_file(runner.alloc_bin),
            },
        },
        "elapsed_seconds": runner.elapsed(),
        "wave_wall_cap_seconds": int(WAVE_WALL_CAP_S),
        "timing_authority": "diagnostic_only",
        "holdout_learning": False,
        "fresh_holdout_executed": False,
        "invocation_counts": runner.counts,
        "train_paired_results": train_paired_results,
        "diagnostic_sweep": diag_sweep,
        "diagnostic_paired_results": diag_paired,
    }
    out_summary = CAMP_DIR / "C8_CAMPAIGN_SUMMARY.json"
    out_summary.write_text(json.dumps(summary, indent=2, ensure_ascii=False, allow_nan=False) + "\n")
    print(f"[DONE] wrote {out_summary} in {runner.elapsed():.1f}s (counts={runner.counts})", flush=True)


if __name__ == "__main__":
    main()
