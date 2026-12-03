#!/usr/bin/env python3
"""Independent input, geometric, derivative and observation checks."""
import argparse, json, math
from pathlib import Path
import numpy as np
from scipy.linalg import expm, svdvals
from models import HERE, HIST_IDS, model, rel, checksum

def observe(row,ref):
    # No trusted solver-reported error or success-only shortcut.
    n=int(ref["n"]);times=np.array(ref["times"]);T=float(ref["T"])
    status=str(row.get("status","")).upper()
    if status not in ("COMPLETE","COMPLETED","SUCCESS","OK"):
        return {"status":"INCOMPLETE_NATIVE","reason":row.get("error",row.get("status"))}
    if "final_t" not in row:return {"status":"INVALID_OBSERVATION","reason":"missing final_t"}
    if not np.isfinite(row["final_t"]) or abs(float(row["final_t"])-T)>8*np.finfo(float).eps*max(1,T):
        return {"status":"INVALID_OBSERVATION","reason":"incomplete final time"}
    try:t=np.array(row["times"]);ys=np.array(row["states"],dtype=float)
    except (KeyError,ValueError,TypeError):return {"status":"INVALID_OBSERVATION","reason":"missing or irregular trajectory"}
    if t.shape!=times.shape or not np.array_equal(t,times):
        return {"status":"INVALID_OBSERVATION","reason":"requested output clock"}
    if ys.shape!=(len(times),n) or not np.all(np.isfinite(ys)):
        return {"status":"INVALID_OBSERVATION","reason":"missing or nonfinite states"}
    if ref.get("status")!="COMPLETE":return {"status":"MISSING_REFERENCE"}
    initial=np.array(ref.get("initial",ref["states"][0]))
    if not np.array_equal(ys[0],initial):
        return {"status":"INVALID_OBSERVATION","reason":"represented initial vector mismatch","initial_max_abs":float(np.max(np.abs(ys[0]-initial)))}
    if ref.get("status")!="COMPLETE":return {"status":"MISSING_REFERENCE"}
    rr=np.array(ref["states"]);proxy=float(ref["reference_proxy"])
    err=rel(ys,rr);dense=rel(ys[1:-1],rr[1:-1])
    endpoint=row.get("final_state",row.get("endpoint",ys[-1]))
    endpoint=np.asarray(endpoint,dtype=float)
    if endpoint.shape!=(n,) or not np.all(np.isfinite(endpoint)):
        return {"status":"INVALID_OBSERVATION","reason":"invalid endpoint"}
    return {"status":"VERIFIED","E":err,"E_dense_interior":dense,"E_endpoint":rel(endpoint,rr[-1]),"reference_proxy":proxy,"targets":{str(x):(err+proxy<=x and proxy<=.01*x) for x in [1e-4,1e-6,1e-8]},"output_count":len(times),"norm_floor":1e-30,"min_state":float(np.min(ys)),"max_state":float(np.max(ys))}

def observer_tests():
    ref={"n":2,"T":1.,"times":[0.,.5,1.],"states":[[1.,2.],[1.1,2.1],[1.2,2.2]],"initial":[1.,2.],"reference_proxy":1e-12,"status":"COMPLETE"}
    good={"status":"COMPLETE","final_t":1.,"times":ref["times"],"states":ref["states"]}
    tests={}
    assert observe(good,ref)["status"]=="VERIFIED";tests["valid_complete"]="PASS"
    for key,value in [
        ("truncated_states",{"states":good["states"][:-1]}),
        ("nan_state",{"states":[[1.,2.],[float("nan"),2.1],[1.2,2.2]]}),
        ("corrupt_clock",{"times":[0.,.5001,1.]}),
        ("false_success_final_time",{"final_t":.9}),
        ("solver_failure_with_full_array",{"status":"FAILURE"}),
        ("wrong_initial",{"states":[[1.+1e-15,2.],[1.1,2.1],[1.2,2.2]]}),
    ]:
        assert observe(dict(good,**value),ref)["status"]!="VERIFIED";tests[key]="PASS"
    nofinal={k:v for k,v in good.items() if k!="final_t"}
    assert observe(nofinal,ref)["status"]=="INVALID_OBSERVATION";tests["missing_final_time"]="PASS"
    tiny=dict(ref,states=[[1e-20,2e-20],[1e-20,2e-20],[1e-20,2e-20]],initial=[1e-20,2e-20])
    rr=dict(good,states=[[1e-20,2e-20],[2e-20,4e-20],[1e-20,2e-20]])
    assert abs(observe(rr,tiny)["E"]-1)<1e-14;tests["norm_floor_is_not_one"]="PASS"
    return tests

