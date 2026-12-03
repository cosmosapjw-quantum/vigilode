#!/usr/bin/env python3
"""Bounded reproduction of the published H1 finite assertions, without timing."""
from pathlib import Path
import datetime as dt
import hashlib
import importlib.metadata
import json
import os
import platform
import subprocess
import sys
import time

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
UNIT = ROOT / "research/vigilode_rdi/H1"
SCIENCE = "cd5b293330b238322ab49acca40497a537f6d3e7"
BIN = Path(os.environ.get("H1_BINARY_DIR", "/home/cosmosapjw/.cargo-targets/vigilode-rdi-h1-20261203/measurement/examples"))
OUT = HERE / "outputs"
OUT.mkdir(exist_ok=True)
def sha(p):
    return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def dump(p, obj):
    Path(p).write_text(json.dumps(obj, indent=2, allow_nan=False) + "\n")
def git(*a):
    return subprocess.check_output(["git", *a], cwd=ROOT, text=True).strip()
def now():
    return dt.datetime.now(dt.timezone.utc).isoformat()

assert git("rev-parse", "HEAD") == SCIENCE, "Reproduce from the unchanged H1 science commit"
manifest_source = json.loads((UNIT / "ARTIFACT_MANIFEST.json").read_text())
inputs = set(manifest_source["files"])
inputs.update(["research/vigilode_rdi/H1/ARTIFACT_MANIFEST.json", "Cargo.lock",
               "fixtures/rodas5p_coefficients_snapshot.json",
               "tools/mathharness_vigilode/fixtures/ark4_3_6l2sa_imex.json"])
inputs.update(str(p.relative_to(ROOT)) for p in (ROOT / "tools/mathharness_vigilode").rglob("*.py"))
inputs.add(str(Path(__file__).relative_to(ROOT)))
input_artifacts = [{"path": p, "sha256": sha(ROOT/p)} for p in sorted(inputs)]
for p, entry in manifest_source["files"].items():
    assert sha(ROOT/p) == entry["sha256"] and (ROOT/p).stat().st_size == entry["bytes"], p
expected_binaries = {}
for line in (UNIT/"BINARIES.sha256").read_text().splitlines():
    digest, path = line.split(None, 1)
    expected_binaries[Path(path).name] = digest
for name, digest in expected_binaries.items():
    assert sha(BIN/name) == digest, "Published binary differs: " + name

env = os.environ.copy()
env.update(PYTHONDONTWRITEBYTECODE="1", PYTHONPATH=str(ROOT/"tools/mathharness_vigilode"),
           RAYON_NUM_THREADS="1", OPENBLAS_NUM_THREADS="1", OMP_NUM_THREADS="1")
prefix = ["prlimit", "--as=8589934592:8589934592", "--", "taskset", "-c", env.get("H1_CPU", "0"), "timeout", "120s"]
commands = [
    ("NATIVE.json", [str(BIN/"rdi_h1")]),
    ("COEFFICIENTS.json", [str(BIN/"rdi_h1"), "--coefficients"]),
    ("NATIVE_CONTROLS.json", [str(BIN/"rdi_h1_controls")]),
    ("H0_INTAKE.json", [sys.executable, str(UNIT/"consume_h0.py")]),
    ("THEORY_EXACT.json", [sys.executable, str(UNIT/"theory_exact.py")]),
    ("INDEPENDENT_ORACLE.json", [sys.executable, str(UNIT/"independent_oracle.py"), "--native", str(OUT/"NATIVE.json"), "--out", str(OUT/"INDEPENDENT_ORACLE.json")]),
    ("NATIVE_CONTROL_COMPARISON.json", [sys.executable, str(UNIT/"compare_controls.py"), "--native", str(OUT/"NATIVE.json"), "--controls", str(OUT/"NATIVE_CONTROLS.json"), "--out", str(OUT/"NATIVE_CONTROL_COMPARISON.json")]),
    ("C9_PROBE.json", [sys.executable, str(UNIT/"c9_probe.py"), str(BIN/"rdi_h1")]),
    ("LIMIT_REPLAY.json", [sys.executable, str(UNIT/"check_limits.py"), str(BIN/"rdi_h1")]),
    ("ARK_STIFF_LIMIT.json", [sys.executable, str(UNIT/"ark_stiff_limit.py"), "--coefficients", str(OUT/"COEFFICIENTS.json")]),
    ("mutation_replay.json", [sys.executable, "-m", "mathharness_vigilode", "rdi-audit", "--native-binary", str(BIN/"rdi_h1")]),
    ("oracle_tests.log", [sys.executable, str(UNIT/"test_oracle.py"), "-v"]),
    ("mutation_tests.log", [sys.executable, "-m", "unittest", "discover", "-s", "tools/mathharness_vigilode/tests", "-v"]),
]
software = [{"name":"Python","version":platform.python_version()}]
for name in ["numpy","scipy","sympy","mpmath"]:
    software.append({"name":name,"version":importlib.metadata.version(name)})
