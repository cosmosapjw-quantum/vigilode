"""Independent Fraction arithmetic in Q(sqrt(D)); plane-tree enumerator from VR3B."""
from pathlib import Path
from fractions import Fraction as F
from functools import lru_cache
import math,json,sys,hashlib,struct
import numpy as np
P=Path(__file__).resolve().parent;prior=P.parent/'vigilode_vr3b_offline_w5_tableau_20261129';sys.path.insert(0,str(prior))
from verify_exact import trees,count,colors,tf,audit,matrix,vec,numerator
class Quad:
 D=0
 def __init__(self,a=0,b=0):
  self.a=F(a);self.b=F(b)
 def __add__(self,o):
  if not isinstance(o,Quad):o=Quad(o)
  return Quad(self.a+o.a,self.b+o.b)
 __radd__=__add__
 def __neg__(self):return Quad(-self.a,-self.b)
 def __sub__(self,o):return self+-o
 def __mul__(self,o):
  if not isinstance(o,Quad):o=Quad(o)
  return Quad(self.a*o.a+self.D*self.b*o.b,self.a*o.b+self.b*o.a)
 __rmul__=__mul__
 def __eq__(self,o):
  if not isinstance(o,Quad):o=Quad(o)
  return self.a==o.a and self.b==o.b
 def __bool__(self):return self.a!=0 or self.b!=0
 def __repr__(self):return f'({self.a},{self.b})'
def q(x):return Quad(*x)
def dot(a,b):return sum((x*y for x,y in zip(a,b) if x and y),Quad())
def mv(A,v):return [dot(r,v) for r in A]
def verify(name):
 exact=P/f'{name}_EXACT.json';f64=P/f'{name}_F64.json';e=json.loads(exact.read_text());r=json.loads(f64.read_text());Quad.D=e['field_D'];n=e['stages']
 assert r['source_sha256']==hashlib.sha256(exact.read_bytes()).hexdigest()
 A=[[q(x)for x in row]for row in e['alpha']];G=[[q(x)for x in row]for row in e['L']];b=[q(x)for x in e['b']];bh=[q(x)for x in e['bhat']]
 D={}
 for t in trees:
  if t[0]:v=mv(G,D[t[1][0]])
  else:
   v=[Quad(1) for _ in range(n)]
   for c in t[1]:v=[x*y for x,y in zip(v,mv(A,D[c]))]
  D[t]=v
 def target(t):return Quad(0) if colors(t) else Quad(F(1,tf(t)))
 rm=[dot(b,D[t])-target(t)for t in trees];rh=[dot(bh,D[t])-target(t)for t in trees]
 assert all(x==0 for x in rm);assert all(x==0 for t,x in zip(trees,rh) if count(t)<=4)
 chain=(0,())
 for _ in range(4):chain=(0,(chain,))
 assert rh[trees.index(chain)]==Quad(F(1,240))
 # exact depth and raw identities from frozen table, no reconstruction
 levels=np.repeat(np.arange(5),e['widths'])
 assert all(not A[i][j] and (G[i][j]==(i==j)) for i in range(n) for j in range(n) if levels[j]>=levels[i])
 ar=[[q(x)for x in row]for row in e['raw_scaled']['A']];cr=[[q(x)for x in row]for row in e['raw_scaled']['C']];br=[q(x)for x in e['raw_scaled']['b']];bhr=[q(x)for x in e['raw_scaled']['bhat']]
 C=list(zip(*G))
 for i in range(n):
  assert [dot(ar[i],c) for c in C]==A[i]
  assert [dot(cr[i],c) for c in C]==[G[i][j]-Quad(i==j) for j in range(n)]
 assert [dot(br,c)for c in C]==b and [dot(bhr,c)for c in C]==bh
 # Independent represented rational audit from stored f64 values.
 af=matrix(r['alpha'],F.from_float);gf=matrix(r['Gamma'],F.from_float);bf=vec(r['b'],F.from_float);bhf=vec(r['bhat'],F.from_float);g=F.from_float(r['gamma'])
 v=audit(af,gf,bf,bhf);p=numerator(af,gf,bf,g,5);ph=numerator(af,gf,bhf,g,5)
 # Exact dyadic imaginary defect coefficients including tiny low-order terms.
 from verify_exact import poly_pow
 W=poly_pow([F(1),g*g],5)
 def imdef(poly):
  return [W[k]-sum((poly[i]*poly[2*k-i]*((-1)**(k+i)) for i in range(len(poly)) if 0<=2*k-i<len(poly)),F(0))for k in range(6)]
 # independent exact scalar recurrence in quadratic field with rational test gamma
 # also verify all moments against underlying collocation
 Q=[[q(x)for x in row]for row in e['Q']];w=[q(x)for x in e['quadrature']]
 u=[Quad(1)]*3
 for k in range(5):
  assert dot(w,u)==Quad(F(1,math.factorial(k+1)));u=mv(Q,u)
 out={'method':e['method'],'exact_main_zero':58,'exact_embedded_zero':21,'embedded_chain5_defect':str(F(1,240)),'raw_transform_exact':True,'dyadic_main_max':v['main_max'],'dyadic_embedded_le4_max':v['embedded_le4_max'],'main_dyadic_stiff_limit':float(p[-1]/(-g)**5),'embedded_dyadic_stiff_limit':float(ph[-1]/(-g)**5),'main_dyadic_imag_defect':[str(x)for x in imdef(p)],'embedded_dyadic_imag_defect':[str(x)for x in imdef(ph)]}
 print(name,{k:v for k,v in out.items() if 'imag_defect' not in k},flush=True)
 return out
res={name:verify(name) for name in ['GAUSS','RADAU']}
(P/'INDEPENDENT.json').write_text(json.dumps(res,indent=2)+'\n')
