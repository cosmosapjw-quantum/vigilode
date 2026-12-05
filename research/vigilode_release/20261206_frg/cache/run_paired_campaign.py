#!/usr/bin/env python3
"""Frozen five-block cache campaign with immutable raw outputs."""
import datetime, hashlib, json, os, pathlib, signal, subprocess, time
ROOT = pathlib.Path(__file__).resolve().parents[4]
BASE = pathlib.Path("/home/cosmosapjw/vigilode-preserved/20261206-frg-release")
FOLDER = pathlib.Path(__file__).resolve().parent/"raw"
FOLDER.mkdir(exist_ok=True)
OUT = FOLDER/"CAMPAIGN.json"
assert not OUT.exists(), "campaign output already exists"
plan= json.loads((ROOT/"research/vigilode_release/20261206_frg/BENCHMARK_PLAN.json").read_text())
identity=json.loads((BASE/"binaries"/"BINARY_IDENTITY.json").read_text())
env=os.environ.copy()
env.update(RAYON_NUM_THREADS="1",OMP_NUM_THREADS="1",OPENBLAS_NUM_THREADS="1",MKL_NUM_THREADS="1")
def sha(p):return hashlib.sha256(pathlib.Path(p).read_bytes()).hexdigest()
runs=[]
start=time.monotonic()
campaign=dict(schema="vigilode.cache-five-block-campaign.v1",date_utc=datetime.datetime.now(datetime.timezone.utc).isoformat(),plan_sha256=sha(ROOT/"research/vigilode_release/20261206_frg/BENCHMARK_PLAN.json"),binary_identity=identity,runs=runs,scope="diagnostic_only",whole_campaign_budget_seconds=300)
def save(): OUT.write_text(json.dumps(campaign,indent=2)+"\n")
def run(label,arm,iterations,alloc=False):
    remaining=300-(time.monotonic()-start)
    if remaining<=0: raise TimeoutError("whole campaign resource bound")
    binary=BASE/"binaries"/(arm+("_alloc" if alloc else ""))
    assert sha(binary)==identity[binary.name]["sha256"]
    output=FOLDER/(label+".json")
    command=[str(binary),"--label",label,"--iterations",str(iterations),"--out",str(output)]
    assert not output.exists()
    clock=time.monotonic()
    with (FOLDER/(label+".stdout.log")).open("xb") as out,(FOLDER/(label+".stderr.log")).open("xb") as err:
        proc=subprocess.Popen(command,cwd=ROOT,env=env,stdout=out,stderr=err,start_new_session=True)
        timed_out=False
        try:code=proc.wait(timeout=min(20,remaining))
        except subprocess.TimeoutExpired:
            timed_out=True;os.killpg(proc.pid,signal.SIGTERM)
            try:code=proc.wait(timeout=2)
            except subprocess.TimeoutExpired:os.killpg(proc.pid,signal.SIGKILL);code=proc.wait(timeout=2)
    row=dict(label=label,arm=arm,allocator_instrumented=alloc,argv=command,exit_code=code,timed_out=timed_out,process_wall_seconds=time.monotonic()-clock)
    if output.exists():
        row.update(output=str(output.relative_to(ROOT)),output_sha256=sha(output),output_bytes=output.stat().st_size)
        data=json.loads(output.read_text())
        row.update(records=len(data["records"]),all_complete=data.get("all_complete"))
    runs.append(row);save();print(json.dumps(row),flush=True)
    if code!=0 or timed_out or not row.get("all_complete"): raise RuntimeError("campaign arm failed; preserved")
try:
    for arm in ["baseline","candidate"]:run("warmup_"+arm,arm,1)
    for block,order in enumerate(plan["blocks"],1):
        for letter in order:
            arm="baseline" if letter=="A" else "candidate"
            run(f"block{block:02d}_"+arm,arm,3)
    for arm in ["baseline","candidate"]:run("allocation_"+arm,arm,1,True)
    campaign["status"]="COMPLETE"
except Exception as exc:
    campaign["status"]="FAILED_OR_INCOMPLETE";campaign["failure"]=repr(exc)
finally:
    campaign["total_wall_seconds"]=time.monotonic()-start;save()
if campaign["status"]!="COMPLETE":raise SystemExit(1)
