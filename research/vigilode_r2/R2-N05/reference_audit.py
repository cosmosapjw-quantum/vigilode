"""Independent face assembly and empirical semidiscrete endpoint reference.
No holdout use, no claimed rigorous reference enclosure."""
from pathlib import Path
import os,time,hashlib,json,math,collections,sys
import numpy as np
import scipy
from scipy.sparse import coo_matrix,diags
from scipy.sparse.linalg import splu
from scipy.integrate import solve_ivp
N=Path(__file__).resolve().parent;R=N.parents[2]
def rd(p):return json.loads(Path(p).read_text())
def put(p,x):Path(p).write_text(json.dumps(x,indent=2,allow_nan=False,ensure_ascii=False)+'\n')
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def records(p,tag):return [json.loads(l.split(tag+' ',1)[1])for l in Path(p).read_text().splitlines()if tag+' ' in l]
checks=collections.Counter()
def ck(x,k):assert x,k;checks[k]+=1
run=rd(N/'final01/EXECUTION.json');ck(run['status']=='PASS_EXECUTION' and run['inputs_unchanged'],'actual native source run')
for name,h in run['outputs'].items():ck(sha(N/'final01'/name)==h,'raw output hash')
raw=N/'final01/r2_sphere_crossover.stdout'
src=records(raw,'R5_SOURCE');train=records(raw,'R5_TRAIN')
ck(len(src)==2 and {(r['nt'],r['np'])for r in src}=={(16,32),(32,64)},'source keys')
ck(len(train)==4 and {(r['nt'],r['np'],r['rtol'])for r in train}=={(a,b,t)for a,b in [(16,32),(32,64)]for t in [1e-4,1e-6]},'training keys')
refs={};out=[];lu_inputs=[]
for r in src:
 nt,np0=r['nt'],r['np'];n=nt*np0;dt=math.pi/nt;dp=math.tau/np0
 y=np.array(r['y0']);area=np.array(r['area']);ix=np.arange(n)
 theta=(ix//np0+.5)*dt;phi=(ix%np0)*dp
 # Independent area expression versus actual represented Rust area.
 area2=2*np.sin(theta)*math.sin(dt/2)*dp
 ck(np.max(np.abs(area2/area-1))<2e-14,'cell areas')
 ck(abs(area.sum()-4*math.pi)<1e-12,'sphere area sum')
 a=1+.8*np.sin(2*phi+1)*np.sin(theta)+.15*np.cos(3*theta)
 row=[];col=[];val=[];face_ratios=[]
 def edge(i,j,g):
  ck(g>0 and np.isfinite(g),'positive face conductance')
  for rr,cc,v in [(i,i,-g/area[i]),(i,j,g/area[i]),(j,i,g/area[j]),(j,j,-g/area[j])]:
   row.append(rr);col.append(cc);val.append(v)
 for i in range(n):
  rr,x=divmod(i,np0);j=rr*np0+(x+1)%np0
  av=(a[i]+a[j])/2;face_ratios.append(av);edge(i,j,av*dt/(math.sin((rr+.5)*dt)*dp))
  if rr+1<nt:
   j=i+np0;av=(a[i]+a[j])/2;face_ratios.append(av);edge(i,j,av*math.sin((rr+1)*dt)*dp/dt)
 A=coo_matrix((val,(row,col)),shape=(n,n)).tocsc();A.sum_duplicates();A.sort_indices()
 J=A+diags(1.5*(1-2*y),format='csc')
 # Compare actual native full column probes to independent geometry,
 # including diagonal and periodic seam. No hidden dropped columns.
 ri=[];ci=[];data=[]
 for i,rr in enumerate(r['jacobian_rows']):
  ck([j for j,v in rr]==sorted(set(j for j,v in rr)),'column order')
  for j,v in rr:ri.append(i);ci.append(j);data.append(v)
 native=coo_matrix((data,(ri,ci)),shape=(n,n)).tocsc();native.sort_indices()
 ck(native.nnz==J.nnz==r['pattern_nnz'],'actual structural nnz')
 ck(np.array_equal(native.indptr,J.indptr)and np.array_equal(native.indices,J.indices),'all CSC entries correspond')
 coeff_err=float(np.max(np.abs(native.data-J.data)/np.maximum(1.,np.abs(J.data))))
 ck(coeff_err<5e-13,'independent represented Jacobian correspondence')
 def f(t,u):return A@u+1.5*u*(1-u)
 def jac(t,u):return A+diags(1.5*(1-2*u),format='csc')
 rhsdiff=float(np.max(np.abs(f(0,y)-np.array(r['rhs']))));rhsrel=rhsdiff/max(1.,float(np.max(np.abs(f(0,y)))))
 jvp=J@np.array(r['jvp_direction']);jvprel=float(np.max(np.abs(jvp-np.array(r['jvp'])))/max(1.,np.max(np.abs(jvp))))
 ck(rhsrel<5e-11 and jvprel<5e-13,'RHS and directional JVP correspondence')
 K=diags(area)@A;skew=K-K.T;skewmax=float(np.max(np.abs(skew.data)))if skew.nnz else 0.
 conservation=float(np.max(np.abs(area@A)));null=float(np.max(np.abs(A@np.ones(n))))
 ck(skewmax<1e-12 and conservation<1e-11 and null<1e-9,'discrete diffusion symmetry conservation')
 # Actual reference tightened and different integrator. Empirical error proxy,
 # not an interval proof. Keep initial exact represented native y0.
 rs=[];ys=[]
 for method,tol in [('Radau',1e-11),('Radau',1e-12),('BDF',1e-12)]:
  start=time.monotonic();sol=solve_ivp(f,(0.,.2),y,method=method,rtol=tol,atol=1e-3*tol,jac=jac,t_eval=[.2]);elapsed=time.monotonic()-start
  ck(sol.success and sol.t[-1]==.2,'reference complete')
  ys.append(sol.y[:,-1]);rs.append({'method':method,'rtol':tol,'nfev':sol.nfev,'njev':sol.njev,'nlu':sol.nlu,'seconds':elapsed})
 ref=ys[1];scale=.001+np.abs(ref)
 proxy=max(float(np.max(np.abs(z-ref)/scale))for z in ys)
 ck(proxy<=1e-8,'reference disagreement within tight training tolerance / 100')
 refs[(nt,np0)]=(ref,proxy)
 # Independent SuperLU fill proxy, not faer. Fixed h0 and diagnostic h=.01,
 # actual native column J at y0, same shift matrix given to LU.
 fills=[]
 for h in [1e-6,.01]:
  snap=R/'fixtures/rodas5p_coefficients_snapshot.json'
  ck(sha(snap)=='211255f6125b648c6955833c3da537d9c031ec78168b2918563c29fa88c8bce6','actual tableau snapshot')
  text=rd(snap)['gamma']
  gamma=float(text) if '/' not in text else float(text.split('/')[0])/float(text.split('/')[1])
  ck(gamma==rd(R/'research/vigilode_v03/N03/ACTUAL_TABLEAU.json')['gamma'],'actual represented gamma')
  W=diags(np.full(n,1/(h*gamma)),format='csc')-native
  W.sort_indices();fac=splu(W)
  fills.append({'h':h,'gamma':gamma,'input_nnz':W.nnz,'L_nnz':fac.L.nnz,'U_nnz':fac.U.nnz,'ratio':(fac.L.nnz+fac.U.nnz)/W.nnz,'scope':'independent SciPy SuperLU at initial state, not actual faer fill'})
  lu_inputs.append({'nt':nt,'np':np0,'h':h,'n':n,'col_ptr':W.indptr.tolist(),'row_idx':W.indices.tolist(),'values':W.data.tolist()})
 out.append({'nt':nt,'np':np0,'n':n,'area_sum':float(area.sum()),'cell_coefficient_min_max':[float(a.min()),float(a.max())],'face_coefficient_min_max':[float(min(face_ratios)),float(max(face_ratios))],'face_contrast':float(max(face_ratios)/min(face_ratios)),'native_jacobian_nnz':native.nnz,'max_coeff_relative_error':coeff_err,'rhs_relative_error':rhsrel,'jvp_relative_error':jvprel,'weighted_skew_max':skewmax,'weighted_conservation_max':conservation,'constant_null_max':null,'reference_runs':rs,'reference_disagreement_proxy':proxy,'endpoint':ref.tolist(),'superlu_fill_proxy':fills})
 print(nt,np0,'reference proxy',proxy,'coefficient error',coeff_err,'fill',[(v['L_nnz'],v['U_nnz'])for v in fills],flush=True)
put(N/'REFERENCES.json',{'status':'EMPIRICAL_INDEPENDENT_REFERENCE','scipy':scipy.__version__,'numpy':np.__version__,'source_raw_sha256':sha(raw),'rows':out,'scope':'Same finite-volume semidiscrete operator independently assembled; cross-solver difference is proxy, not rigorous upper bound.'})
put(N/'LU_INPUTS.json',{'scope':'actual native full-column J at initial state, W shift at h0 and .01, not trajectory','rows':lu_inputs})
# Training analysis: exact record parity, measured paired timing.
pairs=[]
for r in train:
 nt,np0,tol=r['nt'],r['np'],r['rtol'];ref,proxy=refs[(nt,np0)];scale=.001+np.abs(ref);a=r['arms'];tt=r['time_ns']
 ck(len(a)==3 and len(tt)==5 and all(len(v)==3 and min(v)>0 for v in tt),'paired blocks')
 ck(all(z['success'] and z['t'][-1]==.2 and z['attempts']==z['accepted']+z['rejected']for z in a),'complete ledger')
 ck(a[0]['endpoint']==a[1]['endpoint'] and a[0]['accepted']==a[1]['accepted'] and a[0]['rejected']==a[1]['rejected'],'actual old/new sparse parity')
 ck(a[1]['counters']['jvp_calls']*8==a[0]['counters']['jvp_calls']*6,'JVP count ratio')
 for k in a[0]['counters']:
  if k not in ('jvp_calls','jvp_vectors'):ck(a[0]['counters'][k]==a[1]['counters'][k],'unchanged other work')
 errors=[float(np.max(np.abs(np.array(z['endpoint'])-ref)/scale))for z in a]
 bands=[(max(0,e-proxy),e+proxy)for e in errors]
 def match(base,candidate):
  x,y=bands[base];u,v=bands[candidate]
  ratio=None if x<=0 else [u/y,v/x]
  return {'matched':ratio is not None and ratio[0]>=.8 and ratio[1]<=1.25 and max(y,v)<=tol and proxy<=tol/100,'ratio':ratio}
 mm={f'{b}_{c}':match(b,c)for b,c in [(2,0),(2,1),(0,1)]}
 speed={f'{b}_{c}':float(np.median([z[b]/z[c]for z in tt]))for b,c in [(2,0),(2,1),(0,1)]}
 pair={'nt':nt,'np':np0,'rtol':tol,'errors':errors,'error_proxy_bands':bands,'reference_proxy':proxy,'matches':mm,'speed_medians':speed,'wall_ms_median':[float(np.median([z[i]for z in tt])/1e6)for i in range(3)],'time_ns':tt,'steps':[z['accepted']for z in a],'rejected':[z['rejected']for z in a],'counters':[z['counters']for z in a],'driver_work':[z['driver_work']for z in a],'allocations':r['allocations']}
 pairs.append(pair)
rng=np.random.default_rng(20261201);summary={}
for base,cand in [(2,0),(2,1),(0,1)]:
 key=f'{base}_{cand}';a=np.array([[r[base]/r[cand]for r in x['time_ns']]for x in pairs])
 med=np.median(a,axis=1);rr=[]
 for _ in range(10000):
  vv=a[np.arange(4)[:,None],rng.integers(0,5,(4,5))];m=np.median(vv,axis=1);rr.append(float(np.median(m[rng.integers(0,4,4)])))
 summary[key]={'matched':sum(x['matches'][key]['matched']for x in pairs),'total':4,'median_case_speedup':float(np.median(med)),'lower95':float(np.quantile(rr,.025)),'upper95':float(np.quantile(rr,.975)),'min_case_median':float(min(med)),'max_case_median':float(max(med)),'max_accepted_ratio':max(x['steps'][cand]/x['steps'][base]for x in pairs),'total_rejected':sum(x['rejected'][cand]for x in pairs)}
# Select among only the declared full cohort. Separate cold setup costs.
def passes(key):
 z=summary[key];return z['matched']==4 and z['lower95']>=1.15 and z['max_accepted_ratio']<=1.2 and z['total_rejected']==0
# Whole-call allocation probe includes setup and drop; require no increase in
# observed requested and peak delta bytes vs old for refinement.
no_regress=all(x['allocations'][1]['requested_bytes']<=x['allocations'][0]['requested_bytes']and x['allocations'][1]['peak_live_delta_bytes']<=x['allocations'][0]['peak_live_delta_bytes']for x in pairs)
chosen='sparse-six' if passes('2_1')and summary['0_1']['matched']==4 and summary['0_1']['median_case_speedup']>=1 and no_regress else 'sparse-old' if passes('2_0')else None
out={'status':'TRAINING_ONLY_EMPIRICAL_PROXY','arms':['sparse-old','sparse-six','p2-separable'],'raw_sha256':sha(raw),'cases':pairs,'summary':summary,'allocation_refinement_no_regress':no_regress,'selected_training_candidate':chosen,'actual_timed_calls':60,'allocation_calls':12,'resamples':10000,'seed':20261201,'scope':'only 4 small-grid rows; complete public endpoint including route construction; empirical independent reference difference; no RC2/protected P1 qualification or all-worker hot-loop certification'}
put(N/'TRAINING_RESULTS.json',out)
put(N/'AUDIT_RESULTS.json',{'status':'PASS_SCOPED','checks':dict(checks),'assertions':sum(checks.values()),'inputs':{str(raw.relative_to(R)):sha(raw),str((N/'PROTOCOL.json').relative_to(R)):sha(N/'PROTOCOL.json')},'outputs':{k:sha(N/k)for k in ['REFERENCES.json','LU_INPUTS.json','TRAINING_RESULTS.json']}})
print(json.dumps({'summary':summary,'selection':chosen,'allocation_no_regress':no_regress,'checks':sum(checks.values())},indent=2),flush=True)
