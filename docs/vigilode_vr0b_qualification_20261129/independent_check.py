"""Replay only pinned independent oracle functions, not prior script side effects."""
import ast,hashlib,json,math,pathlib,subprocess
import numpy as np
from scipy import __version__ as scipy_version
D=pathlib.Path(__file__).resolve().parent
BASE='dc5d4e151a0a4bebe58f34de4e751a243c3b7d09'
P='docs/vigilode_vr0b_semantic_recovery_20261129/'
def funcs(name):
    b=subprocess.check_output(['git','show',BASE+':'+P+name])
    tree=ast.parse(b)
    # Exact prior definition and imports; excludes all top-level experiments.
    defs=[x for x in tree.body if isinstance(x,(ast.Import,ast.ImportFrom,ast.FunctionDef))]
    ns={}
    exec(compile(ast.Module(body=defs,type_ignores=[]),name,'exec'),ns)
    return ns,hashlib.sha256(b).hexdigest()
h,hsha=funcs('helmholtz_spectral_oracle.py')
s,ssha=funcs('spatial_truncation_oracle.py')
records={}
for l in (D/'native.log').read_text().splitlines():
    if 'VR0Q_NATIVE ' in l:
        r=json.loads(l.split('VR0Q_NATIVE ',1)[1]); assert r['test'] not in records
        records[r['test']]=r['data']
expected={'c1_cartesian_helmholtz_convergence','c2_sphere_convergence','c7_reaction_truncation'}
assert set(records)==expected, set(records)
def rates(e):return [math.log2(a/b) for a,b in zip(e,e[1:])]
rows=[]
for r in records['c1_cartesian_helmholtz_convergence']['rows']:
    ns=[x['m'] for x in r['levels']]; assert ns==[16,32,64]
    values=[h['run'](x['cells'],r['lengths'],r['diffusivity'],r['boundaries']) for x in r['levels']]
    rows.append({'family':'C1','case':r['case'],'boundary':r['boundaries'],'levels':ns,'rust':r['errors'],'oracle':values,'native_orders':r['orders'],'oracle_orders':rates(values),'residual_inf_over_error':[x['normalized_residual_inf']/x['error'] for x in r['levels']]})
assert len(rows)==2
sphere={n:s['sphere'](n) for n in [128,256,512]}
for r in records['c2_sphere_convergence']['rows']:
    values=[sphere[n][r['mode']]['band'] for n in sphere];pole=[sphere[n][r['mode']]['pole'] for n in sphere]
    rows.append({'family':'C2','case':r['mode'],'levels':list(sphere),'rust':r['band_errors'],'oracle':values,'native_orders':r['band_orders'],'oracle_orders':rates(values),'pole_native':r['pole_ring_errors'],'pole_oracle':pole,'pole_orders':rates(pole)})
assert len(rows)==7
for r in records['c7_reaction_truncation']['rows']:
    assert r['ladder']==([64,128,256] if r['dims']==2 else [32,64,128])
    values=[s['reaction'](n,r['dims'],r['model']) for n in r['ladder']]
    rows.append({'family':'C7','case':r['model'],'dims':r['dims'],'levels':r['ladder'],'rust':r['errors'],'oracle':values,'native_orders':r['orders'],'oracle_orders':rates(values)})
assert len(rows)==12
for r in rows:
    pairs=list(zip(r['rust'],r['oracle']))
    if 'pole_native' in r:pairs+=list(zip(r['pole_native'],r['pole_oracle']))
    r['max_abs_difference']=max(abs(a-b) for a,b in pairs)
    r['finite_order_pass']=min(r['native_orders']+r['oracle_orders'])>=1.9
    assert r['max_abs_difference']<=1e-9,r
    assert all(math.isfinite(x) for x in r['rust']+r['oracle'])
# Y10 exact relation and sampling factor on historical original and new grids.
prior=json.loads(subprocess.check_output(['git','show',BASE+':'+P+'SPATIAL_TRUNCATION_ORACLE.json']))
old=next(x for x in prior['sphere'] if x['mode']=='Y10')
analytic=[]
for n in [16,32,64,128,256,512]:
    dt=np.pi/n;t=(np.arange(n)+.5)*dt
    sample=np.max(abs(np.cos(t[(t>=np.pi/6)&(t<=5*np.pi/6)])))/np.max(abs(np.cos(t)))
    band=(1-np.sin(dt)/dt)*sample
    v=old['band_errors'][old['ladder'].index(n)]
    assert abs(band-v)<1e-9,(n,band,v)
    analytic.append({'rings':n,'sampling_factor':float(sample),'closed_form_band_error':float(band),'previous_oracle':v})
eta=(2**0.1-1)/(2**0.1+1)
out={'base':BASE,'numpy':np.__version__,'scipy':scipy_version,'prior_function_source_sha256':[hsha,ssha],'rows':rows,'max_abs_difference':max(r['max_abs_difference'] for r in rows),'finite_order_pass_count':sum(r['finite_order_pass'] for r in rows),'minimum_observed_order':min(min(r['native_orders']) for r in rows),'y10_closed_form':analytic,'sufficient_relative_leading_term_remainder':eta}
(D/'RESULTS.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
for r in rows: print(r['family'],r['case'],r.get('dims'),r['native_orders'],r['max_abs_difference'])
print('SUMMARY',out['finite_order_pass_count'],len(rows),out['minimum_observed_order'],out['max_abs_difference'])
assert all(r['finite_order_pass'] for r in rows)
assert all(0.8<=x<=1.2 for r in rows if r['case']=='Y11' for x in r['pole_orders'])