def equations(cids):
    rows=[]
    for cid in cids:
        m=model(cid);i=np.arange(m.n);t=.173*m.T;y=m.y0+.03*np.sin(i+1);v=np.cos(.37*(i+1))
        eps=2e-6
        finite=(m.rhs(t,y+eps*v)-m.rhs(t,y-eps*v))/(2*eps)
        analytic=m.jac(t,y)@v
        derivative_error=float(np.linalg.norm(finite-analytic)/max(np.linalg.norm(analytic),1e-30))
        row={"case":cid,"n":m.n,"jacobian_central_directional_relative_error":derivative_error,"jacobian_check_pass":derivative_error<2e-7,"full_split_relative_difference":rel(m.F(t,y)+m.G(t,y),m.rhs(t,y))}
        fixture=HERE/"fixtures"/(cid+".json")
        if fixture.exists():
            f=json.loads(fixture.read_text());d=f.get("diagnostic",f.get("diag",{}))
            # Native schema normalized by export script after exact original is retained.
            if d:
                pairs={"F":m.F(t,y),"G":m.G(t,y),"full":m.rhs(t,y),"Jv":analytic,"y":y,"v":v}
                row["native_parity"]={k:rel(np.array(d[k]),val) for k,val in pairs.items() if k in d}
                row["native_initial_exact"]=bool(np.array_equal(np.array(f["y0"]),m.y0))
                row["native_diagnostic_time"]=d.get("t")
        if cid in ("H07","H08","H09"):
            L=m.L
            row["diffusion"]={"max_row_sum_abs":float(np.max(np.abs(np.array(L.sum(axis=1))))),"max_column_sum_abs":float(np.max(np.abs(np.array(L.sum(axis=0))))),"symmetry_max_abs":float(np.max(np.abs((L-L.T).data))) if (L-L.T).nnz else 0.,"quadratic_form":float(v@(L@v)),"constant_action_max":float(np.max(np.abs(L@np.ones(m.n))))}
            rate={"H07":2.,"H08":1.2,"H09":.8}[cid]
            row["reaction_mass_balance_abs"]=float(abs(np.sum(m.rhs(t,y))-rate*np.sum(y*(1-y))))
            if cid=="H08":
                B=m.A+m.A.T
                row["advection_skew_max_abs"]=float(np.max(np.abs(B.data))) if B.nnz else 0.
        if cid=="H03":
            A=m.A.toarray();L=m.L.toarray();total=A+L
            ts=np.linspace(0,m.T,101)
            gains=np.array([svdvals(expm(total*x))[0] for x in ts])
            row["nonnormal"]={"commutator_frobenius":float(np.linalg.norm(L@A-A@L)),"max_sampled_semigroup_2norm":float(np.max(gains)),"time_at_sampled_max":float(ts[np.argmax(gains)]),"max_eigenvalue_real":float(np.max(np.real(np.linalg.eigvals(total)))),"sample_count":len(ts)}
        rows.append(row)
    return rows

if __name__=="__main__":
    p=argparse.ArgumentParser();p.add_argument("cases",nargs="?",default=",".join(f"H{i:02}" for i in range(1,11)));a=p.parse_args()
    result={"schema":"RDI-V1-checks-v1","observer_tests":observer_tests(),"equation_checks":equations(a.cases.split(",")),"source_sha256":{f:checksum(HERE/f) for f in ["models.py","checks.py"]}}
    (HERE/"CHECKS.json").write_text(json.dumps(result,indent=2,allow_nan=False)+"\n")
    print(json.dumps({"observer":result["observer_tests"],"equations":[{"case":r["case"],"jac":r["jacobian_central_directional_relative_error"]} for r in result["equation_checks"]]},indent=2))
