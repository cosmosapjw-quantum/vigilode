"""Check development evidence at the pinned baseline. Run in this directory."""
import csv, itertools as it, json, math, pathlib, re
from pathlib import Path

if not __debug__:
    raise RuntimeError("assertions required")
here=Path(__file__).resolve().parent
def rows(file,fields,keys):
    with (here/file).open() as f:
        data=list(csv.DictReader(f))
    idx={tuple(r[k] for k in fields.split()):r for r in data}
    assert len(idx)==len(data) and set(idx)==keys,file
    return idx

risk={(a,b,c,d) for a in ['64','65','180'] for b,c in [('diag','1010'),('block','1005')] for d in ['end','off','wf']}
space=risk|{(a,b,c,d) for a in ['64','65','180'] for b,c in [('diag','1010'),('block','1005'),('diag','0'),('block','0'),('diag','1004'),('block','1004')] for d in ['end','off','wf','seq']}
def verify_range(prefix):
    x,y=[rows('range-'+prefix+tag+'.csv','n form exp mode',space) for tag in ['base','guard']]
    for k in sorted(space):
        n=int(k[0])
        for tag,r in [('base',x[k]),('guard',y[k])]:
            ok=(k not in risk or (tag=='base' and n>64))
            assert r['success']==r['reached']==str(ok).lower(),(k,tag,r)
            assert int(r['attempts'])==(1 if ok else 8)
            if k[3]=='seq':assert r['driver']=='rodas5p-sequential-dense-v2'
            else:assert r['driver'].startswith('rodas5p-fast-client')
            e=float(r['max_abs_err'])
            assert math.isfinite(e)
            if k not in risk:
                assert e<1e-16
                assert all(x[k][v]==y[k][v] for v in ['driver','success','attempts','reached','max_abs_err','y0','y1'])
            else:
                assert r['factor_ok']==r['solve_ok']==str(ok).lower()
                if ok:assert e>=2.**-16
    return dict(per_arm=len(space),mass_extremes_per_arm=len(risk),normal_and_sequential_comparisons=len(space-risk),
        false_success_base=sum(x[k]['success']=='true' for k in risk),false_success_guard=sum(y[k]['success']=='true' for k in risk),
        non_success_guard=sum(y[k]['success']=='false' for k in risk),max_control_error=max(float(y[k]['max_abs_err']) for k in space-risk))

def dae():
    keys=set(it.product(['dense','band','fd','band_fd','sparse_band'],['end','off','wf'],['1e-4','1e-6','1e-8']))
    a,b=[rows('path-'+t+'.csv','jac mode rtol',keys) for t in ['base','guard']]
    assert a==b
    for key,r in a.items():
        assert r['alias_bits']=='true'
        assert all(math.isfinite(float(r[k])) for k in ['max_err','end_err','constraint'])
    for t in ['base','guard']:
        log=(here/('path-'+t+'.log')).read_text()
        for n in (64,65,180):
            s=str(n>64 and t=='base').lower()
            assert f"refactor n={n} overflow_accepted={s} invalid_solve_allowed={s} normal_recovery=true singular_factor_ok={s}" in log
            for band in ['true','false']:
                count,size=(2,8*(n*n+3*n)) if band=='true' else (0,0)
                assert f"allocation n={n} band={band} visits=23 min_requests={count} min_bytes={size} " in log
    return {mode:{tol:{col:max(float(r[col]) for (j,m,t),r in a.items() if m==mode and t==tol) for col in ['max_err','end_err','constraint']} for tol in ['1e-4','1e-6','1e-8']} for mode in ['end','off','wf']}

c=json.loads((here/'controls.json').read_text())
assert c['receipts']['tests_and_builds']==39 and not c['receipts']['binding_mismatches']
assert len(c['receipts']['substitutions'])==2 and all(r['legacy']=='PASS' and not r['binding_check'] for r in c['receipts']['substitutions'].values())
assert all(c['synthetic_G_E3_6'][k]==['PASS',False] for k in ['different_state_same_error','duplicate','no_state'])
assert all(not c['synthetic_AF3'][k]['shape_finite'] for k in ['last_only','missing_component','nonfinite'])
out=dict(status="BLOCK_RELEASE",baseline="f12b5338fe144094b38b0c3e61014d5ce5b2cb57",tree="3eddba3cfd6dfa7961694d85e7f9dce91d0c98b9",source_crates="12d8be1a4effd4e1d1156aceeb86cab38c7a6a82",
    dev=verify_range(""),measurement=verify_range("opt-"),dae_45_maxima=dae(),confirmed_VR1B_state_bits=False,
    guard="research patch only, no recovery for rejected solves",G0=False)
print(json.dumps(out,indent=2,allow_nan=False))
