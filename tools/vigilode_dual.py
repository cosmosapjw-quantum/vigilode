"""Small coordinator for the immutable finite graph; never executes a solver."""
from pathlib import Path,PurePosixPath
import argparse,copy,hashlib,json,subprocess,os,tempfile

ROOT=Path(__file__).resolve().parents[1]
IDS=("B0","A1","A2","A3","A4","G1","G2","G3","G4","Z1")
EDGES={("B0","A1"),("B0","G1"),("A1","A2"),("A2","A3"),("A3","A4"),("G1","G2"),("G2","G3"),("G3","G4"),("A4","Z1"),("G4","Z1")}
WAVES=[["B0"],["A1","G1"],["A2","G2"],["A3","G3"],["A4","G4"],["Z1"]]
OUTCOMES={"COMPLETED_POSITIVE_SCOPED","COMPLETED_NEGATIVE_SCOPED","COMPLETED_INCONCLUSIVE","BLOCKED_EXTERNAL"}
STAGES={f"{k}{j}" for k in ("R","C") for j in range(1,11)}
STAGE_STATUS={"DONE","REUSED","NOT_APPLICABLE","NOT_RUN","FAILED","BLOCKED"}
def need(x,msg):
    if not x:raise ValueError(msg)
def rd(p):return json.loads(Path(p).read_text())
def sha(b):return hashlib.sha256(b).hexdigest()
def git(*a):return subprocess.check_output(["git","-C",str(ROOT),*a],text=True).strip()
def blob(commit,path):return subprocess.check_output(["git","-C",str(ROOT),"show",commit+":"+path])
def safe(p):
    x=PurePosixPath(p)
    need(not x.is_absolute() and ".." not in x.parts and str(x)==p,"unsafe relative path")
    return ROOT/p
def read():
    ssot=rd(ROOT/"DUAL_SSOT.json")
    return ssot,rd(safe(ssot["dag"])),rd(safe(ssot["state"]))

def derive_state(state,dag):
    """Terminal outcomes release scheduling dependencies, not scientific authority."""
    s=copy.deepcopy(state);ns=s["nodes"]
    for n in dag["nodes"]:
        row=ns[n["id"]]
        if row["state"]=="TERMINAL":continue
        row["state"]="READY" if all(ns[d]["state"]=="TERMINAL" for d in n["depends_on"]) else "PENDING"
    ready=[n["id"] for n in dag["nodes"] if ns[n["id"]]["state"]=="READY"]
    s["ready_nodes"]=ready
    # Parallel recommendation contains at most one ready node per track.
    s["next_wave"]=list(ready)
    s["status"]="CLOSED" if all(x["state"]=="TERMINAL" for x in ns.values()) else "READY" if ready else "WAITING"
    return s

def validate_state(s,d):
    need(s["dag"]==d["id"] and set(s["nodes"])==set(IDS),"state ids")
    for n in d["nodes"]:
        x=s["nodes"][n["id"]]
        need(x["state"] in ("READY","PENDING","TERMINAL"),"invalid state")
        if x["state"]=="TERMINAL":
            need(x["outcome"] in OUTCOMES and isinstance(x["evidence_commit"],str) and len(x["evidence_commit"])==40,"terminal evidence required")
            need(set(x["ports"])==set(n["output_ports"]),"terminal ports")
            need(all(s["nodes"][a]["state"]=="TERMINAL" for a in n["depends_on"]),"premature completion")
        else:need(x["outcome"] is None and x["evidence_commit"] is None and x["ports"]=={},"nonterminal evidence")
    need(derive_state(s,d)==s,"incorrect readiness")

def validate_plan(check_sources=False,check_initial_harness=False):
    ssot,d,s=read();p=safe(ssot["plan_root"])
    for path,h in ssot["frozen_contract_sha256"].items():
        need(sha(safe(path).read_bytes())==h,"frozen contract changed: "+path)
    need(d["id"]=="VIGILODE-DUAL-v1.0" and d["frozen"] and not d["allow_new_nodes"],"graph authority")
    need(len(d["nodes"])==d["node_count"]==10 and {x["id"]for x in d["nodes"]}==set(IDS),"node count")
    need(len(d["edges"])==d["edge_count"]==10 and {(x["from"],x["to"])for x in d["edges"]}==EDGES,"edge lock")
    need(d["waves"]==WAVES and d["stage_count"]=={"R":100,"C":100},"wave/stage lock")
    seen=set();count=0
    for n in d["nodes"]:
        z=rd(p/n["contract"])
        need(z["id"]==n["id"] and z["depends_on"]==n["depends_on"] and z["output_ports"]==n["output_ports"] and z["limits"]==n["limits"],"node contract mismatch")
        need(set(z["depends_on"])<=seen,"cyclic/order")
        need({(a,z["id"])for a in z["depends_on"]}=={e for e in EDGES if e[1]==z["id"]},"dependency mismatch")
        need(len(z["output_ports"])==len(set(z["output_ports"])) and z["termination"],"ports/termination")
        for k in ("R","C"):
            st=z["stages"][k];need([v["id"]for v in st]==[f"{k}{i}"for i in range(1,11)],"stage ids")
            need(all(v["contract"] and v["sketch"] and v["evidence"]for v in st),"empty stage")
            md=(p/"nodes"/(z["id"]+".md")).read_text()
            need(all("### "+v["id"]+" "+v["contract"] in md for v in st),"render mismatch")
            count+=len(st)
        seen.add(z["id"])
    validate_state(s,d)
    c=rd(p/"CORPUS.json");need(len(c["A_holdout"]["rows"])==8 and len(c["G_holdout"]["rows"])==12,"population lock")
    checked=0
    if check_sources:
        lock=rd(p/"SOURCE_LOCK.json")
        for v in lock["sources"]:
            raw=blob(v["commit"],v["path"])
            need(sha(raw)==v["sha256"] and git("rev-parse",v["commit"]+":"+v["path"])==v["git_blob"],"source identity: "+v["path"])
            checked+=1
    if check_initial_harness:
        h=ssot["initial_harness"];m=safe(h["manifest"])
        need(sha(m.read_bytes())==h["manifest_sha256"],"initial harness manifest")
        for f,digest in rd(m)["files"].items():
            need(sha((m.parent/f).read_bytes())==digest,"initial harness source: "+f)
    return {"status":"PASS_PLAN_STRUCTURE_ONLY","nodes":10,"edges":10,"stage_contracts":count,"source_files_checked":checked,"initial_harness_checked":check_initial_harness,"ready_nodes":s["ready_nodes"],"terminal_nodes":sum(v["state"]=="TERMINAL"for v in s["nodes"].values()),"scientific_claim":"none"}

