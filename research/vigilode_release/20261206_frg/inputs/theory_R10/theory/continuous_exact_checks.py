#!/usr/bin/env python3
"""Exact polynomial certificates for two captured native C2 packets.

Run from project root through the predeclared Mathbox contract, or directly:
python theory/continuous_exact_checks.py --output theory/continuous_exact_run/evidence.json
No solver is rerun. Inputs are the captured represented polynomial and model.
"""
from __future__ import annotations
import argparse
from fractions import Fraction as Q
from math import comb, sqrt
from pathlib import Path
import hashlib
import itertools
import json
import struct

ROOT = Path(__file__).resolve().parents[1]


def trim(a):
    a = list(a)
    while len(a) > 1 and a[-1] == 0:
        a.pop()
    return a or [Q(0)]


def add(*args):
    a = [Q(0)] * max(map(len, args))
    for b in args:
        for i, x in enumerate(b):
            a[i] += x
    return trim(a)


def scale(a, c):
    return trim([c*x for x in a])


def mul(a, b):
    c = [Q(0)] * (len(a)+len(b)-1)
    for i, x in enumerate(a):
        for j, y in enumerate(b):
            c[i+j] += x*y
    return trim(c)


def derivative(a):
    return trim([i*a[i] for i in range(1, len(a))])


def evaluate(a, x):
    z = Q(0)
    for v in reversed(a):
        z = z*x+v
    return z


def restrict(a, lo, hi):
    width = hi-lo
    return trim([sum((a[j]*comb(j,k)*lo**(j-k)*width**k
                      for j in range(k,len(a))), Q(0))
                 for k in range(len(a))])


def bernstein(a, n=None):
    n = len(a)-1 if n is None else n
    assert n >= len(a)-1
    return [sum((a[j]*Q(comb(k,j),comb(n,j))
                 for j in range(min(k,len(a)-1)+1)),Q(0))
            for k in range(n+1)]


def split_bernstein(b, u=Q(1,2)):
    rows=[list(b)]
    while len(rows[-1])>1:
        old=rows[-1]
        rows.append([(1-u)*old[i]+u*old[i+1] for i in range(len(old)-1)])
    return [r[0] for r in rows], [r[-1] for r in reversed(rows)]


def bits(s):
    return Q.from_float(struct.unpack('>d',bytes.fromhex(s))[0])


def strings(x):
    if isinstance(x,Q): return f'{x.numerator}/{x.denominator}'
    if isinstance(x,(list,tuple)): return [strings(y) for y in x]
    if isinstance(x,dict): return {k:strings(v) for k,v in x.items()}
    return x


def dot(a,b):
    return sum((x*y for x,y in zip(a,b)),Q(0))


def matvec(a,v):
    return [dot(r,v) for r in a]


def normalize_bounds(y0,y1,e,d0,d1,de,atol,rtol):
    # This concrete implementation deliberately uses the theorem's simple
    # sufficient precondition, including positivity of every lower scale.
    assert len(y0)==len(y1)==len(e)==len(d0)==len(d1)==len(de)>0
    assert atol>0 and rtol>=0
    assert all(x>=0 for x in d0+d1+de)
    lo=hi=Q(0)
    scales=[]
    for a,b,z,da,db,dz in zip(y0,y1,e,d0,d1,de):
        sm=atol+rtol*max(max(abs(a)-da,Q(0)),max(abs(b)-db,Q(0)))
        sp=atol+rtol*max(abs(a)+da,abs(b)+db)
        assert sm>0
        lo+=(max(abs(z)-dz,Q(0))/sp)**2
        hi+=((abs(z)+dz)/sm)**2
        scales.append([sm,sp])
    lo/=len(e);hi/=len(e)
    decision='ACCEPT_CERTIFIED' if hi<=1 else 'REJECT_CERTIFIED' if lo>1 else 'UNDECIDED'
    return {'lower_squared':lo,'upper_squared':hi,'scales':scales,'decision':decision}


