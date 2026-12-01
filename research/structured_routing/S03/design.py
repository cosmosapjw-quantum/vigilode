"""Descriptor-only crossover design; never read S03 solve/timing results."""
from pathlib import Path
import json, math, hashlib, subprocess
N=Path(__file__).resolve().parent;R=N.parents[2]
p=R/'research/structured_routing/S02/POLICY.json';policy=json.loads(p.read_text())
assert p.read_bytes()==subprocess.check_output(['git','show','0b4a924517e6989c0941f33cbe1e68885b0e88c3:'+str(p.relative_to(R))])
assert policy['mode']=='factorized' and policy['p_phi']==policy['c_phi']=='log'
c=policy['coef']
def sep(sh):
 n=math.prod(sh)
 if n==0:return 0
 if n<=16:return n**3
 a=sh.index(max(sh));s=n//sh[a];l=list(sh);r=list(sh);l[a]=sh[a]//2;r[a]=sh[a]-l[a]-1
 return s**3+sep(l)+sep(r)
def features(sh,K,D,q,T):
 n=math.prod(sh);vv=[]
 for i in range(n):
  x=[(i//math.prod(sh[:a]))%m for a,m in enumerate(sh)]
  y=.1+math.prod(math.sin(math.pi*(j+1)/(m+1))for j,m in zip(x,sh))+(.03 if sum(x)%2==0 else -.03)
  vv.append(-q*(1.125 if x[0]<sh[0]//2 else 1.875)*(1-2*y))
 v=math.fsum(vv)/n;d=max(abs(t-v)for t in vv)
 alpha=1/(policy['hbar']*policy['gamma'])+.5+v
 lo=sum(4*D*(m+1)**2*math.sin(math.pi/(2*(m+1)))**2 for m in sh)
 hi=sum(4*D*(m+1)**2*math.cos(math.pi/(2*(m+1)))**2 for m in sh)
 eps=(K-1)/(K+1);beta=hi/(alpha+hi);eta=d/(alpha+lo);z=eps*beta+eta
 assert alpha>0 and z<1 and alpha+(1-eps)*lo-d>0
 kp=(alpha+(1+eps)*hi+d)/(alpha+(1-eps)*lo-d);kc=(1+z)/(1-z);ell=sum(math.log2(2*(m+1))for m in sh)/10
 costs={'sparse':c['sparse'][0]+c['sparse'][1]*sep(sh)/n/1000,'p2':c['p2'][0]+c['p2'][1]*(c['q_p2'][0]+c['q_p2'][1]*math.log(kp)),'pc':c['pc'][2]*ell*(c['app_pc'][0]+c['app_pc'][1]*math.log(kc))}
 simple='pc'if K==1 else 'sparse'if len(sh)==2 else'p2';pred=min(costs,key=costs.get)
 w=(costs['sparse']/(c['pc'][2]*ell)-c['app_pc'][0])/c['app_pc'][1]
 zcrit=math.tanh(w/2)
 # This is only the PC-vs-sparse model boundary, not PC-vs-P2 or true solver boundary.
 kcrit=None
 if beta>0:
  ecrit=(zcrit-eta)/beta
  if 0<=ecrit<1:kcrit=(1+ecrit)/(1-ecrit)
 return {'choice':pred,'simple':simple,'disagreement':pred!=simple,'predicted_cost':costs,'predicted_simple_over_model':costs[simple]/costs[pred],'z':z,'zcrit_PC_vs_sparse':zcrit,'Kcrit_PC_vs_sparse':kcrit,'beta':beta,'eta':eta,'alpha':alpha,'kappa_W':kp,'kappa_PC':kc,'n':n}
# Selection from descriptors only: bracket near-1 crossovers on two identical
# geometries, large reaction at K=1, thin geometry, and agreement controls.
spec=[
 ('A1',[28,36],1.05,.03,1,.2),
 ('A2',[28,36],1.5,.03,1,.2),
 ('A3',[28,36],1.75,.03,1,.2),
 ('A4',[28,36],2.,.03,1,.2),
 ('B1',[10,12,14],1.05,.03,1,.2),
 ('B2',[10,12,14],1.5,.03,1,.2),
 ('B3',[10,12,14],1.75,.03,1,.2),
 ('C1',[28,36],1.,.03,64,.1),
 ('C2',[10,12,14],1.,.015,32,.1),
 ('D1',[48,8,4],2.,.06,1,.1),
 ('D2',[48,8,4],1.25,.015,8,.4),
 ('D3',[48,8,4],1.,.03,1,.4),
]
rows=[]
for i,sh,K,D,q,T in spec:
 a=features(sh,K,D,q,T);rows.append({'id':i,'shape':sh,'K':K,'D':D,'q_scale':q,'T':T,'descriptor':a})
 print(i,sh,K,D,q,T,a['choice'],a['simple'],round(a['predicted_simple_over_model'],5))
assert len(rows)==12
assert sum(x['descriptor']['disagreement']for x in rows)==8
(N/'CASES.json').write_text(json.dumps({'source_policy_sha256':hashlib.sha256(p.read_bytes()).hexdigest(),'policy_commit':'0b4a924517e6989c0941f33cbe1e68885b0e88c3','selection':'purposive descriptor-only crossover, 8 disagreement and 4 control; not representative prevalence sample; no outcomes observed','rows':rows},indent=2)+'\n')
