#!/usr/bin/env python3
"""Consolidate observed N14 outputs and prepare finite DAG closeout for review."""
import datetime
import hashlib
import json
from pathlib import Path
import shutil
import subprocess

ROOT = Path(__file__).resolve().parents[3]
N = ROOT / "research/vigilode_v03/N14"
BASE = "461e71d18e6d2e0a51d9bba13219b5857b4ff6a4"
PREFIX = "research/vigilode_v03/N14/"
def read(path):
    return json.loads((ROOT / path).read_text())
def put(name, data):
    (N / name).write_text(json.dumps(data, indent=2, sort_keys=True, ensure_ascii=False) + "\n")
def sha(path):
    with Path(path).open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()
def main():
    run = read(PREFIX + "offline01/EXECUTION.json")
    package = read(PREFIX + "RELEASE_MANIFEST.json")
    integrity = read(PREFIX + "INTEGRITY_RESULTS.json")
    state = read("research/vigilode_v03/EXECUTION_STATE.json")
    assert run["status"] == "completed", "Actual offline episode must complete first"
    assert run["totals"] == {"passed":108,"failed":0,"ignored":0,"measured":0,"filtered_out":0,"binaries":18}
    assert run["inputs_unchanged"] and run["quickstart"]["success_marker"]
    assert run["quickstart"]["exit_code"] == 0 and run["final_envelope_verification_exit_code"] == 0
    assert run["pilot_checks"]["passed"]
    assert package["byte_identical"] and integrity["rejected_count"] == 3
    protected = read(PREFIX + "PROTECTED_IDENTITIES.json")
    assert all(sha(ROOT / v["path"]) == v["sha256"] for v in protected["protected_artifacts"])
    ports = read(PREFIX + "INPUT_PORTS.json")
    assert len(ports) == 43 and all(sha(ROOT / v["path"]) == v["sha256"] for v in ports)
    assert not subprocess.check_output(["git","diff",BASE,"--","crates","Cargo.toml","Cargo.lock","rust-toolchain.toml"], cwd=ROOT)
    archive = Path(package["archive_builds"][0]["archive"])
    assert sha(archive) == package["archive_sha256"]
    dest = N / "package" / archive.name
    dest.parent.mkdir(exist_ok=True)
    if not dest.exists():
        shutil.copyfile(archive, dest)
    assert sha(dest) == package["archive_sha256"]
    package["git_artifact_path"] = dest.relative_to(ROOT).as_posix()
    package["offline_execution"] = "PASS_DECLARED_PACKAGE_INVENTORY"
    package["offline_evidence"] = PREFIX + "OFFLINE_AND_REPRODUCTION_RESULTS.json"
    package["runtime_inventory"] = run["totals"]
    package["fresh_target_episodes"] = 1
    package["interpretation"] = "Reproducible research candidate; solver release remains scientific HOLD"
    put("RELEASE_MANIFEST.json", package)
    compile_records = [r for r in run["commands"] if r["label"].startswith("compile_")]
    offline = {
        "node":"V03-N14","status":"PASS_DECLARED_RESEARCH_PACKAGE",
        "assertion_tested":"Exact eighteen integration test binaries and one scoped quickstart complete from authenticated source/vendor in one absent-target episode; registered pilot population completes; envelope inputs unchanged",
        "evidence_kind":"implementation-verified within declared test and environment scope",
        "archive_sha256":package["archive_sha256"],"envelope_manifest_sha256":package["envelope_manifest_sha256"],
        "source_commit":BASE,"source_tree":package["source_tree"],
        "archives_created":2,"archives_byte_identical":True,
        "source_files":package["source_files"],"envelope_files":package["envelope_files"],
        "vendor_packages":package["vendor_packages"],"vendor_payload_files":package["vendor_payload_files"],
        "integrity_negative_fixtures":{"executed":3,"rejected_for_expected_reason":3},
        "fresh_target_episodes":1,"initial_target_absent":run["target_absent_before"],
        "cargo_compilation_commands":len(compile_records),
        "cargo_home_creation":"Actual wrapper shell traces show a newly mktemp-created home/config for each command, subsequently removed",
        "cargo_homes":[r["cargo_home_from_actual_shell_trace"][0] for r in compile_records],
        "cargo_homes_removed":all(r["cargo_home_removed_after"] for r in compile_records),
        "quickstart":run["quickstart"],"tests":run["tests"],"totals":run["totals"],
        "registered_pilot_checks":run["pilot_checks"],
        "compiler_artifacts":"offline01/COMPILER_ARTIFACTS.json",
        "input_hashes_before":"offline01/INPUT_HASHES_BEFORE.json",
        "input_hashes_after":"offline01/INPUT_HASHES_AFTER.json",
        "inputs_unchanged":True,"software":run["software"],"platform":run["platform"],
        "elapsed_seconds":run["elapsed_seconds"],
        "compile_seconds":{r["label"]:r["elapsed_seconds"] for r in compile_records},
        "run_record":"offline01/EXECUTION.json",
        "counts_semantics":"108 libtest tests; one contains a separate108-configuration adaptive pilot. These populations are not added together.",
        "nonclaims":["No all-workspace/all-feature/platform qualification","No new same-error timing/CI/performance promotion","No new global/continuum certificate","Original spatial FAIL and G0 NOT_REQUALIFIED remain","Timeout group-kill branch inspected but not fault-injected"],
    }
    put("OFFLINE_AND_REPRODUCTION_RESULTS.json", offline)
    decision = {
        "node":"V03-N14","decision":"NO_SOLVER_RELEASE",
        "scientific_disposition":"SCIENTIFIC_HOLD","scientific_release_ready":False,
        "research_distribution":"REPRODUCIBLE_RESEARCH_CANDIDATE",
        "package_reproduction":"PASS_DECLARED_RESEARCH_PACKAGE",
        "solver_publication":"NOT_RUN","solver_publication_authorized":False,
        "research_branch_publication":"AUTHORIZED_PENDING_REMOTE_READBACK",
        "frozen_optimized_candidate":None,"production":"HOLD","G0":"NOT_REQUALIFIED",
        "baseline":"v0.2.0-scoped-rc2 retained unchanged",
        "reasons":[
            {"id":"no_performance_candidate","evidence":"research/vigilode_v03/N13/PERFORMANCE_DECISION.json","fact":"0 optimized matches;36 unmatched; speedup/CI null"},
            {"id":"complete_allocation_not_met","evidence":"research/vigilode_v03/N11/ALLOCATION_RESULTS.json","fact":"raw scalar zero does not cover complete certified/error/fallback paths"},
            {"id":"original_spatial_failures","evidence":"research/vigilode_v03/N12/SCOPE_DECISION.json","fact":"C1/C2/C7 original gates still FAIL"},
            {"id":"restricted_providers_and_composition","evidence":"SUPPORT_MATRIX.json","fact":"Local/global reference and provider scopes remain limited; no default activation"},
            {"id":"publication_boundary","evidence":"AGENTS.md and fixed N14 contract","fact":"Whole research node permits research artifacts, not solver release/main/crates.io/retag"},
        ],
        "output":"RELEASE_MANIFEST.json","support":"SUPPORT_MATRIX.json",
        "release_workflow_if_later_selected":"Reassess scope/scientific evidence before any separately authorized draft/assets/readback/prerelease; current research package is not a ready optimized solver release",
        "next_node":None,"automatic_next_version":False,
    }
    put("RELEASE_DECISION.json", decision)
    closed=[]
    for row in state["nodes"]:
        if row["id"] == "V03-N14":
            continue
        assert row["execution_state"] == "completed" and row["outcome"] == "qualified_limited"
        rec = read(row["record"])
        closed.append({"id":row["id"],"execution_state":row["execution_state"],"outcome":row["outcome"],
                       "record":row["record"],"record_sha256":sha(ROOT/row["record"]),
                       "output_ports":list(row["outputs"]),"interpretation":"Closed only within recorded scope; capability admission remains port/domain-specific"})
    closed.append({"id":"V03-N14","execution_state":"completed","outcome":"qualified_limited",
                   "record":PREFIX+"NODE_CLOSEOUT.json","output_ports":["release_scope","release_candidate","release_decision","dag_closeout"],
                   "interpretation":"Operational research-envelope verification and finite closure; scientific solver HOLD"})
    backlog=[
        {"priority":1,"option":"Complete certified attempt cost/allocation improvement","status":"INACTIVE_NOT_A_DAG_NODE",
         "next_discriminating_work":"Profile allocations and target/witness/certification/guard/receipt cost on fixed supported pilots; choose one workspace reuse candidate preserving residual/witness semantics; compare complete achieved-error-matched cost",
         "stop_rule":"No same-error total cost improvement or damaged semantics => retain baseline; no automatic generalization"},
        {"priority":2,"option":"Frozen candidate same-error qualification","status":"INACTIVE_CONDITIONAL",
         "entry":"Only after a useful source-bound candidate is actually frozen",
         "next_discriminating_work":"Use isolated target per source, preserve all36 denominators/unmatched cases, complete allocation and actual paired cost/uncertainty"},
        {"priority":3,"option":"Original continuum spatial gate work","status":"INACTIVE_OPTIONAL",
         "entry":"Only if continuum spatial support is selected",
         "next_discriminating_work":"Keep original grids/norms/thresholds; change or prove spatial accuracy using actual operator evidence rather than temporal integrator claims"},
        {"priority":4,"option":"Broader provider/composition certification","status":"INACTIVE_OPTIONAL",
         "next_discriminating_work":"Choose a demanded domain: callback-to-target binding, full adaptive trace, live nonidentity connection or nonlinear tube provider; no blanket expansion"},
    ]
    closure={
        "node":"V03-N14","plan_id":state["plan_id"],"status":"CLOSED_SCOPED_NO_RELEASE",
        "node_count":14,"terminal_node_count":14,"all_nodes_terminal":True,"nodes":closed,
        "graph":state["plan_graph"],"graph_sha256":state["plan_graph_sha256"],
        "support_capabilities":len(read(PREFIX+"SUPPORT_MATRIX.json")["capabilities"]),
        "predecessor_unique_ports":43,"final_output_ports":4,"total_output_ports":47,
        "required_N13_port":"qualified_support_matrix","consumed":"research/vigilode_v03/N13/SUPPORT_MATRIX.json",
        "next_node":None,"ready_nodes":[],"new_nodes":0,"automatic_next_versions":0,
        "scientific_release_ready":False,"solver_release":"NO_SOLVER_RELEASE","G0":"NOT_REQUALIFIED","production":"HOLD",
        "inactive_options":backlog,"inactive_options_authorization":"No execution authority created by this list; choose a later explicit task",
        "historical_failures_preserved":True,
        "status_semantics":"completed/qualified_limited closes each fixed contract; does not assert all planned capabilities achieved",
        "self_reference_policy":"N14 record has path only; its own digest is not recursively embedded",
        "closed_at_utc":datetime.datetime.now(datetime.timezone.utc).isoformat(),
    }
    put("DAG_CLOSEOUT.json", closure)
    acceptance=[
        {"id":"N14-A1","status":"PASS_SCOPED","evidence":["DAG_CLOSEOUT.json","SUPPORT_MATRIX.json","CAPABILITY_EVIDENCE_MAP.json"],"claim":"14 terminal scoped decisions,17capabilities,43unique precursor ports+4outputs"},
        {"id":"N14-A2","status":"PASS_IDENTITY","evidence":["RELEASE_MANIFEST.json","SOURCE_IDENTITY.json","PROTECTED_IDENTITIES.json","RC2_REMOTE_BEFORE.json"],"claim":"Distinct research envelope identity; source/tree/lock/vendor hashes bound; RC2 retained; final preservation readback in delivery receipt"},
        {"id":"N14-A3","status":"PASS_DECLARED_INVENTORY","evidence":["OFFLINE_AND_REPRODUCTION_RESULTS.json","offline01/EXECUTION.json"],"claim":"fresh target+new Cargo homes, quickstart,18binaries108tests,108pilot configurations complete"},
        {"id":"N14-A4","status":"PASS_SCOPED_INTEGRITY","evidence":["INTEGRITY_RESULTS.json","RELEASE_MANIFEST.json"],"claim":"2byte-identicalarchives and3targetedrefusals; toolchainnotbundled"},
        {"id":"N14-A5","status":"PASS_SCOPE_PRESERVATION","evidence":["SUPPORT_MATRIX.json","USER_CONTRACT.md","CLAIM_LEDGER.json"],"claim":"OriginalspatialFAIL/G0HOLD and witness/reference domains preserved"},
        {"id":"N14-A6","status":"NOT_RUN_NOT_AUTHORIZED","evidence":["RELEASE_DECISION.json"],"claim":"No new solver release/assets/tag/latest/main/crates.io mutation; researchGitpublicationhandledseparately"},
        {"id":"N14-A7","status":"PASS_FINITE_CLOSEOUT","evidence":["DAG_CLOSEOUT.json"],"claim":"14nodesonly,nextnull,readyempty,noautocycle"},
    ]
    closeout={
        "node":"V03-N14","execution_state":"completed","outcome":"qualified_limited","base_commit":BASE,
        "acceptance":acceptance,
        "output_ports":{"release_scope":"SUPPORT_MATRIX.json","release_candidate":"RELEASE_MANIFEST.json",
                        "release_decision":"RELEASE_DECISION.json","dag_closeout":"DAG_CLOSEOUT.json"},
        "evidence":{"package":"OFFLINE_AND_REPRODUCTION_RESULTS.json","review":"INDEPENDENT_REVIEW.md",
                    "runtime":"offline01/EXECUTION.json","native_subagent":"ACTUALLY_USED;scopeauthor,packagingauthor,independentreviewer"},
        "implementation":{"production_source_changed":False,"cargo_library_version_changed":False,
                          "frozen_candidate":None,"performance_promoted":False,"full_allocation_met":False,
                          "global_G0_requalified":False,"research_candidate_verified":True},
        "limits":["Only explicit18binaryinventory+quickstart on Rust1.94.1/Linuxx86_64; no fullworkspace/feature/platform qualification",
                  "Historical producer evidence reused within domains; no mathematical theorem inferred from hashes/testcounts",
                  "N11 completeallocationNOT_MET, N12 originalspatialFAIL, N13 nooptimizedcandidate retained",
                  "No solver release publication; research artifact publication and backup verified separately",
                  "One independent native review pass; group-timeout kill branch inspected, not fault-injected"],
        "review_status":"FINAL_SAME_PASS_REVIEW_PENDING",
        "next_node":None,"next_node_executed":False,"publication":{"status":"RESEARCH_BRANCH_PENDING"},
    }
    put("NODE_CLOSEOUT.json", closeout)
    mapping={
      "R1":["USER_CONTRACT.md"],"R2":["CAPABILITY_EVIDENCE_MAP.json"],"R3":["SUPPORT_MATRIX.json"],
      "R4":["RELEASE_REVIEW.md"],"R5":["USER_CONTRACT.md"],"R6":["RELEASE_SCOPE_CHECK.json","INDEPENDENT_REVIEW.md"],
      "R7":["CLAIM_LEDGER.json"],"R8":["RELEASE_DECISION.json"],"R9":["REPRODUCE.md","REBUILD_FROM_GIT.md"],"R10":["DAG_CLOSEOUT.json"],
      "C1":["SUPPORT_MATRIX.json","INPUT_PORTS.json"],"C2":["DELIVERY_SOURCE_MAP.md"],"C3":["PACKAGING_DESIGN.md"],
      "C4":["RUN_MANIFEST.json"],"C5":["package_candidate.py","verify_candidate.py","run_offline.py","qualify_package.py"],
      "C6":["INTEGRITY_RESULTS.json","IMPLEMENTATION_REPAIRS.json"],"C7":["CAPABILITY_EVIDENCE_MAP.json","CLAIM_LEDGER.json"],
      "C8":["OFFLINE_AND_REPRODUCTION_RESULTS.json"],"C9":["INDEPENDENT_REVIEW.md"],
      "C10":["RELEASE_DECISION.json","DAG_CLOSEOUT.json","PUBLICATION_RECEIPT.json"],
    }
    put("EXECUTION_RECORD.json",{"node":"V03-N14","scope":"Whole fixed node selected by user",
        "stages":{k:{"evidence":v,"status":"pending_finalization" if k in {"R6","C9","C10"} else "completed_with_scoped_evidence"}for k,v in mapping.items()},
        "skills":{"physmath_research_loop":"1.3.0 whole-node authorization from AGENTS","mathbox":"finite assertion and provenance audit","keystone":"independent read-only review; user authorized necessary repairs","superpowers_and_skillquiver":"actualverificationbeforecompletion"},
        "delegation":{"mode":"actual_native","production":["n14_scope","n14_delivery_map"],"independent_review":"n14_review","review_passes":1},
        "tool_reuse":"Prior original literature/CAS evidence reused; no new theorem requires a new Exa/SciSpace/Parallel/Wolfram search this packaging node",
        "budget_observed":{"archives":2,"fresh_target_episodes":1,"cargo_compile_commands":4,"integration_binaries":18,"libtest_tests":108,"adaptive_pilot_configurations":108,"negative_integrity_fixtures":3,"new_nodes":0,"automatic_versions":0},
        "failure_classification":"Preflight packaging/include and process-timeout source defects corrected before archives; no observed scientific regression or runtime failed selected test"})
    state["nodes"][-1]={
        "id":"V03-N14","execution_state":"completed","outcome":"qualified_limited",
        "record":PREFIX+"NODE_CLOSEOUT.json",
        "outputs":{port:{"owner":"V03-N14","availability":"available","path":PREFIX+name,
                         "evidence_status":"implementation-verified declared research package; scientific release HOLD; scope in closeout",
                         "sha256":sha(N/name)}
                   for port,name in closeout["output_ports"].items()},
        "closeout_status":"closed_scoped_no_solver_release",
    }
    state.update(next_node=None,ready_nodes=[],dag_status="CLOSED_SCOPED_NO_RELEASE",
                 status_semantics="Legacy validator requires ACTIVE; actual execution/DAG closure is governed by dag_status, all terminal node states, next_node=null and ready_nodes=[]",
                 promotion_requirement="DAG closed scoped; reproducible research envelope only. N11 allocation failure, N12 spatial FAIL and N13 no optimized candidate retained. No automatic next node/version.",
                 automatic_next_versions=0,dag_closeout=PREFIX+"DAG_CLOSEOUT.json",
                 last_completed_payload_commit=None,
                 updated_at_utc=datetime.datetime.now(datetime.timezone.utc).isoformat())
    (ROOT/"research/vigilode_v03/EXECUTION_STATE.json").write_text(json.dumps(state,indent=2)+"\n")
    ssot=read("SSOT.json")
    ssot.update(status="DAG_CLOSED_SCOPED_NO_RELEASE",next_node=None,last_completed_node="V03-N14",
                last_completed_outcome="qualified_limited",last_completed_payload_commit=None,
                dag_closeout=PREFIX+"DAG_CLOSEOUT.json",automatic_next_versions=0)
    (ROOT/"SSOT.json").write_text(json.dumps(ssot,indent=2)+"\n")
    old=(ROOT/"SSOT.md").read_text()
    start=old.index("**현재 실행:**")
    end=old.index("\n\n**시작 문서:**",start)
    replacement=("**현재 실행:** V03-N14 completed / qualified_limited. 고정 14개 노드를 모두 종료했다. "
      "**다음 자동 노드는 없다(next_node=null, ready_nodes=[]).** "
      "[N14 결과](research/vigilode_v03/N14/REPORT_KO.md), [종료 결정](research/vigilode_v03/N14/DAG_CLOSEOUT.json), "
      "[지원표](research/vigilode_v03/N14/SUPPORT_MATRIX.json), [실행 상태](research/vigilode_v03/EXECUTION_STATE.json)를 따른다. "
      "동일 bytes archive 2개, 3개 integrity negative fixtures 거절, fresh-target offline quickstart 및18binaries108tests 성공. "
      "17개 capability의 범위별 근거를 합류했다. **NO_SOLVER_RELEASE / SCIENTIFIC_HOLD**, production HOLD, G0 NOT_REQUALIFIED. "
      "N11 full allocation NOT_MET, 원 spatial FAIL, N13 optimized36cases unmatched 유지. "
      "연구 archive 보존은 새 solver release가 아니다. EXECUTION_STATE의 ACTIVE 값은 기존 validator 호환값이며 실제 DAG 종료는 dag_status와 terminal nodes/empty next pointers가 명시한다.")
    (ROOT/"SSOT.md").write_text(old[:start]+replacement+old[end:])
    manifest=read("docs/ssot/vigilode-v0.3-frg-20261130/PLAN_MANIFEST.json")
    for row in manifest["files"]:
        if row["path"] in {"SSOT.json","SSOT.md"}:
            f=ROOT/row["path"];row["bytes"]=f.stat().st_size;row["sha256"]=sha(f)
    (ROOT/"docs/ssot/vigilode-v0.3-frg-20261130/PLAN_MANIFEST.json").write_text(json.dumps(manifest,indent=2)+"\n")
    put("CLOSEOUT_CHECKS.json",{"node":"V03-N14","predecessor_port_hashes":43,
        "protected_artifact_hashes":len(protected["protected_artifacts"]),"all_checked_equal":True,
        "production_source_diff_empty":True,"node_count":14,"completed_nodes":14,"output_ports":47,
        "next_node":None,"ready_nodes":[],"scientific_release_ready":False,
        "review_status":"same_pass_final_review_pending","structural_validator":"run after report and review receipt exist"})
    print(json.dumps({"status":"concrete_scoped_closeout_prepared_for_review","tests":run["totals"],
                      "candidate":package["git_artifact_path"],"next_node":None,"ready_nodes":[]},indent=2))
if __name__=="__main__":
    main()
