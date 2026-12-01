"""Fit/choose actual model variants solely from the authenticated S01 records."""
import json,hashlib,sys,math,itertools,random,zipfile,subprocess
from pathlib import Path
import numpy as np
from scipy.optimize import nnls
N=Path(__file__).resolve().parent;ROOT=N.parents[2]
p=ROOT/'research/structured_routing/S01/actual01/RESULTS.json'
sha=lambda p:hashlib.sha256(Path(p).read_bytes()).hexdigest()
a=json.loads(p.read_text());assert a['matched_timed']==8
assert p.read_bytes()==subprocess.check_output(['git','show','e2b856c70b3ea8d84d1691af2b08b5c25e618577:'+str(p.relative_to(ROOT))])
gamma=float(json.loads((ROOT/'fixtures/rodas5p_coefficients_snapshot.json').read_text())['gamma'])
assert gamma==.21193756319429014
arms=['sparse','p2','pc']
def sep(shape):
 n=math.prod(shape)
 if not n:return 0
 if n<=16:return n**3
 axis=max(range(len(shape)),key=lambda i:shape[i]);s=n//shape[axis]
 l=list(shape);r=list(shape);l[axis]=shape[axis]//2;r[axis]=shape[axis]-l[axis]-1
 return s**3+sep(l)+sep(r)
def features(shape,K,vbar=0.,d=0.):
 n=math.prod(shape);alpha=1/(.01*gamma)+.5+vbar
 m=2/(K+1);M=2*K/(K+1)
 lam0=sum(4*.03*(v+1)**2*math.sin(math.pi/(2*(v+1)))**2 for v in shape)
 lam1=sum(4*.03*(v+1)**2*math.cos(math.pi/(2*(v+1)))**2 for v in shape)
 beta=lam1/(alpha+lam1);delta=d/(alpha+lam0)
 lp=1-(1-m)*beta-delta;up=1+(M-1)*beta+delta
 lw=alpha+m*lam0-d;uw=alpha+M*lam1+d
 assert lp>0 and lw>0
 return {'n':n,'G':sep(shape),'ell':sum(math.log2(2*(v+1))for v in shape)/10,'kappa_p2':uw/lw,'kappa_pc':up/lp,'spectral_pc':[lp,up]}
rows=[]
for x in a['rows']:
 f=features(x['shape'],x['contrast'])
 assert f['G']==x['features']['separator_factor_work_proxy']
 y={arm:1e6*x['CPU_median_s'][arm]/(x['steps'][arm]['attempts']*x['n'])for arm in arms}
 w={arm:x['work'][arm]['jvp_calls']/x['steps'][arm]['attempts']for arm in arms}
 app=x['work']['pc']['preconditioner_apps']/x['steps']['pc']['attempts']
 rows.append({'shape':x['shape'],'K':x['contrast'],'f':f,'cpu':x['CPU_median_s'],'y':y,'q':w,'app':app})
def phi(k,kind):return math.sqrt(k)-1 if kind=='sqrt' else math.log(k)
def solve_fit(X,y):
 X=np.array(X,float);y=np.array(y,float);sc=np.maximum(np.linalg.norm(X,axis=0),1e-30)
 c=nnls(X/sc,y)[0]/sc
 return c.tolist()
def dot(a,b):return float(np.dot(a,b))
def train(rs,mode,p,c):
 fs=[x['f']for x in rs];xp=[[1,phi(f['kappa_p2'],p)]for f in fs];xc=[[1,phi(f['kappa_pc'],c)]for f in fs]
 coef={'sparse':solve_fit([[1,f['G']/f['n']/1000]for f in fs],[x['y']['sparse']for x in rs])}
 if mode=='direct':
  coef['p2']=solve_fit(xp,[x['y']['p2']for x in rs])
  coef['pc']=solve_fit([[1,f['ell'],f['ell']*z[1]]for f,z in zip(fs,xc)],[x['y']['pc']for x in rs])
 else:
  coef['q_p2']=solve_fit(xp,[x['q']['p2']for x in rs]);coef['q_pc']=solve_fit(xc,[x['q']['pc']for x in rs]);coef['app_pc']=solve_fit(xc,[x['app']for x in rs])
  coef['p2']=solve_fit([[1,x['q']['p2']]for x in rs],[x['y']['p2']for x in rs])
  coef['pc']=solve_fit([[1,x['q']['pc'],x['app']*x['f']['ell']]for x in rs],[x['y']['pc']for x in rs])
 return {'mode':mode,'p_phi':p,'c_phi':c,'coef':coef}
