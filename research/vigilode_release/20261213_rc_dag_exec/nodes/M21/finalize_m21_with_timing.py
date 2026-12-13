#!/usr/bin/env python3
"""Merge serial CPU-8 Williams timing results into M21 krylov.json, raw_manifest.json, and validation.json.

Run by the orchestrator AFTER Wave 3 parallel subagents complete:
  taskset -c 8 /home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/M21/m21_timing_bench \
    --timing-cpu8 --blocks 6 \
    --out /home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/M21/m21_cpu8_timing.json
  python3 -B research/vigilode_release/20261213_rc_dag_exec/nodes/M21/finalize_m21_with_timing.py
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
from typing import Any


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def canonical_dump(obj: Any) -> str:
    return json.dumps(obj, indent=2, sort_keys=True) + "\n"


def main() -> None:
    default_out = Path(__file__).resolve().parent
    default_run = Path("/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/M21")

    ap = argparse.ArgumentParser(description="Merge serial CPU-8 Williams timing JSON into M21 artifacts.")
    ap.add_argument("--timing-json", type=Path, default=default_run / "m21_cpu8_timing.json")
    ap.add_argument("--check-json", type=Path, default=default_run / "m21_timing_bench_check1.json")
    ap.add_argument("--out-dir", type=Path, default=default_out)
    ap.add_argument("--strict-cpu8", action="store_true", help="Fail if cpus_allowed_list != '8'")
    args = ap.parse_args()

    if not args.timing_json.is_file():
        raise SystemExit(f"Missing timing JSON: {args.timing_json}")
    timing = json.loads(args.timing_json.read_text())
    if timing.get("schema") != "vigilode.rc.dag_exec.m21_cpu8_timing.v1":
        raise SystemExit(f"Unexpected timing schema: {timing.get('schema')}")

    cpus = str(timing.get("cpus_allowed_list", ""))
    if args.strict_cpu8 and cpus != "8":
        raise SystemExit(f"Expected cpus_allowed_list == '8', got {cpus!r}")

    # Verify zero witness mismatches and counter parity against deterministic --check receipt
    check_by_case: dict[str, dict[str, dict[str, Any]]] = {}
    if args.check_json.is_file():
        chk = json.loads(args.check_json.read_text())
        for c in chk["cases"]:
            check_by_case[c["case"]] = {a["arm"]: a for a in c["arms"]}

    wall_clock_summary: dict[str, Any] = {}
    for c in timing["cases"]:
        cname = c["case"]
        if c.get("witness_mismatches", 1) != 0:
            raise SystemExit(f"Witness mismatches detected in timed case {cname}: {c['witness_mismatches']}")
        arms = c["arms"]
        for arm_name, a in arms.items():
            if not (isinstance(a["median_ns"], (int, float)) and a["median_ns"] > 0):
                raise SystemExit(f"Invalid median_ns for {cname}/{arm_name}: {a['median_ns']}")
            if cname in check_by_case and arm_name in check_by_case[cname]:
                ref = check_by_case[cname][arm_name]
                for field in ("jvp_calls", "pc_calls", "poly_steps"):
                    if a[field] != ref[field]:
                        raise SystemExit(
                            f"Counter parity mismatch on {cname}/{arm_name}.{field}: timed={a[field]} vs check={ref[field]}"
                        )

        cand_ns = arms["candidate_002a8c19"]["median_ns"]
        fastest_arm = min(arms.items(), key=lambda kv: kv[1]["median_ns"])[0]
        wall_clock_summary[cname] = {
            "n": c["n"],
            "extra_pc_work": c["extra_pc_work"],
            "candidate_median_ns": cand_ns,
            "fastest_arm": fastest_arm,
            "fastest_median_ns": arms[fastest_arm]["median_ns"],
            "cand_over_frg_default_ratio": arms["frg_default"]["cand_over_arm_median_ratio"],
            "cand_over_poly_degree_1_ratio": arms["poly_degree_1"]["cand_over_arm_median_ratio"],
            "cand_over_pc_off_ratio": arms["pc_off"]["cand_over_arm_median_ratio"],
            "cand_over_projection_off_ratio": arms["projection_off"]["cand_over_arm_median_ratio"],
            "cand_over_exact_exit_off_ratio": arms["exact_exit_off"]["cand_over_arm_median_ratio"],
            "cand_faster_than_frg_default_blocks": f"{arms['frg_default']['cand_faster_blocks']}/{arms['frg_default']['total_blocks']}",
            "cand_faster_than_pc_off_blocks": f"{arms['pc_off']['cand_faster_blocks']}/{arms['pc_off']['total_blocks']}",
        }

    krylov_path = args.out_dir / "krylov.json"
    manifest_path = args.out_dir / "raw_manifest.json"
    validation_path = args.out_dir / "validation.json"
    review_path = args.out_dir / "review.json"

    krylov = json.loads(krylov_path.read_text())
    krylov["serial_cpu8_timing"] = {
        "status": "MERGED_CPU8_WILLIAMS_COMPLETE",
        "timing_json_path": str(args.timing_json),
        "timing_json_sha256": sha256_file(args.timing_json),
        "cpus_allowed_list": cpus,
        "williams_blocks": timing["williams_blocks"],
        "reps_per_block": timing["reps_per_block"],
        "warmups": timing["warmups"],
        "witness_mismatches_total": sum(c["witness_mismatches"] for c in timing["cases"]),
        "timing_authority_note": timing["timing_authority_note"],
        "summary_by_case": wall_clock_summary,
        "cases": timing["cases"],
    }
    krylov_path.write_text(canonical_dump(krylov))
    krylov_sha = sha256_file(krylov_path)

    manifest = json.loads(manifest_path.read_text())
    manifest["artifact_sha256"] = krylov_sha
    manifest["log_digests"]["m21_cpu8_timing.json"] = sha256_file(args.timing_json)
    cmd = (
        f"taskset -c 8 {default_run}/m21_timing_bench --timing-cpu8 "
        f"--blocks {timing['williams_blocks']} --out {args.timing_json}"
    )
    if cmd not in manifest["commands"]:
        manifest["commands"].append(cmd)
    merge_cmd = f"python3 -B {args.out_dir}/finalize_m21_with_timing.py --timing-json {args.timing_json}"
    if merge_cmd not in manifest["commands"]:
        manifest["commands"].append(merge_cmd)
    manifest_path.write_text(canonical_dump(manifest))

    validation = json.loads(validation_path.read_text())
    validation["checks"]["serial_cpu8_timing_merged"] = True
    validation["checks"]["serial_cpu8_timing_zero_witness_mismatches"] = (
        sum(c["witness_mismatches"] for c in timing["cases"]) == 0
    )
    validation["checks"]["serial_cpu8_timing_pinned_cpu8"] = (cpus == "8")
    validation_path.write_text(canonical_dump(validation))

    # Verify all 4 required JSON artifacts are non-empty and have 4 distinct SHA-256 digests
    digests = {
        p.name: sha256_file(p)
        for p in (krylov_path, manifest_path, validation_path, review_path)
    }
    if len(set(digests.values())) != 4:
        raise SystemExit(f"Digest collision across M21 JSON artifacts: {digests}")

    receipt = {
        "status": "MERGED_OK",
        "cpus_allowed_list": cpus,
        "artifact_digests": digests,
        "wall_clock_summary": wall_clock_summary,
    }
    print(canonical_dump(receipt))


if __name__ == "__main__":
    main()
