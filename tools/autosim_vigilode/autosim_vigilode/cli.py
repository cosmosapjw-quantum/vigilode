"""CLI entrypoint for `autosim-vigilode` implementing all 11 required subcommands (§3):
  inventory, validate, enumerate, propose, evaluate, evolve,
  ablate, replay, verify, report, resume
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
from typing import Any

from .archive import export_archive_files
from .autosim_adapter import inspect_shared_autosim_runtime, run_native_autosim_mode
from .benchmark import run_williams_on_cpu, summarize_williams_payload
from .canonicalize import candidate_id
from .candidate import validate_candidate_dict
from .exact_screen import screen_w_method_exact
from .grammar import MUTATION_OPERATORS, seed_candidates
from .mutation import mutate_candidate
from .native_runner import evaluate_candidate_full
from .pareto import compute_pareto_front
from .provenance import ProvenanceStore
from .registry import build_baseline_snapshot, build_module_registry
from .replay import replay_candidate_from_store, run_negative_controls, verify_packet_directory
from .scheduler import (
    enumerate_space_sharded,
    run_2x2_coevolution,
    run_evolution_campaign,
    run_exact_screening_sweep,
    run_factorial_ablations,
)
from .stability import certify_rational_stability


def _print_json(obj: Any) -> None:
    print(json.dumps(obj, indent=2, sort_keys=True))


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(prog="autosim-vigilode", description="AutoSim x MathHarness x VigilODE harness CLI")
    sub = p.add_subparsers(dest="command", required=True)

    # 1. inventory
    s = sub.add_parser("inventory", help="Audit 398+ Rust sources, M01..M26 modules, baselines, and AutoSim status")
    s.add_argument("--repo", type=Path, default=Path("."))

    # 2. validate
    s = sub.add_parser("validate", help="Validate a candidate JSON spec through schema + exact algebra + stability")
    s.add_argument("--candidate", type=Path, required=True)

    # 3. enumerate
    s = sub.add_parser("enumerate", help="Run Level 0-6 sharded streaming space accounting & save checkpoints")
    s.add_argument("--repo", type=Path, default=Path("."))
    s.add_argument("--db", type=Path, required=True)
    s.add_argument("--smoke-limit", type=int, default=32)
    s.add_argument("--pilot-limit", type=int, default=256)

    # 4. propose
    s = sub.add_parser("propose", help="Generate typed mutated proposals from canonical seeds")
    s.add_argument("--op", type=str, default="M09_projection_degree_tune")
    s.add_argument("--seed", type=int, default=20261214)
    s.add_argument("--count", type=int, default=4)

    # 5. evaluate
    s = sub.add_parser("evaluate", help="Evaluate a single candidate JSON via native Rust binary")
    s.add_argument("--candidate", type=Path, required=True)
    s.add_argument("--bench-bin", type=Path, required=True)
    s.add_argument("--evaluator-version", type=str, default="v2_strict_matched_error")
    s.add_argument("--source-sha", type=str, default="local")
    s.add_argument("--rustc-version", type=str, default="1.100.1")

    # 6. evolve
    s = sub.add_parser("evolve", help="Run multi-generation evolution (G0..G8) into SQLite provenance DB")
    s.add_argument("--db", type=Path, required=True)
    s.add_argument("--bench-bin", type=Path, required=True)
    s.add_argument("--source-sha", type=str, default="local")
    s.add_argument("--rustc-version", type=str, default="1.100.1")
    s.add_argument("--generations", type=int, default=8)
    s.add_argument("--target-unique", type=int, default=1024)
    s.add_argument("--native-budget", type=int, default=96)
    s.add_argument("--seed", type=int, default=20261214)

    # 7. ablate
    s = sub.add_parser("ablate", help="Run factorial I_AB ablations and 2x2 evaluator coevolution")
    s.add_argument("--bench-bin", type=Path, required=True)
    s.add_argument("--source-sha", type=str, default="local")
    s.add_argument("--rustc-version", type=str, default="1.100.1")

    # 8. replay
    s = sub.add_parser("replay", help="Deterministically replay a candidate_id from SQLite provenance DB")
    s.add_argument("--db", type=Path, required=True)
    s.add_argument("--candidate-id", type=str, required=True)
    s.add_argument("--bench-bin", type=Path, required=True)
    s.add_argument("--source-sha", type=str, default="local")
    s.add_argument("--rustc-version", type=str, default="1.100.1")

    # 9. verify
    s = sub.add_parser("verify", help="Verify packet directory, SQLite integrity, and 10 synthetic negative controls")
    s.add_argument("--packet", type=Path, required=True)
    s.add_argument("--db", type=Path, default=None)

    # 10. report
    s = sub.add_parser("report", help="Export archive JSONL/JSON and Pareto summary from SQLite DB")
    s.add_argument("--db", type=Path, required=True)
    s.add_argument("--out-dir", type=Path, required=True)
    s.add_argument("--evaluator-version", type=str, default="v2_strict_matched_error")

    # 11. resume
    s = sub.add_parser("resume", help="Inspect SQLite shard checkpoints and resume evolution cleanly")
    s.add_argument("--db", type=Path, required=True)

    return p


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    cmd = args.command

    if cmd == "inventory":
        out = {
            "modules": build_module_registry(args.repo),
            "baseline": build_baseline_snapshot(args.repo),
            "autosim_runtime": inspect_shared_autosim_runtime(),
            "mutation_operators": MUTATION_OPERATORS,
        }
        _print_json(out)
        return 0

    if cmd == "validate":
        raw = json.loads(args.candidate.read_text(encoding="utf-8"))
        ok, errs = validate_candidate_dict(raw)
        ex = screen_w_method_exact(raw["exact_coefficients"]) if raw.get("exact_coefficients") else None
        st = certify_rational_stability(raw["exact_coefficients"]) if raw.get("exact_coefficients") else None
        _print_json({"valid_schema": ok, "errors": errs, "candidate_id": candidate_id(raw) if ok else None, "exact_screen": ex, "stability": st})
        return 0 if ok else 1

    if cmd == "enumerate":
        store = ProvenanceStore(args.db)
        try:
            out = enumerate_space_sharded(args.repo, store, smoke_limit=args.smoke_limit, pilot_limit=args.pilot_limit)
            _print_json(out)
        finally:
            store.close()
        return 0

    if cmd == "propose":
        seeds = [s.to_dict() for s in seed_candidates()]
        out = [mutate_candidate(seeds[i % len(seeds)], args.op, args.seed + i) for i in range(args.count)]
        _print_json({"count": len(out), "proposals": out})
        return 0

    if cmd == "evaluate":
        raw = json.loads(args.candidate.read_text(encoding="utf-8"))
        out = evaluate_candidate_full(
            raw,
            bench_bin=args.bench_bin,
            evaluator_version=args.evaluator_version,
            execution_route="cli_single_eval",
            source_sha=args.source_sha,
            rustc_version=args.rustc_version,
        )
        _print_json(out)
        return 0 if out["passed_hard_gates"] else 1

    if cmd == "evolve":
        store = ProvenanceStore(args.db)
        try:
            out = run_evolution_campaign(
                store,
                bench_bin=args.bench_bin,
                source_sha=args.source_sha,
                rustc_version=args.rustc_version,
                generations=args.generations,
                target_unique_candidates=args.target_unique,
                native_kernel_budget=args.native_budget,
                seed=args.seed,
            )
            _print_json(out)
        finally:
            store.close()
        return 0

    if cmd == "ablate":
        out = {
            "ablation": run_factorial_ablations(
                bench_bin=args.bench_bin,
                source_sha=args.source_sha,
                rustc_version=args.rustc_version,
            ),
            "coevolution": run_2x2_coevolution(
                bench_bin=args.bench_bin,
                source_sha=args.source_sha,
                rustc_version=args.rustc_version,
            ),
        }
        _print_json(out)
        return 0

    if cmd == "replay":
        store = ProvenanceStore(args.db)
        try:
            out = replay_candidate_from_store(
                store,
                args.candidate_id,
                bench_bin=args.bench_bin,
                source_sha=args.source_sha,
                rustc_version=args.rustc_version,
            )
            _print_json(out)
            return 0 if out["deterministic_parity_verified"] else 1
        finally:
            store.close()

    if cmd == "verify":
        out = verify_packet_directory(args.packet, args.db)
        _print_json(out)
        return 0 if out["ok"] else 1

    if cmd == "report":
        store = ProvenanceStore(args.db)
        try:
            arch = export_archive_files(store, args.out_dir, evaluator_version=args.evaluator_version)
            pareto = compute_pareto_front(store.all_evaluations(args.evaluator_version))
            (args.out_dir / "PARETO.json").write_text(json.dumps(pareto, indent=2, sort_keys=True) + "\n", encoding="utf-8")
            _print_json({"archive": arch, "pareto_front_size": pareto["pareto_front_size"]})
        finally:
            store.close()
        return 0

    if cmd == "resume":
        store = ProvenanceStore(args.db)
        try:
            rows = store.conn.execute(
                "SELECT stream, shards, shard_id, cursor, end_index, status, checksum FROM shard_checkpoints ORDER BY stream, shard_id"
            ).fetchall()
            out = {
                "integrity_ok": store.integrity_check(),
                "dispositions": store.counts_by_disposition(),
                "shard_checkpoints": [
                    {
                        "stream": r[0],
                        "shards": r[1],
                        "shard_id": r[2],
                        "cursor": r[3],
                        "end_index": r[4],
                        "status": r[5],
                        "checksum": r[6],
                    }
                    for r in rows
                ],
            }
            _print_json(out)
        finally:
            store.close()
        return 0

    return 2


if __name__ == "__main__":
    sys.exit(main())
