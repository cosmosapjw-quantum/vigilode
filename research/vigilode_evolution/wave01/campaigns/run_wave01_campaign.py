#!/usr/bin/env python3
"""Finite-capped C8 campaign runner for VIGILODE-EVO-v1.0 wave01.

Executes:
  1. Train error-only calibration (NC2, NL2, PR2, IMEX-5, IMEX-6; rtol 1e-4..1e-9).
  2. Calibration freeze (C8_CALIBRATION_FREEZE.json) using exact match_curves (ratio <= 1.25).
  3. Paired full-cost timing (3 warmups + 15 alternating AB/BA blocks, fresh & reuse,
     10,000-draw bootstrap seed=20261204) + separate callbacks & CountingAlloc audits.
  4. Diagnostic split evaluation (H03, H05, H06, H07, H08, H09, H10; never fed into learning).
"""
from __future__ import annotations
import datetime
import gzip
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
RAW_DIR = CAMP_DIR / "raw"

TRAIN_CASES = ["NC2", "NL2", "PR2", "IMEX-5", "IMEX-6"]
DIAG_CASES = ["H03", "H05", "H06", "H07", "H08", "H09", "H10"]
ALL_ARMS = ["rl-seed", "rl-02", "kt-seed", "kt-06", "kt-03", "k1", "ark43-direct", "rodas-mf"]
RTOLS = [1e-4, 1e-5, 1e-6, 1e-7, 1e-8, 1e-9]
TARGETS = [1e-4, 1e-6, 1e-8]

