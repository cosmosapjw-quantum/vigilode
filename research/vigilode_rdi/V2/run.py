#!/usr/bin/env python3
"""Finite frozen calibration and paired replay; no candidate mutation."""
import argparse, gzip, hashlib, json, os, pathlib, resource, subprocess, time
ROOT=pathlib.Path(__file__).resolve().parents[3]
DIR=pathlib.Path(__file__).resolve().parent
SOURCE_DIR=DIR
EXTERNAL_BIN=pathlib.Path(os.environ.get("RDI_SUNDIALS_BIN","/home/cosmosapjw/.cargo-targets/vigilode-rdi-v2-20261203/sundials_single"))
BIN=pathlib.Path(os.environ.get("RDI_VALIDATION_BIN","/home/cosmosapjw/.cargo-targets/vigilode-rdi-v2-20261203/measurement/examples/rdi_validation"))
ENV=dict(os.environ,OPENBLAS_NUM_THREADS="1",OMP_NUM_THREADS="1",RAYON_NUM_THREADS="1",PYTHONDONTWRITEBYTECODE="1")
def digest(path): return hashlib.sha256(path.read_bytes()).hexdigest()
def dump(path,value):
    path=pathlib.Path(path);path.parent.mkdir(parents=True,exist_ok=True)
    tmp=path.with_suffix(path.suffix+".tmp");tmp.write_text(json.dumps(value,indent=2,allow_nan=False)+"\n");tmp.replace(path)
def command(row,core):
    if row["arm"].startswith("sundials_"):
        return ["taskset","-c",str(core),"prlimit","--as=8589934592:8589934592","timeout","--kill-after=3s","120s",str(EXTERNAL_BIN),str(SOURCE_DIR/"fixtures"/(row["case"]+".json")),row["case"],row["arm"],str(row["rtol"])]
    return ["taskset","-c",str(core),"prlimit","--as=8589934592:8589934592","timeout","--kill-after=3s","120s",str(BIN),"solve",row["case"],row["arm"],str(row["rtol"]),str(row["steps"])]
def execute(row,core=0,raw=True,prefix="cal",expected_hash=None):
    cmd=command(row,core);before=resource.getrusage(resource.RUSAGE_CHILDREN);start=time.perf_counter()
    try:
        p=subprocess.run(cmd,cwd=ROOT,env=ENV,capture_output=True,text=True,timeout=126)
        elapsed=time.perf_counter()-start;after=resource.getrusage(resource.RUSAGE_CHILDREN)
        try:v=json.loads(p.stdout)
        except (ValueError,TypeError):v={"status":"process_failure","message":p.stdout[-1000:]}
        if p.returncode!=0:v["status"]="timeout" if (p.returncode==124 or (p.returncode==137 and elapsed>=120)) else ("killed_unknown" if p.returncode in (137,-9) else "process_failure")
        v.update({k:row[k] for k in ("id","case","cohort","arm","rtol","steps","level") if k in row});v.update({"process_wall_seconds":elapsed,"process_cpu_seconds":after.ru_utime+after.ru_stime-before.ru_utime-before.ru_stime,"exit_code":p.returncode,"stderr":p.stderr[-4000:],"command":cmd,"pid_scope":"per-call child; RSS native VmHWM","core":core})
    except subprocess.TimeoutExpired as e:
        v=dict(row,status="timeout",exit_code=None,message=str(e),process_wall_seconds=time.perf_counter()-start,command=cmd,core=core)
    if not raw and v.get("status")=="success":
        metric(v)
    if expected_hash is not None and "states" in v:
        actualhash=hashlib.sha256(json.dumps(v["states"],separators=(",",":"),allow_nan=False).encode()).hexdigest()
        v["calibration_trajectory_equal"]=(actualhash==expected_hash)
        if actualhash!=expected_hash:
            raw=True;v["raw_capture_reason"]="trajectory differs from selected calibration hash"
        else:v["raw_reconstruction"]="exact trajectory hash matches selected calibration raw"
    if raw:
        path=DIR/"raw"/(prefix+"-"+row["id"]+".json.gz");path.parent.mkdir(exist_ok=True)
        with gzip.open(path,"wt") as f:json.dump(v,f,separators=(",",":"),allow_nan=False)
        v["raw_path"]=str(path.relative_to(ROOT));v["raw_sha256"]=digest(path)
    if "states" in v:
        b=json.dumps(v["states"],separators=(",",":"),allow_nan=False).encode();v["trajectory_sha256"]=hashlib.sha256(b).hexdigest()
        v["output_count"]=len(v["states"])
        del v["states"]
    return v
