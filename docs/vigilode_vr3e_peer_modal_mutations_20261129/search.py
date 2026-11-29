"""MathHarness drives actual algebra-preserving coefficient mutations (not posthoc labeling)."""
from pathlib import Path
import hashlib,json,zipfile,sys,random,math
import numpy as np
P=Path(__file__).resolve().parent
H=Path.home()/'vigilode-preserved/20261125-final-preflight/harness/mathharness-general-3.1.0';Z=Path.home()/'Dropbox/mathharness-general-3.1.0.zip'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
assert sha(Z)=='937ddfd13e860162e6bf454d0b3178c64d34a59de5c0d1df98dc513020f678ee'
with zipfile.ZipFile(Z) as z:
 m=json.loads(z.read('mathharness-general-3.1.0/SHA256SUMS.json'))
 for n,d in m['files'].items():
  f=(H/n).resolve();assert H in f.parents and sha(f)==d,n
sys.path.insert(0,str(H))
from mathharness_general.search.primitives import UCT,ProposalBandit,MapElites
from mathharness_general.exploration import explore
nodes=[[-1,-.5,0,.4,.8,1],[-1,-.6,-.2,.2,.6,1],[-1,-.8,-.3,.3,.8,1],[-1,-.75,-.25,.25,.75,1]]
n=6
D=np.diag(np.arange(1,n,dtype=float),1);Pas=np.array([[math.comb(j,i)if i<=j else 0 for j in range(n)]for i in range(n)],float)
vs=[np.vander(c,n,increasing=True)for c in nodes];vis=[np.linalg.inv(v)for v in vs]
radii=np.logspace(-3,3,41);angles=np.array([0,30,60,75,85,90])*math.pi/180
z=(-radii[:,None]*np.exp(1j*angles)).ravel()
ratios=[.8,1.,1.25]
def modal(g,mu,r):
 Th=np.diag(r**np.arange(n))@Pas
 beta=np.diag((1-np.array(mu))*r**np.arange(n-1)/np.arange(1,n),-1)
 a=beta+g*Th;b=Th-r*a@D
 return b,a,Th,beta
def assess(g,mu,ci):
 # Finite spectral radius, normalized per sample; constant ratio != stable variable products.
 peak=0.;imag=0.;worst=.0;co=0.;lead=0.;bounds=[]
 V,Vi=vs[ci],vis[ci];c=np.array(nodes[ci])
 for r in ratios:
  B,A,Th,bt=modal(g,mu,r);M=(B[None,:,:]+z[:,None,None]*bt[None,:,:])/(1-g*z[:,None,None])
  rho=np.max(np.abs(np.linalg.eigvals(M)),axis=1);pk=float(max(rho));peak=max(pk,peak);imag=max(imag,float(max(rho[5::6])))
  Bn=V@B@Vi;An=V@A@Vi;Tn=V@Th@Vi
  co=max(co,float(np.linalg.norm(Bn-Tn,np.inf)+np.linalg.norm(Tn,np.inf)+np.linalg.norm(An,np.inf)))
  d=(c-1)/r;df=(c**6-Bn@(d**6)-6*An@(d**5))/720
  lead=max(lead,float(np.linalg.norm(df,np.inf)))
  if r==1:
   l=np.zeros(n);l[0]=1.
   for j in range(1,n):l[j]=(l[:j]@B[:j,j])/(1-B[j,j])
   proj=float(abs(l@Vi@df));peak1=pk
  bounds.append(pk)
 # Penalize finite growth above one before optimizing leading defect and coefficient size.
 score=-(1500*max(0.,peak-1)+300*max(0.,peak1-1)+10*math.log10(1+1000*proj)+math.log10(1+co)+.25*math.log10(1+lead))
 return dict(score=score,peak=peak,peak_ratio1=peak1,imag_peak=imag,ratio_peaks=bounds,coefficient_norm=co,local_defect6_inf=lead,projected_fixed_defect6=proj)
rng=random.Random(1729)
choices=[list(range(11,28)),[-2,-1,0,1,2],[-2,-1,0,1,2],[-2,-1,0,1,2],[-2,-1,0,1,2],[-2,-1,0,1,2],list(range(4))]
tree=UCT(lambda p:choices[len(p)] if len(p)<len(choices) else [])
bandit=ProposalBandit(['UCT','mutation','crossover']);archive=MapElites();seen={};trace=[]
def record(k,mode,parent=None):
 if k in seen:return False
 g=k[0]/20;mu=[x/8 for x in k[1:6]];ci=k[6]
 row={'genome':list(k),'gamma':g,'mu':mu,'node_index':ci,'proposal':mode,'parent':parent,**assess(g,mu,ci)}
 old=max((v['score']for v in seen.values()),default=-math.inf);seen[k]=row;trace.append(row)
 cell=f'{int(g*5)}|{sum(x!=0 for x in mu)}|{ci}'
 improved=archive.insert(cell,row['score'],list(k));tree.backup(k,float(row['score']>old or improved));return improved or row['score']>old
for g in [11,12,13,16,18,20,21,22,23,24,26,27]:
 record((g,0,0,0,0,0,0),'base')
for k in range(8192):
 if len(seen)>=256:break
 arm=bandit.pick(rng);best=sorted(seen,key=lambda x:seen[x]['score'],reverse=True)[:24]
 if arm=='UCT':v=tuple(tree.propose(rng));p=None
 elif arm=='mutation':
  p=rng.choice(best);v=list(p);i=rng.randrange(len(v));v[i]=rng.choice(choices[i]);v=tuple(v)
 else:
  a,b=rng.sample(best,2);p=[list(a),list(b)];v=tuple(rng.choice([x,y])for x,y in zip(a,b))
 success=record(v,arm,list(p)if p is not None else None);bandit.update(arm,success)
assert len(seen)==256
best=sorted(seen.values(),key=lambda x:x['score'],reverse=True);selected=[]
for a in best:
 if not selected or all(a['genome'][:6]!=x['genome'][:6]for x in selected):selected.append(a)
 if len(selected)==2:break
old=[{'id':'P6B','gamma':.6194119750662505,'mu':[0]*5,'node_index':0,**assess(.6194119750662505,[0]*5,0)},{'id':'P6C','gamma':1.0870802406372967,'mu':[0]*5,'node_index':0,**assess(1.0870802406372967,[0]*5,0)},{'id':'R110','gamma':1.1,'mu':[0]*5,'node_index':0,**assess(1.1,[0]*5,0)}]
out={'manifest_files':len(m['files']),'archive_sha':sha(Z),'unique':len(seen),'proposal_counts':{a:sum(x['proposal']==a for x in trace)for a in ['base','UCT','mutation','crossover']},'map_elites_cells':len(archive.cells),'bandit':bandit.ab,'selected':selected,'originals':old,'nodes':nodes,'trace':trace,'scope':'finite spectral scan, not A-stability or variable-product stability; actual mutation/evaluation loop'}
(P/'SEARCH.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print('HARNESS',len(m['files']),len(seen),out['proposal_counts'],len(archive.cells))
for x in old+selected:print('CANDIDATE',x)