SAME_CONTRACT_PAIRS = [
    ("kt-06", "kt-seed"),
    ("kt-03", "kt-seed"),
    ("rl-02", "rl-seed"),
]
CROSS_CONTROL_PAIRS = [
    ("kt-03", "k1"),
    ("kt-06", "ark43-direct"),
    ("kt-03", "ark43-direct"),
    ("rl-02", "ark43-direct"),
    ("kt-06", "rodas-mf"),
    ("kt-03", "rodas-mf"),
    ("rl-02", "rodas-mf"),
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
WAVE_WALL_CAP_S = 7200
BOOTSTRAP_DRAWS = 10000
BOOTSTRAP_SEED = 20261204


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


def bootstrap_speedup_ci(log_ratios: list[float], seed: int = BOOTSTRAP_SEED, draws: int = BOOTSTRAP_DRAWS):
    rng = random.Random(seed)
    n = len(log_ratios)
    meds = []
    for _ in range(draws):
        sample = [log_ratios[rng.randrange(n)] for _ in range(n)]
        meds.append(statistics.median(sample))
    meds.sort()
    lo = math.exp(meds[int(0.025 * draws)])
    hi = math.exp(meds[int(0.975 * draws)])
    return [lo, hi]


def load_references():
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


class Runner:
    def __init__(self, refs: dict):
        self.refs = refs
        self.bins = {
            "plain": ROOT / "target/measurement/examples/rdi_evo_wave01",
            "callbacks": ROOT / "target/measurement/examples/rdi_evo_wave01",
            "allocation": ROOT / "target/measurement/examples/rdi_evo_wave01_alloc",
        }
        for k, p in self.bins.items():
            if not p.is_file():
                raise FileNotFoundError(f"missing measurement binary ({k}): {p}")
        self.env = os.environ.copy()
        self.env.update(THREAD_ENV)
        self.wall_start = time.monotonic()
        self.seq = 0
        self.counts = {
            "total_invocations": 0,
            "success": 0,
            "unsupported": 0,
            "incomplete": 0,
            "timeout": 0,
            "oom": 0,
            "error": 0,
        }
        RAW_DIR.mkdir(parents=True, exist_ok=True)

    def invoke(self, case: str, arm: str, mode: str, lifecycle: str, rtol: float, tag: str, save_raw: bool = True):
        if time.monotonic() - self.wall_start > WAVE_WALL_CAP_S - 300:
            raise RuntimeError("approaching wave wall cap 7200s")
        self.seq += 1
        self.counts["total_invocations"] += 1
        bin_path = self.bins[mode]
        cmd = [
            "taskset", "-c", "0",
            "prlimit", f"--as={PER_NATIVE_MEM_BYTES}",
            str(bin_path), "run", case, arm, mode, lifecycle, f"{rtol:.1e}",
        ]
        t0 = time.monotonic()
        try:
            proc = subprocess.run(
                cmd,
                env=self.env,
                capture_output=True,
                timeout=PER_NATIVE_TIMEOUT_S,
            )
            elapsed = time.monotonic() - t0
            stdout, stderr = proc.stdout, proc.stderr
            rc = proc.returncode
            pstatus = "completed" if rc == 0 else ("oom" if rc in (-9, 137) else "error")
        except subprocess.TimeoutExpired as exc:
            elapsed = time.monotonic() - t0
            stdout = exc.stdout or b""
            stderr = exc.stderr or b""
            rc = 124
            pstatus = "timeout"

        stdout_sha = hashlib.sha256(stdout).hexdigest()
        stderr_sha = hashlib.sha256(stderr).hexdigest()
        raw_rel = None
        if save_raw:
            stem = f"{self.seq:04d}_{tag}_{case}_{arm}_{lifecycle}_{mode}_{rtol:.0e}"
            gz_path = RAW_DIR / f"{stem}.stdout.gz"
            gz_path.write_bytes(gzip.compress(stdout, mtime=0))
            if stderr:
                (RAW_DIR / f"{stem}.stderr.gz").write_bytes(gzip.compress(stderr, mtime=0))
            raw_rel = str(gz_path.relative_to(ROOT))

        doc = None
        if pstatus == "completed":
            try:
                doc = json.loads(stdout.decode("utf-8"))
            except (ValueError, UnicodeDecodeError):
                pstatus = "error"

        rec = {
            "seq": self.seq,
            "tag": tag,
            "case": case,
            "arm": arm,
            "mode": mode,
            "lifecycle": lifecycle,
            "rtol": rtol,
            "process_status": pstatus,
            "exit_code": rc,
            "outer_seconds": elapsed,
            "raw_stdout_sha256": stdout_sha,
            "raw_stderr_sha256": stderr_sha,
            "raw_path": raw_rel,
            "status": pstatus,
            "error": None,
            "endpoint_error": None,
            "proxy": self.refs[case]["proxy"],
            "vector_sha256": None,
            "solver_seconds": None,
            "work": None,
            "contract_metadata": None,
            "extra": None,
            "allocation_audit": None,
            "callback_audit": None,
        }

        if doc is None:
            self.counts[pstatus if pstatus in self.counts else "error"] += 1
            return rec

        if doc.get("status") == "unsupported":
            rec["status"] = "unsupported"
            rec["reason"] = doc.get("reason")
            self.counts["unsupported"] += 1
            return rec

        meas = doc.get("measured", {})
        native = meas.get("native", {})
        times = meas.get("actual_output_times", [])
        states = meas.get("states", [])
        ref_states = self.refs[case]["states"]
        ok = (
            doc.get("status") == "success"
            and native.get("success") is True
            and len(states) == len(ref_states)
            and len(times) == len(ref_states)
            and all(math.isfinite(x) for row in states for x in row)
        )
        if not ok:
            rec["status"] = "incomplete"
            rec["message"] = native.get("message")
            rec["work"] = native.get("work")
            self.counts["incomplete"] += 1
            return rec

        errs = [rel_l2(s, r) for s, r in zip(states, ref_states)]
        rec["status"] = "success"
        rec["error"] = max(errs)
        rec["endpoint_error"] = errs[-1]
        rec["vector_sha256"] = vector_sha256(times, states)
        rec["solver_seconds"] = float(doc["phases"]["solver_seconds"])
        rec["setup_seconds"] = float(doc["phases"]["caller_setup"]["seconds"])
        rec["integration_seconds"] = float(meas["phases"]["integration_api"]["seconds"])
        rec["output_seconds"] = float(meas["phases"]["post_output"]["seconds"])
        rec["accepted"] = native.get("accepted")
        rec["rejected"] = native.get("rejected")
        rec["attempts"] = native.get("attempts")
        rec["work"] = native.get("work")
        rec["extra"] = native.get("extra")
        rec["contract_metadata"] = doc.get("contract_metadata")
        if mode == "allocation":
            rec["allocation_audit"] = {
                "caller_setup": doc["phases"]["caller_setup"]["rust_allocation"],
                "integration_api": meas["phases"]["integration_api"]["rust_allocation"],
                "post_output": meas["phases"]["post_output"]["rust_allocation"],
            }
        if mode == "callbacks":
            rec["callback_audit"] = meas.get("callback_audit")
        self.counts["success"] += 1
        return rec


def main():
    refs = load_references()
    runner = Runner(refs)
    host_meta = {
        "hostname": platform.node(),
        "platform": platform.platform(),
        "python": platform.python_version(),
        "core": 0,
        "threads": 1,
        "timing_authority": "diagnostic_only",
        "started_kst": datetime.datetime.now(datetime.timezone(datetime.timedelta(hours=9))).isoformat(),
        "binary_sha256": {
            "rdi_evo_wave01": sha256_file(runner.bins["plain"]),
            "rdi_evo_wave01_alloc": sha256_file(runner.bins["allocation"]),
        },
        "source_sha256": {
            "crates/rodas5p-integrators/src/evo_wave01.rs": sha256_file(ROOT / "crates/rodas5p-integrators/src/evo_wave01.rs"),
            "crates/vigilode/examples/rdi_evo_wave01_support/mod.rs": sha256_file(ROOT / "crates/vigilode/examples/rdi_evo_wave01_support/mod.rs"),
        },
    }

    # ---- Phase A: Train Error-Only Calibration ----
    print("[Phase A] Train error-only calibration ...", flush=True)
    cal_rows = {}  # (case, arm) -> list of calibration recs
    for case in TRAIN_CASES:
        for arm in ALL_ARMS:
            rows = []
            for rtol in RTOLS:
                # Save raw only for representative rtol 1e-6 to keep disk compact; hash always saved
                rec = runner.invoke(case, arm, "plain", "fresh", rtol, "cal", save_raw=(rtol == 1e-6))
                rows.append(rec)
            cal_rows[(case, arm)] = rows

    # Error-only matching using exact match_curves (zero timing consultation)
    matched_same = []
    matched_cross = []
    unmatched_records = []

    def do_match(pair_list, dest_list, same_contract: bool):
        for case in TRAIN_CASES:
            for cand_arm, base_arm in pair_list:
                cand_curve = [
                    {
                        "id": f"{r['rtol']:.0e}",
                        "rtol": r["rtol"],
                        "status": r["status"],
                        "error": r["error"],
                        "proxy": r["proxy"],
                    }
                    for r in cal_rows[(case, cand_arm)]
                ]
                base_curve = [
                    {
                        "id": f"{r['rtol']:.0e}",
                        "rtol": r["rtol"],
                        "status": r["status"],
                        "error": r["error"],
                        "proxy": r["proxy"],
                    }
                    for r in cal_rows[(case, base_arm)]
                ]
                for target in TARGETS:
                    m = match_curves(cand_curve, base_curve, target, ratio_limit=1.25)
                    if m["status"] == "MATCHED":
                        c_row = next(r for r in cal_rows[(case, cand_arm)] if f"{r['rtol']:.0e}" == m["candidate"])
                        b_row = next(r for r in cal_rows[(case, base_arm)] if f"{r['rtol']:.0e}" == m["baseline"])
                        dest_list.append({
                            "case": case,
                            "split": "train",
                            "target": target,
                            "candidate_arm": cand_arm,
                            "baseline_arm": base_arm,
                            "same_contract": same_contract,
                            "candidate_rtol": c_row["rtol"],
                            "baseline_rtol": b_row["rtol"],
                            "candidate_error": c_row["error"],
                            "baseline_error": b_row["error"],
                            "proxy": c_row["proxy"],
                            "error_ratio_upper": m["error_ratio_upper"],
                            "candidate_cal_vector_sha256": c_row["vector_sha256"],
                            "baseline_cal_vector_sha256": b_row["vector_sha256"],
                        })
                    else:
                        unmatched_records.append({
                            "case": case,
                            "split": "train",
                            "target": target,
                            "candidate_arm": cand_arm,
                            "baseline_arm": base_arm,
                            "same_contract": same_contract,
                            "status": "UNMATCHED",
                        })

    do_match(SAME_CONTRACT_PAIRS, matched_same, True)
    do_match(CROSS_CONTROL_PAIRS, matched_cross, False)

    cal_freeze = {
        "schema": "vigilode-evo-wave01-c8-calibration-freeze-v1",
        "host_meta": host_meta,
        "train_cases": TRAIN_CASES,
        "arms": ALL_ARMS,
        "rtols": RTOLS,
        "targets": TARGETS,
        "matched_same_contract_pairs": matched_same,
        "matched_cross_control_pairs": matched_cross,
        "unmatched_count": len(unmatched_records),
        "unmatched_records": unmatched_records,
        "calibration_summary": {
            f"{case}:{arm}": [
                {
                    "rtol": r["rtol"],
                    "status": r["status"],
                    "error": r["error"],
                    "endpoint_error": r["endpoint_error"],
                    "accepted": r.get("accepted"),
                    "rejected": r.get("rejected"),
                    "rhs_calls": (r["work"] or {}).get("rhs_calls"),
                    "jvp_calls": (r["work"] or {}).get("jvp_calls"),
                    "linear_solves": (r["work"] or {}).get("linear_solves"),
                    "linear_iterations": (r["work"] or {}).get("linear_iterations"),
                    "vector_sha256": r["vector_sha256"],
                }
                for r in rows
            ]
            for (case, arm), rows in cal_rows.items()
        },
    }
    (CAMP_DIR / "C8_CALIBRATION_FREEZE.json").write_text(
        json.dumps(cal_freeze, indent=2, ensure_ascii=False, allow_nan=False) + "\n"
    )
    print(
        f"[Phase A] Frozen: {len(matched_same)} same-contract matched pairs, "
        f"{len(matched_cross)} cross-control matched pairs, {len(unmatched_records)} unmatched.",
        flush=True,
    )

    # ---- Phase B: Paired Full-Cost Timing (3 warmups + 15 alternating blocks, fresh & reuse) ----
    # Run ALL same-contract matched pairs across ALL train cases/targets, plus representative
    # cross-control pairs (IMEX-5, IMEX-6, NL2, PR2 at target 1e-6, or 1e-4 if 1e-6 unmatched)
    cross_selected = []
    seen_cross = set()
    for pref_target in [1e-6, 1e-4, 1e-8]:
        for item in matched_cross:
            key = (item["case"], item["candidate_arm"], item["baseline_arm"])
            if item["case"] in ("IMEX-5", "IMEX-6", "NL2", "PR2") and item["target"] == pref_target and key not in seen_cross:
                seen_cross.add(key)
                cross_selected.append(item)

    timed_pairs_plan = matched_same + cross_selected
    print(f"[Phase B] Timing {len(timed_pairs_plan)} frozen pairs x 2 lifecycles (3 warmups + 15 alternating blocks) ...", flush=True)

    timed_results = []
    audit_cache = {}  # (case, arm, rtol, lifecycle, mode) -> rec

    for idx, pair in enumerate(timed_pairs_plan, start=1):
        case = pair["case"]
        c_arm, b_arm = pair["candidate_arm"], pair["baseline_arm"]
        c_rtol, b_rtol = pair["candidate_rtol"], pair["baseline_rtol"]
        for lifecycle in ("fresh", "reuse"):
            # 3 warmups + 15 alternating timed blocks
            blocks = []
            c_ref_rec = None
            b_ref_rec = None
            valid_all = True
            for blk in range(18):
                is_warmup = blk < 3
                order = [("cand", c_arm, c_rtol), ("base", b_arm, b_rtol)]
                if blk % 2 == 1:
                    order = order[::-1]
                out_map = {}
                for role, arm_name, rtol_val in order:
                    rec = runner.invoke(
                        case, arm_name, "plain", lifecycle, rtol_val,
                        f"p{idx:02d}_{'w' if is_warmup else 'b'}{blk:02d}",
                        save_raw=(not is_warmup and blk == 3),
                    )
                    out_map[role] = rec
                if not is_warmup:
                    cr, br = out_map["cand"], out_map["base"]
                    if cr["status"] != "success" or br["status"] != "success":
                        valid_all = False
                        continue
                    if c_ref_rec is None:
                        c_ref_rec, b_ref_rec = cr, br
                    blocks.append({
                        "block": blk - 3,
                        "candidate": cr["solver_seconds"],
                        "baseline": br["solver_seconds"],
                        "log_speedup": math.log(br["solver_seconds"] / cr["solver_seconds"]),
                        "candidate_vector_sha256": cr["vector_sha256"],
                        "baseline_vector_sha256": br["vector_sha256"],
                    })

            # Separate callback & allocation audits (cached per unique (case, arm, rtol, lifecycle, mode))
            audits = {}
            for role, arm_name, rtol_val, ref_rec in [("candidate", c_arm, c_rtol, c_ref_rec), ("baseline", b_arm, b_rtol, b_ref_rec)]:
                audits[role] = {}
                for amode in ("callbacks", "allocation"):
                    akey = (case, arm_name, rtol_val, lifecycle, amode)
                    if akey not in audit_cache:
                        audit_cache[akey] = runner.invoke(case, arm_name, amode, lifecycle, rtol_val, f"aud_{amode}", save_raw=True)
                    ar = audit_cache[akey]
                    parity = (
                        ref_rec is not None
                        and ar["status"] == "success"
                        and ar["vector_sha256"] == ref_rec["vector_sha256"]
                        and ar["work"] == ref_rec["work"]
                    )
                    audits[role][amode] = {
                        "status": ar["status"],
                        "plain_numerical_parity": parity,
                        "vector_sha256": ar["vector_sha256"],
                        "raw_path": ar["raw_path"],
                        "raw_stdout_sha256": ar["raw_stdout_sha256"],
                        "allocation_audit": ar.get("allocation_audit"),
                        "callback_audit": ar.get("callback_audit"),
                    }

            logs = [b["log_speedup"] for b in blocks]
            ci95 = bootstrap_speedup_ci(logs) if len(logs) == 15 else None
            med_speedup = math.exp(statistics.median(logs)) if len(logs) == 15 else None
            timed_results.append({
                "pair_index": idx,
                "case": case,
                "split": "train",
                "target": pair["target"],
                "same_contract": pair["same_contract"],
                "lifecycle": lifecycle,
                "candidate_arm": c_arm,
                "baseline_arm": b_arm,
                "candidate_rtol": c_rtol,
                "baseline_rtol": b_rtol,
                "valid_all_15_blocks": valid_all and len(blocks) == 15,
                "error_ratio_upper": pair["error_ratio_upper"],
                "candidate_error": c_ref_rec["error"] if c_ref_rec else None,
                "baseline_error": b_ref_rec["error"] if b_ref_rec else None,
                "candidate_endpoint_error": c_ref_rec["endpoint_error"] if c_ref_rec else None,
                "baseline_endpoint_error": b_ref_rec["endpoint_error"] if b_ref_rec else None,
                "proxy": pair["proxy"],
                "median_speedup_base_over_cand": med_speedup,
                "ci95_bootstrap_10000_seed_20261204": ci95,
                "candidate_median_seconds": statistics.median([b["candidate"] for b in blocks]) if blocks else None,
                "baseline_median_seconds": statistics.median([b["baseline"] for b in blocks]) if blocks else None,
                "paired_times": [{"candidate": b["candidate"], "baseline": b["baseline"]} for b in blocks],
                "candidate_work": c_ref_rec["work"] if c_ref_rec else None,
                "baseline_work": b_ref_rec["work"] if b_ref_rec else None,
                "candidate_extra": c_ref_rec["extra"] if c_ref_rec else None,
                "baseline_extra": b_ref_rec["extra"] if b_ref_rec else None,
                "candidate_contract": c_ref_rec["contract_metadata"] if c_ref_rec else None,
                "baseline_contract": b_ref_rec["contract_metadata"] if b_ref_rec else None,
                "candidate_raw_path": c_ref_rec["raw_path"] if c_ref_rec else None,
                "baseline_raw_path": b_ref_rec["raw_path"] if b_ref_rec else None,
                "audits": audits,
            })

    # ---- Phase C: Diagnostic Split (H03, H05, H06, H07, H08, H09, H10) ----
    print("[Phase C] Diagnostic split (not fresh holdout, never fed to learning) ...", flush=True)
    diag_rows = []
    for case in DIAG_CASES:
        arms_for_case = ["kt-seed", "kt-06", "kt-03", "rl-02", "rl-seed", "k1", "ark43-direct", "rodas-mf"]
        rtols_for_case = [1e-6] if case in ("H06", "H10") else [1e-4, 1e-6, 1e-8]
        for arm in arms_for_case:
            for rtol in rtols_for_case:
                rec = runner.invoke(case, arm, "plain", "fresh", rtol, "diag", save_raw=(rtol == 1e-6))
                diag_rows.append({
                    "case": case,
                    "split": "diagnostic",
                    "arm": arm,
                    "rtol": rtol,
                    "status": rec["status"],
                    "reason": rec.get("reason"),
                    "error": rec["error"],
                    "endpoint_error": rec["endpoint_error"],
                    "proxy": rec["proxy"],
                    "solver_seconds": rec["solver_seconds"],
                    "accepted": rec.get("accepted"),
                    "rejected": rec.get("rejected"),
                    "work": rec["work"],
                    "extra": rec["extra"],
                    "vector_sha256": rec["vector_sha256"],
                    "raw_path": rec["raw_path"],
                })

    # Also run paired H08 diagnostic 15-block timing for kt-06 vs kt-seed and kt-03 vs kt-seed (diagnostic only!)
    diag_paired_h08 = []
    for c_arm, b_arm in [("kt-06", "kt-seed"), ("kt-03", "kt-seed")]:
        c_rtol, b_rtol = 1e-6, 1e-6
        for lifecycle in ("fresh", "reuse"):
            blocks = []
            c_ref, b_ref = None, None
            for blk in range(18):
                order = [("cand", c_arm, c_rtol), ("base", b_arm, b_rtol)]
                if blk % 2 == 1:
                    order = order[::-1]
                om = {}
                for role, an, rv in order:
                    om[role] = runner.invoke("H08", an, "plain", lifecycle, rv, f"diag_h08_{blk:02d}", save_raw=(blk == 3))
                if blk >= 3 and om["cand"]["status"] == "success" and om["base"]["status"] == "success":
                    if c_ref is None:
                        c_ref, b_ref = om["cand"], om["base"]
                    blocks.append({
                        "candidate": om["cand"]["solver_seconds"],
                        "baseline": om["base"]["solver_seconds"],
                        "log_speedup": math.log(om["base"]["solver_seconds"] / om["cand"]["solver_seconds"]),
                    })
            logs = [b["log_speedup"] for b in blocks]
            diag_paired_h08.append({
                "case": "H08",
                "split": "diagnostic",
                "not_fresh_holdout": True,
                "candidate_arm": c_arm,
                "baseline_arm": b_arm,
                "lifecycle": lifecycle,
                "rtol": 1e-6,
                "n_blocks": len(blocks),
                "candidate_error": c_ref["error"] if c_ref else None,
                "baseline_error": b_ref["error"] if b_ref else None,
                "median_speedup_base_over_cand": math.exp(statistics.median(logs)) if len(logs) == 15 else None,
                "ci95": bootstrap_speedup_ci(logs) if len(logs) == 15 else None,
                "candidate_work": c_ref["work"] if c_ref else None,
                "baseline_work": b_ref["work"] if b_ref else None,
            })

    summary = {
        "schema": "vigilode-evo-wave01-c8-summary-v1",
        "host_meta": host_meta,
        "completed_kst": datetime.datetime.now(datetime.timezone(datetime.timedelta(hours=9))).isoformat(),
        "total_campaign_wall_seconds": time.monotonic() - runner.wall_start,
        "execution_counts": runner.counts,
        "actual_budgeted_choice": False,
        "actual_budgeted_choice_note": "All 3 R8-selected native candidates (RL-02, KT-06, KT-03) and their 2 seeds were mandatorily executed across the train calibration matrix; R8 itself capped 6 non-refuted proposals to implementation_budget=3.",
        "bootstrap": {"draws": BOOTSTRAP_DRAWS, "seed": BOOTSTRAP_SEED, "used": True},
        "timed_train_pairs": timed_results,
        "diagnostic_sweep": diag_rows,
        "diagnostic_h08_paired": diag_paired_h08,
    }
    (CAMP_DIR / "C8_CAMPAIGN_SUMMARY.json").write_text(
        json.dumps(summary, indent=2, ensure_ascii=False, allow_nan=False) + "\n"
    )
    print(json.dumps({
        "status": "C8_NATIVE_COMPLETE",
        "wall_seconds": round(summary["total_campaign_wall_seconds"], 2),
        "execution_counts": runner.counts,
        "timed_train_pair_records": len(timed_results),
        "diagnostic_rows": len(diag_rows),
        "diagnostic_h08_paired": [
            {k: d[k] for k in ("candidate_arm", "baseline_arm", "lifecycle", "median_speedup_base_over_cand", "ci95")}
            for d in diag_paired_h08
        ],
    }, indent=2))


if __name__ == "__main__":
    main()
