"""Independent represented-endpoint, feature and charged-choice replay."""
from pathlib import Path
from fractions import Fraction as F
import collections,gzip,hashlib,itertools,json,math,statistics,subprocess
N=Path(__file__).resolve().parent;R=N.parents[2];O=N/'actual01'
def rd(p):return json.loads(Path(p).read_text())
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
p=rd(N/'PROTOCOL.json');policy=rd(N/'POLICY.json');t=rd(N/'TRAINING.json');r=rd(O/'RESULTS.json')
assert sha(O/'RAW.jsonl.gz')==r['raw_sha256']
assert sha(N/'BUILD.stdout')==r['build_stdout_sha256'] and sha(N/'BUILD.stderr')==r['build_stderr_sha256']
assert all(sha(R/k)==v for k,v in r['inputs_before_after'].items())
assert sha(R/'research/structured_routing/S01/actual01/RESULTS.json')==policy['training_sha256']
assert policy==json.loads(subprocess.check_output(['git','show','67666496802125fc1190368be4bcb3a134823e0f:'+str((N/'POLICY.json').relative_to(R))]))
assert len(t['models'])==8 and len({tuple(x['key'])for x in t['models']})==8
sel=min(t['models'],key=lambda s:(s['mean_log_regret'],s['max_regret'],s['mean_abs_log_cost_error'],s['key']))
assert sel==t['selected'] and sel['key']==policy['selected_key']
raw=[json.loads(l)for l in gzip.open(O/'RAW.jsonl.gz','rt')]
assert len(raw)==240 and r['calls']==240
rec={};order=[]
for x in raw:
 assert x['status']=='RETURNED'and x['exit']==0
 for k in ('stdout','stderr'):assert hashlib.sha256(x[k].encode()).hexdigest()==x[k+'_sha256']
 key=(x['case'],x['kind'],x['arm'],x['tol'],x['rep'])
 assert key not in rec
 rec[key]=(x,json.loads(x['stdout']));order.append(key)
assert dict(collections.Counter(x['kind']for x in raw))==r['calls_by_kind']
f=lambda a:F.from_float(float(a))
def E(y,ref):
 assert len(y)==len(ref)
 return max(abs(f(a)-f(b))/(f(.001)+abs(f(b)))for a,b in zip(y,ref))
def close(a,b):return math.isclose(float(a),float(b),rel_tol=3e-12,abs_tol=1e-17)
def separator(shape):
 n=math.prod(shape)
 if n==0:return 0
 if n<=16:return n**3
 j=shape.index(max(shape));s=n//shape[j];l=list(shape);h=list(shape);l[j]=shape[j]//2;h[j]=shape[j]-l[j]-1
 return s**3+separator(l)+separator(h)
