"""Independent H0 reference and historical replay; no candidate or holdout runs."""
import json,statistics as st,hashlib,math
from pathlib import Path
import numpy as np
import scipy
from scipy.sparse import diags
from scipy.integrate import solve_ivp
P=Path(__file__).resolve().parent
ROOT=P.parents[2]
def rd(p):return json.loads(Path(p).read_text())
def put(p,x):Path(p).write_text(json.dumps(x,indent=2,allow_nan=False)+'\n')
def err(a,b):
    a=np.asarray(a);b=np.asarray(b)
    assert a.shape==b.shape and np.isfinite(a).all() and np.isfinite(b).all()
    return float(np.max(np.linalg.norm(a-b,axis=1)/np.maximum(np.linalg.norm(b,axis=1),1e-30)))
def reference(case):
    n=case['n'];t=np.asarray(case['times']);y0=np.asarray(case['y0']);i=np.arange(n)
    if case['case_id']=='IMEX-5':
        dx=1/n;c=.05/dx**2;k=.5/(2*dx)
        L=diags([c*np.ones(n-1),-2*c*np.ones(n),c*np.ones(n-1)],[-1,0,1],format='lil');L[0,-1]=L[-1,0]=c;L=L.tocsc()
        def rhs(t,y):return L@y-k*(np.roll(y,-1)**2-np.roll(y,1)**2)+y*(1-y)
        def jac(t,y):
            J=diags([2*k*y[:-1],1-2*y,-2*k*y[1:]],[-1,0,1],format='lil');J[0,-1]=2*k*y[-1];J[-1,0]=-2*k*y[0];return L+J.tocsc()
        initial=y0; restore=lambda a:a
        expected=.5+.3*np.sin(2*np.pi*i/n)+.1*np.cos(4*np.pi*i/n)
        assert np.max(abs(y0-expected))<1e-14
        assert np.max(abs(np.asarray(L.sum(axis=0))))<1e-12
    elif case['case_id']=='IMEX-6':
        s=10+50000*np.arange(n-1)/(n-2);damp=1+.5*np.cos(np.pi*i/n)
        L=diags([s,-np.r_[0,s]-np.r_[s,0]-damp,s],[-1,0,1],format='csc')
        q=1.5+.8*np.sin(.17*i)
        star=lambda t:1+.2*np.sin(2*t+.1*i)
        # e=y-y*: exact cancellation of forcing; nonzero represented IC.
        def rhs(t,e):
            g=star(t);return L@e-q*e*(3*g*g+3*g*e+e*e)
        def jac(t,e):return L+diags(-3*q*(star(t)+e)**2,format='csc')
        initial=y0-star(0);restore=lambda a:a+np.array([star(x) for x in t])
        assert np.max(abs(initial-.02*np.sin(.3*i)))<1e-14
        assert np.linalg.norm(initial)>0
    else:raise ValueError(case['case_id'])
    # Independent directional finite difference at actual initial state.
    v=np.cos(.31*i);eps=1e-5
    fd=(rhs(0,initial+eps*v)-rhs(0,initial-eps*v))/(2*eps)
    jv=jac(0,initial)@v
    defect=float(np.linalg.norm(fd-jv)/max(np.linalg.norm(jv),1e-30))
    assert defect<1e-7
    refs=[];meta=[]
    for method,rtol in [('Radau',2e-12),('Radau',2e-13),('BDF',2e-13)]:
        sol=solve_ivp(rhs,(t[0],t[-1]),initial,t_eval=t,method=method,rtol=rtol,atol=rtol*.01,jac=jac)
        assert sol.success and np.array_equal(sol.t,t),sol.message
        refs.append(restore(sol.y.T));meta.append(dict(method=method,rtol=rtol,nfev=sol.nfev,njev=sol.njev,nlu=sol.nlu))
    proxy=max(err(refs[1],refs[0]),err(refs[1],refs[2]))
    return refs[1],dict(proxy=proxy,proxy_kind='empirical reference disagreement, not certified bound',runs=meta,jac_directional_fd_rel=defect,initial_deviation_norm=float(np.linalg.norm(initial)),reference=refs[1].tolist())
def strict_match(a,b,target,proxy):
    # Error interval ratio, not a theorem about true error: empirical proxy.
    lo=min(a-proxy,b-proxy);hi=max(a+proxy,b+proxy)
    return proxy<=target/100 and hi<=target and lo>0 and hi/lo<=1.25
