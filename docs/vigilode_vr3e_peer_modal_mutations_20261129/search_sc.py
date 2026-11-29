from pathlib import Path
import sys,json,math,random
from fractions import Fraction as F
import sympy as s
P=Path(__file__).resolve().parent
env={'__file__':str(P/'search.py')}
exec((P/'search.py').read_text().split('rng=random.Random(1729)')[0],env)
assess=env['assess'];UCT=env['UCT'];ProposalBandit=env['ProposalBandit'];MapElites=env['MapElites']
n=6;R=s.Rational;c=s.Matrix([-1,R(-1,2),0,R(2,5),R(4,5),1]);V=s.Matrix(n,n,lambda i,j:c[i]**j);Vi=V.inv();d=c-s.ones(n,1)
D=s.zeros(n)
for j in range(1,n):D[j-1,j]=j
Pas=s.Matrix(n,n,lambda i,j:s.binomial(j,i)if i<=j else 0)
c6=Vi*c.applyfunc(lambda x:x**6);d6=Vi*d.applyfunc(lambda x:x**6);d5=Vi*d.applyfunc(lambda x:x**5)
# exact projected defect as rational arithmetic
def lead(g,mu):
 beta=s.zeros(n)
 for i in range(1,n):beta[i,i-1]=(1-mu[i-1])/i
 a=beta+g*Pas;b=Pas-a*D;l=s.zeros(1,n);l[0]=1
 for j in range(1,n):l[j]=sum(l[i]*b[i,j]for i in range(j))/(1-b[j,j])
 return (l*(c6-b*d6-6*a*d5))[0]
def candidate(k):
 g=R(k[0],20);mu=[R(v,8)for v in k[1:]]
 f0=lead(g,mu+[R(0)]);f1=R(7,8)*lead(g,mu+[R(1,8)]);slope=8*(f1-f0)
 if slope==0:return None
 q=-f0/slope
 if abs(q)>R(1,4):return None
 assert lead(g,mu+[q])==0
 vals=mu+[q]
 a=assess(float(g),list(map(float,vals)),0)
 return {'genome':list(k),'gamma_exact':str(g),'mu_exact':[str(v)for v in vals],'node_index':0,'gamma':float(g),'mu':list(map(float,vals)),**a}
choices=[list(range(11,28))]+[[-2,-1,0,1,2]]*4
tree=UCT(lambda p:choices[len(p)]if len(p)<5 else []);bandit=ProposalBandit(['UCT','mutate','cross']);arc=MapElites();rng=random.Random(1730);attempted=set();valid={};trace=[]
for _ in range(1024):
 if len(valid)>=128:break
 mode=bandit.pick(rng);best=sorted(valid,key=lambda k:valid[k]['score'],reverse=True)[:20]
 if mode=='UCT' or not best:k=tuple(tree.propose(rng))
 elif mode=='mutate':
  k=list(rng.choice(best));j=rng.randrange(5);k[j]=rng.choice(choices[j]);k=tuple(k)
 else:
  a=rng.choice(best);b=rng.choice(best);k=tuple(rng.choice([x,y])for x,y in zip(a,b))
 if k in attempted:bandit.update(mode,False);continue
 attempted.add(k);r=candidate(k);success=False
 if r:
  r['proposal']=mode;valid[k]=r;success=arc.insert(str((k[0]//2,sum(x!=0 for x in k[1:]))),r['score'],list(k))
 trace.append({'genome':list(k),'accepted_exact_constraint':bool(r),'proposal':mode,'score':r['score']if r else None})
 tree.backup(k,float(success));bandit.update(mode,success)
assert valid
best=max(valid.values(),key=lambda x:x['score'])
out={'attempted':len(attempted),'valid':len(valid),'selected':best,'trace':trace,'valid_rows':list(valid.values()),'map_cells':len(arc.cells),'bandit':bandit.ab,'scope':'exact fixed-step principal defect cancellation, finite stability scan'}
(P/'SC_SEARCH.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n');print('SC',len(attempted),len(valid),best,flush=True)