def native_certificate(nc, ec):
    name=nc['case'];dim=nc['dimension']; pb=nc['packet_bits']
    h=bits(pb['h']); t0=bits(pb['t_old']);tn=bits(pb['t_new'])
    assert h>0 and tn-t0==h and nc['native_gate']
    p=[[Q(s) for s in a] for a in ec['power_coefficients_ascending']]
    supplied=[[Q(s) for s in a] for a in ec['defect_coefficients_ascending']]
    initial=[bits(s) for s in pb['y0']];ending=[bits(s) for s in pb['y1']]
    A=[[Q.from_float(x) for x in row] for row in nc['model']['linear_matrix']]
    q=Q.from_float(nc['model']['quadratic']);qi=nc['model']['quadratic_component']
    assert len(p)==dim and nc['model']['autonomous']
    fp=[add(*[scale(p[j],A[i][j]) for j in range(dim)]) for i in range(dim)]
    fp[qi]=add(fp[qi],scale(mul(p[qi],p[qi]),q))
    D=[add(scale(derivative(p[i]),1/h),scale(fp[i],Q(-1))) for i in range(dim)]
    assert all(trim(a)==trim(b) for a,b in zip(D,supplied))
    assert all(evaluate(p[i],Q(0))==initial[i] and evaluate(p[i],Q(1))==ending[i] for i in range(dim))
    assert initial==[Q.from_float(x) for x in nc['model']['initial']]

    # On K=[-1,1]^d: df0/dy0=-2+y0<=-1; all other derivatives
    # equal A. This explicit model proof is tied to these exact fixtures.
    assert A[0][0]==-2 and q==Q(1,2) and qi==0
    M=[row[:] for row in A];M[0][0]=Q(-1)
    assert all(M[i][j]>=0 for i in range(dim) for j in range(dim) if i!=j)
    B=[[M[i][j] if i<j else Q(0) for j in range(dim)] for i in range(dim)]
    assert all(B[i][j]>=M[i][j] for i in range(dim) for j in range(dim))
    bD=[bernstein(a) for a in D]
    delta=[max(abs(x) for x in row) for row in bD]

    # Strict upper triangular B has B^d=0. Integrate its finite exponential
    # exactly to construct a degree-d positive radius from zero uncertainty.
    rho=[[Q(0)]*(dim+1) for _ in range(dim)]
    v=delta[:];factor=Q(1)
    for k in range(1,dim+1):
        factor*=h/Q(k)
        for i in range(dim):rho[i][k]=factor*v[i]
        v=matvec(B,v)
    assert all(x==0 for x in v)
    rho=[trim(a) for a in rho]
    BR=[add(*[scale(rho[j],B[i][j]) for j in range(dim)]) for i in range(dim)]
    assert all(add(scale(derivative(rho[i]),1/h),scale(BR[i],-1),[-delta[i]])==[0] for i in range(dim))

    barrier=[];margins=[];subdivision=[]
    for i in range(dim):
        base=add(scale(derivative(rho[i]),1/h),
                 scale(add(*[scale(rho[j],M[i][j]) for j in range(dim)]),-1))
        plus=bernstein(add(base,D[i]));minus=bernstein(add(base,scale(D[i],-1)))
        assert min(plus)>=0 and min(minus)>=0
        assert min(bernstein(rho[i]))>=0 and evaluate(rho[i],0)==0
        upper=bernstein(add([Q(1)],scale(p[i],-1),scale(rho[i],-1)))
        lower=bernstein(add([Q(1)],p[i],scale(rho[i],-1)))
        assert min(upper)>0 and min(lower)>0
        barrier.append({'plus_min':min(plus),'minus_min':min(minus),
                        'plus_coefficients':plus,'minus_coefficients':minus})
        margins.append(min(min(upper),min(lower)))

        # Independent subdivision algorithms and physical derivative scaling.
        halves=split_bernstein(bD[i])
        children=[]
        for j,(lo,hi) in enumerate([(Q(0),Q(1,2)),(Q(1,2),Q(1))]):
            child=restrict(D[i],lo,hi)
            assert bernstein(child,len(D[i])-1)==halves[j]
            assert min(halves[j])>=min(bD[i]) and max(halves[j])<=max(bD[i])
            pr=restrict(p[i],lo,hi)
            restricted_derivative=scale(derivative(pr),1/(h*(hi-lo)))
            original_derivative=restrict(scale(derivative(p[i]),1/h),lo,hi)
            assert restricted_derivative==original_derivative
            children.append(max(abs(x) for x in halves[j]))
        subdivision.append({'parent_abs_bound':delta[i],'half_abs_bounds':children})

    radii=[evaluate(a,Q(1)) for a in rho]
    atol,rtol=bits(pb['atol']),bits(pb['rtol'])
    scales=[atol+rtol*max(abs(a),abs(b)) for a,b in zip(initial,ending)]
    normalized_sq=sum(((r/s)**2 for r,s in zip(radii,scales)),Q(0))/dim
    # Positive coefficients make rho_i(theta)<=rho_i(1) for the whole slab.
    assert all(c>=0 for a in rho for c in a)

    samplebounds=[]
    for sm in nc['samples']:
        th=(bits(sm['time_bits'])-t0)/h
        assert 0<=th<=1 and sm['bitwise_equal']
        eps=[abs(evaluate(p[i],th)-bits(sm['returned_bits'][i])) for i in range(dim)]
        exactbound=[evaluate(rho[i],th)+eps[i] for i in range(dim)]
        sq=sum(((r/s)**2 for r,s in zip(exactbound,scales)),Q(0))/dim
        samplebounds.append({'theta':th,'evaluation_discrepancy':eps,
                             'true_solution_to_returned_bound':exactbound,
                             'frozen_normalized_bound_squared':sq})

    embedded=[bits(s) for s in pb['embedded_error']]
    wrms=normalize_bounds(initial,ending,embedded,[Q(0)]*dim,[Q(0)]*dim,[Q(0)]*dim,atol,rtol)
    assert wrms['decision']=='ACCEPT_CERTIFIED'
    native_err=bits(pb['accepted_wrms'])
    return {'case':name,'dimension':dim,'h':h,'comparison_matrix':M,
            'nonnegative_nilpotent_matrix':B,'polynomial_degree':max(map(len,p))-1,
            'residual_degrees':[len(a)-1 for a in D],'residual_absolute_bounds':delta,
            'rho_power_coefficients':rho,'rho_endpoint':radii,
            'minimum_box_margin':min(margins),'barrier_checks':barrier,
            'subdivision_checks':subdivision,'frozen_scales':scales,
            'frozen_normalized_true_error_upper_squared':normalized_sq,
            'frozen_normalized_true_error_upper_float':sqrt(float(normalized_sq)),
            'rho_endpoint_float':[float(x) for x in radii],
            'residual_absolute_bounds_float':[float(x) for x in delta],
            'sample_enclosures':samplebounds,
            'embedded_real_arithmetic_decision':wrms,
            'native_embedded_squared_rounding_difference':native_err*native_err-wrms['upper_squared'],
            'verified':'EXACT_RATIONAL_CONTINUOUS_CERTIFICATE',
            'scope':'Exact ODE versus represented p on whole slab; returned binary64 values at17 captured times only; not a deployed generic certifier.'}


