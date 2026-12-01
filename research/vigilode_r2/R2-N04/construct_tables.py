"""Bounded new gamma mutations of the fixed D6 Gauss sweep family."""
from pathlib import Path
from fractions import Fraction as F
from dataclasses import dataclass
from math import comb,factorial,isqrt
import json,hashlib,sys,zipfile,random,math,struct
N=Path(__file__).resolve().parent;R=N.parents[2];P=R/'docs/vigilode_vr3d_static_common_w_20261129'
def read(p):return json.loads(Path(p).read_text())
def put(p,x):Path(p).write_text(json.dumps(x,indent=2,ensure_ascii=False,allow_nan=False)+'\n')
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
# Authenticate original MathHarness, actual UCT ordering.
lock=read(N.parent/'R2-N01/INPUT_LOCK.json');H=Path(lock['mathharness_source']);Z=Path(lock['mathharness_archive'])
assert sha(Z)==lock['mathharness_sha256']
with zipfile.ZipFile(Z) as z:
 m=json.loads(z.read('mathharness-general-3.1.0/SHA256SUMS.json'))
 for f,h in m['files'].items():assert (H/f).resolve().is_relative_to(H.resolve()) and sha(H/f)==h
sys.path.insert(0,str(H))
from mathharness_general.search.primitives import UCT
sys.path.insert(0,str(R/'docs/vigilode_vr3b_offline_w5_tableau_20261129'))
from verify_exact import trees,count,colors,tf,audit,numerator
reg=read(N/'PROTOCOL.json')['full_table_registry'];assert len(reg)==8 and len(set(reg))==8
tree=UCT(lambda p:sorted(reg) if len(p)==0 else [])
rng=random.Random(20261201);seq=[];trace=[]
for _ in range(8):
 key=tuple(tree.propose(rng));assert len(key)==1 and key[0] in reg
 fresh=key[0] not in seq;tree.backup(key,float(fresh));trace.append({'key':key,'coverage_reward':int(fresh)})
 if fresh:seq.append(key[0])
assert set(seq)==set(reg) and len(seq)==8
put(N/'PROPOSALS.json',{'archive_sha256':sha(Z),'manifest_files':len(m['files']),'seed':20261201,'uct_calls':8,'unique':len(seq),'trace':trace,'registry':reg,'actual_order':seq,'reward_scope':'coverage only; no measured performance reward'})
@dataclass(frozen=True)
class Q15:
 a:F=F(0);b:F=F(0)
 def __add__(self,x):
  if not isinstance(x,Q15):x=Q15(F(x))
  return Q15(self.a+x.a,self.b+x.b)
 __radd__=__add__
 def __neg__(self):return Q15(-self.a,-self.b)
 def __sub__(self,x):return self+-x
 def __mul__(self,x):
  if not isinstance(x,Q15):x=Q15(F(x))
  return Q15(self.a*x.a+15*self.b*x.b,self.a*x.b+self.b*x.a)
 __rmul__=__mul__
 def __bool__(self):return bool(self.a or self.b)
 def pair(self):return [str(self.a),str(self.b)]
def q(x):return Q15(*map(F,x))
def dot(a,b):return sum((x*y for x,y in zip(a,b) if x and y),Q15())
def mv(A,v):return [dot(r,v)for r in A]
def mm(A,B):return [[dot(r,c)for c in zip(*B)]for r in A]
def vec(v):return [q(x)for x in v]
def mat(v):return [vec(x)for x in v]
base=read(P/'D6_EXACT.json');hist=read(P/'D6LL_EXACT.json');gauss=read(R/'docs/vigilode_vr3c_exact_collocation_w5_20261129/GAUSS_EXACT.json')
A=mat(base['alpha']);L=mat(base['L']);Q=mat(gauss['Q']);w=vec(gauss['quadrature']);n=16
assert n==base['stages'] and base['widths']==[1,3,3,3,3,3] and len(A)==len(L)==n
I=[[Q15(F(i==j))for j in range(n)]for i in range(n)]
Lin=[r[:] for r in I]
for i in range(n):
 for j in range(i):Lin[i][j]=-sum((L[i][k]*Lin[k][j]for k in range(j,i)),Q15())
