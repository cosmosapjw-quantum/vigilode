#!/usr/bin/env python3
"""Export finite inputs, preserve changed-input references, execute fixed observations."""
from pathlib import Path
import argparse, datetime, hashlib, json, os, shutil, subprocess, sys, time
import numpy as np
from models import HERE, HIST_IDS, model, checksum, rel
from checks import observe
DEFAULT_BIN="/home/cosmosapjw/.cargo-targets/vigilode-rdi-v2-20261203/measurement/examples/rdi_validation"
def dump(p,d):p.write_text(json.dumps(d,indent=2,allow_nan=False)+"\n")
def call(binary,args):
    command=["taskset","-c","3","prlimit","--as=8589934592:8589934592","timeout","300s",binary]+args
    env=os.environ.copy();env.update(OPENBLAS_NUM_THREADS="1",OMP_NUM_THREADS="1",RAYON_NUM_THREADS="1")
    start=time.perf_counter()
    p=subprocess.run(command,env=env,capture_output=True,text=True,timeout=305)
    try:row=json.loads(p.stdout)
    except json.JSONDecodeError:row={"status":"WALL_CAP" if p.returncode==124 else "PROCESS_FAILURE","raw_stdout":p.stdout,"raw_stderr":p.stderr}
    row["execution"]={"command":command,"exit_code":p.returncode,"process_wall_seconds":time.perf_counter()-start,"binary_sha256":checksum(binary)}
    return row
def fixtures(binary):
    cases=[f"H{i:02}" for i in range(1,11)]+HIST_IDS+["H05EXACT","H05HL"]
    for cid in cases:
        row=call(binary,["fixture",cid,"512"])
        if "y0" not in row:raise RuntimeError(row)
        dump(HERE/"fixtures"/(cid+".json"),row)
        print("FIXTURE",cid,row["n"],flush=True)
    # Retain old independently represented inputs as actual prior evidence.
    for cid in cases:
        for p in sorted((HERE/"refs").glob(cid+"_*.json")):
            row=json.loads(p.read_text())
            if row.get("status")!="COMPLETE":continue
            arr=HERE/row["array_file"];y0=np.load(arr)["y0"]
            exact_native=np.array(json.loads((HERE/"fixtures"/(cid+".json")).read_text())["y0"])
            if not np.array_equal(y0,exact_native):
                dest=HERE/"refs"/"pre_fixture";dest.mkdir(exist_ok=True)
                delta={"case":cid,"max_initial_abs_difference":float(np.max(np.abs(y0-exact_native))),"reason":"native represented initial vector now available; repeat changed-input reference, historical run preserved","old_record":p.name,"old_array":arr.name}
                dump(dest/(p.stem+"_input_change.json"),delta)
                shutil.move(str(p),dest/p.name);shutil.move(str(arr),dest/arr.name)
                print("INPUT_CHANGE",cid,delta["max_initial_abs_difference"],flush=True)
    singular=call(binary,["singular"]);dump(HERE/"SINGULAR_NATIVE.json",singular)
    print("SINGULAR",singular,flush=True)
def fixed(binary):
    refs=json.loads((HERE/"REFERENCES.json").read_text())["cases"];rows=[]
    for cid in ["H01","H02","H03","H04","H05EXACT","H05HL","H07"]:
        for steps in [8,16,32,64,128,256,512]:
            path=HERE/"fixed"/f"{cid}_{steps}.json";path.parent.mkdir(exist_ok=True)
            if path.exists():row=json.loads(path.read_text())
            else:
                row=call(binary,["solve",cid,"k1","1e-9",str(steps)])
                dump(path,row)
            if cid in ("H05EXACT","H05HL"):
                m=model(cid,nsteps=steps)
                initial=np.array(json.loads((HERE/"fixtures"/(cid+".json")).read_text())["y0"])
                states=m.exact(m.times);discrepancy=rel(initial,states[0]);states[0]=initial
                ref={"n":m.n,"T":m.T,"times":m.times.tolist(),"states":states.tolist(),"initial":initial.tolist(),"reference_proxy":max(64*np.finfo(float).eps,discrepancy),"status":"COMPLETE"}
            else:ref=refs[cid]
            checked=observe(row,ref)
            result={"case":cid,"steps":steps,"h":ref["T"]/steps,"native":{k:v for k,v in row.items() if k not in ["states","times"]},"science":checked,"raw_path":str(path.relative_to(HERE))}
            rows.append(result);print("FIXED",cid,steps,checked,flush=True)
    ladders={}
    for cid in sorted({r["case"] for r in rows}):
        rr=[r for r in rows if r["case"]==cid];slopes=[]
        for a,b in zip(rr,rr[1:]):
            q={"coarse_steps":a["steps"],"fine_steps":b["steps"]}
            for field in ["E_endpoint","E_dense_interior","E"]:
                if a["science"]["status"]==b["science"]["status"]=="VERIFIED":
                    ea=a["science"][field];eb=b["science"][field];floor=max(a["science"]["reference_proxy"],b["science"]["reference_proxy"],64*np.finfo(float).eps)
                    q[field]={"coarse_error":ea,"fine_error":eb,"slope":float(np.log2(ea/eb)) if ea>0 and eb>0 else None,"above_proxy_floor":min(ea,eb)>10*floor,"floor":floor}
            slopes.append(q)
        ladders[cid]=slopes
    dump(HERE/"FIXED_ANALYSIS.json",{"schema":"RDI-V1-fixed-v1","rows":rows,"ladders":ladders,"fixed_linear_solve_tolerance":"native integrate_fixed_steps_observed default fixed config; RTOL CLI does not tune fixed policy","binary_sha256":checksum(binary)})
def main():
    p=argparse.ArgumentParser();p.add_argument("action",choices=["fixtures","fixed"]);p.add_argument("--binary",default=DEFAULT_BIN);a=p.parse_args()
    globals()[a.action](a.binary)
if __name__=="__main__":main()