def predict(model,f):
 co=model['coef'];xp=[1,phi(f['kappa_p2'],model['p_phi'])];xc=[1,phi(f['kappa_pc'],model['c_phi'])]
 if model['mode']=='direct':p=xp;c=[1,f['ell'],f['ell']*xc[1]]
 else:p=[1,dot(co['q_p2'],xp)];c=[1,dot(co['q_pc'],xc),f['ell']*dot(co['app_pc'],xc)]
 z={'sparse':dot(co['sparse'],[1,f['G']/f['n']/1000]),'p2':dot(co['p2'],p),'pc':dot(co['pc'],c)}
 return {k:max(1e-12,v) for k,v in z.items()}
def assess(key):
 regrets=[];errors=[];folds=[]
 for shape in sorted({tuple(x['shape'])for x in rows}):
  trainrows=[x for x in rows if tuple(x['shape'])!=shape];model=train(trainrows,*key)
  for x in rows:
   if tuple(x['shape'])!=shape:continue
   z=predict(model,x['f']);chosen=min(z,key=z.get);oracle=min(x['cpu'],key=x['cpu'].get);regret=x['cpu'][chosen]/x['cpu'][oracle]
   regrets.append(regret);errors.extend(abs(math.log(z[k]/x['y'][k]))for k in arms)
   folds.append({'shape':shape,'K':x['K'],'choice':chosen,'oracle':oracle,'regret':regret,'predicted_us_per_n_attempt':z})
 return {'key':key,'mean_log_regret':float(np.mean(np.log(regrets))),'max_regret':max(regrets),'mean_abs_log_cost_error':float(np.mean(errors)),'folds':folds}
# Real MathHarness allocation of the finite candidate-evaluation budget.
l=json.loads((ROOT/'research/vigilode_r2/R2-N01/INPUT_LOCK.json').read_text());H=Path(l['mathharness_source']);Z=Path(l['mathharness_archive'])
assert sha(Z)==l['mathharness_sha256']
with zipfile.ZipFile(Z)as z:
 m=json.loads(z.read('mathharness-general-3.1.0/SHA256SUMS.json'))
 for f,h in m['files'].items():assert (H/f).resolve().is_relative_to(H.resolve()) and sha(H/f)==h
sys.path.insert(0,str(H))
from mathharness_general.search.primitives import UCT
keys=list(itertools.product(['direct','factorized'],['sqrt','log'],['sqrt','log']))
tree=UCT(lambda path:[k for k in keys]if not path else[])
rng=random.Random(20261202);seen=set();scores=[];trace=[]
for _ in range(len(keys)):
 path=tree.propose(rng);key=path[0];assert key not in seen;seen.add(key);s=assess(key);scores.append(s);reward=-s['mean_log_regret'];tree.backup(path,reward);trace.append({'candidate':key,'reward_negative_mean_log_regret':reward})
assert seen==set(keys)
winner=min(scores,key=lambda s:(s['mean_log_regret'],s['max_regret'],s['mean_abs_log_cost_error'],s['key']))
model=train(rows,*winner['key'])
policy={'training_commit':'e2b856c70b3ea8d84d1691af2b08b5c25e618577','training_sha256':sha(p),'gamma':gamma,'hbar':.01,**model,'selected_key':winner['key'],'scope':'diagnostic prior, initial state/shift, assumes common number of attempts; no production rule'}
(N/'POLICY.json').write_text(json.dumps(policy,indent=2)+'\n')
(N/'TRAINING.json').write_text(json.dumps({'rows':rows,'models':scores,'selected':winner,'training_predicted':[{'shape':x['shape'],'K':x['K'],'cost':predict(model,x['f']),'chosen':min(predict(model,x['f']),key=predict(model,x['f']).get)}for x in rows],'mathharness':{'sha256':sha(Z),'manifest_files':len(m['files']),'actual_distinct_evaluations':len(seen),'trace':trace,'reward_scope':'S01 grouped CV, not independent holdout posterior'}},indent=2)+'\n')
print('trained winner',winner['key'],winner['mean_log_regret'],winner['max_regret'],model,flush=True)
