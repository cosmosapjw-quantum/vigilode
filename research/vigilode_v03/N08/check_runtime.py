#!/usr/bin/env python3
"""Independent rational full-block method oracle; ODE exp via exact alternating sums."""
from fractions import Fraction as F
from pathlib import Path
import json,sys,hashlib,math
root=Path(__file__).resolve().parent
tab=root.parent/'N03/ACTUAL_TABLEAU.json'
def q(x):return F.from_float(float(x))
def interval(v):return tuple(q(x) for x in v)
checks=[]
def ck(name,ok):
    assert ok,name
    checks.append(name)
def covers(v,lo,hi=None):
    a,b=interval(v)
    return a<=lo and b>=(lo if hi is None else hi)
def poly(c,x):return c[0]*x*x+c[1]*x+c[2]
def exp_neg(x):
    assert 0<=x<=1
    t=F(1);s=t
    for i in range(1,42):
        t*=x/i;s+=(-1)**i*t
        if i==40:hi=s
    return s,hi
def scale_bounds(a,b,x):
    v=(a*x,b*x)
    return min(v),max(v)
def goal_bounds(lo,hi):
    # J(x)=x^2+2x, monotone on the positive scalar reference used here.
    assert lo>=0
    return lo*lo+2*lo,hi*hi+2*hi
def fmt(a,b):return [float(a),float(b)]
def solve(A,b):
    # Independent exact full dense Gaussian elimination, not the stage recurrence.
    R=[list(a)+[v] for a,v in zip(A,b)]
    n=len(R)
    for i in range(n):
        p=next(j for j in range(i,n) if R[j][i])
        R[i],R[p]=R[p],R[i]
        t=R[i][i];R[i]=[a/t for a in R[i]]
        for j in range(n):
            if j!=i:
                t=R[j][i];R[j]=[a-t*b for a,b in zip(R[j],R[i])]
    return [r[-1] for r in R]
t=json.loads(tab.read_text());alpha=[[q(x) for x in v] for v in t['alpha']]
gamma=[[q(x) for x in v] for v in t['gamma_matrix']];b=[q(x) for x in t['b']]
G=q(t['gamma']);S=len(b)
log=Path(sys.argv[1]);out=[]
raw=log.read_text().splitlines()
records=[json.loads(l.split('N08_NATIVE ',1)[1]) for l in raw if 'N08_NATIVE ' in l]
ck('native_records',len(records)==5)
for v in records:
    a=q(v['a']);h=q(v['h']);n=v['n'];g=v['numbers'];mode=g['reference']
    D=1-h*G*a
    A=[[D if i==j else (-h*a*(alpha[i][j]+gamma[i][j]) if j<i else F(0)) for j in range(S)] for i in range(S)]
    k=solve(A,[h*a]*S);mult=1+sum(bi*ki for bi,ki in zip(b,k))
    ref=q(v['initial_reference']);prev=q(v['initial_computed'])
    tau_abs=[];local_actual=[];stage_actual=[]
    for i,r in enumerate(v['records']):
        y=q(r['y']);yn=q(r['next']);kh=[q(x) for x in r['stages']]
        ck('grid_and_state',q(r['t'])==h*i and q(r['h'])==h and r['index']==i and y==prev)
        ck('multiplier',covers(r['method_multiplier'],mult))
        stage=sum(bi*(ki*y-khi) for bi,ki,khi in zip(b,k,kh))
        ass=y+sum(bi*khi for bi,khi in zip(b,kh))-yn
        ck('stage_containment',covers(r['stage'],stage))
        ck('assembly_containment',covers(r['assembly'],ass))
        ck('same_method_defect',stage+ass==mult*y-yn)
        stage_actual.append(float(stage))
        local_actual.append(float(mult*y-yn))
        if mode=='ExactOde':
            fl,fh=exp_neg(-a*h)
            tl,th=scale_bounds(fl-mult,fh-mult,y)
            ck('local_tau',covers(r['tau'],tl,th))
            tau_abs.append(max(abs(tl),abs(th)))
            el,eh=exp_neg(-a*h*i)
            zl,zh=scale_bounds(el,eh,ref)
            el,eh=exp_neg(-a*h*(i+1))
            nl,nh=scale_bounds(el,eh,ref)
            ck('tangent_flow',covers(g['steps'][i]['tangent'],fl,fh))
        else:
            ck('exact_stage_tau_zero',interval(r['tau'])==(F(0),F(0)))
            zl=zh=ref*mult**i;nl=nh=ref*mult**(i+1)
            ck('tangent_method',covers(g['steps'][i]['tangent'],mult))
        er=q(g['steps'][i]['before_radius']);en=q(g['steps'][i]['after_radius'])
        ck('forward_radius_before',max(abs(zl-y),abs(zh-y))<=er)
        ck('forward_radius_after',max(abs(nl-yn),abs(nh-yn))<=en)
        proposal=q(g['steps'][i]['proposal']);lam=[q(x) for x in g['dual']]
        ck('global_dual_residual',covers(g['steps'][i]['dual_residual'],proposal*lam[i+1]-lam[i]))
        prev=yn
    if mode=='ExactOde':
        el,eh=exp_neg(-a*h*n);yl,yh=scale_bounds(el,eh,ref)
    else:yl=yh=ref*mult**n
    gl,gh=goal_bounds(yl,yh)
    exact_computed=prev**2+2*prev;computed=q(g['computed_goal'])
    ck('terminal_evaluation',covers(g['terminal_evaluation'],exact_computed-computed))
    ck('ideal_goal',covers(g['ideal'],gl-exact_computed,gh-exact_computed))
    ck('evaluated_goal',covers(g['interval'],gl-computed,gh-computed))
    ck('forward_goal',max(abs(gl-computed),abs(gh-computed))<=q(g['forward_bound']))
    out.append({'reference':mode,'local_mode':v['mode'],'n':n,'h':v['h'],'initial_reference':v['initial_reference'],'initial_computed':v['initial_computed'],
        'method_multiplier_exact':str(mult),'method_multiplier_f64':float(mult),'goal_exact_or_bracket':fmt(gl-computed,gh-computed),
        'ideal_goal_exact_or_bracket':fmt(gl-exact_computed,gh-exact_computed),'actual_stage_defects':stage_actual,'actual_method_local_defects':local_actual,
        'max_tau_abs_upper':float(max(tau_abs,default=0)),'computed_terminal':v['numbers']['terminal'],'global_bound':g['interval'],'radius':g['radius'],
        'forward_bound':g['forward_bound'],'terminal_state_radius':g['state_radii'][-1],'work':g['work']})
