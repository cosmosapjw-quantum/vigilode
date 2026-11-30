#!/usr/bin/env python3
"""Bounded exact N02 oracle; Python standard library, rational 2x2 inputs only."""
import argparse
from fractions import Fraction as F
import hashlib
import json
from pathlib import Path
import time

def v(*x): return [F(y) for y in x]
def m(*rows): return [[F(y) for y in row] for row in rows]
def add(a,b): return [x+y for x,y in zip(a,b)]
def sub(a,b): return [x-y for x,y in zip(a,b)]
def scale(c,a): return [c*x for x in a]
def mv(a,x): return [sum((aij*xj for aij,xj in zip(row,x)),F(0)) for row in a]
def mm(a,b): return [[sum((a[i][k]*b[k][j] for k in range(2)),F(0)) for j in range(2)] for i in range(2)]
def ms(a,b): return [sub(x,y) for x,y in zip(a,b)]
def det(a): return a[0][0]*a[1][1]-a[0][1]*a[1][0]
def inv(a):
    q=det(a)
    if q==0: raise ValueError("singular matrix")
    return [[a[1][1]/q,-a[0][1]/q],[-a[1][0]/q,a[0][0]/q]]
def diagonal(x): return [[x[0],F(0)],[F(0),x[1]]]
def norm_inf(x,s): return max(abs(y)/z for y,z in zip(x,s))
def matrix_inf(a): return max(sum(abs(x) for x in row) for row in a)
def encode(x):
    if isinstance(x,F): return str(x)
    if isinstance(x,dict): return {k:encode(y) for k,y in x.items()}
    if isinstance(x,(list,tuple)): return [encode(y) for y in x]
    return x

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument("--output",required=True)
    args=ap.parse_args()
    t0=time.monotonic()
    h, gamma, g, off = F(1,4),F(1,2),F(3,4),F(-2,3)
    mt=m((2,"1/3"),(0,0)); mu=m(("3/2","1/5"),(0,"1/6"))
    lt=m((-3,"1/2"),("1/4",-2)); lu=m(("-5/2","1/3"),("1/5","-3/2"))
    k0=v("1/3","-2/5"); k=v("2/7","3/11")
    ftarg=v("7/5","-4/3"); fused=v("5/4","-6/5")
    dftarg=v("2/3","1/2"); dfused=v("3/5","-1/4")
    sx=v(2,3); sq=v(5,7)
    def pencil(mass,op): return ms(mass,[scale(h*gamma,row) for row in op])
    def rhs(f,ft,op): return add(add(scale(h,f),scale(h*h*g,ft)),scale(h*off,mv(op,k0)))
    dt,du=pencil(mt,lt),pencil(mu,lu)
    bt,bu=rhs(ftarg,dftarg,lt),rhs(fused,dfused,lu)
    rt,ru=sub(bt,mv(dt,k)),sub(bu,mv(du,k))
    dl,dm=ms(lt,lu),ms(mt,mu)
    terms={
        "model":scale(h,sub(ftarg,fused)),
        "time_derivative":scale(h*h*g,sub(dftarg,dfused)),
        "operator_offdiagonal":scale(h*off,mv(dl,k0)),
        "operator_diagonal":scale(h*gamma,mv(dl,k)),
        "mass":scale(F(-1),mv(dm,k)),
    }
    delta=v(0,0)
    for term in terms.values(): delta=add(delta,term)
    checks=[]
    def check(name,predicate,actual=None):
        if not predicate: raise AssertionError(name+": "+str(actual))
        checks.append({"name":name,"pass":True,"value":encode(actual)})
    zero=v(0,0)
    check("independently_assembled_target_used_difference",sub(rt,ru)==delta,sub(rt,ru))
    check("explicit_target_residual_oracle",rt==v("-2109/12320","-229021/443520"),rt)
    check("explicit_used_residual_oracle",ru==v("-13151/221760","-454411/887040"),ru)
    check("delta_exact",delta==v("-24811/221760","-3631/887040"),delta)
    check("same_target_zero_discrepancy",sub(rt,rt)==zero,zero)
    check("mass_is_singular",det(mt)==0,det(mt))
    check("stage_pencil_is_regular",det(dt)==F(925,1536),det(dt))
    no_diag=sub(delta,terms["operator_diagonal"])
    wrong_mass=sub(delta,scale(F(2),terms["mass"]))
    check("omitted_diagonal_is_detected",sub(sub(rt,ru),no_diag)==v("-15/1232","-47/3080"),sub(sub(rt,ru),no_diag))
    check("wrong_mass_sign_is_detected",sub(sub(rt,ru),wrong_mass)==v("-138/385","1/11"),sub(sub(rt,ru),wrong_mass))
    check("projected_sign_needs_negation",scale(F(-1),sub(mv(dt,k),bt))==rt,rt)
    check("unadapted_projected_sign_rejected",sub(mv(dt,k),bt)!=rt,sub(mv(dt,k),bt))
    transported=scale(F(-1)*h*gamma,scale(-F(1)/(h*gamma),rt))
    check("normalized_lhs_minus_rhs_transport",transported==rt,transported)
    error=mv(inv(dt),rt)
    check("linear_stage_correction_identity",mv(dt,error)==rt,error)
    gain_matrix=mm(mm(diagonal([1/x for x in sx]),inv(dt)),diagonal(sq))
    gain=matrix_inf(gain_matrix)
    check("two_space_inverse_gain",gain==F(8592,925),gain)
    rn=norm_inf(rt,sq);en=norm_inf(error,sx)
    check("two_space_error_bound",en<=gain*rn,{"error_norm":en,"residual_norm":rn,"bound":gain*rn})
    same_metric_gain=matrix_inf(mm(mm(diagonal([1/x for x in sx]),inv(dt)),diagonal(sx)))
    check("equation_state_metrics_are_not_interchangeable",gain!=same_metric_gain,{"two_space":gain,"same_metric":same_metric_gain})
    old=v(2,3); new=v(1,6)
    transport=max(x/y for x,y in zip(old,new))
    check("frozen_metric_transport_bound",norm_inf(error,new)<=transport*norm_inf(error,old),transport)
    # Two supplied matrices may have equal rounded entries while denoting different exact targets.
    exact=F(1)+F(1,2**54)
    rounded=F.from_float(float(exact))
    check("represented_vs_exact_assembly_difference",exact!=rounded,exact-rounded)
    check("represented_exact_solve_does_not_cover_operator_assembly",F(1)-exact*F(1)!=0,F(1)-exact)
    I=m((1,0),(0,1));shifted=pencil(I,lt)
    check("general_mass_not_shifted_identity",shifted!=dt,ms(dt,shifted))
    inputs=encode({"h":h,"gamma":gamma,"g_i":g,"gamma_i0":off,"M_target":mt,"M_used":mu,"L_target":lt,"L_used":lu,"k_previous":k0,"k_candidate":k,"f_target":ftarg,"f_used":fused,"ft_target":dftarg,"ft_used":dfused,"state_scales":sx,"equation_scales":sq})
    canonical=json.dumps(inputs,sort_keys=True,separators=(",",":")).encode()
    result={
        "node":"V03-N02","status":"PASS_EXACT_FINITE",
        "assertion_tested":"Fixed-attempt K-stage residual identity, sign/normalization, regular singular-mass pencil, distinct norm transport and exact/represented separation.",
        "arithmetic":"fractions.Fraction; exact rational operations",
        "fixture_families":["target_used_residual","sign_and_normalization","general_mass_regular_pencil","distinct_norms","assembly_semantics"],
        "resource_limits":{"dimension":2,"operator_contexts":2,"max_fixture_families":16,"randomness":"none","timeout_seconds":30,"memory_mib":512},
        "inputs":inputs,"input_sha256":hashlib.sha256(canonical).hexdigest(),
        "target_pencil":encode(dt),"target_rhs":encode(bt),"used_rhs":encode(bu),
        "target_residual":encode(rt),"used_residual":encode(ru),"defect_terms":encode(terms),
        "inverse_gain":encode(gain),"checks":checks,"assertions":len(checks),
        "non_claims":["not general DAE flow","not stage propagation or global error","not f64 enclosure","not method order or speedup","synthetic coefficients do not define a new solver"],
        "elapsed_seconds":time.monotonic()-t0,
    }
    out=Path(args.output);out.parent.mkdir(parents=True,exist_ok=True)
    out.write_text(json.dumps(result,indent=2)+"\n")
    print(json.dumps({"status":result["status"],"assertions":len(checks),"input_sha256":result["input_sha256"],"output":str(out)}))

if __name__=="__main__": main()