def controls():
    # Power/Bernstein conversion and independent de Casteljau on a hand case.
    a=[Q(0),Q(1),Q(-1)]
    assert bernstein(a)==[0,Q(1,2),0]
    assert restrict(a,Q(0),Q(1,2))==[0,Q(1,2),Q(-1,4)]
    # Coefficient-first cancellation for p=t^2, f(t,y)=2t on [0,1].
    assert add(derivative([0,0,Q(1)]),[0,Q(-2)])==[0]
    assert [Q(-2),Q(2)]!=[0,0]  # separate interval subtraction is wider

    z=[Q(0)];e=[Q(99,100)];da=[Q(0)];db=[Q(1,10)]
    uncertain=normalize_bounds(z,[Q(1)],e,da,db,da,Q(1,10),Q(9,10))
    assert uncertain['decision']=='UNDECIDED'
    acc=normalize_bounds(z,[Q(1)],[Q(1,2)],da,db,[Q(1,100)],Q(1,10),Q(9,10))
    rej=normalize_bounds(z,[Q(1)],[Q(3,2)],da,db,[Q(1,100)],Q(1,10),Q(9,10))
    assert acc['decision']=='ACCEPT_CERTIFIED' and rej['decision']=='REJECT_CERTIFIED'
    same_num_before=Q(99,100)**2
    same_num_after=(Q(99,100)/Q(91,100))**2
    assert same_num_before<=1 and same_num_after>1
    # All27 corners/centers of a one-component interval model, no randomness.
    model=normalize_bounds([Q(1,10)],[Q(1)],[Q(99,100)],
                           [Q(1,10)],[Q(1,10)],[Q(1,100)],Q(1,10),Q(9,10))
    corner_count=0
    for i,j,k in itertools.product([-1,0,1],repeat=3):
        y0=Q(1,10)+i*Q(1,10);y1=Q(1)+j*Q(1,10);err=Q(99,100)+k*Q(1,100)
        exact=(err/(Q(1,10)+Q(9,10)*max(abs(y0),abs(y1))))**2
        assert model['lower_squared']<=exact<=model['upper_squared']
        corner_count+=1
    assert corner_count==27

    # Tiny finite catalogue: only radius-compatible paths are enumerated.
    first=[('A',Q(1),Q(2)),('B',Q(3),Q(1,2))]
    second=[('small',Q(1),Q(1)),('large',Q(100),Q(2))]
    feasible=[(c1+c2,a,b,r,cap) for a,c1,r in first for b,c2,cap in second if r<=cap]
    best=min(feasible,key=lambda z:z[0])
    assert best[:3]==(Q(4),'B','small') and len(feasible)==3
    assert first[0][2]>second[0][2]

    # Quantitative composition is checked with independent parenthesizations.
    def compose(g,f):return (g[0]*f[0],g[1]+g[0]*f[1])
    fs=[(Q(2),Q(1,3)),(Q(3),Q(1,5)),(Q(1,2),Q(1,7))]
    left=compose(fs[2],compose(fs[1],fs[0]))
    right=compose(compose(fs[2],fs[1]),fs[0])
    assert left==right
    return {'bernstein_hand_case':bernstein(a),'wrms_accept':acc,'wrms_reject':rej,
            'wrms_undecided':uncertain,'denominator_only_flip_squared':[same_num_before,same_num_after],
            'wrms_grid_cases':corner_count,'minplus_all_compatible_paths':feasible,
            'minplus_optimum':best,'composition_both_sides':list(left),
            'non_claim':'Finite controls support code and discriminate stated false implications; universal theorems rely on the written proofs.'}