maps=[json.loads(l.split('N08_MAP ',1)[1]) for l in raw if 'N08_MAP ' in l]
ck('map_records',len(maps)==2)
ex=json.loads((root/'EXACT_RESULTS.json').read_text())['represented_binary64']
Y=[F(x) for x in ex['computed']];U=[F(x) for x in ex['reference']]
for v in maps:
    g=v['numbers'];goal=F(ex['goal']);evald=Y[-1]**2+2*Y[-1]-q(g['computed_goal'])
    ck('map_ideal_goal',covers(g['ideal'],goal))
    ck('map_evaluated_goal',covers(g['interval'],goal+evald))
    ck('map_eval',covers(g['terminal_evaluation'],evald))
    for i,(y,u) in enumerate(zip(Y,U)):
        ck('map_tube',abs(u-y)<=q(g['state_radii'][i]))
    p=[q(x) for x in g['dual']]
    for i,st in enumerate(g['steps']):
        B=F(ex['tangents'][i]);prop=q(st['proposal'])
        e=U[i]-Y[i];err=F(ex['remainders'][i])+(B-prop)*e
        ck('map_remainder',abs(err)<=q(st['remainder_radius']))
        ck('map_tangent',covers(st['tangent'],B))
        ck('map_dual_residual',covers(st['dual_residual'],prop*p[i+1]-p[i]))
        ck('map_local_defect',covers(st['ports'][0]['interval'],F(ex['local_defects'][i])))
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
result={'status':'PASS_EXACT_RUNTIME_ORACLE','assertions':len(checks),'checks':checks,'native':out,'maps':maps,
    'inputs':{str(p):sha(p) for p in [tab,log,root/'EXACT_RESULTS.json',Path(__file__)]},
    'scope':'Full exact represented stage block Gaussian elimination and independent exact rational Taylor 40/41 brackets of scalar analytic ODE. Compare all local ports, tangents, state radii and terminal goal. No general nonlinear ODE, adaptive grid or performance certification.'}
Path(sys.argv[2]).write_text(json.dumps(result,indent=2)+'\n')
print('RUNTIME_ORACLE',len(checks),'native',len(out),'maps',len(maps))
for r in out:print(r['reference'],r['local_mode'],r['n'],r['goal_exact_or_bracket'],r['global_bound'],r['radius'],r['forward_bound'],r['max_tau_abs_upper'])