def main():
    raw=rd(P/'PILOT_RAW.json');assert len(raw['rows'])==34
    refs={};meta={}
    for c in raw['cases']:
        refs[c['case_id']],meta[c['case_id']]=reference(c)
    put(P/'REFERENCES.json',dict(scipy=scipy.__version__,numpy=np.__version__,cases=meta))
    rows=[]
    for r in raw['rows']:
        row={k:v for k,v in r.items() if k!='y'}
        if r['success']:
            ref=refs[r['case_id']];y=np.asarray(r['y'])
            row['dense_error']=err(y,ref);row['endpoint_error']=err(y[-1:],ref[-1:])
        rows.append(row)
    groups={}
    for r in rows:groups.setdefault((r['case_id'],r['arm'],r['rtol']),[]).append(r)
    curves=[]
    for (case,arm,rtol),rr in groups.items():
        ok=all(r['success'] for r in rr)
        e=max(r['dense_error'] for r in rr) if ok else None
        curves.append(dict(case=case,arm=arm,rtol=rtol,success=ok,error=e,median_s=st.median(r['elapsed_s']for r in rr),repeats=len(rr),accepted=[r['accepted']for r in rr],statuses=[r['status']for r in rr]))
    comparisons=[]
    for case in refs:
        a=[r for r in curves if r['case']==case and r['arm']=='ros_imex_ark43' and r['success']]
        b=[r for r in curves if r['case']==case and r['arm']=='sparse_lu_sym_reuse' and r['success']]
        for target in [1e-4,1e-6,1e-8]:
            d=meta[case]['proxy']
            m=[(x,y)for x in a for y in b if strict_match(x['error'],y['error'],target,d)]
            # Choose on error alone; maximize minimum lower error, then minimize ratio.
            pair=min(m,key=lambda xy:(-min(xy[0]['error']-d,xy[1]['error']-d),max(xy[0]['error']+d,xy[1]['error']+d)/min(xy[0]['error']-d,xy[1]['error']-d),xy[0]['rtol'],xy[1]['rtol'])) if m else None
            ac=[x for x in a if x['error']+d<=target and d<=target/100];bc=[x for x in b if x['error']+d<=target and d<=target/100]
            ceiling=(min(ac,key=lambda x:x['median_s']),min(bc,key=lambda x:x['median_s'])) if ac and bc else None
            def summarize(p):
                return dict(imex=p[0],sparse=p[1],sparse_over_imex=p[1]['median_s']/p[0]['median_s']) if p else None
            comparisons.append(dict(case=case,target=target,strict=summarize(pair),ceiling=summarize(ceiling),strict_status='MATCHED_EMPIRICAL' if pair else 'UNMATCHED'))
    # Historical raw ratios: do not reclassify ceiling-selected cells as strict.
    hist=rd(ROOT/'research/imex_frg_20261202/imex_pde_suite.json')
    hist_ratios={}
    for arm in ['frg_current_w_v2','p2_reuse','sparse_lu_sym_reuse']:
        ratios=[r['arms'][arm]['median_wall_ms']/r['arms']['ros_imex_ark43']['median_wall_ms'] for r in hist['rows'] if r['arms'][arm]['status']=='matched' and r['arms']['ros_imex_ark43']['status']=='matched']
        hist_ratios[arm]=dict(n=len(ratios),median=st.median(ratios),geomean=math.exp(st.mean(map(math.log,ratios))))
    g=rd(ROOT/'research/imex_frg_20261202/track_g_nonregression.json')
    g0={}
    for arm in ['p2_reuse','frg_current_w_v2','frg_composite_fastlane']:
        rr=[r for r in g['rows']if r['group']=='g_holdout']
        ratios=[r['arms'][arm]['accepted_steps']/r['arms']['protected_jf']['accepted_steps']for r in rr]
        g0[arm]=dict(n=len(ratios),above_1_2=sum(x>1.2 for x in ratios),max=max(ratios))
    ext=rd(ROOT/'research/imex_adversarial_20261203/SUMMARY.json')
    external={}
    for r in ext['head_to_head_speedups']['err_dense_l2']:
        if r['comparator_arm'] not in ['rust_peer_ark548l2sa','rust_peer_sbdf3','rust_peer_ark324l2sa','julia-kencarp4-fft','diffrax-kencarp4-fft']:continue
        ratios=[v['other_sec']/v['vigilode_sec']for v in r['per_cell']]
        external[r['comparator_arm']]=dict(n=len(ratios),median=st.median(ratios),geomean=math.exp(st.mean(map(math.log,ratios))),reported_median=r['median_speedup'])
        assert math.isclose(st.median(ratios),r['median_speedup'],rel_tol=1e-12)
    out=dict(timing_authority='diagnostic_only',new_native_calls=len(rows),successful=sum(r['success']for r in rows),curves=curves,comparisons=comparisons,rows=rows,historical_internal_ratios=hist_ratios,historical_g0_steps=g0,historical_external=external)
    put(P/'ANALYSIS.json',out)
    print('references',[(k,v['proxy'],v['jac_directional_fd_rel'])for k,v in meta.items()])
    print('native',out['new_native_calls'],out['successful'],'strict matches',sum(r['strict']is not None for r in comparisons),'ceiling',sum(r['ceiling']is not None for r in comparisons))
    for x in comparisons:print(x['case'],x['target'],x['strict_status'],None if not x['strict']else x['strict']['sparse_over_imex'],None if not x['ceiling']else x['ceiling']['sparse_over_imex'])
    print('historical',hist_ratios,g0,external)
if __name__=='__main__':main()