receipts = []
start = time.monotonic()
m = {
    "schema_version":2, "claim_id":"VIGILODE-RDI-v1.0:H1:published-finite-assertion-reproduction",
    "repository":{"commit":SCIENCE,"dirty":bool(git("status","--porcelain"))},
    "command":[sys.executable, str(Path(__file__))],
    "environment":{"software":software,"hardware":platform.platform()},
    "mathematics":{
        "assertion_tested":"The 15 original 2D autonomous native/control/oracle cases, published exact coefficient maps, and the four original mutation discriminators reproduce at the unchanged H1 science commit and binary identities.",
        "coefficient_domain":"binary64 native; exact rational and binary64-dyadic coefficient lifts; 80-decimal independent oracle",
        "conventions":"Identity mass; K has state units; residual RHS minus LHS; defect high minus low; F plus fixed homogeneous linear G; h=1/8 baseline.",
        "inputs":["H1 52-file artifact manifest", "Original H1 scientific scripts and MathHarness code", "Published H1 native binaries"],
        "bounds":{"native_rows":15,"methods":3,"fixtures_per_method":5,"mutation_recipes":5,"changed_recipes":4,"per_process_seconds":120,"address_space_bytes":8589934592},
        "non_claims":["No new solver or method", "No arbitrary-W order theorem", "No nonautonomous native implementation", "No G0 performance qualification", "No timing reproduction or full-workspace build"]
    },
    "randomness":{"used":False,"generator":"","seed":None},
    "run":{"started_at":now(),"runtime_seconds":None,"exit_status":None,"status":"running",
           "resource_limits":{"memory_bytes":8589934592,"cpu_seconds":None,"max_cores":1,"max_threads":1}},
    "outputs":[], "checks":[], "result":"pending",
    "residual_risks":["Original three mutation verifier errors remain errors; exact leading-term evidence is separately retained.",
                      "This replay reuses byte-identical published executables and does not constitute a fresh Rust build."],
    "input_artifacts":input_artifacts,"declared_results":[str((OUT/n).relative_to(ROOT)) for n,_ in commands if n.endswith(".json")]
}
dump(HERE/"COMPUTATION_MANIFEST.json",m)
try:
    for name, args in commands:
        t=time.monotonic()
        r=subprocess.run(prefix+args,cwd=ROOT,env=env,capture_output=True,timeout=125)
        separate_out = name in {"INDEPENDENT_ORACLE.json","NATIVE_CONTROL_COMPARISON.json"}
        if separate_out:
            if r.stdout:
                (OUT/(name+".stdout.log")).write_bytes(r.stdout)
        else:
            (OUT/name).write_bytes(r.stdout+(r.stderr if name.endswith(".log") else b""))
        if r.stderr and not name.endswith(".log"):
            (OUT/(name+".stderr.log")).write_bytes(r.stderr)
        record={"output":name,"argv":prefix+args,"exit_code":r.returncode,"runtime_seconds":time.monotonic()-t}
        receipts.append(record)
        dump(HERE/"COMMANDS.json",receipts)
        print(json.dumps(record),flush=True)
        if r.returncode:
            raise RuntimeError("Command failed: "+name)
        assert (OUT/name).is_file(), "Missing output: "+name

    comparisons=[]
    for name,_ in commands:
        if name.endswith(".json"):
            old=json.loads((UNIT/name).read_text())
            new=json.loads((OUT/name).read_text())
            comparisons.append({"name":name,"byte_identity":sha(UNIT/name)==sha(OUT/name),"content_identity":old==new})
    native=json.loads((OUT/"NATIVE.json").read_text())
    control=json.loads((OUT/"NATIVE_CONTROL_COMPARISON.json").read_text())
    oracle=json.loads((OUT/"INDEPENDENT_ORACLE.json").read_text())
    mutation=json.loads((OUT/"mutation_replay.json").read_text())
    assert len(native["rows"])==len(control["rows"])==len(oracle["rows"])==15
    assert control["status"]==oracle["status"]=="PASS_SCOPED"
    assert len(mutation["recipes"])==5 and len(mutation["eliminated_by_full_probes"])==4
    assert len(mutation["survivors_under_scalar_main"])==4
    statuses=[x["status"] for x in mutation["native_directed_interval"]["interval_reports"]]
    assert statuses.count("verifier_error")==3
    assert all(x["content_identity"] for x in comparisons), "Scientific content changed; inspect before claiming reproduction"
    for entry in input_artifacts:
        entry["sha256_after"]=sha(ROOT/entry["path"])
        assert entry["sha256_after"]==entry["sha256"], "Input changed during execution"
    summary={
        "outcome":"REPRODUCED_PUBLISHED_H1_FINITE_ASSERTIONS",
        "science_commit":SCIENCE,
        "commands_succeeded":len(receipts),
        "scientific_comparisons":comparisons,
        "native_rows":15,
        "control_max_abs_by_method":control["max_abs_by_method"],
        "independent_80_decimal_max_abs":oracle["max_abs"],
        "mutations_detected":4,"changed_recipes":4,"scalar_main_detected":0,
        "preserved_native_verifier_errors":3,
        "original_source_files_verified":len(manifest_source["files"]),
        "input_files_unchanged":len(input_artifacts),
        "binary_sha256":expected_binaries,
        "new_timing":False,"fresh_rust_build":False,"new_solver_candidates":0,
        "claim_boundary":"Existing H1 2D autonomous typed baseline evaluator only; current coordinator and T1 are unchanged."
    }
    dump(HERE/"SUMMARY.json",summary)
    m["checks"]=[{"name":"scientific_content_identity","passed":True,"count":len(comparisons)},
                 {"name":"source_and_binary_identity","passed":True,"source_files":len(manifest_source["files"])},
                 {"name":"input_unchanged","passed":True,"count":len(input_artifacts)}]
    m["result"]=summary["outcome"]
    m["run"].update(status="completed",exit_status=0)
except Exception as e:
    m["result"]=str(e)
    m["run"].update(status="failed",exit_status=1)
    raise
finally:
    m["run"]["runtime_seconds"]=time.monotonic()-start
    m["run"]["finished_at"]=now()
    m["outputs"]=[{"path":str(p.relative_to(ROOT)),"sha256":sha(p),"kind":"result" if p.suffix == ".json" else "log"} for p in sorted(OUT.iterdir()) if p.is_file()]
    dump(HERE/"COMPUTATION_MANIFEST.json",m)