def predict(shape,K,law,y):
 n=math.prod(shape);q=[0. if law=='linear'else (1.125 if i%shape[0]<shape[0]//2 else 1.875)for i in range(n)]
 v=[-a*(1-2*b)for a,b in zip(q,y)];mean=math.fsum(v)/n;d=max(abs(a-mean)for a in v)
 a=1/(policy['hbar']*policy['gamma'])+.5+mean
 m,M=2/(K+1),2*K/(K+1)
 l=sum(.12*(s+1)**2*math.sin(math.pi/(2*(s+1)))**2 for s in shape)
 u=sum(.12*(s+1)**2*math.cos(math.pi/(2*(s+1)))**2 for s in shape)
 lo=1-(1-m)*u/(a+u)-d/(a+l);hi=1+(M-1)*u/(a+u)+d/(a+l)
 kp=(a+M*u+d)/(a+m*l-d);kc=hi/lo;ell=sum(math.log2(2*(s+1))for s in shape)/10
 G=separator(shape);co=policy['coef']
 def dot(k,x):return math.fsum(a*b for a,b in zip(co[k],x))
 assert policy['mode']=='factorized' and policy['p_phi']==policy['c_phi']=='log'
 qp=dot('q_p2',[1,math.log(kp)]);qc=dot('q_pc',[1,math.log(kc)]);app=dot('app_pc',[1,math.log(kc)])
 c={'sparse':dot('sparse',[1,G/n/1000]),'p2':dot('p2',[1,qp]),'pc':dot('pc',[1,qc,ell*app])}
 return {'alpha':a,'vbar':mean,'d':d,'G':G,'ell':ell,'lambda_min_K0':l,'lambda_max_K0':u,'kappa_p2':kp,'kappa_pc':kc,'pc_bounds':[lo,hi],'predicted_q_p2':qp,'predicted_q_pc':qc,'predicted_apps_pc':app,'cost':c}
arms=p['arms'];allcases=[];qerrors=[];costerrors=[];maxfrac=0.
for row,c in zip(r['rows'],p['cases']):
 assert all(row[k]==v for k,v in c.items())
 i=c['id'];n=math.prod(c['shape'])
 pk=(i,'predict','predict',1e-6,0);sk=(i,'source','source',1e-6,0);rk=(i,'reference','reference',None,0)
 assert order.index(pk)<order.index(sk)<order.index(rk)<min(order.index(k)for k in order if k[0]==i and k[1]=='calibration')
 pr=rec[pk][1];s=rec[sk][1];ref=rec[rk][1]
 assert rd(O/('source_'+i+'.json'))==s and len(s['y0'])==n
 z=predict(c['shape'],c['K'],c['law'],s['y0'])
 for k,v in z.items():
  if k=='cost':assert all(close(v[a],pr['features'][k][a])for a in arms)
  elif k=='pc_bounds':assert all(close(a,b)for a,b in zip(v,pr['features'][k]))
  else:assert close(v,pr['features'][k])
 assert min(z['cost'],key=z['cost'].get)==pr['choice']==row['choice']
 y=ref['endpoints'][1]
 d=max(E(v,y)for v in ref['endpoints']);assert close(d,ref['proxy']) and d<=f(p['target'])/100
 assert max(ref['native_action_backward_scaled'])<1e-13 and len(ref['runs'])==3
 cal={}
 for a,rtol in itertools.product(arms,p['rtols']):
  x,o=rec[i,'calibration',a,rtol,0];v=o['result']
  assert v['success'] and v['end_t']==.2 and len(v['endpoint'])==n and v['accepted']+v['rejected']==v['attempts']
  e=E(v['endpoint'],y)
  cal[a,rtol]=(e,v)
  stored=next(q for q in row['calibration']if q['arm']==a and q['rtol']==rtol)
  assert close(e,stored['E'])
 combos=[]
 for ts in itertools.product(p['rtols'],repeat=3):
  es=[cal[a,t][0]for a,t in zip(arms,ts)]
  lo=min(es)-d;hi=max(es)+d
  if lo>0 and hi<=f(p['target']) and hi/lo<=F(5,4):combos.append((-lo,hi/lo,ts))
 assert combos
 _,ratio,ts=min(combos);assert dict(zip(arms,ts))==row['matched_rtols'] and close(ratio,row['matched_ratio'])
 med={}
 for a in arms+['auto']:
  b=row['choice']if a=='auto'else a;rtol=row['matched_rtols'][b];cc=[]
  for j in range(3):
   x,o=rec[i,'timed',a,rtol,j];assert o['executed']==b and o['result']==cal[b,rtol][1]
   assert x['cpu_s']>0;cc.append(x['cpu_s'])
   if a=='auto':assert o['selection']==pr['features'] and o['selector_ns']>0
  med[a]=statistics.median(cc)
  assert med[a]==row['CPU_median_s'][a]
 best=min(arms,key=med.get);assert best==row['oracle']
 dim='sparse'if len(c['shape'])==2 else'p2';simple='pc'if c['K']==1 else dim
 for a,b in list(zip(arms+['auto'],arms+['auto']))+[('dimension',dim),('separability',simple),('predicted_route_uncharged',row['choice'])]:
  assert close(med[b]/med[best],row['regret'][a])
 for a in arms:
  actual=1e6*med[a]/(n*row['steps'][a]['attempts'])
  costerrors.append(abs(math.log(z['cost'][a]/actual)))
 for a in ('p2','pc'):
  actual=row['work'][a]['jvp_calls']/row['steps'][a]['attempts']
  qerrors.append({'case':i,'arm':a,'predicted':z['predicted_q_'+a],'actual':actual,'relative':z['predicted_q_'+a]/actual-1})
 maxfrac=max(maxfrac,max(row['selector_ns'])/1e9/med[row['choice']])
 allcases.append({'id':i,'choice':row['choice'],'oracle':best,'simple':simple,'match_ratio':float(ratio),'reference_proxy':float(d)})
assert len(allcases)==8 and all(x['choice']==x['oracle']==x['simple']for x in allcases)
for k,v in r['regret'].items():
 a=[x['regret'][k]for x in r['rows']]
 assert close(statistics.median(a),v['median']) and close(max(a),v['max']) and close(math.exp(statistics.mean(math.log(t)for t in a)),v['geometric_mean'])
out={'status':'PASS_SCOPED_REPLAY','records':len(raw),'reference_integrations':sum(len(rec[x][1]['runs'])for x in rec if x[1]=='reference'),'cases':allcases,'holdout_mean_abs_log_cost_error':statistics.mean(costerrors),'predicted_count_errors':qerrors,'max_selector_wall_relative_to_selected_CPU_diagnostic':maxfrac,'all_eight_training_models_same_CV_regret':len({(x['mean_log_regret'],x['max_regret'])for x in t['models']})==1,'scope':'Independent represented arithmetic and native record replay. No timing precision or rigorous floating reference certificate; no independent native reviewer.'}
(N/'AUDIT.json').write_text(json.dumps(out,indent=2)+'\n')
print('PASS_SCOPED_REPLAY',len(raw),'actual records, 24 ref integrations, 8 matched cases, 96 native timed results; independent feature reconstruction and exact-rational matching.')
print('heldout mean abs log cost error',out['holdout_mean_abs_log_cost_error'],'max selector fraction diagnostic',maxfrac,'max count relative abs error',max(abs(x['relative'])for x in qerrors))
