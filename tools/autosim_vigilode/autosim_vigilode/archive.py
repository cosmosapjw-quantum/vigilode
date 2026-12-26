"""Candidate archive exporters (`CANDIDATE_INDEX.jsonl`, `LINEAGE.json`, `REJECTIONS.jsonl`)."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

from .canonicalize import canonical_json
from .provenance import ProvenanceStore


def export_archive_files(
    store: ProvenanceStore,
    out_dir: Path,
    *,
    evaluator_version: str | None = None,
) -> dict[str, Any]:
    out_dir = Path(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)

    evals = store.all_evaluations(evaluator_version=evaluator_version)
    rejs = store.all_rejections()
    edges = store.lineage_edges()

    cand_path = out_dir / "CANDIDATE_INDEX.jsonl"
    with cand_path.open("w", encoding="utf-8") as f:
        for e in evals:
            row = {
                "candidate_id": e["candidate_id"],
                "job_id": e["job_id"],
                "mode": e["mode"],
                "stage_family": e["stage_family"],
                "mutation_operator": e["mutation_operator"],
                "generation": e["generation"],
                "evaluator_version": e["evaluator_version"],
                "execution_route": e["execution_route"],
                "disposition": e["disposition"],
                "false_success": e["false_success"],
                "passed_hard_gates": e["passed_hard_gates"],
                "metrics": e["metrics"],
                **{k: e[k] for k in ("source_sha", "binary_sha", "suite_sha", "rustc_version", "cpu_id")},
            }
            f.write(canonical_json(row) + "\n")

    rej_path = out_dir / "REJECTIONS.jsonl"
    with rej_path.open("w", encoding="utf-8") as f:
        for r in rejs:
            f.write(canonical_json(r) + "\n")

    lin_obj = {
        "schema": "vigilode.autosim.lineage.v1",
        "edge_count": len(edges),
        "edges": edges,
    }
    lin_path = out_dir / "LINEAGE.json"
    lin_path.write_text(json.dumps(lin_obj, indent=2, sort_keys=True) + "\n", encoding="utf-8")

    return {
        "candidate_index_rows": len(evals),
        "rejection_rows": len(rejs),
        "lineage_edges": len(edges),
    }
