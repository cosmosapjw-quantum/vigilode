#!/usr/bin/env python3
"""Deterministically bind completed V1 scientific evidence to its two output ports."""
import collections, hashlib, json, os, platform, subprocess
from pathlib import Path
import numpy as np, scipy
from models import HERE, ROOT, checksum
def rd(n):return json.loads((HERE/n).read_text())
def put(n,d):(HERE/n).write_text(json.dumps(d,indent=2,allow_nan=False)+"\n")
def main():
    refs=rd("REFERENCES.json");fixed=rd("FIXED_ANALYSIS.json");adaptive=rd("ADAPTIVE_ANALYSIS.json");checks=rd("CHECKS.json");singular=rd("SINGULAR_NATIVE.json")
    assert len(refs["cases"])==20 and all(r["status"]=="COMPLETE" and len(r["records"])==4 for r in refs["cases"].values())
    assert len(fixed["rows"])==49 and all(r["science"]["status"]=="VERIFIED" for r in fixed["rows"])
    assert adaptive["observed_rows"]==adaptive["scheduled"]==300
    assert adaptive["native_status_counts"]=={"success":263,"unsupported":30,"incomplete":7}
    assert adaptive["observer_status_counts"]=={"VERIFIED":263,"INCOMPLETE_NATIVE":37}
    assert singular["reported_success"] is False and singular["true_residual"]>singular["tolerance"]
    assert all(x=="PASS" for x in checks["observer_tests"].values())
    assert len(checks["equation_checks"])==20
    coverage={k:dict(collections.Counter(r["status"] for r in adaptive["coverage"] if r["cohort"]==k)) for k in ["new","historical"]}
    support={"node":"V1","candidate_id":"RDI-K1-ARK43-TRANSPORT-FIXED-L","status":"SCOPED_SUPPORT_WITH_EXPLICIT_FAILURES","source_commit":"b3522ac3fc9e72c213e883e52099519c9e662078","mass":"identity","domain":{"state":"real regular finite-dimensional IVP, n<=8192","implicit":"declared immutable homogeneous linear G=Ly, owned source epoch","explicit":"smooth nonlinear/nonautonomous F legal","metric":"fixed physical Euclidean coordinates, identity preconditioner; invalidate source/coordinate/epoch changes","observation":"native cubic dense at exact12 RDI clock, endpoint separate"},"unsupported":{"H06":"time-varying G=L(t)y","H10":"nonlinear G"},"coverage_counts":coverage,"coverage":adaptive["coverage"],"order":{"classical_endpoint":"inherited order4 with observed fourth-order resolved examples","dense":"native cubic continuous output; observed nonstiff global requested-time slopes near4 in selected resolved examples, no uniform stiff claim","finite_stiff_H05EXACT":"late tested endpoint slopes near1 and interior near2 with fixed native linear policy","constant_hL_H05HL":"late endpoint and interior slopes near1 in changing problem family"},"no_claims":["uniform stiff order","spatial/continuum convergence","positivity preservation","generic nonlinear/time-dependent implicit support","economic superiority","originalG0qualification","new mixed-method novelty","release/default adoption"]}
    support["observer_policy"]="H2 native cubic dense after endpoint-only integration; corrected00366d6a, old clipped cohort superseded"
    support["observer_repair"]="OBSERVER_REPAIR.json"
    put("SUPPORT_DOMAIN.json",support)
    science={"node":"V1","outcome":"COMPLETED_NEGATIVE_SCOPED","scientific_decision":"Retain narrow fixed-L kernel support and complete failure map; broad solver/G0 promotion unsupported","basis":["derived","numerically checked","implementation-verified"],"references":{"cases":20,"calls":80,"completed":80,"max_tight_proxy":max(r["reference_proxy"] for r in refs["cases"].values()),"all_targets_proxy_valid":all(all(r["targets_proxy_valid"].values()) for r in refs["cases"].values()),"kind":"empirical tight independent disagreement, not enclosure","worker_wall_seconds":sum(v["wall_seconds"] for r in refs["cases"].values() for v in r["records"])},"native":{"fixed_calls":49,"fixed_complete_observations":49,"fixed_accuracy_all_pass":False,"adaptive_calls":300,"adaptive_success":263,"adaptive_unsupported":30,"adaptive_attempt_cap_incomplete":7,"singular_probe_calls":1,"input_fixture_exports":22,"native_batch_shared_with_V2":True},"coverage":coverage,"checks":{"observer_tests":len(checks["observer_tests"]),"equation_parity_cases":20,"singular_native":"typed_rejection","nonnormal_amplification":"H03 sampled semigroup norm1642.621945 atT=.4"},"artifacts":{"equations":"THEORY.md","references":"REFERENCES.json","fixed":"FIXED_ANALYSIS.json","adaptive":"ADAPTIVE_ANALYSIS.json","support":"SUPPORT_DOMAIN.json","review":"REVIEW.json"},"regression_cohorts":{"new_RDI":"10models*3targets","historical_adversarial":"10models*3targets, separately reported","A20_G84_IMEX18":"original archives preserved, not new candidate runs","originalG0":"not requalified; inherited classicalorder4 does not meetmandatory>=4.8"}}
    science["observer_repair"]={"status":"CORRECTED_AND_RERUN","old_terminal":"5d1ed32e17c6174e42535fd81007c6371099b747","superseded_adaptive_runs":300,"current_adaptive_runs":300,"reference_and_fixed_reused":True,"scope":"implementationobserver mismatch; originalcandidatecode/configunchanged"}
    put("SCIENTIFIC_VALIDATION.json",science)
    put("REVIEW.json",{"reviewer":"/root/closure_review","mode":"native separate subagent; one bounded practical independent review","source":"original saved arrays/equations; no candidate edits","independent_recomputation":{"reference_proxies":20,"max_absolute_difference":9.09e-28,"fixed_trajectories":49,"max_error_metric_difference":0},"findings":[{"finding":"49 VERIFIED denotes observation/metric validation, not49 accuracy passes","evidence":"H04step8/16 globalerror8.3859e19/3.3421e9; H05EXACTstep8/16/32 denseerrors22.40/5.71/1.32","resolution":"REPORT explicitly retains failures and treats huge slopes as stability transitions"},{"finding":"finite stiff slopes reflect nativefixedlinearpolicy; not uniform theorem","resolution":"REPORT/THEORY scope as observed finite fixed-L and constant-hL families"}],"status":"ADDRESSED","reviewer_recursion":False})
    review=rd("REVIEW.json");review["observer_repair_continuation"]={"source_authentication":"OBSERVER_AUTHENTICATION_REVIEW.json","final_artifact":"V1_INDEPENDENT_REVIEW_CORRECTED.json","corrected_adaptive_rows":300,"corrected_completed_rows":263,"new_coverage":20,"historical_coverage":28,"status":"CORRECTED_NATIVE_DENSE_DATA_RECHECKED","prior_adaptive_review":"SUPERSEDED_FOR_FROZEN_CANDIDATE_CLAIMS; preservedOBSERVATION_CLIPPED"};put("REVIEW.json",review)
    pins=rd("SOURCE_PINS.json");pins["shared_driver"]={"source_commit":"00366d6a1e9f4ede2567b2ea27e5a1390f10dbc3","path":"crates/vigilode/examples/rdi_validation.rs","sha256":checksum(ROOT/"crates/vigilode/examples/rdi_validation.rs"),"included_in_V1_branch":True,"binary_sha256":"deedef50a7f7f74d275e126cfc43646185a4ccd03f4395d2c8e7ecee5853139a"};pins["reused_execution_group"]={"scope":"fixed49,fixtures22,modelparity,singularprobe; observerbranchesunchanged","source_commit":"6c6ee63b47c8da3a0dbb8fc492660a8f82d5862f","binary_sha256":"ccaf6e9feb278fd35b2161934fde8864176b8e7af116c9b69e4e6f5bda5de183"};put("SOURCE_PINS.json",pins)
    def cmd(c):
        p=subprocess.run(c,cwd=ROOT,capture_output=True,text=True);return (p.stdout+p.stderr).strip()
    put("ENVIRONMENT.json",{"python":platform.python_version(),"numpy":np.__version__,"scipy":scipy.__version__,"platform":platform.platform(),"rustc":cmd(["rustc","--version"]),"cargo":cmd(["cargo","--version"]),"native_profile":"measurement, offline frozen, <=4build jobs","reference_core":2,"fixed_core":3,"adaptive_core":0,"reference_call_cap_seconds":300,"fixed_call_cap_seconds":300,"adaptive_call_cap_seconds":120,"memory_cap_bytes":8589934592,"single_thread_env":{"OPENBLAS_NUM_THREADS":"1","OMP_NUM_THREADS":"1","RAYON_NUM_THREADS":"1"},"frozen_candidate_changed":False,"new_dependencies_installed":False})
    evidence={
    "R1":"SOURCE_PINS.json authenticates H2 source/config; PLAN.json",
    "R2":"THEORY.md inherited H1/H2 proof status and HISTORICAL_REGISTRY.json",
    "R3":"THEORY.md and FIXED_ANALYSIS.json distinguish classical/stiff/dense/spatial",
    "R4":"PLAN.json all10new+10historical, all60target dispositions in SUPPORT_DOMAIN.json",
    "R5":"models.py/THEORY.md exact linear and nonzero-deviation nonlinear references",
    "R6":"CHECKS.json periodic mass balance, H03 amplification, observer false-success; SINGULAR_NATIVE.json",
    "R7":"REFERENCES.json 80calls; FIXED_ANALYSIS.json49actualnativecalls",
    "R8":"REPORT.md floor flags, unstable coarse cases and finite stiff observed slopes",
    "R9":"SUPPORT_DOMAIN.json allunsupported andtargetmisses with frozen scope",
    "R10":"SCIENTIFIC_VALIDATION.json scopednegative promotion decision",
    "C1":"SOURCE_PINS.json and22nativefixtures with exactrepresented initial identity",
    "C2":"rdi_validation.rs actualnativeoutputs/work/reuse counters; ADAPTIVE_ANALYSIS.json",
    "C3":"checks.py independently computesallrequestedtime/endpoint/dense errors; run_science.py slopes",
    "C4":"PLAN.json finitecaps/fixedgrid; ADAPTIVE_SOURCE.json sourcegrid300rows",
    "C5":"fixed/*.json49calls; adaptive_raw/*.json.gz300sharedcandidateobservations",
    "C6":"CHECKS.json9observerchecks, SINGULAR_NATIVE.jsontypedrejection,37explicitnoncompletedrows",
    "C7":"CHECKS.json mass/derivative/operator; FIXED_ANALYSIS.jsonstiff/denseorder",
    "C8":"REFERENCEStightproxy/floorflags andFIXED_ANALYSIS; ENVIRONMENT.json",
    "C9":"REVIEW.json separateindependentrecomputation andclaimcorrection",
    "C10":"REPORT.md RESULT.json SUPPORT_DOMAIN.json REPRODUCE.md completeportableevidence"}
    ports={k:{"availability":"available","path":"research/vigilode_rdi/V1/"+v,"sha256":checksum(HERE/v)} for k,v in {"SCIENTIFIC_VALIDATION":"SCIENTIFIC_VALIDATION.json","SUPPORT_DOMAIN":"SUPPORT_DOMAIN.json"}.items()}
    result={"node":"V1","outcome":"COMPLETED_NEGATIVE_SCOPED","consumed_nodes":{"H2":"f00eba07920eceff652c880aeaafa5b3d0ba4fdf"},"scope":"Frozen narrower existing ARK43/K1 fixed-L scientific validation. Complete finite input/reference/observational evidence; insufficient broad promotion and originalG0 remainsunqualified.","stages":{k:{"status":"DONE","evidence":v} for k,v in evidence.items()},"ports":ports,"limits":{"math_recipes":0,"native_candidates":0,"wall_hours_cap":8,"new_native_fixed_runs":49,"shared_native_adaptive_runs":300,"native_singular_runs":1,"independent_reference_runs":80},"limitations":["263 completed adaptive trajectories are not263 target passes; complete case-targetdenominators new20/30,historical28/30.","H06time-varyingG,H10nonlinearG unsupported; H05six andIMEX6oneattempt-capincompletes retained.","Observed classicalendpointorder4, finite stifforderreduction; unstable coarseH04/H05errors retained.","Referenceproxy empirical; fixedmanufactured64epsilonfloor diagnostic, notcertificate.","A20/G84/IMEX18 originalarchivespreserved separately, originalG0notrequalified.","No newmixedsolver, economiccomparison, default/release ornoveltyauthority inV1.","SharednativebatchwithV2 isnot independentnative rerun; independent scientific equations/references/metrics plus owncopiedraw and driver."],"actual_commands":["references.py run all20 all; 80Radau/BDFcalls capped300s","run_science.py fixtures;22exports+native singularprobe","checks.py all20; nativeequationparity+9observerchecks","run_science.py fixed;49nativeuniformladders","consume_adaptive.py;300rawsharedcandidatehash/independentmetric checks"],"next_ready_after_record":["V2"],"automatic_execution":False,"explicit_user_scope_remaining":["V2","Z1"]}
    result["observer_repair"]={"previous_terminal":"5d1ed32e17c6174e42535fd81007c6371099b747","preserved":"OBSERVATION_CLIPPED","affected":"old300adaptiveclaims superseded","current":"corrected300nativecubicdense atsamegrid","no_candidate_change":True}
    result["limits"]["superseded_observation_clipped_runs"]=300
    result["limitations"].append("Initial adaptive observer clipped steps at requested times; corrected to exact H2 cubic-dense path and rerun300K1 rows. Old data retained separately, excludedfromcurrentports.")
    put("RESULT.json",result)
    files=[p for p in HERE.rglob("*") if p.is_file() and p!=HERE/"ARTIFACT_MANIFEST.json" and "__pycache__" not in p.parts]+[ROOT/"crates/vigilode/examples/rdi_validation.rs"]
    put("ARTIFACT_MANIFEST.json",{"node":"V1","self_excluded":True,"files":[{"path":str(p.relative_to(ROOT)),"bytes":p.stat().st_size,"sha256":checksum(p)} for p in sorted(files)]})
    print(json.dumps({"outcome":result["outcome"],"files":len(files),"coverage":coverage,"ports":ports},indent=2))
if __name__=="__main__":main()
