#!/usr/bin/env python3
"""Freeze executed source, then run the predeclared corpus with Mathbox v2."""
from pathlib import Path
from datetime import datetime, timezone
import hashlib, json, platform, shutil, subprocess, sys
ROOT=Path(__file__).resolve().parents[3]
P=Path(__file__).resolve().parent
REL=P.relative_to(ROOT)
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
def dump(p,x):p.write_text(json.dumps(x,indent=2)+"\n")
def main():
    vendor=P/"mathbox_tools";vendor.mkdir(exist_ok=True)
    previous=Path("/home/cosmosapjw/vigilode-preserved/20261204-external-adapter-repair/mathbox_tools")
    for n in ["run_experiment.py","validate_manifest.py"]:
        if not (vendor/n).is_file():
            shutil.copy2(previous/n,vendor/n)
    inputs=["Cargo.toml","Cargo.lock","crates/vigilode/examples/rdi_validation.rs",
        "research/vigilode_rdi/V2/REFERENCES.json",
        str(REL/"run_corpus.py"),str(REL/"launch_corpus.py"),str(REL/"CONTRACT.json"),
        str(REL/"mathbox_tools/run_experiment.py"),str(REL/"mathbox_tools/validate_manifest.py"),
        "target/measurement/examples/rdi_dense_validation"]
    for p in (ROOT/"crates").rglob("*"):
        if p.is_file() and p.suffix in [".rs",".toml"] and "target" not in p.parts:
            inputs.append(str(p.relative_to(ROOT)))
    inputs.extend(str((ROOT/"research/vigilode_rdi/V2/fixtures"/(c+".json")).relative_to(ROOT))
        for c in ["H01","H02","H03","H04","H07","H08","IMEX-1","ADV-3"])
    inputs=sorted(set(inputs))
    identity={"base_commit":subprocess.check_output(["git","rev-parse","HEAD"],cwd=ROOT,text=True).strip(),
        "captured_utc":datetime.now(timezone.utc).isoformat(),
        "execution_inputs":[{"path":s,"sha256":sha(ROOT/s)} for s in inputs]}
    dump(P/"SOURCE_IDENTITY.json",identity)
    contract={"claim_id":"VIGILODE-DENSE-REPAIR-002-CORPUS",
        "mathematics":{
            "assertion_tested":"Requested-only ARK43 sampling equals full-retained cubic values bitwise with unchanged adaptive work; ARK548 quartic retains endpoint bits and mesh while off-grid errors and stiff regressions are measured against frozen independent references.",
            "coefficient_domain":"binary64 native numerical computation; independent exact rational theory is a separate artifact",
            "conventions":"Identity-mass y'=F+L y, fixed L permission; max requested relative L2, interior/endpoint separate, fixed frozen 12 output times; no output clipping",
            "inputs":["8 frozen native fixtures","3 predeclared nominal rtols","4 explicit observation arms"],
            "bounds":{"cases":8,"rtols":[1e-4,1e-6,1e-8],"arms":4,"cells":96,
                "process_wall_seconds":120,"corpus_wall_seconds":3600,
                "address_space_bytes":8589934592,"raw_output_bytes":2147483648},
            "non_claims":["Finite corpus is not a stiff-uniform order proof",
                "Independent reference disagreement is a proxy, not a rigorous error bound",
                "No G0 target or production solver-default change",
                "Single-run timing does not establish performance ranking"]},
        "software":[{"name":"Python","version":platform.python_version()},
            {"name":"rustc","version":subprocess.check_output(["rustc","--version"],text=True).strip()},
            {"name":"cargo","version":subprocess.check_output(["cargo","--version"],text=True).strip()}],
        "randomness":{"used":False,"generator":"","seed":None},
        "execution_artifacts":inputs}
    dump(P/"MATHBOX_CONTRACT.json",contract)
    command=[sys.executable,str(vendor/"run_experiment.py"),"--root",str(ROOT),
        "--contract",str(P/"MATHBOX_CONTRACT.json"),"--output",str(REL/"corpus_run"),
        "--timeout","3670","--max-output-bytes","4194304",
        "--max-memory-bytes","8589934592","--max-cpu-seconds","3670",
        "--max-cores","1","--max-threads","1",
        "--result",str(REL/"corpus/RESULTS.json")]
    for s in inputs: command.extend(["--input",s])
    command.extend(["--",sys.executable,str(P/"run_corpus.py")])
    dump(P/"CORPUS_INVOCATION.json",{"argv":command})
    return subprocess.call(command,cwd=ROOT)
if __name__=="__main__":sys.exit(main())