def apply_result(s,d,node,commit,result,read_blob):
    n=next(z for z in d["nodes"] if z["id"]==node)
    need(s["nodes"][node]["state"]=="READY","node is not ready")
    need(result["node"]==node and result["outcome"] in OUTCOMES,"result identity/outcome")
    expected={k:s["nodes"][k]["evidence_commit"]for k in n["depends_on"]}
    need(result["consumed_nodes"]==expected,"dependency evidence mismatch")
    for k in ("scope","claim_status","reason","next_action"):
        need(isinstance(result[k],str) and result[k].strip(),"empty "+k)
    need(isinstance(result["actual_commands"],list) and isinstance(result["resource_limits"],dict),"missing execution data")
    need(set(result["stages"])==STAGES,"stage summary incomplete")
    for k,v in result["stages"].items():
        need(v["status"] in STAGE_STATUS and isinstance(v["evidence"],str) and v["evidence"].strip() and isinstance(v["reason"],str),"invalid stage summary")
    ports=result["ports"];need(set(ports)==set(n["output_ports"]),"port mismatch")
    prefix="research/vigilode_dual/nodes/"+node+"/"
    for name,v in ports.items():
        if v["availability"]=="available":
            path=v["path"];safe(path);need(path.startswith(prefix),"port outside owned node")
            need(sha(read_blob(commit,path))==v["sha256"],"port hash mismatch: "+name)
        elif v["availability"]=="unavailable":
            need(isinstance(v["reason"],str) and v["reason"].strip(),"unavailable reason")
        else:raise ValueError("bad availability")
    t=copy.deepcopy(s)
    t["nodes"][node]={"state":"TERMINAL","outcome":result["outcome"],"evidence_commit":commit,"ports":ports}
    return derive_state(t,d)

def record(node,commit):
    validate_plan()
    ssot,d,s=read()
    need(git("branch","--show-current")==ssot["branch"],"coordinator branch only")
    need(not git("status","--porcelain"),"coordinator must be clean before record")
    ref="refs/heads/research/vigilode-dual-"+node.lower()+"-20261202"
    r=git("ls-remote","origin",ref).split()
    need(r==[commit,ref],"published node ref mismatch")
    need(blob(commit,"DUAL_SSOT.json")== (ROOT/"DUAL_SSOT.json").read_bytes(),"different plan identity")
    n=next(v for v in d["nodes"]if v["id"]==node)
    need(subprocess.run(["git","-C",str(ROOT),"merge-base","--is-ancestor",ssot["base_commit"],commit],capture_output=True).returncode==0,"wrong base ancestry")
    if node!="Z1":
        for dep in n["depends_on"]:
            c=s["nodes"][dep]["evidence_commit"]
            need(c is not None and subprocess.run(["git","-C",str(ROOT),"merge-base","--is-ancestor",c,commit],capture_output=True).returncode==0,"wrong predecessor ancestry")
    path="research/vigilode_dual/nodes/"+node+"/RESULT.json"
    result=json.loads(blob(commit,path))
    t=apply_result(s,d,node,commit,result,blob);validate_state(t,d)
    dst=safe(ssot["state"])
    # Coordinator only, atomic local replace. User/agent commits and pushes.
    fd,name=tempfile.mkstemp(prefix=".dual-state-",dir=dst.parent)
    try:
        with os.fdopen(fd,"w")as f:json.dump(t,f,indent=2,ensure_ascii=False);f.write("\n");f.flush();os.fsync(f.fileno())
        os.replace(name,dst)
    finally:
        if os.path.exists(name):os.unlink(name)
    return {"status":"RECORDED_TERMINAL_EVIDENCE_ONLY","node":node,"commit":commit,"outcome":result["outcome"],"ready_nodes":t["ready_nodes"],"no_automatic_execution":True}

def main():
    p=argparse.ArgumentParser();sub=p.add_subparsers(dest="cmd",required=True)
    sub.add_parser("status");v=sub.add_parser("validate");v.add_argument("--check-sources",action="store_true");v.add_argument("--check-initial-harness",action="store_true")
    r=sub.add_parser("record");r.add_argument("node",choices=IDS);r.add_argument("--commit",required=True)
    a=p.parse_args()
    if a.cmd=="status":
        validate_plan();ssot,d,s=read();x={"dag":d["id"],"branch":ssot["branch"],"status":s["status"],"ready_nodes":s["ready_nodes"],"next_wave":s["next_wave"],"nodes":s["nodes"]}
    elif a.cmd=="validate":x=validate_plan(a.check_sources,a.check_initial_harness)
    else:x=record(a.node,a.commit)
    print(json.dumps(x,indent=2,ensure_ascii=False))
if __name__=="__main__":main()
