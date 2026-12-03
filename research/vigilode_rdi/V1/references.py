#!/usr/bin/env python3
"""Finite independent reference ladder. Each solver call is a separate capped process."""
from pathlib import Path
import argparse, datetime, hashlib, json, os, platform, resource, subprocess, sys, time, traceback
import numpy as np
import scipy
from scipy.integrate import solve_ivp
from models import HERE, ROOT, HIST_IDS, checksum, model, rel

def save_json(p,obj): p.write_text(json.dumps(obj,indent=2,allow_nan=False)+"\n")
def stem(cid,method,tol):return f"{cid}_{method}_{tol:.0e}"
def worker(cid,method,tol):
    started=time.perf_counter();m=model(cid)
    n0=m.y0.copy()
    sol=solve_ivp(m.rhs,(0,m.T),n0,method=method,rtol=tol,atol=.01*tol,jac=m.jac,t_eval=m.times)
    ok=bool(sol.success and sol.y.shape==(m.n,len(m.times)) and np.all(np.isfinite(sol.y)) and np.array_equal(sol.t,m.times))
    out={"case":cid,"method":method,"rtol":tol,"atol":tol*.01,"status":"COMPLETE" if ok else "SOLVER_FAILURE","message":sol.message,"nfev":int(sol.nfev),"njev":int(sol.njev),"nlu":int(sol.nlu),"wall_seconds":time.perf_counter()-started,"maxrss_kib":resource.getrusage(resource.RUSAGE_SELF).ru_maxrss,"n":m.n,"T":m.T,"initial_source":"native fixture" if (HERE/"fixtures"/(cid+".json")).exists() else "independently constructed represented binary64","initial_sha256":hashlib.sha256(n0.tobytes()).hexdigest(),"times":sol.t.tolist()}
    arr=HERE/"refs"/(stem(cid,method,tol)+".npz")
    np.savez_compressed(arr,times=sol.t,states=sol.y.T,y0=n0)
    out["array_file"]=str(arr.relative_to(HERE));out["array_sha256"]=checksum(arr)
    save_json(arr.with_suffix(".json"),out)
    print(json.dumps(out),flush=True)
    return 0 if ok else 2

def run(cids,phase):
    records=[];env=os.environ.copy()
    env.update(PYTHONDONTWRITEBYTECODE="1",OPENBLAS_NUM_THREADS="1",OMP_NUM_THREADS="1",MKL_NUM_THREADS="1")
    tols=[2e-11] if phase=="coarse" else ([3e-14] if phase=="tight" else [2e-11,3e-14])
    for cid in cids:
        for method in ["Radau","BDF"]:
            for tol in tols:
                out=HERE/"refs"/(stem(cid,method,tol)+".json")
                if out.exists():
                    records.append(json.loads(out.read_text()));print("REUSE",cid,method,tol,flush=True);continue
                command=["taskset","-c","2","prlimit","--as=8589934592:8589934592","timeout","300s",sys.executable,str(Path(__file__)),"worker",cid,method,str(tol)]
                print("RUN",cid,method,tol,flush=True)
                started=time.perf_counter()
                try:p=subprocess.run(command,env=env,capture_output=True,text=True,timeout=305)
                except subprocess.TimeoutExpired as exc:
                    p=type("Result",(),{"returncode":124,"stdout":exc.stdout or "","stderr":exc.stderr or ""})()
                log=HERE/"logs"/(stem(cid,method,tol)+".log")
                log.write_text(str(p.stdout)+"\n"+str(p.stderr))
                if out.exists():r=json.loads(out.read_text())
                else:
                    r={"case":cid,"method":method,"rtol":tol,"status":"WALL_CAP" if p.returncode==124 else "PROCESS_FAILURE","exit_code":p.returncode,"wall_seconds":time.perf_counter()-started,"log":str(log.relative_to(HERE))}
                    save_json(out,r)
                r["command"]=command;r["exit_code"]=p.returncode;save_json(out,r);records.append(r)
                print("DONE",cid,method,tol,r["status"],r["wall_seconds"],flush=True)
    assemble()
    return 0

def assemble():
    out={};expected=[f"H{i:02}" for i in range(1,11)]+HIST_IDS
    for cid in expected:
        paths=list((HERE/"refs").glob(cid+"_*.json"))
        if not paths:continue
        records=[json.loads(p.read_text()) for p in paths]
        try:m=model(cid)
        except FileNotFoundError:continue
        tight={r["method"]:r for r in records if r.get("rtol")==3e-14 and r["status"]=="COMPLETE"}
        r={"case":cid,"n":m.n,"T":m.T,"times":m.times.tolist(),"records":records,"status":"INCOMPLETE_REFERENCE","reference_proxy":None,"source":m.source}
        if len(tight)==2:
            a=np.load(HERE/tight["Radau"]["array_file"]);b=np.load(HERE/tight["BDF"]["array_file"])
            if not(np.array_equal(a["times"],m.times) and np.array_equal(b["times"],m.times)):raise ValueError("reference clock")
            if not(np.array_equal(a["y0"],m.y0) and np.array_equal(b["y0"],m.y0)):
                r["status"]="INPUT_IDENTITY_MISMATCH"
            else:
                ref=m.exact(m.times) if m.exact is not None else a["states"]
                d=max(rel(a["states"],b["states"]),rel(a["states"],ref),rel(b["states"],ref))
                coarse={}
                for row in records:
                    if row.get("rtol")==2e-11 and row["status"]=="COMPLETE":
                        v=np.load(HERE/row["array_file"])
                        coarse[row["method"]]={"coarse_tight_difference":rel(v["states"],a["states"] if row["method"]=="Radau" else b["states"]),"same_initial":bool(np.array_equal(v["y0"],m.y0))}
                r.update(status="COMPLETE",reference_proxy=d,states=ref.tolist(),initial=m.y0.tolist(),reference_kind="matrix exponential crosschecked Radau/BDF" if m.exact is not None else "tight Radau crosschecked tight BDF",coarse_tight=coarse,reference_proxy_kind="empirical independent tight disagreement, not certified enclosure",targets_proxy_valid={str(t):d<=t*.01 for t in [1e-4,1e-6,1e-8]})
        out[cid]=r
    save_json(HERE/"REFERENCES.json",{"schema":"RDI-V1-references-v1","cases":out,"python":platform.python_version(),"numpy":np.__version__,"scipy":scipy.__version__,"source_sha256":{p:checksum(HERE/p) for p in ["models.py","references.py","PLAN.json"]}})
    print("ASSEMBLED",{k:v["status"] for k,v in out.items()},flush=True)

if __name__=="__main__":
    parser=argparse.ArgumentParser();parser.add_argument("action",choices=["worker","run","assemble"]);parser.add_argument("args",nargs="*");a=parser.parse_args()
    if a.action=="worker":sys.exit(worker(a.args[0],a.args[1],float(a.args[2])))
    if a.action=="run":sys.exit(run(a.args[0].split(","),a.args[1] if len(a.args)>1 else "all"))
    assemble()
