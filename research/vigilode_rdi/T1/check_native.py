"""Training comparator using exact manufactured solutions and global block LU."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import statistics

import mpmath as mp

HERE = Path(__file__).resolve().parent
F = mp.matrix([[-2,1],[0,-3]])
G = mp.matrix([[0,-1],[2,0]])
Y = mp.matrix([2,-1])

def q(s):
    from fractions import Fraction
    x=Fraction(s)
    return mp.mpf(x.numerator)/x.denominator

def reference(case,t):
    if case=="linear":
        return mp.expm(t*(F+G))*Y
    if case=="nonlinear":
        return mp.matrix([q("7/10")/(1+t*q("7/10")),q("1/2")/(1+t)])
    if case=="clock":
        return mp.matrix([1+t+t*t/4,q("1/2")-t/5+t*t*t/7])
    raise ValueError(case)

def minus_norm(y,z):
    return float(mp.norm(mp.matrix(y)-mp.matrix(z),mp.inf))

def trace_check(rows,actual):
    """Solve all stage equations at once, for the first inaccurate-W linear step."""
    h=q("1/8")
    w=mp.matrix([[q("-6/5"),q("7/10")],[q("-3/10"),q("-9/10")]])
    n=len(rows)
    system=mp.eye(2*n)
    rhs=mp.zeros(2*n,1)
    for i,row in enumerate(rows):
        p = F if row["color"]=="F" else G
        rhs[2*i:2*i+2,:]=h*p*Y
        for key,operator in [("a",p),("gamma",w)]:
            for j,value in row[key].items():
                j=int(j)
                system[2*i:2*i+2,2*j:2*j+2] -= h*q(value)*operator
    stages=mp.lu_solve(system,rhs)
    ref = [stages[2*i:2*i+2,:] for i in range(n)]
    assert len(actual["increments"])==n
    discrepancies=[minus_norm(g,e) for g,e in zip(actual["increments"],ref,strict=True)]
    hi,lo=[Y+sum((q(row[k])*s for row,s in zip(rows,ref,strict=True)),mp.zeros(2,1)) for k in ("b","low")]
    output={k:minus_norm(actual[k],v) for k,v in [("hi",hi),("lo",lo),("defect",hi-lo)]}
    assert max(discrepancies+list(output.values()))<1e-13
    return {"method":"independent 40x40 monolithic LU, 80 decimal places",
            "stage_gap_inf":max(discrepancies),"output_gap_inf":output}

def main():
    p=argparse.ArgumentParser()
    p.add_argument("--dir",type=Path,default=HERE)
    args=p.parse_args()
    mp.mp.dps=80
    source=args.dir/"NATIVE.json"
    run=json.loads(source.read_bytes())
    tab=json.loads((HERE/"TABLEAU_CANDIDATES.json").read_text())["selected"][0]
    assert run["id"]==tab["id"] and run["ark43_control_interval"]
    assert run["rodas_control_stages"]==8 and run["dopri_control_stages"]==7
    assert run["shift_factors_per_step"]==4
    checked=trace_check(tab["color_stages"],run["trace"])
    studies=[]
    for case in ("linear","nonlinear","clock"):
        exact=reference(case,mp.mpf(1))
        for mode in ("exact_state_j","independent_w","zero_w"):
            rows=[r for r in run["rows"] if r["case"]==case and r["mode"]==mode]
            assert [r["steps"] for r in rows]==[8,16,32,64,128]
            entry=dict(case=case, mode=mode,
                       max_residual=max(r["max_shift_residual_linf"] for r in rows))
            for k, expected in (("hi",4),("low",3)):
                errors=[minus_norm(r[k],exact) for r in rows]
                slopes=[float(mp.log(a/b,2)) for a,b in zip(errors,errors[1:])]
                # Empirical local-in-h ladder, intentionally measured away from binary64 floors.
                plateau=statistics.median(slopes[1:])
                assert abs(plateau-expected)<0.35,(case,mode,k,slopes)
                entry[k]=dict(errors=errors,slopes=slopes,median_last_three=plateau)
            studies.append(entry)
    assert len(run["rows"])==45
    measured=json.loads((args.dir/"TIMING.json").read_text())
    report=dict(status="PASS_SCOPED",input_sha256=sha256(source.read_bytes()).hexdigest(),
                exact_endpoints={c:[str(v) for v in reference(c,mp.mpf(1))] for c in ("linear","nonlinear","clock")},
                trace=checked,convergence=studies,
                median_step_ns=statistics.median(measured["ns_per_step"]),timing_scope=measured["scope"])
    (args.dir/"CHECK.json").write_text(json.dumps(report,indent=2)+"\n")
    print("T1",len(studies),"ladders; max stage gap",checked["stage_gap_inf"],
          "median step (ns)",report["median_step_ns"])

if __name__=="__main__":
    main()
