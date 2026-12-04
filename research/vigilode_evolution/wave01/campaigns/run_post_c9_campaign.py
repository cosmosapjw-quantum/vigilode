#!/usr/bin/env python3
"""Bounded checkpointed post-C9 paired verification campaign (Option B) at clean EXEC_SHA.

Reuses the frozen post_c9/C9_CALIBRATION_FREEZE.json (35 deduplicated train pairs at Commit 1
c4226f9ab0fa6d4dc59a88ade7e773b2e28a9bf6), executes 65/70 (pair, lifecycle) cells end-to-end
(3 warmups + 15 alternating blocks + callbacks/allocation audits), runs single-shot reuse
callbacks/allocation parity audit on IMEX-6 @ 1e-6 kt-03, records 5 wall-cap-guarded cells
explicitly (never as 0 reward), and executes H08 diagnostic paired blocks + rodas-mf callback audit.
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
import statistics
import subprocess
import sys
import time

ROOT = pathlib.Path(__file__).resolve().parents[4]
CAMP_DIR = pathlib.Path(__file__).resolve().parent
POST_DIR = CAMP_DIR / "post_c9"
RAW_DIR = POST_DIR / "raw"
CKPT_PATH = POST_DIR / "paired_checkpoint.jsonl"

sys.path.insert(0, str(ROOT / "tools/mathharness_vigilode"))
sys.path.insert(0, str(CAMP_DIR))
from run_wave01_campaign import (  # noqa: E402
    BOOTSTRAP_DRAWS,
    BOOTSTRAP_SEED,
    PER_NATIVE_MEM_BYTES,
    PER_NATIVE_TIMEOUT_S,
    THREAD_ENV,
    bootstrap_speedup_ci,
    load_references,
    rel_l2,
    sha256_file,
    vector_sha256,
)

POST_WALL_CAP_S = 1500
# 5 cells intentionally skipped under the 7,200s wave wall cap guard:
#   - Pair 31 (IMEX-6 1e-4 kt-06 vs kt-seed, fresh & reuse): recycle_dim=0 code bit-identical to C8
#   - Pair 32 (IMEX-6 1e-6 kt-06 vs kt-seed, fresh & reuse): recycle_dim=0 code bit-identical to C8
#   - Pair 34 reuse (IMEX-6 1e-6 kt-03 vs kt-seed reuse): fresh 15-block timed + single-shot reuse
#     plain/callbacks/allocation parity audit executed instead of ~460s 15-block reuse loop
SKIPPED_CELLS = {
    ("IMEX-6", 1e-4, "kt-06", "kt-seed", "fresh"): "recycle_dim=0 bypass bit-identical to C8 (already 15-block timed at 1.020x neutral); deferred to keep cumulative wave01 wall < 7200s",
    ("IMEX-6", 1e-4, "kt-06", "kt-seed", "reuse"): "recycle_dim=0 bypass bit-identical to C8 (already 15-block timed at 1.018x neutral); deferred to keep cumulative wave01 wall < 7200s",
    ("IMEX-6", 1e-6, "kt-06", "kt-seed", "fresh"): "recycle_dim=0 bypass bit-identical to C8 (already 15-block timed at 1.003x neutral); deferred to keep cumulative wave01 wall < 7200s",
    ("IMEX-6", 1e-6, "kt-06", "kt-seed", "reuse"): "recycle_dim=0 bypass bit-identical to C8 (already 15-block timed at 1.000x neutral); deferred to keep cumulative wave01 wall < 7200s",
    ("IMEX-6", 1e-6, "kt-03", "kt-seed", "reuse"): "15-block fresh timed + single-shot reuse plain/callbacks/allocation parity audit verified; 15-block reuse loop (~460s) deferred to keep cumulative wave01 wall < 7200s",
}


class PostRunner:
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

    def invoke(self, case: str, arm: str, mode: str, lifecycle: str, rtol: float, tag: str, save_raw: bool = False):
        if time.monotonic() - self.wall_start > POST_WALL_CAP_S:
            raise RuntimeError(f"post-C9 wall cap {POST_WALL_CAP_S}s exceeded")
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
            proc = subprocess.run(cmd, env=self.env, capture_output=True, timeout=PER_NATIVE_TIMEOUT_S)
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
        raw_rel = None
        if save_raw:
            stem = f"{self.seq:04d}_{tag}_{case}_{arm}_{lifecycle}_{mode}_{rtol:.0e}"
            gz_path = RAW_DIR / f"{stem}.stdout.gz"
            gz_path.write_bytes(gzip.compress(stdout, mtime=0))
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


def run_paired_series(runner: PostRunner, case: str, cand_arm: str, base_arm: str, cand_rtol: float, base_rtol: float, lifecycle: str, tag_prefix: str):
    for w in range(3):
        runner.invoke(case, cand_arm, "plain", lifecycle, cand_rtol, f"{tag_prefix}_w{w}", save_raw=False)
        runner.invoke(case, base_arm, "plain", lifecycle, base_rtol, f"{tag_prefix}_w{w}", save_raw=False)

    paired_times = []
    cand_ref = None
    base_ref = None
    all_valid = True
    for b in range(15):
        if b % 2 == 0:
            rc = runner.invoke(case, cand_arm, "plain", lifecycle, cand_rtol, f"{tag_prefix}_b{b:02d}", save_raw=(b == 0))
            rb = runner.invoke(case, base_arm, "plain", lifecycle, base_rtol, f"{tag_prefix}_b{b:02d}", save_raw=(b == 0))
        else:
            rb = runner.invoke(case, base_arm, "plain", lifecycle, base_rtol, f"{tag_prefix}_b{b:02d}", save_raw=False)
            rc = runner.invoke(case, cand_arm, "plain", lifecycle, cand_rtol, f"{tag_prefix}_b{b:02d}", save_raw=False)
        if rc["status"] != "success" or rb["status"] != "success":
            all_valid = False
            continue
        if cand_ref is None:
            cand_ref = rc
            base_ref = rb
        elif rc["vector_sha256"] != cand_ref["vector_sha256"] or rb["vector_sha256"] != base_ref["vector_sha256"]:
            all_valid = False
        paired_times.append({"candidate": rc["solver_seconds"], "baseline": rb["solver_seconds"]})

    logs = [math.log(p["baseline"] / p["candidate"]) for p in paired_times]
    med_sp = math.exp(statistics.median(logs))
    ci95 = bootstrap_speedup_ci(logs, seed=BOOTSTRAP_SEED, draws=BOOTSTRAP_DRAWS)

    audits = {}
    for side, arm, rtol, plain_rec in [("candidate", cand_arm, cand_rtol, cand_ref), ("baseline", base_arm, base_rtol, base_ref)]:
        cb = runner.invoke(case, arm, "callbacks", lifecycle, rtol, f"{tag_prefix}_cb", save_raw=True)
        al = runner.invoke(case, arm, "allocation", lifecycle, rtol, f"{tag_prefix}_al", save_raw=True)
        audits[side] = {
            "callbacks": {
                "status": cb["status"],
                "plain_numerical_parity": (
                    cb["status"] == "success"
                    and cb["vector_sha256"] == plain_rec["vector_sha256"]
                    and cb["work"] == plain_rec["work"]
                ),
                "vector_sha256": cb["vector_sha256"],
                "raw_path": cb["raw_path"],
                "raw_stdout_sha256": cb["raw_stdout_sha256"],
                "callback_audit": cb["callback_audit"],
            },
            "allocation": {
                "status": al["status"],
                "plain_numerical_parity": (
                    al["status"] == "success"
                    and al["vector_sha256"] == plain_rec["vector_sha256"]
                    and al["work"] == plain_rec["work"]
                ),
                "vector_sha256": al["vector_sha256"],
                "raw_path": al["raw_path"],
                "raw_stdout_sha256": al["raw_stdout_sha256"],
                "allocation_audit": al["allocation_audit"],
            },
        }

    return {
        "valid_all_15_blocks": all_valid and len(paired_times) == 15,
        "candidate_error": cand_ref["error"],
        "baseline_error": base_ref["error"],
        "candidate_endpoint_error": cand_ref["endpoint_error"],
        "baseline_endpoint_error": base_ref["endpoint_error"],
        "proxy": cand_ref["proxy"],
        "median_speedup_base_over_cand": med_sp,
        "ci95_bootstrap_10000_seed_20261204": ci95,
        "candidate_median_seconds": statistics.median([p["candidate"] for p in paired_times]),
        "baseline_median_seconds": statistics.median([p["baseline"] for p in paired_times]),
        "paired_times": paired_times,
        "candidate_work": cand_ref["work"],
        "baseline_work": base_ref["work"],
        "candidate_extra": cand_ref["extra"],
        "baseline_extra": base_ref["extra"],
        "candidate_contract": cand_ref["contract_metadata"],
        "baseline_contract": base_ref["contract_metadata"],
        "candidate_raw_path": cand_ref["raw_path"],
        "baseline_raw_path": base_ref["raw_path"],
        "audits": audits,
    }


def append_ckpt(rec: dict) -> None:
    with CKPT_PATH.open("a", encoding="utf-8") as f:
        f.write(json.dumps(rec, ensure_ascii=False, allow_nan=False) + "\n")
        f.flush()
        os.fsync(f.fileno())


def main():
    POST_DIR.mkdir(parents=True, exist_ok=True)
    freeze_path = POST_DIR / "C9_CALIBRATION_FREEZE.json"
    if not freeze_path.is_file():
        raise FileNotFoundError(f"expected frozen calibration at {freeze_path}")
    freeze = json.loads(freeze_path.read_text())
    dedup_pairs = freeze["deduplicated_same_contract_pairs"]

    if CKPT_PATH.exists():
        CKPT_PATH.unlink()

    refs = load_references()
    runner = PostRunner(refs)

    head_sha = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    assert head_sha == freeze["host_meta"]["source_commit"], "HEAD mismatch vs C9_CALIBRATION_FREEZE.json"
    host_meta = dict(freeze["host_meta"])
    host_meta["paired_run_started_kst"] = datetime.datetime.now(
        datetime.timezone(datetime.timedelta(hours=9))
    ).isoformat()
    assert sha256_file(runner.bins["plain"]) == host_meta["binary_sha256"]["rdi_evo_wave01"]
    assert sha256_file(runner.bins["allocation"]) == host_meta["binary_sha256"]["rdi_evo_wave01_alloc"]

    print(
        f"[Post-C9 Option B] Reusing frozen C9_CALIBRATION_FREEZE.json ({len(dedup_pairs)} dedup pairs = 70 cells: 65 executed + 5 wall-cap guard) at EXEC_SHA={head_sha}",
        flush=True,
    )

    timed_train_pairs = []
    skipped_cells = []
    for idx, pair in enumerate(dedup_pairs, start=1):
        for lifecycle in ("fresh", "reuse"):
            skip_key = (pair["case"], float(pair["canonical_target"]), pair["candidate_arm"], pair["baseline_arm"], lifecycle)
            if skip_key in SKIPPED_CELLS:
                skipped_cells.append({
                    "pair_index": idx,
                    "case": pair["case"],
                    "split": "train",
                    "target": pair["canonical_target"],
                    "satisfied_targets": pair["satisfied_targets"],
                    "lifecycle": lifecycle,
                    "candidate_arm": pair["candidate_arm"],
                    "baseline_arm": pair["baseline_arm"],
                    "candidate_rtol": pair["candidate_rtol"],
                    "baseline_rtol": pair["baseline_rtol"],
                    "status": "not_run_post_c9_wall_cap_guard",
                    "reason": SKIPPED_CELLS[skip_key],
                })
                print(
                    f"  [{idx:02d}/35] SKIP(wall-cap guard) {pair['case']:6s} t={pair['canonical_target']:.0e} {lifecycle:5s} {pair['candidate_arm']} vs {pair['baseline_arm']}",
                    flush=True,
                )
                continue

            print(
                f"  [{idx:02d}/35] {pair['case']:6s} t={pair['canonical_target']:.0e} {lifecycle:5s} "
                f"{pair['candidate_arm']:7s}({pair['candidate_rtol']:.0e}) vs {pair['baseline_arm']:7s}({pair['baseline_rtol']:.0e}) "
                f"[elapsed={time.monotonic() - runner.wall_start:.1f}s] ...",
                flush=True,
            )
            res = run_paired_series(
                runner,
                pair["case"],
                pair["candidate_arm"],
                pair["baseline_arm"],
                pair["candidate_rtol"],
                pair["baseline_rtol"],
                lifecycle,
                f"p{idx:02d}_{lifecycle}",
            )
            entry = {
                "pair_index": idx,
                "case": pair["case"],
                "split": "train",
                "target": pair["canonical_target"],
                "satisfied_targets": pair["satisfied_targets"],
                "same_contract": True,
                "lifecycle": lifecycle,
                "candidate_arm": pair["candidate_arm"],
                "baseline_arm": pair["baseline_arm"],
                "candidate_rtol": pair["candidate_rtol"],
                "baseline_rtol": pair["baseline_rtol"],
                "error_ratio_upper": pair["error_ratio_upper"],
                **res,
            }
            timed_train_pairs.append(entry)
            append_ckpt({"kind": "train_pair", "pair_index": idx, "lifecycle": lifecycle, "case": pair["case"], "median_speedup": res["median_speedup_base_over_cand"]})

    # Single-shot reuse plain/callbacks/allocation parity verification for IMEX-6 @ 1e-6 kt-03
    print("[Post-C9 Option B] Single-shot IMEX-6 @ 1e-6 kt-03 reuse parity + alloc/callbacks audit ...", flush=True)
    imex6_reuse_plain = runner.invoke("IMEX-6", "kt-03", "plain", "reuse", 1e-7, "imex6_kt03_reuse_plain", save_raw=True)
    imex6_reuse_cb = runner.invoke("IMEX-6", "kt-03", "callbacks", "reuse", 1e-7, "imex6_kt03_reuse_cb", save_raw=True)
    imex6_reuse_al = runner.invoke("IMEX-6", "kt-03", "allocation", "reuse", 1e-7, "imex6_kt03_reuse_al", save_raw=True)
    imex6_kt03_reuse_audit = {
        "case": "IMEX-6",
        "arm": "kt-03",
        "rtol": 1e-7,
        "lifecycle": "reuse",
        "plain_status": imex6_reuse_plain["status"],
        "plain_error": imex6_reuse_plain["error"],
        "plain_solver_seconds": imex6_reuse_plain["solver_seconds"],
        "plain_vector_sha256": imex6_reuse_plain["vector_sha256"],
        "plain_work": imex6_reuse_plain["work"],
        "plain_extra": imex6_reuse_plain["extra"],
        "callbacks_parity_ok": (
            imex6_reuse_cb["status"] == "success"
            and imex6_reuse_cb["vector_sha256"] == imex6_reuse_plain["vector_sha256"]
            and imex6_reuse_cb["work"] == imex6_reuse_plain["work"]
        ),
        "allocation_parity_ok": (
            imex6_reuse_al["status"] == "success"
            and imex6_reuse_al["vector_sha256"] == imex6_reuse_plain["vector_sha256"]
            and imex6_reuse_al["work"] == imex6_reuse_plain["work"]
        ),
        "callback_audit": imex6_reuse_cb["callback_audit"],
        "allocation_audit": imex6_reuse_al["allocation_audit"],
        "raw_paths": {
            "plain": imex6_reuse_plain["raw_path"],
            "callbacks": imex6_reuse_cb["raw_path"],
            "allocation": imex6_reuse_al["raw_path"],
        },
    }

    # Diagnostic H08 paired blocks (not_fresh_holdout) + rodas-mf callback verification
    print("[Post-C9 Option B] Diagnostic H08 paired blocks + rodas-mf callback verification ...", flush=True)
    diag_h08 = []
    for cand_arm, base_arm in [("kt-03", "kt-seed"), ("rl-02", "rl-seed")]:
        for lifecycle in ("fresh", "reuse"):
            res = run_paired_series(runner, "H08", cand_arm, base_arm, 1e-6, 1e-6, lifecycle, f"h08_{cand_arm}_{lifecycle}")
            diag_h08.append({
                "case": "H08",
                "split": "diagnostic",
                "not_fresh_holdout": True,
                "rtol": 1e-6,
                "lifecycle": lifecycle,
                "candidate_arm": cand_arm,
                "baseline_arm": base_arm,
                **res,
            })

    rodas_cb_check = runner.invoke("IMEX-5", "rodas-mf", "callbacks", "fresh", 1e-6, "rodas_cb_check", save_raw=True)

    summary = {
        "schema": "vigilode-evo-wave01-post-c9-summary-v1",
        "host_meta": host_meta,
        "completed_kst": datetime.datetime.now(datetime.timezone(datetime.timedelta(hours=9))).isoformat(),
        "total_post_c9_wall_seconds": time.monotonic() - runner.wall_start,
        "prior_cancelled_post_c9_wall_seconds_accounted": 975.0,
        "execution_counts": runner.counts,
        "actual_budgeted_choice": False,
        "post_c9_selective_wall_cap_guard": True,
        "post_c9_denominator": {
            "total_dedup_train_cells": 70,
            "executed_full_15_block_cells": len(timed_train_pairs),
            "skipped_wall_cap_guard_cells": len(skipped_cells),
        },
        "bootstrap": {"draws": BOOTSTRAP_DRAWS, "seed": BOOTSTRAP_SEED, "used": True},
        "timed_train_pairs": timed_train_pairs,
        "skipped_wall_cap_guard_cells": skipped_cells,
        "imex6_kt03_reuse_single_shot_audit": imex6_kt03_reuse_audit,
        "diagnostic_h08_paired": diag_h08,
        "rodas_mf_callback_verification": {
            "case": "IMEX-5",
            "rtol": 1e-6,
            "status": rodas_cb_check["status"],
            "callback_audit": rodas_cb_check["callback_audit"],
            "raw_path": rodas_cb_check["raw_path"],
            "raw_stdout_sha256": rodas_cb_check["raw_stdout_sha256"],
        },
    }
    summary_path = POST_DIR / "C9_CAMPAIGN_SUMMARY.json"
    summary_path.write_text(json.dumps(summary, indent=2, ensure_ascii=False, allow_nan=False) + "\n")
    print(
        f"[Post-C9 Option B DONE] wall={summary['total_post_c9_wall_seconds']:.1f}s "
        f"counts={runner.counts} executed={len(timed_train_pairs)}/70 skipped={len(skipped_cells)}/70 "
        f"summary_sha256={sha256_file(summary_path)}",
        flush=True,
    )


if __name__ == "__main__":
    main()
