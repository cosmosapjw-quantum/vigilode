#!/usr/bin/env python3
"""Bind exact terminal evidence and emit the finite Z1 decision.

This performs source/port identity checks. It is not a scientific validator.
The scientific interpretation is written in REPORT.md and THEORY.md and is
reviewed once against the actual upstream numerical and theoretical evidence.
"""
from __future__ import annotations

import argparse
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import subprocess


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", required=True, type=Path)
    parser.add_argument("--v1", required=True)
    parser.add_argument("--v2", required=True)
    parser.add_argument("--coordinator", required=True)
    args = parser.parse_args()
    root = args.repo.resolve()
    here = root / "research/vigilode_rdi/Z1"

    def git(*argv: str) -> bytes:
        return subprocess.check_output(["git", "-C", str(root), *argv])

    def show(commit: str, path: str) -> bytes:
        return git("show", commit + ":" + path)

    def dump(name: str, data: object) -> None:
        (here / name).write_text(json.dumps(data, indent=2, ensure_ascii=False, allow_nan=False) + "\n")

    consumed = {"V1": args.v1, "V2": args.v2}
    records = {}
    ports = {}
    for node, commit in consumed.items():
        assert len(commit) == 40
        git("merge-base", "--is-ancestor", commit, "HEAD")
        path = "research/vigilode_rdi/" + node + "/RESULT.json"
        result_bytes = show(commit, path)
        result = json.loads(result_bytes)
        assert result["node"] == node
        assert result["consumed_nodes"] == {"H2": "f00eba07920eceff652c880aeaafa5b3d0ba4fdf"}
        assert (root / path).read_bytes() == result_bytes
        bound_ports = {}
        for name, port in result["ports"].items():
            assert port["availability"] == "available"
            data = show(commit, port["path"])
            assert sha(data) == port["sha256"]
            assert (root / port["path"]).read_bytes() == data
            bound_ports[name] = dict(port)
            ports[name] = json.loads(data)
        records[node] = {"commit": commit, "tree": git("rev-parse", commit + "^{tree}").decode().strip(), "result_path": path, "result_sha256": sha(result_bytes), "outcome": result["outcome"], "ports": bound_ports}
    candidate_path = "research/vigilode_rdi/H2/FROZEN_CANDIDATE.json"
    candidate_bytes = (root / candidate_path).read_bytes()
    assert sha(candidate_bytes) == "62a8674672fa0764e1e16ea1c3b6fc26fc4d6ad08ee10d75b49179f98025b8df"
    candidate = json.loads(candidate_bytes)
    pin_checks = []
    for pin in candidate["candidate_source_pins"]:
        original = show(candidate["source_commit"], pin["path"])
        assert sha(original) == pin["sha256"]
        assert git("rev-parse", candidate["source_commit"] + ":" + pin["path"]).decode().strip() == pin["git_blob"]
        current = (root / pin["path"]).read_bytes()
        runtime = pin["path"] != candidate["actual_training_driver"]
        if runtime:
            assert current == original
        pin_checks.append({"path": pin["path"], "frozen_sha256": sha(original), "integration_sha256": sha(current), "runtime_identity_required": runtime})
    native = json.loads((root / "research/vigilode_rdi/V2/SOURCE_PINS.json").read_text())
    external = json.loads((root / "research/vigilode_rdi/V2/EXTERNAL_SOURCE_PINS.json").read_text())
    assert sha((root / "crates/vigilode/examples/rdi_validation.rs").read_bytes()) == native["native_harness_sha256"]
    economy = ports["ECONOMY_VERDICT"]
    excerpt = json.loads((here / "ECONOMY_SUMMARY_EXCERPT.json").read_text())
    assert excerpt["source_sha256"] == records["V2"]["ports"]["ECONOMY_VERDICT"]["sha256"]
    if economy.get("promote") is not False:
        raise RuntimeError("Final economy verdict requires explicit interpretation before closure")
    g0 = json.loads((here / "G0_DISPOSITION.json").read_text())
    authority = g0["authority"]
    assert sha(show(authority["commit"], authority["path"])) == authority["sha256"]
    state = json.loads(show(args.coordinator, "research/vigilode_rdi/EXECUTION_STATE.json"))
    for node, commit in consumed.items():
        assert state["nodes"][node]["evidence_commit"] == commit
    support = ports["SUPPORT_DOMAIN"]
    upstream = {node: value["evidence_commit"] for node, value in state["nodes"].items() if value["state"] == "TERMINAL"}
    baseline = "5841f4ad208c7a8ab9eba067b65a1e969b60f56b"
    baseline_paths = ["research/imex_frg_20261202/REPORT.md", "research/imex_frg_20261202/SUMMARY.json"]
    production_paths = ["crates/vigilode/src/options.rs", "crates/vigilode/src/solve.rs", "crates/vigilode/src/automatic.rs", "crates/vigilode/src/production.rs"]
    production = []
    for path in production_paths:
        current = (root / path).read_bytes()
        assert current == show("f00eba07920eceff652c880aeaafa5b3d0ba4fdf", path)
        production.append({"path": path, "sha256": sha(current), "unchanged_from_H2": True})
    dump("SOURCE_PINS.json", {"schema": "RDI-Z1-source-identity-v1", "checked_at_utc": datetime.now(timezone.utc).isoformat(), "consumed": records, "coordinator_before_Z1_record": args.coordinator, "upstream_terminal_commits": upstream, "frozen_candidate": {"path": candidate_path, "sha256": sha(candidate_bytes), "candidate_id": candidate["candidate_id"], "source_commit": candidate["source_commit"], "source_tree": candidate["source_tree"]}, "frozen_pin_checks": pin_checks, "measured_evaluation_harness": native, "external_evaluation_harness": external, "production_api_files": production, "historical_IMEX_FRG": [{"commit": baseline, "path": path, "sha256": sha(show(baseline, path))} for path in baseline_paths], "identity_status": "PASS_EXACT_SOURCE_AND_PORT_IDENTITY", "identity_is_scientific_pass": False})
    external_hash = external.get("binary_sha256")
    if external_hash is None:
        raise RuntimeError("External binary hash field must be read explicitly before closure")
    decision = {
        "schema": "VIGILODE-RDI-Z1-final-decision-v1",
        "node": "Z1", "dag": "VIGILODE-RDI-v1.0",
        "decision": "KEEP_EXISTING_PRODUCTION_API_BEHAVIOR",
        "new_mixed_solver_adopted": False,
        "production_default_changed": False,
        "production_meaning": "Preserve each existing public API's method/routing/permission behavior. Tier::Protected is a contract tier, not a universal numerical-method selector. The explicit Rodas5p facade retains its protected RODAS5P driver family.",
        "research_candidate": candidate["candidate_id"],
        "research_candidate_action": "RETAIN_EXACT_FIXED_L_RECIPE_AND_KERNEL_AS_RESEARCH_OPT_IN_ARCHIVE",
        "research_candidate_is_new_integrator": False,
        "research_candidate_promoted_to_default": False,
        "scientific_outcome": "COMPLETED_NEGATIVE_SCOPED",
        "consumed_nodes": consumed,
        "science": {"port": records["V1"]["ports"]["SCIENTIFIC_VALIDATION"], "support_port": records["V1"]["ports"]["SUPPORT_DOMAIN"], "coverage_counts": support["coverage_counts"], "reference_calls_complete": 80, "fixed_observations_complete": 49, "fixed_observations_are_accuracy_passes": False, "candidate_adaptive": {"complete": 263, "unsupported": 30, "attempt_cap": 7}, "scope": support["domain"]},
        "economy": {"port": records["V2"]["ports"]["ECONOMY_VERDICT"], "verdict": economy["verdict"], "promote": False, "timing_authority": "diagnostic_only_host_not_exclusively_isolated", "same_backend": economy["same_backend"], "strongest_native": economy["strongest_native"], "external": economy["external"]},
        "original_G0": {"disposition": g0["overall"], "thresholds_widened": False, "authority": authority},
        "implementation_repair": {"category": "evaluation_observer_implementation_error", "scope": "adaptive k1/reset/ark43 observations and all dependent frozen-candidate matching/timing", "action": "preserve OBSERVATION_CLIPPED; restore exact H2 dense-observer semantics and rerun changed dependencies", "candidate_core_or_configuration_changed": False, "old_adaptive_science_or_timing_used_for_final_claims": False},
        "reproducibility": {"candidate_source_commit": candidate["source_commit"], "candidate_source_tree": candidate["source_tree"], "measurement_source_commit": native["measured_commit"], "measurement_source_tree": native["measured_tree"], "native_driver_sha256": native["native_harness_sha256"], "native_binary_sha256": native["binary_sha256"], "external_binary_sha256": external_hash, "local_prompt": "research/vigilode_rdi/Z1/LOCAL_CODING_AGENT_PROMPT.md", "local_preparer": "research/vigilode_rdi/Z1/prepare_local_bench.py", "local_agent_status_at_source_publication": "PREPARED_FOR_HANDOFF_NOT_LAUNCHED", "actual_preparation_receipt": "final coordinator delivery receipt binds the post-push exact source and actual preflight/smoke"},
        "limits": {"new_math_recipes": 0, "new_native_candidates": 0, "new_large_experiments_in_Z1": 0, "new_DAG_nodes": 0, "production_release": False, "force_push": False},
        "actual_mathharness_version": "0.3.0+rdi",
        "universal_impossibility_claim": False,
        "next": None,
        "automatic_further_research": False
    }
    dump("FINAL_DECISION.json", decision)
    prompt_path = here / "LOCAL_CODING_AGENT_PROMPT.md"
    handoff = {"schema": "RDI-Z1-reproducible-handoff-v1", "node": "Z1", "status": "PUBLISHED_SOURCE_PACKET_READY_FOR_POST_PUSH_PREPARATION", "prompt": {"path": str(prompt_path.relative_to(root)), "sha256": sha(prompt_path.read_bytes())}, "preparer": {"path": "research/vigilode_rdi/Z1/prepare_local_bench.py", "sha256": sha((here / "prepare_local_bench.py").read_bytes())}, "smoke": {"path": "research/vigilode_rdi/Z1/local_smoke.py", "sha256": sha((here / "local_smoke.py").read_bytes()), "scope": "four bounded reproducibility/typed-failure checks, no performance qualification"}, "source_binding": "The helper appends the actual published Z1 commit/tree, worktree, branch and CPU at preparation time; no self-referential commit placeholder.", "candidate_source_commit": candidate["source_commit"], "consumed_nodes": consumed, "support": records["V1"]["ports"]["SUPPORT_DOMAIN"], "reproduction": "V1/REPRODUCE.md, V2/REPRODUCE.md and LOCAL_CODING_AGENT_PROMPT.md", "planned_worktree": "/home/cosmosapjw/worktrees/vigilode-rdi-local-bench-20261203", "planned_branch": "research/vigilode-rdi-local-bench-20261203", "agent_launch": "Only explicit --launch starts codex exec; current work prepares and verifies the handoff without launching an agent.", "post_publication_receipts": "research/vigilode_rdi/final_delivery/ in the coordinator branch, plus /home/cosmosapjw/vigilode-preserved/20261203-rdi-finalwave/", "closed_DAG_next": None}
    dump("REPRODUCIBLE_HANDOFF.json", handoff)
    evidence = {
        "R1": "SOURCE_PINS.json binds exact corrected V1/V2 terminal commits and all ports.",
        "R2": "THEORY.md historical IMEX-FRG relation; G0_DISPOSITION.json preserves exact original authority and thresholds.",
        "R3": "THEORY.md distinguishes new mixed method, existing ARK43 kernel transport and existing API routing.",
        "R4": "REPORT.md and CLAIM_EVIDENCE_MATRIX.md scoped positives, negatives and limits.",
        "R5": "THEORY.md cost decomposition and V2 measured same-backend/stronger-control results; no multiplied gains.",
        "R6": "CLAIM_EVIDENCE_MATRIX.md and H2 exact counterexample; no unsupported novelty, stability or universal no-go claim.",
        "R7": "V1 corrected observation and V2 exact requested clock, strict matching, output policies and timing limitations.",
        "R8": "FINAL_DECISION.json preserves existing production API behavior and archives the narrower research recipe.",
        "R9": "REPRODUCIBLE_HANDOFF.json, exact-source preparer, full prompt and support port.",
        "R10": "FINAL_DECISION.json next=null; fixed 12-node graph terminates.",
        "C1": "SOURCE_PINS.json exact commits, trees, frozen files, source and output ports.",
        "C2": "THEORY.md H1/P2/K1/H2 algebra and unchanged candidate source mapping; no library/default mutation.",
        "C3": "LOCAL_CODING_AGENT_PROMPT.md, local_smoke.py, prepare_local_bench.py and V1/V2 reproduction commands.",
        "C4": "No new numerical recipe/candidate/large experiment; upstream results reused.",
        "C5": "Exact V1/V2 commits integrated; shared corrected native harness identical; OBSERVATION_CLIPPED excluded from current conclusions.",
        "C6": "TEST_OUTPUT.txt local helper tests; focused local_smoke result is bound after publication in final delivery receipts.",
        "C7": "CLAIM_EVIDENCE_MATRIX.md and FINAL_DECISION.json.",
        "C8": "THEORY.md retains actual MathHarness0.3.0+rdi and prior24tests/mutation ablations with source identity.",
        "C9": "FINAL_REVIEW.json single practical integration review, including material observer repair continuation.",
        "C10": "Post-publication remote readback, restored bundles, exact-source local preparation/smoke and safe cleanup must be closed in the coordinator final_delivery receipt binding this exact Z1 commit. Source-side marker remains PARTIAL until that operational receipt exists; no circular self-asserted push proof."
    }
    stages = {key: {"status": "PARTIAL" if key == "C10" else "DONE", "evidence": value} for key, value in evidence.items()}
    result = {"node": "Z1", "outcome": "COMPLETED_NEGATIVE_SCOPED", "consumed_nodes": consumed, "scope": "Finite corrected scientific/economic integration; preserve production API behavior, archive narrower fixed-L research recipe, next=null.", "stages": stages, "ports": {name: {"availability": "available", "path": "research/vigilode_rdi/Z1/" + name + ".json", "sha256": sha((here / (name + ".json")).read_bytes())} for name in ["FINAL_DECISION", "REPRODUCIBLE_HANDOFF"]}, "operational_closure": "C10 completes through the after-publication coordinator receipt; source commit cannot embed its own future remote identity.", "next": None, "automatic_execution": False}
    dump("RESULT.json", result)
    print(json.dumps({"consumed": consumed, "ports": result["ports"], "coverage": support["coverage_counts"], "decision": decision["decision"], "C10": "pending exact-commit after-publication receipt"}, indent=2))


if __name__ == "__main__":
    main()