_REFS=None
def metric(v):
    global _REFS
    import numpy as np
    if _REFS is None:_REFS=json.loads((SOURCE_DIR/"REFERENCES.json").read_text())["cases"]
    r=_REFS.get(v["case"])
    if not r or r.get("status")!="COMPLETE":v["metric_status"]="missing_reference";return
    a=np.asarray(v.get("states",[]),dtype=float);b=np.asarray(r["states"],dtype=float)
    if a.shape!=b.shape or not np.isfinite(a).all() or not np.array_equal(a[0],np.asarray(r["initial"])) or v.get("times")!=r["times"] or v.get("final_t")!=r["T"]:
        v["status"]="false_success";v["metric_status"]="shape_clock_nonfinite_or_terminal";return
    e=np.linalg.norm(a-b,axis=1)/np.maximum(np.linalg.norm(b,axis=1),1e-30)
    v["error"]=float(e.max());v["endpoint_error"]=float(e[-1]);v["reference_proxy"]=r["reference_proxy"];v["metric_status"]="verified"
def schedule():
    p=json.loads((SOURCE_DIR/"PLAN.json").read_text());cases=p["cases_new"]+p["cases_historical"];rows=[]
    for i in range(15):
        for case in cases:
            for arm in p["arms"]:
                if arm=="sbdf3" and i>=len(p["fixed_steps"]):continue
                steps=p["fixed_steps"][i] if arm=="sbdf3" else 0
                rtol=1e-8 if steps else p["rtols"][i]
                rows.append({"id":f"{case}_{arm}_{i:02d}","case":case,"cohort":"new" if case.startswith("H") else "historical","arm":arm,"rtol":rtol,"steps":steps,"level":i})
    return rows
def auth():
    frozen=json.loads((ROOT/"research/vigilode_rdi/H2/FROZEN_CANDIDATE.json").read_text())
    pins=[]
    for p in frozen["candidate_source_pins"]:
        b=subprocess.check_output(["git","show",frozen["source_commit"]+":"+p["path"]],cwd=ROOT)
        h=hashlib.sha256(b).hexdigest()
        if h!=p["sha256"]:raise RuntimeError("bad original frozen pin "+p["path"])
        current=digest(ROOT/p["path"])
        if p["path"]!="crates/vigilode/examples/rdi_h2.rs" and current!=h:raise RuntimeError("candidate changed "+p["path"])
        pins.append(dict(p,current_sha256=current,original_verified=True))
    return {"measured_commit":subprocess.check_output(["git","rev-parse","HEAD"],cwd=ROOT,text=True).strip(),"measured_tree":subprocess.check_output(["git","rev-parse","HEAD^{tree}"],cwd=ROOT,text=True).strip(),"binary":str(BIN),"binary_sha256":digest(BIN),"native_harness_sha256":digest(ROOT/"crates/vigilode/examples/rdi_validation.rs"),"pins":pins}
def budget(phase,hours):
    path=DIR/(phase+"_BUDGET.json");now=time.time()
    if path.exists(): v=json.loads(path.read_text())
    else:
        v={"phase":phase,"started_epoch":now,"deadline_epoch":now+hours*3600,"max_hours":hours};dump(path,v)
    nodepath=DIR/"EXECUTION_BUDGET.json"
    if nodepath.exists(): node=json.loads(nodepath.read_text())
    else:
        node={"started_epoch":now,"deadline_epoch":now+8*3600,"max_hours":8};dump(nodepath,node)
    return min(v["deadline_epoch"],node["deadline_epoch"])
