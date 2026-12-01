"""Necessary autonomous scalar checks for raw U form; exact rational inputs only.

Does not certify nonlinear/color-tree order, nonautonomous terms, A/L stability,
matrix amplification or implementation. The independent w variable represents
h times an approximate scalar linearization. For exact-J use w=z.
"""
from fractions import Fraction as Q
from math import factorial

def rational(x):
    if isinstance(x, (float, bool)) or not isinstance(x, (str, int, Q)):
        raise ValueError("exact rational string/integer required")
    return Q(x)

def tableau(t):
    a=[[rational(v) for v in row] for row in t["A"]]
    c=[[rational(v) for v in row] for row in t["C"]]
    b=[rational(v) for v in t["b_code"]]
    gamma=rational(t["gamma"]); n=len(b)
    if not (0<n<=16 and gamma>0 and len(a)==len(c)==n):
        raise ValueError("invalid stage shape or gamma")
    for rows in (a,c):
        if any(len(row)!=n or any(row[j]!=0 for j in range(i,n)) for i,row in enumerate(rows)):
            raise ValueError("strict lower triangular raw-U rows required")
    return a,c,b,gamma

def _add(a,b):
    v=dict(a)
    for k,x in b.items():v[k]=v.get(k,Q(0))+x
    return {k:x for k,x in v.items() if x}

def _scale(a,c):return {k:x*c for k,x in a.items() if x*c}

def _mul(a,b,p):
    out={}
    for (i,j),x in a.items():
        for (k,l),y in b.items():
            if i+j+k+l<=p:out[i+k,j+l]=out.get((i+k,j+l),Q(0))+x*y
    return {k:x for k,x in out.items() if x}

def screen(t,p=5,mode="W"):
    if not 1<=p<=8 or mode not in ("W","exact-J"):
        raise ValueError("unsupported exact scalar screen")
    a,c,b,g=tableau(t); n=len(b)
    inv={(0,k) if mode=="W" else (k,0):g**k for k in range(p+1)}
    z={(1,0):Q(1)};one={(0,0):Q(1)};U=[];depth=[]
    for i in range(n):
        y=dict(one);mix={}
        ds=[]
        for j in range(i):
            y=_add(y,_scale(U[j],a[i][j]))
            mix=_add(mix,_scale(U[j],c[i][j]))
            if a[i][j] or c[i][j]:ds.append(depth[j])
        U.append(_mul(_scale(_add(_mul(z,y,p),mix),g),inv,p))
        depth.append(1+max(ds,default=0))
    R=dict(one)
    for w,v in zip(b,U):R=_add(R,_scale(v,w))
    err=_add(R,{(i,0):-Q(1,factorial(i)) for i in range(p+1)})
    return {"kind":"necessary_scalar_order_only","mode":mode,"order_tested":p,
            "exact_scalar_conditions":not err,
            "defects":[{"z":i,"w":j,"coefficient":str(v)} for (i,j),v in sorted(err.items())],
            "stage_levels":depth,"critical_depth_all_stages":max(depth),
            "main_depth":max((d for d,w in zip(depth,b) if w),default=0),
            "nonlinear_order_proven":False,"stability_proven":False,
            "note":"Decimal strings are exact represented decimals, not proof of underlying rounded published coefficients."}

def upstream_scalar_check(t,p=5,mode="W"):
    """Independent polynomial arithmetic from authenticated upstream, loaded by caller."""
    from mathharness_general.poly_exact import Polynomial as P
    a,c,b,g=tableau(t);z=P.var("z");w=P.var("w") if mode=="W" else z
    one=P.const(1);zero=P.const(0)
    def trunc(x):return P({m:v for m,v in x.terms.items() if sum(k for _,k in m)<=p})
    inv=zero
    for k in range(p+1):inv=inv+(w**k).scale(g**k)
    U=[]
    for i in range(len(b)):
        y=one;mix=zero
        for j in range(i):
            y=y+U[j].scale(a[i][j]);mix=mix+U[j].scale(c[i][j])
        U.append(trunc((z*y+mix).scale(g)*inv))
    R=one
    for c0,u in zip(b,U):R=R+u.scale(c0)
    target=zero
    for k in range(p+1):target=target+(z**k).scale(Q(1,factorial(k)))
    error=trunc(R-target)
    defs=[]
    for m,c0 in error.terms.items():
        powers=dict(m);defs.append({"z":powers.get("z",0),"w":powers.get("w",0),"coefficient":str(c0)})
    result=screen(t,p,mode)
    assert sorted(defs,key=lambda x:(x["z"],x["w"]))==result["defects"]
    return {"upstream_crosscheck":"MATCH","result":result}