def main():
    ap=argparse.ArgumentParser();ap.add_argument('--output',required=True);args=ap.parse_args()
    native=ROOT/'fixtures/c2_dense_export/native_export.json'
    exact=ROOT/'fixtures/c2_dense_export/EXACT_RECONSTRUCTION.json'
    ns=json.loads(native.read_text());es=json.loads(exact.read_text())
    assert len(ns['cases'])==len(es['cases'])==2
    controls_result=controls()
    cases=[]
    for nc,ec in zip(ns['cases'],es['cases']):
        assert nc['case']==ec['case']
        cases.append(native_certificate(nc,ec))
    out={'schema':'frg-vigilode-continuous-exact-1',
         'inputs_sha256':{str(p.relative_to(ROOT)):hashlib.sha256(p.read_bytes()).hexdigest() for p in [native,exact]},
         'arithmetic':'Python fractions.Fraction, exact rational operations; float summaries are display-only',
         'domain':'two fixed native C2 captured polynomials, scalar and3D; K=[-1,1]^d; identity mass; exact represented initial data',
         'cases':cases,'controls':controls_result,'status':'COMPLETED'}
    op=ROOT/args.output;op.parent.mkdir(parents=True,exist_ok=True)
    op.write_text(json.dumps(strings(out),indent=2)+'\n')
    print(json.dumps({'status':out['status'],'cases':[{k:c[k] for k in ['case','rho_endpoint_float','residual_absolute_bounds_float','frozen_normalized_true_error_upper_float']} for c in cases],
                      'controls':{'wrms_grid_cases':controls_result['wrms_grid_cases'],'minplus_optimum_cost':4},
                      'output':str(op),'sha256':hashlib.sha256(op.read_bytes()).hexdigest()},indent=2))


if __name__=='__main__':main()
