#!/usr/bin/env python3
"""Phase C8A: Train-only calibration freeze + train & historical diagnostic paired campaign for VIGILODE-EVO-v1.0 wave06.

Strictly precedes Phase C8B (fresh holdout generation and confirmation):
  1. Calibrates arms on train split ONLY (NC2, NL2, PR2, IMEX-5, IMEX-6) across half-decade rtol grid.
  2. Freezes C8A_CALIBRATION_FREEZE.json (including deterministic target -> frozen_rtol transfer policy).
  3. Runs 3 warmup + 15 alternating AB/BA paired blocks (fresh & reuse, 10,000-draw bootstrap seed=20261204)
     plus separate callbacks & CountingAllocator (0,0) audits on:
     - Train official seed pairs (eligible_learning = true)
     - Train ablations & cross controls (eligible_learning = false)
     - Historical diagnostic H07@1e-6, H08@1e-6 paired + H01..H10 disposition sweep
       (strictly split="diagnostic", not_fresh_holdout=true, eligible_learning=false).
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
BIN_PLAIN = ROOT / "target/measurement/examples/rdi_evo_wave06"
BIN_ALLOC = ROOT / "target/measurement/examples/rdi_evo_wave06_alloc"

TRAIN_CASES = ["NC2", "NL2", "PR2", "IMEX-5", "IMEX-6"]
DIAG_SWEEP_CASES = ["H01", "H02", "H03", "H04", "H05", "H06", "H07", "H08", "H09", "H10"]
DIAG_PAIRED_CASES = ["H07", "H08"]

TRAIN_ARMS = [
    "ss-seed",
    "w6-ss03-only",
    "w6-cc02-sparse",
    "w6-ss03-cc02",
    "rl-seed",
    "w6-rl02-only",
    "w6-rl04-control",
    "w6-rl02-dd12",
    "w6-rl02-dd12-fourier",
    "w6-rl02-dd12-band",
    "dd-seed-jvp",
    "w6-dd12-jvp-uniform",
    "w6-ddseed-gc06",
    "w6-dd12-gc06",
    "rodas-mf",
]

RTOLS = [1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7, 3e-8, 1e-8, 3e-9, 1e-9]
TARGETS = [1e-4, 1e-6, 1e-8]

OFFICIAL_SEED_PAIRS = [
    ("w6-ss03-cc02", "ss-seed"),
    ("w6-rl02-dd12", "rl-seed"),
    ("w6-dd12-gc06", "dd-seed-jvp"),
]

ABLATION_PAIRS = [
    ("w6-ss03-cc02", "w6-ss03-only"),
    ("w6-ss03-cc02", "w6-cc02-sparse"),
    ("w6-rl02-dd12", "w6-rl02-only"),
    ("w6-rl02-dd12", "w6-rl04-control"),
    ("w6-rl02-dd12-fourier", "w6-rl02-dd12"),
    ("w6-rl02-dd12-band", "w6-rl02-dd12"),
    ("w6-dd12-gc06", "w6-dd12-jvp-uniform"),
    ("w6-dd12-gc06", "w6-ddseed-gc06"),
    ("w6-dd12-gc06", "rodas-mf"),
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
BOOTSTRAP_DRAWS = 10000
BOOTSTRAP_SEED = 20261204
WARMUP_BLOCKS = 3
MEASURED_BLOCKS = 15
KST = datetime.timezone(datetime.timedelta(hours=9))


def sha256_file(path: pathlib.Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def git_head() -> str:
    return subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()


def rel_l2(a: list[float], b: list[float]) -> float:
    num = math.sqrt(sum((x - y) * (x - y) for x, y in zip(a, b)))
    den = max(math.sqrt(sum(y * y for y in b)), 1e-30)
    return num / den


def max_rel_l2(states: list[list[float]], ref_states: list[list[float]]) -> float:
    if len(states) != len(ref_states) or not states:
        return float("inf")
    return max(rel_l2(a, b) for a, b in zip(states, ref_states))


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


def set_mem_limit() -> None:
    resource.setrlimit(resource.RLIMIT_AS, (PER_NATIVE_MEM_BYTES, PER_NATIVE_MEM_BYTES))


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
    for c in DIAG_SWEEP_CASES:
        refs[c] = {
            "states": v2[c]["states"],
            "proxy": float(v2[c]["reference_proxy"]),
            "source": "research/vigilode_rdi/V2/REFERENCES.json",
        }
    return refs


def run_native(case: str, arm: str, mode: str, lifecycle: str, rtol: float) -> dict:
    binary = BIN_ALLOC if mode == "allocation" else BIN_PLAIN
    env = dict(os.environ)
    env.update(THREAD_ENV)
    cmd = ["taskset", "-c", "0", str(binary), "run", case, arm, mode, lifecycle, f"{rtol:.12g}"]
    t0 = time.monotonic()
    try:
        proc = subprocess.run(
            cmd,
            cwd=ROOT,
            env=env,
            capture_output=True,
            text=True,
            timeout=PER_NATIVE_TIMEOUT_S,
            preexec_fn=set_mem_limit,
        )
    except subprocess.TimeoutExpired:
        return {"status": "timeout", "elapsed_s": time.monotonic() - t0, "case": case, "arm": arm, "rtol": rtol}
    if proc.returncode != 0:
        return {
            "status": "error",
            "returncode": proc.returncode,
            "stderr": proc.stderr[-500:],
            "case": case,
            "arm": arm,
            "rtol": rtol,
        }
    return json.loads(proc.stdout)


def extract_error(doc: dict, ref_states: list[list[float]]) -> float | None:
    if doc.get("status") != "success":
        return None
    states = doc["measured"]["states"]
    err = max_rel_l2(states, ref_states)
    return err if math.isfinite(err) else None


def run_paired_block(
    case: str,
    split: str,
    cand_arm: str,
    base_arm: str,
    cand_rtol: float,
    base_rtol: float,
    target: float,
    lifecycle: str,
    refs: dict,
    eligible_learning: bool,
) -> dict:
    ref_states = refs[case]["states"]
    ref_proxy = refs[case]["proxy"]

    for _ in range(WARMUP_BLOCKS):
        run_native(case, cand_arm, "plain", lifecycle, cand_rtol)
        run_native(case, base_arm, "plain", lifecycle, base_rtol)

    cand_times = []
    base_times = []
    log_ratios = []
    cand_doc = None
    base_doc = None

    for b in range(MEASURED_BLOCKS):
        if b % 2 == 0:
            dc = run_native(case, cand_arm, "plain", lifecycle, cand_rtol)
            db = run_native(case, base_arm, "plain", lifecycle, base_rtol)
        else:
            db = run_native(case, base_arm, "plain", lifecycle, base_rtol)
            dc = run_native(case, cand_arm, "plain", lifecycle, cand_rtol)
        if dc.get("status") != "success" or db.get("status") != "success":
            return {
                "case": case,
                "split": split,
                "candidate_arm": cand_arm,
                "baseline_arm": base_arm,
                "target": target,
                "lifecycle": lifecycle,
                "status": "incomplete_during_paired",
                "eligible_learning": False,
                "cand_status": dc.get("status"),
                "base_status": db.get("status"),
            }
        tc = float(dc["phases"]["solver_seconds"])
        tb = float(db["phases"]["solver_seconds"])
        cand_times.append(tc)
        base_times.append(tb)
        log_ratios.append(math.log(max(tb, 1e-12) / max(tc, 1e-12)))
        cand_doc = dc
        base_doc = db

    cand_err = extract_error(cand_doc, ref_states)
    base_err = extract_error(base_doc, ref_states)
    err_ratio = max(cand_err, base_err) / max(min(cand_err, base_err), 1e-30)

    # Separate callbacks & allocation audits (NEVER mixed into plain timing!)
    cb_c = run_native(case, cand_arm, "callbacks", lifecycle, cand_rtol)
    cb_b = run_native(case, base_arm, "callbacks", lifecycle, base_rtol)
    al_c = run_native(case, cand_arm, "allocation", lifecycle, cand_rtol)
    al_b = run_native(case, base_arm, "allocation", lifecycle, base_rtol)

    c_alloc = al_c["measured"]["phases"]["integration_api"]["rust_allocation"] if al_c.get("status") == "success" else None
    b_alloc = al_b["measured"]["phases"]["integration_api"]["rust_allocation"] if al_b.get("status") == "success" else None

    med_speedup = math.exp(statistics.median(log_ratios))
    ci95 = bootstrap_speedup_ci(log_ratios)

    return {
        "case": case,
        "split": split,
        "not_fresh_holdout": split == "diagnostic",
        "eligible_learning": eligible_learning and (split == "train") and (err_ratio <= 1.25),
        "candidate_arm": cand_arm,
        "baseline_arm": base_arm,
        "target": target,
        "lifecycle": lifecycle,
        "status": "matched" if err_ratio <= 1.25 else "error_unmatched",
        "timing_authority": "diagnostic_only",
        "candidate_rtol": cand_rtol,
        "baseline_rtol": base_rtol,
        "candidate_error": cand_err,
        "baseline_error": base_err,
        "error_ratio": err_ratio,
        "reference_proxy": ref_proxy,
        "reference_source": refs[case]["source"],
        "candidate_median_seconds": statistics.median(cand_times),
        "baseline_median_seconds": statistics.median(base_times),
        "median_speedup": med_speedup,
        "ci95_speedup": ci95,
        "candidate_work": cand_doc["measured"]["native"]["work"],
        "baseline_work": base_doc["measured"]["native"]["work"],
        "candidate_extra": cand_doc["measured"]["native"]["extra"],
        "baseline_extra": base_doc["measured"]["native"]["extra"],
        "candidate_contract": cand_doc["contract_metadata"],
        "baseline_contract": base_doc["contract_metadata"],
        "candidate_hot_loop_alloc": c_alloc,
        "baseline_hot_loop_alloc": b_alloc,
        "candidate_callback_valid": cb_c.get("measured", {}).get("callback_audit", {}).get("exclusive_accounting_valid")
        if isinstance(cb_c.get("measured", {}).get("callback_audit"), dict)
        else None,
        "baseline_callback_valid": cb_b.get("measured", {}).get("callback_audit", {}).get("exclusive_accounting_valid")
        if isinstance(cb_b.get("measured", {}).get("callback_audit"), dict)
        else None,
    }


def main() -> None:
    t_start = time.monotonic()
    assert BIN_PLAIN.exists() and BIN_ALLOC.exists(), "Build --profile measurement binaries first!"
    exec_sha = git_head()
    refs = load_references()
    print(f"[C8A] Starting Phase C8A at EXEC_SHA={exec_sha}", flush=True)

    # 1. Train-only calibration curves (with JSONL checkpoint)
    cal_ckpt = CAMP_DIR / "c8a_cal_checkpoint.jsonl"
    cached_cal: dict[tuple[str, str, str], dict] = {}
    if cal_ckpt.exists():
        for ln in cal_ckpt.read_text(encoding="utf-8").splitlines():
            if ln.strip():
                r = json.loads(ln)
                cached_cal[(r["case"], r["arm"], f"{r['rtol']:.6g}")] = r

    cal_curves: dict[str, dict[str, list[dict]]] = {}
    unsupported_rows = []
    for case in TRAIN_CASES:
        cal_curves[case] = {}
        ref_states = refs[case]["states"]
        for arm in TRAIN_ARMS:
            pts = []
            unsup_logged = False
            for rtol in RTOLS:
                key = (case, arm, f"{rtol:.6g}")
                if key in cached_cal:
                    rec = cached_cal[key]
                else:
                    doc = run_native(case, arm, "plain", "fresh", rtol)
                    st = doc.get("status")
                    err = extract_error(doc, ref_states) if st == "success" else None
                    rec = {
                        "case": case,
                        "arm": arm,
                        "rtol": rtol,
                        "status": st,
                        "reason": doc.get("reason"),
                        "error": err,
                        "seconds": doc.get("phases", {}).get("solver_seconds") if st == "success" else None,
                    }
                    with cal_ckpt.open("a", encoding="utf-8") as cf:
                        cf.write(json.dumps(rec, ensure_ascii=False, allow_nan=False) + "\n")
                    cached_cal[key] = rec
                if rec["status"] == "unsupported":
                    if not unsup_logged:
                        unsupported_rows.append({"case": case, "arm": arm, "reason": rec.get("reason")})
                        unsup_logged = True
                    break
                if rec.get("error") is not None:
                    pts.append({"rtol": rec["rtol"], "error": rec["error"], "seconds": rec["seconds"]})
            cal_curves[case][arm] = pts
        print(f"[C8A] Calibrated train case {case}: {sum(1 for a in TRAIN_ARMS if cal_curves[case][a])} active arms", flush=True)

    # 2. Match curves on train for official seed pairs and ablations
    matched_train_specs = []
    for pairs, is_seed in [(OFFICIAL_SEED_PAIRS, True), (ABLATION_PAIRS, False)]:
        for cand, base in pairs:
            for case in TRAIN_CASES:
                c_pts = cal_curves[case].get(cand, [])
                b_pts = cal_curves[case].get(base, [])
                if not c_pts or not b_pts:
                    continue
                proxy = refs[case]["proxy"]
                c_curve = [{"id": f"{p['rtol']:.6g}", "status": "success", "error": p["error"], "proxy": proxy} for p in c_pts]
                b_curve = [{"id": f"{p['rtol']:.6g}", "status": "success", "error": p["error"], "proxy": proxy} for p in b_pts]
                for target in TARGETS:
                    mc = match_curves(c_curve, b_curve, target=target, ratio_limit=1.25)
                    if mc.get("status") == "MATCHED":
                        matched_train_specs.append({
                            "case": case,
                            "candidate_arm": cand,
                            "baseline_arm": base,
                            "is_official_seed_pair": is_seed,
                            "target": target,
                            "candidate_rtol": float(mc["candidate"]),
                            "baseline_rtol": float(mc["baseline"]),
                            "calibration_error_ratio_upper": mc["error_ratio_upper"],
                        })

    # Compute deterministic frozen target -> nominal_rtol transfer policy from train medians ONLY
    frozen_rtol_policy: dict[str, dict[str, float]] = {}
    for arm in TRAIN_ARMS:
        frozen_rtol_policy[arm] = {}
        for target in TARGETS:
            cands = []
            for case in TRAIN_CASES:
                pts = cal_curves[case].get(arm, [])
                ok = [p for p in pts if p["error"] <= target]
                if ok:
                    # Coarsest rtol meeting target on this train case
                    cands.append(max(p["rtol"] for p in ok))
            if cands:
                # Conservative train-derived nominal rtol (geometric median, clamped <= target)
                geo = math.exp(statistics.median(math.log(x) for x in cands))
                frozen_rtol_policy[arm][f"{target:.0e}"] = min(geo, target)
            else:
                frozen_rtol_policy[arm][f"{target:.0e}"] = target

    freeze_doc = {
        "schema": "vigilode-evo-wave06-c8a-calibration-freeze-v1",
        "wave": "W6",
        "frozen_at": datetime.datetime.now(KST).isoformat(),
        "exec_sha": exec_sha,
        "native_binary_sha256": sha256_file(BIN_PLAIN),
        "alloc_binary_sha256": sha256_file(BIN_ALLOC),
        "platform": platform.platform(),
        "train_cases": TRAIN_CASES,
        "targets": TARGETS,
        "rtol_grid": RTOLS,
        "holdout_seen": False,
        "frozen_rtol_transfer_policy": frozen_rtol_policy,
        "matched_train_specs": matched_train_specs,
        "unsupported_train_entries": unsupported_rows,
        "train_calibration_curves": cal_curves,
    }
    freeze_path = CAMP_DIR / "C8A_CALIBRATION_FREEZE.json"
    freeze_path.write_text(json.dumps(freeze_doc, indent=2, ensure_ascii=False, allow_nan=False) + "\n")
    print(f"[C8A] Frozen C8A_CALIBRATION_FREEZE.json with {len(matched_train_specs)} matched train specs", flush=True)

    # 3. Execute deduplicated paired 3-warmup + 15-block measurements on train (official seeds + ablations)
    paired_ckpt = CAMP_DIR / "c8a_paired_checkpoint.jsonl"
    paired_cache: dict[tuple, dict] = {}
    if paired_ckpt.exists():
        for ln in paired_ckpt.read_text(encoding="utf-8").splitlines():
            if ln.strip():
                r = json.loads(ln)
                pk = (r["case"], r["candidate_arm"], r["baseline_arm"], f"{r['candidate_rtol']:.6g}", f"{r['baseline_rtol']:.6g}", r["lifecycle"])
                paired_cache[pk] = r

    paired_train_rows = []
    for idx, spec in enumerate(matched_train_specs, 1):
        for lifecycle in ["fresh", "reuse"]:
            pk = (
                spec["case"],
                spec["candidate_arm"],
                spec["baseline_arm"],
                f"{spec['candidate_rtol']:.6g}",
                f"{spec['baseline_rtol']:.6g}",
                lifecycle,
            )
            if pk in paired_cache:
                base_row = dict(paired_cache[pk])
                base_row["target"] = spec["target"]
                base_row["is_official_seed_pair"] = spec["is_official_seed_pair"]
                base_row["eligible_learning"] = bool(
                    spec["is_official_seed_pair"] and base_row.get("status") == "matched"
                )
                base_row["deduplicated_identical_rtol_pair"] = True
                row = base_row
            else:
                row = run_paired_block(
                    case=spec["case"],
                    split="train",
                    cand_arm=spec["candidate_arm"],
                    base_arm=spec["baseline_arm"],
                    cand_rtol=spec["candidate_rtol"],
                    base_rtol=spec["baseline_rtol"],
                    target=spec["target"],
                    lifecycle=lifecycle,
                    refs=refs,
                    eligible_learning=spec["is_official_seed_pair"],
                )
                row["is_official_seed_pair"] = spec["is_official_seed_pair"]
                row["deduplicated_identical_rtol_pair"] = False
                with paired_ckpt.open("a", encoding="utf-8") as pf:
                    pf.write(json.dumps(row, ensure_ascii=False, allow_nan=False) + "\n")
                paired_cache[pk] = row
                print(
                    f"[C8A-PAIR] ({idx}/{len(matched_train_specs)}) {spec['case']} {spec['candidate_arm']} vs {spec['baseline_arm']} @{spec['target']:.0e} {lifecycle}: speedup={row.get('median_speedup', 0):.3f}x status={row.get('status')} elapsed={time.monotonic()-t_start:.1f}s",
                    flush=True,
                )
            paired_train_rows.append(row)
    print(f"[C8A] Completed {len(paired_train_rows)} train paired rows ({len(paired_cache)} unique measured)", flush=True)

    # 4. Historical diagnostic H01..H10 disposition sweep (at rtol=1e-6) + H07/H08@1e-6 paired blocks
    diag_sweep_arms = ["w6-ss03-cc02", "ss-seed", "w6-rl02-dd12", "w6-rl02-dd12-fourier", "w6-rl02-dd12-band", "rl-seed", "w6-dd12-gc06", "dd-seed-jvp", "rodas-mf"]
    diag_sweep = []
    for case in DIAG_SWEEP_CASES:
        ref_states = refs[case]["states"]
        for arm in diag_sweep_arms:
            doc = run_native(case, arm, "plain", "fresh", 1e-6)
            err = extract_error(doc, ref_states) if doc.get("status") == "success" else None
            diag_sweep.append({
                "case": case,
                "split": "diagnostic",
                "not_fresh_holdout": True,
                "eligible_learning": False,
                "arm": arm,
                "rtol": 1e-6,
                "status": doc.get("status"),
                "reason": doc.get("reason"),
                "error": err,
                "seconds": doc.get("phases", {}).get("solver_seconds") if doc.get("status") == "success" else None,
                "work": doc.get("measured", {}).get("native", {}).get("work") if doc.get("status") == "success" else None,
            })

    # Calibrate H07 & H08 (historical diagnostic ONLY) at target 1e-6 for W6-C1 vs ss-seed & W6-C2-fourier vs rl-seed
    diag_paired_rows = []
    diag_pair_defs = [
        ("H07", "w6-ss03-cc02", "ss-seed"),
        ("H07", "w6-ss03-cc02", "w6-ss03-only"),
        ("H07", "w6-rl02-dd12-fourier", "rl-seed"),
        ("H08", "w6-ss03-cc02", "ss-seed"),
        ("H08", "w6-ss03-cc02", "w6-ss03-only"),
        ("H08", "w6-rl02-dd12-fourier", "rl-seed"),
    ]
    diag_cal_cache: dict[tuple[str, str], list[dict]] = {}
    for case, cand, base in diag_pair_defs:
        ref_states = refs[case]["states"]
        for arm in (cand, base):
            if (case, arm) not in diag_cal_cache:
                pts = []
                for rtol in [1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7]:
                    d = run_native(case, arm, "plain", "fresh", rtol)
                    err = extract_error(d, ref_states)
                    if err is not None:
                        pts.append({"rtol": rtol, "error": err, "seconds": d["phases"]["solver_seconds"]})
                diag_cal_cache[(case, arm)] = pts
        proxy = refs[case]["proxy"]
        c_curve = [{"id": f"{p['rtol']:.6g}", "status": "success", "error": p["error"], "proxy": proxy} for p in diag_cal_cache[(case, cand)]]
        b_curve = [{"id": f"{p['rtol']:.6g}", "status": "success", "error": p["error"], "proxy": proxy} for p in diag_cal_cache[(case, base)]]
        mc = match_curves(c_curve, b_curve, target=1e-6, ratio_limit=1.25)
        if mc.get("status") == "MATCHED":
            for lifecycle in ["fresh", "reuse"]:
                row = run_paired_block(
                    case=case,
                    split="diagnostic",
                    cand_arm=cand,
                    base_arm=base,
                    cand_rtol=float(mc["candidate"]),
                    base_rtol=float(mc["baseline"]),
                    target=1e-6,
                    lifecycle=lifecycle,
                    refs=refs,
                    eligible_learning=False,
                )
                row["is_official_seed_pair"] = (base in ("ss-seed", "rl-seed"))
                diag_paired_rows.append(row)
                print(
                    f"[C8A-DIAG] {case} {cand} vs {base} @1e-6 {lifecycle}: speedup={row.get('median_speedup', 0):.3f}x status={row.get('status')} elapsed={time.monotonic()-t_start:.1f}s",
                    flush=True,
                )

    summary = {
        "schema": "vigilode-evo-wave06-c8a-summary-v1",
        "wave": "W6",
        "generated_at": datetime.datetime.now(KST).isoformat(),
        "elapsed_seconds": time.monotonic() - t_start,
        "exec_sha": exec_sha,
        "native_binary_sha256": sha256_file(BIN_PLAIN),
        "alloc_binary_sha256": sha256_file(BIN_ALLOC),
        "calibration_freeze_sha256": sha256_file(freeze_path),
        "timing_authority": "diagnostic_only",
        "actual_budgeted_choice": False,
        "warmups": WARMUP_BLOCKS,
        "measured_blocks": MEASURED_BLOCKS,
        "bootstrap_draws": BOOTSTRAP_DRAWS,
        "bootstrap_seed": BOOTSTRAP_SEED,
        "counts": {
            "train_paired_total": len(paired_train_rows),
            "train_official_seed_matched_eligible": sum(1 for r in paired_train_rows if r.get("eligible_learning")),
            "diagnostic_paired_total": len(diag_paired_rows),
            "diagnostic_sweep_total": len(diag_sweep),
        },
        "train_paired_rows": paired_train_rows,
        "diagnostic_paired_rows": diag_paired_rows,
        "diagnostic_sweep_rows": diag_sweep,
    }
    out_path = CAMP_DIR / "C8A_TRAIN_CAMPAIGN_SUMMARY.json"
    out_path.write_text(json.dumps(summary, indent=2, ensure_ascii=False, allow_nan=False) + "\n")
    print(f"[C8A] DONE in {summary['elapsed_seconds']:.1f}s -> {out_path.name}", flush=True)
    print(f"[C8A] Counts: {summary['counts']}", flush=True)


if __name__ == "__main__":
    main()
