"""Semantic checks on public development artifacts, no solver launches."""
from pathlib import Path
import csv
import hashlib
import json
import math
import re
import sys

D=Path(__file__).resolve().parent
def load(name):
    return json.loads((D/name).read_text())
def require(ok, msg):
    if not ok:
        raise ValueError(msg)

code=load("DAG.json")["code"]
sha=lambda b: hashlib.sha256(b).hexdigest()
def rows(run):
    return [{k:v for k,v in x.items() if k!="wall_seconds"} for x in run["raw"]["cases"]]
last=load("AS_final.json")
require([x["disposition"] for x in last]==["NUMERICAL_FAILURE","ADMITTED","ADMITTED","ADMITTED","UNBOUND"],"dispositions")
require(all(x["source_sha"]==code for x in last) and not last[4]["native_launched"], "native")
for i,n in enumerate([7,7,6,2]):
    x=last[i]
    require(x["native_launched"] and x["binary_sha"]==x["raw"]["binary_sha"],"hash")
    require(len(rows(x))==n and all(rows(x)==rows(load(p)[i]) for p in ("AS_smoke.json","AS_smoke_v3.json")),"drift")

r=list(csv.DictReader((D/"DAE.csv").open()))
require(len(r)==15 and [s["method"] for s in r]==[m for m in ("F02","F03_off","F03_on") for i in range(5)],"DAE methods")
for j in range(3):
    a=r[5*j:5*j+5]
    for i,s in enumerate(a):
        require(int(s["steps"])==20*2**i and int(s["solves"])==int(s["steps"])*(5 if j==2 else 4),"solve count")
        require(all(math.isfinite(float(v)) and float(v)>=0 for k,v in s.items() if k!="method"),"invalid DAE")
        if j==2:
            require(float(s["restart_constraint_peak"])<2e-15, "projection")
        elif j==1:
            require({**r[i],"method":"F03_off"}==s,"off ablation")
    order=math.log2(float(a[-2]["endpoint"])/float(a[-1]["endpoint"]))
    require(abs(order-(3 if j==2 else 2))<0.02,"observed order")
    cell=next(x for x in rows(last[int(j==2)]) if x["category"]=="index1_dae")
    require(float(a[2]["endpoint"])==cell["endpoint_error"] and float(a[2]["constraint_end"])==cell["constraint_defect"],"DAE cross-check")

h=load("H1.json")
native=h.pop("native_directed_interval")
require([r["passes"] for r in native["interval_reports"]]==[True,None,None,False,None],"interval status")
require([r["recipe_id"] for r in native["interval_reports"]]==[r["recipe_id"] for r in h["recipes"]],"recipe IDs")
require(h["eliminated_by_full_probes"]==h["survivors_under_scalar_main"] and len(h["eliminated_by_full_probes"])==4,"mutation")
if len(sys.argv)>1:
    other=json.load(sys.stdin)
    require(other.pop("native_directed_interval") is None and other==h,"H1 replay")

data=load("INDEPENDENT.json")
ep=(D/"endpoint.txt").read_text().splitlines()
require(len(ep)==3, "three endpoints")
for s in ep:
    obs,ref,tol=[float(x.split("=")[1]) for x in s.split()]
    require(tol==1e-9*max(abs(ref),1e-6) and abs(obs-ref)<=tol,"bound")
before=data["diag/run"]
require(abs(float(before["val"])-float(before["reference"]))>float(before["tolerance"]), "required red")
require(data["audit"]["status"]=="CHECKS_MATCH" and float(data["diag/after"]["val"])==float(ep[0].split()[0][9:]),"paired replay")
survey=list(map(json.loads,(D/"mass_after.jsonl").read_text().splitlines()))
for k,metric in [("plain_err","baseline_mse"),("err","candidate_mse")]:
    require(math.isclose(math.fsum(x[k]**2 for x in survey)/246,data["metrics246"][metric],rel_tol=1e-13),"MSE")
require(all(d[p]["same_excluding_time"] for d in load("MASS_REPEAT.json").values() for p in ("final","measure")),"mass repeats")
p=load("PRECISION_MEASUREMENT.json")
require(len(p["runs"])==4 and all(x["source_sha"]==code and len(rows(x))==24 for x in p["runs"].values()),"precision scope")
dev=load("PRECISION_DEV_TIMEOUT.json")
require(p["runs"].keys()==dev["runs"].keys() and all(x["disposition"]=="TIMEOUT" for x in dev["runs"].values()), "retain timeout")
tests=(D/"TESTS.txt").read_text()
for tag in ["dev","measurement"]:
    lines=tests.split("["+tag+"]\n")[1].split("\n[")[0]
    counts=re.findall(r"test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored;", lines)
    require(len(counts)==13 and [sum(map(int,c)) for c in zip(*counts)]==[82,0,1],"Rust "+tag)
require("5 passed; 1 failed" in tests, "red baseline")
print("Development evidence consistent. HOLD, P21 MAJOR, OQ-6 LOCKED.")
