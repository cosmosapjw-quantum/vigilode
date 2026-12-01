"""Typed observations, matched-error gate, append-only per-node evidence."""
import hashlib,json,math,statistics
from fractions import Fraction
from pathlib import Path

def canonical(x):return json.dumps(x,sort_keys=True,separators=(",",":"),ensure_ascii=False,allow_nan=False).encode()
def identity(x):return hashlib.sha256(canonical(x)).hexdigest()
def sha_file(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def positive(x):return isinstance(x,(int,float)) and not isinstance(x,bool) and math.isfinite(x) and x>0
def nonnegative(x):return isinstance(x,(int,float)) and not isinstance(x,bool) and math.isfinite(x) and x>=0

CONTEXT=("scope","case","target","reference","host","profile","threads","output","baseline_id","metric")
WORK=("jvp_calls","rhs_calls","preconditioner_apps","linear_iterations","accepted_steps","rejected_steps","jacobian_builds","newton_iterations","peak_bytes","allocation_count","depth_median","depth_p95","fallback_fraction")
STATUSES=("success","typed_failure","unsupported","timeout","oom","reference_unavailable","not_run","implementation_failure","numerical_failure","permission_denied")

def error_band(e,d,target):
    if not (nonnegative(e) and nonnegative(d) and positive(target)):return None
    e,d,target=map(Fraction,(e,d,target))
    if d>target/100 or e+d>target:return None
    return (max(Fraction(0),e-d),e+d)

def match_curves(a,b,target,ratio_limit=1.25):
    """Choose an error match without consulting timings, preserving unmatched rows."""
    if not positive(ratio_limit) or ratio_limit<1:raise ValueError("ratio limit")
    matches=[]
    for x in a:
        for y in b:
            if x.get("status")!="success" or y.get("status")!="success":continue
            ax=error_band(x.get("error"),x.get("proxy"),target)
            bx=error_band(y.get("error"),y.get("proxy"),target)
            if ax is None or bx is None:continue
            lo=min(ax[0],bx[0]);hi=max(ax[1],bx[1])
            if lo>0 and hi/lo<=Fraction(ratio_limit):
                matches.append((-lo,hi/lo,str(x["id"]),str(y["id"]),x,y))
    if not matches:return {"status":"UNMATCHED","candidate_rows":len(a),"baseline_rows":len(b)}
    q=min(matches,key=lambda t:t[:4])
    return {"status":"MATCHED","candidate":q[4]["id"],"baseline":q[5]["id"],"error_ratio_upper":float(q[1])}

def evaluate(r):
    """A per-case actual paired observation. No universal scientific PASS."""
    c=r["context"]
    if set(c)!=set(CONTEXT) or not positive(c["target"]) or c["metric"] not in ("wall","cpu"):
        raise ValueError("invalid context")
    if not isinstance(c["threads"],int) or c["threads"]<=0:raise ValueError("threads")
    if r["split"] not in ("train","holdout","historical","diagnostic"):raise ValueError("split")
    for k in ("recipe_id","implementation","baseline_implementation","source_commit","binary_sha256","evidence_path","evidence_sha256"):
        if not isinstance(r.get(k),str) or not r[k]:raise ValueError("missing "+k)
    for k,n in (("source_commit",40),("binary_sha256",64),("evidence_sha256",64)):
        if len(r[k])!=n or any(ch not in "0123456789abcdef" for ch in r[k]):raise ValueError("invalid "+k)
    a,b=r["candidate"],r["baseline"]
    if any(x.get("status") not in STATUSES for x in (a,b)):raise ValueError("status")
    for arm in (a,b):
        if not isinstance(arm.get("work",{}),dict):raise ValueError("work vector")
        for k,v in arm.get("work",{}).items():
            if v is not None and not nonnegative(v):raise ValueError("invalid work "+k)
    out={"context":c,"recipe_id":r["recipe_id"],"implementation":r["implementation"],
         "baseline_implementation":r["baseline_implementation"],"split":r["split"],
         "eligible_learning":False,"work":{"candidate":a.get("work",{}),"baseline":b.get("work",{})}}
    if a["status"]!="success" or b["status"]!="success":
        statuses=[a["status"],b["status"]]
        category="FAILURE" if any(z in ("implementation_failure","numerical_failure") for z in statuses) else "REFUSED" if "typed_failure" in statuses else "CENSORED"
        out.update(status=category,statuses=statuses);return out
    if not all(x.get("output_complete") is True and x.get("permission_ok") is True and x.get("semantics_ok") is True for x in (a,b)):
        out.update(status="INVALID_CONTRACT");return out
    # Per-arm metadata must equal the common frozen comparison context;
    # callers must bind this to real run evidence. No cross-host pooling.
    if a.get("comparison_context")!=c or b.get("comparison_context")!=c:
        out.update(status="CONTEXT_MISMATCH");return out
    m=match_curves([{"id":"c",**a}],[{"id":"b",**b}],c["target"])
    if m["status"]!="MATCHED":
        out.update(status="UNMATCHED");return out
    pairs=r.get("paired_times",[])
    if not pairs or any(not positive(z.get("candidate")) or not positive(z.get("baseline")) for z in pairs):
        out.update(status="MISSING_TIMING");return out
    logs=[math.log(z["baseline"]/z["candidate"]) for z in pairs]
    # Descriptive paired distribution, not a confidence interval.
    out.update(status="MATCHED",error_ratio_upper=m["error_ratio_upper"],n_pairs=len(logs),
               median_log_speedup=statistics.median(logs),min_log_speedup=min(logs),max_log_speedup=max(logs),
               median_speedup=math.exp(statistics.median(logs)),candidate_error_upper=a["error"]+a["proxy"],baseline_error_upper=b["error"]+b["proxy"],eligible_learning=r["split"]=="train")
    for key in WORK:
        if key in a.get("work",{}) and key in b.get("work",{}):
            aa,bb=a["work"][key],b["work"][key]
            if aa is not None and not nonnegative(aa):raise ValueError("invalid candidate work "+key)
            if bb is not None and not nonnegative(bb):raise ValueError("invalid baseline work "+key)
    return out

def append_record(path,r,root):
    """Single owner per journal; verify evidence bytes and refuse duplicates."""
    path=Path(path);root=Path(root).resolve();ev=(root/r["evidence_path"]).resolve()
    if not ev.is_relative_to(root) or not ev.is_file() or sha_file(ev)!=r["evidence_sha256"]:
        raise ValueError("evidence file identity mismatch")
    v=evaluate(r);key=identity({k:r[k] for k in ("context","recipe_id","implementation","baseline_implementation","source_commit","binary_sha256","evidence_sha256")})
    # Exclusive advisory lock on local Linux; each worker has its own ledger.
    import fcntl
    path.parent.mkdir(parents=True,exist_ok=True)
    with path.open("a+",encoding="utf-8") as f:
        fcntl.flock(f,fcntl.LOCK_EX);f.seek(0)
        prior=[json.loads(s) for s in f if s.strip()]
        if any(x["observation_id"]==key for x in prior):
            raise ValueError("duplicate observation")
        f.seek(0,2);f.write(canonical({"observation_id":key,"record":r,"evaluation":v}).decode()+"\n")
        f.flush()
        import os
        os.fsync(f.fileno())
    return {"observation_id":key,**v}

def read_ledger(path):
    p=Path(path)
    rows=[json.loads(s) for s in p.read_text().splitlines() if s.strip()] if p.exists() else []
    seen=set()
    for row in rows:
        key=row["observation_id"]
        r=row["record"]
        expected=identity({k:r[k] for k in ("context","recipe_id","implementation","baseline_implementation","source_commit","binary_sha256","evidence_sha256")})
        if key!=expected or key in seen or row["evaluation"]!=evaluate(r):raise ValueError("invalid ledger replay")
        seen.add(key)
    return rows

def opportunity(phase_seconds):
    """Time-only descriptive Amdahl diagnostic; allocation is independent."""
    if not phase_seconds or any(not nonnegative(x) for x in phase_seconds.values()) or sum(phase_seconds.values())<=0:raise ValueError("phase time")
    total=sum(phase_seconds.values())
    return {k:{"time_share":v/total,"ideal_fixed_remainder_speedup":None if v==total else total/(total-v)} for k,v in phase_seconds.items()}