assert mm(L,Lin)==I==mm(Lin,L)
Ar=mm(A,Lin);Cr=[[I[i][j]-Lin[i][j]for j in range(n)]for i in range(n)]
assert mm(Ar,L)==A and mm(Cr,L)==[[L[i][j]-I[i][j]for j in range(n)]for i in range(n)]
# Exact graph depth from actual nonzero transformed raw entries, diag excluded.
depth=[]
for i in range(n):
 assert all(not Ar[i][j] and not Cr[i][j] for j in range(i,n))
 depth.append(1+max([depth[j]for j in range(i)if Ar[i][j]or Cr[i][j]] or [0]))
assert depth==[1]+[i for i in range(2,7)for _ in range(3)]
v=[Q15(F(1))]*3
for k in range(6):
 assert dot(w,v)==Q15(F(1,factorial(k+1)));v=mv(Q,v)
# W elementary weights, independent of positive g after normalization of T.
V={}
for t in trees:
 if t[0]:v=mv(L,V[t[1][0]])
 else:
  v=[Q15(F(1))]*n
  for ch in t[1]:v=[a*b for a,b in zip(v,mv(A,V[ch]))]
 V[t]=v
assert len(trees)==58 and sum(count(t)<=4 for t in trees)==21
p=lambda k,a:sum(F(comb(6,j)*(-1)**j,factorial(k-j))*a**j for j in range(k+1))
m=lambda k,a:sum(F(comb(k,j),factorial(j+1))*(-a)**(k-j) for j in range(k+1))
def poly(g,beta,kappa,theta,embedded):
 a=theta*g;x=[p(k,a)for k in range(7)];x[6]+=beta*m(5,a)
 if embedded:x[5]+=F(1,2)*m(4,a);x[6]+=kappa*m(5,a)-F(1,2)*a*m(4,a)
 return x
def defect(P,a):
 return [F(comb(6,k))*a**(2*k)-sum((-1)**(k+i)*P[i]*P[2*k-i]for i in range(7)if 0<=2*k-i<7)for k in range(7)]
def evalpoly(P,z):return sum(x*z**i for i,x in enumerate(P))
# exact rounding from rational sqrt(15) bracket; no approximation of the proof.
D=10**100;sr=isqrt(15*D*D);S=(F(sr,D),F(sr+1,D))
def rnd(x):
 a,b=sorted([x.a+x.b*S[0],x.a+x.b*S[1]])
 v=float((a+b)/2);f=F.from_float(v)
 lo=(f+F.from_float(math.nextafter(v,-math.inf)))/2;hi=(f+F.from_float(math.nextafter(v,math.inf)))/2
 assert lo<a<=b<hi
 return v
def bits(x):return struct.unpack('<Q',struct.pack('<d',x))[0]
def fracmat(a):return [[F.from_float(x)for x in r]for r in a]
def frdot(a,b):return sum((x*y for x,y in zip(a,b)if x and y),F(0))
def frmm(A,B):return [[frdot(r,c)for c in zip(*B)]for r in A]
def raw_scalar(A,C,b,g,theta):
 # Exact raw U interpretation, transform to K using actual represented L=(I-C)^-1.
 n=len(A);L=[[F(i==j)for j in range(n)]for i in range(n)]
 for i in range(n):
  for j in range(i):L[i][j]=sum(C[i][k]*L[k][j]for k in range(j,i))
 a=[[g*x for x in r]for r in frmm(A,L)]
 G=[[g*x for x in r]for r in L]
 B=[g*frdot(b,c)for c in zip(*L)]
 Gt=[[theta*x for x in r]for r in G]
 return a,G,B,numerator(a,Gt,B,theta*g,6)
