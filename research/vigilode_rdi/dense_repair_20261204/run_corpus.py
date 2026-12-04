#!/usr/bin/env python3
"""Bounded, deterministic native dense-repair corpus; all failures remain records."""
from pathlib import Path
from datetime import datetime, timezone
import collections, hashlib, json, math, os, resource, struct, subprocess, sys, time
ROOT=Path(__file__).resolve().parents[3]
P=Path(__file__).resolve().parent
BIN=ROOT/"target/measurement/examples/rdi_dense_validation"
CASES=["H01","H02","H03","H04","H07","H08","IMEX-1","ADV-3"]
RTOLS=[1e-4,1e-6,1e-8]
ARMS=["ark43-full","ark43-sampled","ark548-cubic","ark548-quartic"]
CELL_WALL_SECONDS=120
CORPUS_WALL_SECONDS=3600
CELL_OUTPUT_BYTES=32*1024*1024
CORPUS_OUTPUT_BYTES=2*1024**3
AS_BYTES=8*1024**3
def dump(p,x):
    p.write_text(json.dumps(x,indent=2,allow_nan=False)+"\n")
def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()
def limits():
    resource.setrlimit(resource.RLIMIT_AS,(AS_BYTES,AS_BYTES))
    resource.setrlimit(resource.RLIMIT_CPU,(119,120))
    resource.setrlimit(resource.RLIMIT_FSIZE,(CELL_OUTPUT_BYTES//2,CELL_OUTPUT_BYTES//2))
def bits(rows):
    return b"".join(struct.pack("<d",float(v)) for row in rows for v in row)
def error_metrics(row,ref):
    if row.get("status")!="success": return None
    if row["times"]!=ref["times"] or row["actual_output_times"]!=ref["times"]:
        raise AssertionError("reference/actual clocks differ")
    if len(row["states"])!=len(ref["states"]): raise AssertionError("reference shape differs")
    errors=[]
    for actual,expect in zip(row["states"],ref["states"]):
        if len(actual)!=len(expect): raise AssertionError("reference dimension differs")
        errors.append(math.hypot(*(a-b for a,b in zip(actual,expect)))/
            max(math.hypot(*expect),1e-30))
    d=ref["reference_proxy"]
    return {"E_all":max(errors),"E_interior":max(errors[1:-1]),
        "E_endpoint":errors[-1],"per_time":errors,"reference_proxy":d,
        "E_plus_proxy":max(errors)+d,
        "interpretation":"proxy-qualified finite-corpus error, not a certified rigorous error bound"}
def main():
    started=time.monotonic()
    raw=P/"corpus"/"raw"
    raw.mkdir(parents=True,exist_ok=False)
    refs=json.loads((ROOT/"research/vigilode_rdi/V2/REFERENCES.json").read_text())["cases"]
    plan=[(c,t,a) for c in CASES for t in RTOLS for a in ARMS]
    dump(P/"corpus"/"PLAN.json",{"cases":CASES,"rtols":RTOLS,"arms":ARMS,
        "cells":len(plan),"cell_wall_seconds":CELL_WALL_SECONDS,
        "corpus_wall_seconds":CORPUS_WALL_SECONDS,"address_space_bytes":AS_BYTES,
        "timing_scope":"single-run diagnostics only; no speed ranking",
        "reference_path":"research/vigilode_rdi/V2/REFERENCES.json",
        "binary_sha256":sha(BIN),"started_utc":datetime.now(timezone.utc).isoformat()})
    rows=[]
    output_bytes=0
    env=os.environ.copy()
    for k in ["OMP_NUM_THREADS","OPENBLAS_NUM_THREADS","MKL_NUM_THREADS","NUMEXPR_NUM_THREADS",
              "VECLIB_MAXIMUM_THREADS","BLIS_NUM_THREADS"]: env[k]="1"
    for idx,(case,tol,arm) in enumerate(plan):
        key=f"{idx:03d}_{case}_{tol:.0e}_{arm}"
        command=[str(BIN),"solve",case,arm,str(tol)]
        stdout_path=raw/(key+".stdout.json")
        stderr_path=raw/(key+".stderr.txt")
        wall0=time.monotonic()
        remaining=CORPUS_WALL_SECONDS-(wall0-started)
        status="not_run_budget"
        exit_code=None
        if remaining>0 and output_bytes+CELL_OUTPUT_BYTES<=CORPUS_OUTPUT_BYTES:
            with stdout_path.open("wb") as out,stderr_path.open("wb") as err:
                proc=subprocess.Popen(command,cwd=ROOT,stdout=out,stderr=err,
                    env=env,preexec_fn=limits,start_new_session=True)
                try:
                    exit_code=proc.wait(timeout=min(CELL_WALL_SECONDS,remaining))
                    status="process_complete" if exit_code==0 else "process_failure"
                except subprocess.TimeoutExpired:
                    import signal
                    os.killpg(proc.pid,signal.SIGKILL); proc.wait(); status="timeout"; exit_code=proc.returncode
            byte_count=stdout_path.stat().st_size+stderr_path.stat().st_size
            output_bytes+=byte_count
            if byte_count>CELL_OUTPUT_BYTES: status="output_limit"
        record={"case":case,"rtol":tol,"arm":arm,"status":status,
            "command":command,"exit_code":exit_code,"process_wall_seconds":time.monotonic()-wall0}
        if stdout_path.exists():
            record["stdout"]={"path":str(stdout_path.relative_to(ROOT)),"sha256":sha(stdout_path)}
            record["stderr"]={"path":str(stderr_path.relative_to(ROOT)),"sha256":sha(stderr_path)}
        if status=="process_complete":
            try:
                native=json.loads(stdout_path.read_text())
                record.update({k:v for k,v in native.items() if k!="states"})
                record["state_payload_sha256"]=hashlib.sha256(bits(native.get("states",[]))).hexdigest()
                if native.get("states"):
                    record["endpoint_bits_sha256"]=hashlib.sha256(bits([native["states"][-1]])).hexdigest()
                record["accuracy"]=error_metrics(native,refs[case])
            except Exception as e:
                record["status"]="invalid_native_record";record["validation_error"]=repr(e)
        rows.append(record)
        dump(P/"corpus"/"RESULTS.partial.json",{"rows":rows})
        print(json.dumps({"cell":idx+1,"of":len(plan),"case":case,"rtol":tol,"arm":arm,
            "status":record["status"],"E":(record.get("accuracy") or {}).get("E_all")}),flush=True)
    bykey={(r["case"],r["rtol"],r["arm"]):r for r in rows}
    storage_pairs=[];accuracy_pairs=[]
    for case in CASES:
        for tol in RTOLS:
            full=bykey[(case,tol,"ark43-full")];sampled=bykey[(case,tol,"ark43-sampled")]
            base={"case":case,"rtol":tol}
            if full["status"]==sampled["status"]=="success":
                checks={"all_output_bits_equal":full["state_payload_sha256"]==sampled["state_payload_sha256"],
                    "accepted_equal":full["accepted"]==sampled["accepted"],
                    "rejected_equal":full["rejected"]==sampled["rejected"],
                    "attempts_equal":full["attempts"]==sampled["attempts"],
                    "work_equal":full["work"]==sampled["work"],
                    "sampled_no_clipped_steps":sampled["extra"]["output_clipped_steps"]==0,
                    "sampled_no_retained_segments":sampled["extra"]["observation"]["storage"]["retained_segments"]==0}
                storage_pairs.append(dict(base,status="checked",checks=checks,
                    all_pass=all(checks.values()),
                    full_storage=full["extra"]["observation"]["storage"],
                    sampled_storage=sampled["extra"]["observation"]["storage"]))
            else: storage_pairs.append(dict(base,status="incomplete_pair",full=full["status"],sampled=sampled["status"]))
            cubic=bykey[(case,tol,"ark548-cubic")];quartic=bykey[(case,tol,"ark548-quartic")]
            if cubic["status"]==quartic["status"]=="success":
                ce=cubic["accuracy"]["E_interior"];qe=quartic["accuracy"]["E_interior"]
                checks={"endpoint_bits_equal":cubic["endpoint_bits_sha256"]==quartic["endpoint_bits_sha256"],
                    "accepted_equal":cubic["accepted"]==quartic["accepted"],
                    "rejected_equal":cubic["rejected"]==quartic["rejected"],
                    "attempts_equal":cubic["attempts"]==quartic["attempts"]}
                accuracy_pairs.append(dict(base,status="checked",checks=checks,all_pass=all(checks.values()),
                    E_cubic=ce,E_quartic=qe,quartic_over_cubic=qe/ce if ce else None,
                    error_classification="improved" if qe<ce else "equal" if qe==ce else "regressed",
                    extra_work={k:quartic["work"][k]-cubic["work"][k] for k in cubic["work"]}))
            else: accuracy_pairs.append(dict(base,status="incomplete_pair",cubic=cubic["status"],quartic=quartic["status"]))
    result={"schema":"vigilode-dense-repair-corpus-v1","rows":rows,"storage_pairs":storage_pairs,
        "accuracy_pairs":accuracy_pairs,"status_counts":dict(collections.Counter(r["status"] for r in rows)),
        "source_binary_sha256":sha(BIN),"wall_seconds":time.monotonic()-started,"raw_bytes":output_bytes,
        "stop_condition":"predeclared 96-cell corpus; no adaptive expansion or target tuning",
        "non_claims":["no stiff-uniform dense order","no production default promotion",
            "no G0 pass claim","single-run timings do not support speed ranking"]}
    dump(P/"corpus"/"RESULTS.json",result)
    bad=[r for r in rows if r["status"]=="false_success"]
    failed=[p for p in storage_pairs+accuracy_pairs if p.get("all_pass") is False]
    print(json.dumps({"complete":True,"status_counts":result["status_counts"],
        "storage_passes":sum(p.get("all_pass",False) for p in storage_pairs),
        "accuracy_mesh_passes":sum(p.get("all_pass",False) for p in accuracy_pairs),
        "accuracy_changes":dict(collections.Counter(p.get("error_classification","unmeasured") for p in accuracy_pairs)),
        "false_success_count":len(bad),"failed_invariants":len(failed)}),flush=True)
    return 1 if bad or failed else 0
if __name__=="__main__": sys.exit(main())