def calibrate(args):
    ident=auth();dump(DIR/"SOURCE_PINS.json",ident)
    rows=schedule();existing=[]
    out=DIR/"CALIBRATION.jsonl"
    if out.exists():existing=[json.loads(x) for x in out.read_text().splitlines()]
    done={r["id"] for r in existing};start=time.monotonic();n=0;deadline=budget("CALIBRATION",args.hours)
    dump(DIR/"SCHEDULE.json",{"count":len(rows),"order":"level,case,arm; one call each; no tuning","rows":rows})
    with out.open("a") as f:
        for row in rows:
            if row["id"] in done:continue
            if time.time()>deadline:
                v=dict(row,status="not_run_budget",message="predeclared calibration wall budget exhausted")
            else:v=execute(row,args.core)
            f.write(json.dumps(v,separators=(",",":"),allow_nan=False)+"\n");f.flush();n+=1
            if n%20==0 or v["status"] not in ("success","unsupported"): print(json.dumps({"completed_this_session":n,"id":row["id"],"status":v["status"],"wall":v.get("wall_seconds"),"elapsed":time.monotonic()-start}),flush=True)
    dump(DIR/"CALIBRATION_RECEIPT.json",{"new_rows":n,"schedule_rows":len(rows),"wall_seconds":time.monotonic()-start,"identity":ident,"completed_utc":time.strftime("%Y-%m-%dT%H:%M:%SZ",time.gmtime())})
def replay(args):
    pairs=json.loads(pathlib.Path(args.pairs).read_text())["pairs"]
    expected=json.loads(((DIR/"SOURCE_PINS.json") if (DIR/"SOURCE_PINS.json").exists() else (SOURCE_DIR/"SOURCE_PINS.json")).read_text())
    if digest(BIN)!=expected["binary_sha256"]:
        if not args.allow_rebuilt_binary: raise RuntimeError("binary differs; use --allow-rebuilt-binary only for recorded source-identical rebuild")
        current=auth()
        if current["native_harness_sha256"]!=expected["native_harness_sha256"]:raise RuntimeError("harness changed")
        dump(DIR/"REBUILT_IDENTITY.json",dict(current,original_binary_sha256=expected["binary_sha256"]))
    start=time.monotonic();deadline=budget("TIMING",args.hours);path=pathlib.Path(args.output or str(DIR/"TIMING.jsonl"));path.parent.mkdir(parents=True,exist_ok=True)
    existing=[json.loads(x) for x in path.read_text().splitlines()] if path.exists() else []
    done={(r["pair_id"],r["phase"],r["block"],r["position"]) for r in existing}
    with path.open("a") as f:
        for pair in pairs:
            for phase,count in (("warmup",3),("timed",15)):
                for block in range(count):
                    order=[("candidate",pair["candidate"]),("control",pair["control"])]
                    if block%2:order.reverse()
                    for pos,(role,row) in enumerate(order):
                        key=(pair["id"],phase,block,pos)
                        if key in done:continue
                        if time.time()>deadline:v=dict(row,status="not_run_budget",message="predeclared paired timing wall budget exhausted")
                        else:v=execute(row,args.core,raw=False,prefix=f"timing-{pair['id']}-{phase}-{block}-{role}",expected_hash=pair.get(role+"_trajectory_sha256"))
                        expectedhash=pair.get(role+"_trajectory_sha256")
                        v["calibration_trajectory_equal"]=(v.get("trajectory_sha256")==expectedhash)
                        v.update({"pair_id":pair["id"],"target":pair["target"],"phase":phase,"block":block,"position":pos,"role":role,"pair_kind":pair["kind"]})
                        f.write(json.dumps(v,separators=(",",":"),allow_nan=False)+"\n");f.flush()
            print(json.dumps({"pair":pair["id"],"elapsed":time.monotonic()-start}),flush=True)
    dump(path.with_suffix(".receipt.json"),{"new_or_resumed":True,"wall_seconds":time.monotonic()-start,"binary_sha256":digest(BIN),"pairs":len(pairs),"warmups":3,"blocks":15,"core":args.core})
if __name__=="__main__":
    p=argparse.ArgumentParser();p.add_argument("phase",choices=["calibrate","replay","auth"]);p.add_argument("--hours",type=float,default=3);p.add_argument("--core",type=int,default=0);p.add_argument("--pairs");p.add_argument("--output");p.add_argument("--output-dir");p.add_argument("--allow-rebuilt-binary",action="store_true");a=p.parse_args()
    if a.output_dir:
        DIR=pathlib.Path(a.output_dir).resolve();DIR.relative_to(ROOT);DIR.mkdir(parents=True,exist_ok=True)
    if a.phase=="calibrate":calibrate(a)
    elif a.phase=="replay":replay(a)
    else:dump(DIR/"SOURCE_PINS.json",auth())