rows=[];outdir=N/'tables';outdir.mkdir(exist_ok=False)
for gs in seq:
 g=F(gs);beta=-p(6,g)/m(5,g);eta=F(1,2);kap=eta*g*m(4,g)/m(5,g)
 b=[Q15()]*n;bh=[Q15()]*n
 for i in range(3):b[13+i]=(1+beta)*w[i];b[10+i]=-beta*w[i]
 bh=b[:]
 for i in range(3):bh[10+i]=bh[10+i]+(eta-kap)*w[i];bh[7+i]=bh[7+i]-eta*w[i];bh[13+i]=bh[13+i]+kap*w[i]
 for t in trees:
  target=Q15(F(0)if colors(t)else F(1,tf(t)))
  assert dot(b,V[t])==target,(gs,t)
  if count(t)<=4:assert dot(bh,V[t])==target,(gs,t,'embedded')
 assert any(dot(bh,V[t])!=Q15(F(0)if colors(t)else F(1,tf(t))) for t in trees if count(t)==5)
 br=[dot(b,c)for c in zip(*Lin)];bhr=[dot(bh,c)for c in zip(*Lin)];er=[a-b for a,b in zip(br,bhr)]
 assert [dot(br,c)for c in zip(*L)]==b and [dot(bhr,c)for c in zip(*L)]==bh
 # Verify polynomial formula via the original unrolled scalar sweep equation,
 # directly in the quadratic field (not through moments).
 oracle=[]
 for theta in [F(4,5),F(1),F(6,5)]:
  for z in [F(-1),F(-100),F(1,8)]:
   a=theta*g;ks=[Q15()]*n
   for i in range(n):
    rhs=z*(Q15(F(1))+dot(A[i][:i],ks[:i]))+a*z*dot(L[i][:i],ks[:i])
    ks[i]=rhs*F(1,1)/(1-a*z) if False else rhs*(1/(1-a*z))
   for row,emb in [(b,False),(bh,True)]:
    v=Q15(F(1))+dot(row,ks);r=evalpoly(poly(g,beta,kap,theta,emb),z)/(1-a*z)**6
    assert v==Q15(r),(gs,theta,z,emb)
   oracle.append({'theta':str(theta),'z':str(z)})
 # Round raw U data directly with exact nearest-bin proof.
 aa=[[rnd(x*(1/g))for x in row]for row in Ar];cc=[[rnd(x)for x in row]for row in Cr]
 bb=[rnd(x*(1/g))for x in br];ee=[rnd(x*(1/g))for x in er];gf=rnd(Q15(g))
 A0,C0=fracmat(aa),fracmat(cc);b0=list(map(F.from_float,bb));e0=list(map(F.from_float,ee));gg=F.from_float(gf)
 a0,G0,B0,P0=raw_scalar(A0,C0,b0,gg,F(1));_,_,Bh0,Ph0=raw_scalar(A0,C0,[x-y for x,y in zip(b0,e0)],gg,F(1))
 rep=audit(a0,G0,B0,Bh0)
 ideal={};represented={}
 for name,emb,rw,pr in [('main',False,b0,P0),('embedded',True,[x-y for x,y in zip(b0,e0)],Ph0)]:
  pol=poly(g,beta,kap,F(1),emb);df=defect(pol,g);assert pol[-1]==0
  rp=defect(pr,gg);lead=next((i for i,x in enumerate(rp)if x),None)
  theta=F(4,5);p4=poly(g,beta,kap,theta,emb);_,_,_,p4r=raw_scalar(A0,C0,rw,gg,theta)
  ideal[name]={'numerator':list(map(str,pol)),'imag_defect':list(map(str,df)),'coefficient_nonnegative_A_sufficient':all(x>=0 for x in df),'stiff_limit':'0','theta_4_5_stiff_limit':str(p4[-1]/(theta*g)**6),'theta_4_5_stiff_limit_float':float(p4[-1]/(theta*g)**6),'theta_4_5_stiff_necessary_pass':abs(p4[-1])<=(theta*g)**6}
  represented[name]={'numerator':list(map(str,pr)),'imag_defect':list(map(str,rp)),'stiff_limit':str(pr[-1]/gg**6),'leading_defect_degree':None if lead is None else 2*lead,'leading_defect_sign':0 if lead is None else (1 if rp[lead]>0 else -1),'coefficient_nonnegative_A_sufficient':all(x>=0 for x in rp),'exact_L':pr[-1]==0,'theta_4_5_stiff_limit':str(p4r[-1]/(theta*gg)**6),'theta_4_5_stiff_limit_float':float(p4r[-1]/(theta*gg)**6)}
 # Independently verify exact historical control identity and literal raw bits.
 if g==F(1,3):
  assert b==vec(hist['b']) and bh==vec(hist['bhat'])
  v=read(P/'D6LL_TABLE.json');assert aa==v['raw_A'] and cc==v['Cscaled'] and bb==v['raw_b'] and ee==v['raw_e'] and gf==v['gamma']
 words=[gf]+[x for a in (aa,cc)for r in a for x in r]+bb+ee
 payload={'gamma':str(g),'beta':str(beta),'kappa':str(kap),'widths':base['widths'],'depths':depth,'exact_b':[x.pair()for x in b],'exact_bhat':[x.pair()for x in bh],'raw_f64':{'gamma':gf,'A':aa,'C':cc,'b':bb,'error':ee},'raw_bits_sha256':hashlib.sha256(b''.join(struct.pack('<Q',bits(x))for x in words)).hexdigest(),'raw_words':len(words),'exact_source_A_L_sha256':sha(P/'D6_EXACT.json'),'ideal':ideal,'represented':represented,'represented_raw_backtransform_main_max':rep['main_max'],'represented_raw_backtransform_embedded_max':rep['embedded_le4_max'],'exact_main_tree_checks':58,'exact_embedded_tree_checks':21,'exact_original_scalar_pair_checks':2*len(oracle),'control_exact_identity':g==F(1,3),'admission':'REJECTED_SCOPED_FAMILY_STABILITY'}
 dest=outdir/(gs.replace('/','_')+'.json');put(dest,payload)
 rows.append({'gamma':gs,'beta':str(beta),'kappa':str(kap),'main_A_coeff':ideal['main']['coefficient_nonnegative_A_sufficient'],'embedded_A_coeff':ideal['embedded']['coefficient_nonnegative_A_sufficient'],'stale_main':ideal['main']['theta_4_5_stiff_limit_float'],'stale_embedded':ideal['embedded']['theta_4_5_stiff_limit_float'],'raw_main_leading_defect_sign':represented['main']['leading_defect_sign'],'raw_embedded_leading_defect_sign':represented['embedded']['leading_defect_sign'],'raw_main_Wmax':rep['main_max'],'raw_embedded_Wmax':rep['embedded_le4_max'],'artifact':str(dest.relative_to(R)),'sha256':sha(dest),'decision':'REJECTED'})
 print(gs,'order 58/21','A coeff',rows[-1]['main_A_coeff'],rows[-1]['embedded_A_coeff'],'stale',rows[-1]['stale_main'],rows[-1]['stale_embedded'],flush=True)
put(N/'TABLE_RESULTS.json',{'status':'PASS_EXACT_CONSTRUCTION_REJECT_ALL_FOR_STALE_ROBUST_SCOPE','count':len(rows),'new_mutations':7,'historical_control':1,'exact_W5_checks':8*58,'exact_W4_checks':8*21,'exact_scalar_pair_checks':8*18,'raw_words_nearest_rounded':8*545,'depth':6,'stages':16,'rows':rows,'nonclaim':'No native execution or general A-stability proof from coefficient-negative tests alone; family obstruction independently established.'})
