"""Independent exact checker: plane-tree enumeration, Fraction, and direct Taylor jets."""
from pathlib import Path
from fractions import Fraction as F
from functools import lru_cache
import itertools,math,json,struct,hashlib
import sympy as sp
P=Path(__file__).resolve().parent;ROOT=P.parent.parent
@lru_cache(None)
def count(t):return 1+sum(count(c) for c in t[1])
@lru_cache(None)
def colors(t):return t[0]+sum(colors(c) for c in t[1])
@lru_cache(None)
def tf(t):return count(t)*math.prod(tf(c) for c in t[1])
@lru_cache(None)
def ordered(n):
 if n==0:return ((),)
 return tuple((k,)+s for k in range(1,n+1) for s in ordered(n-k))
@lru_cache(None)
def plane(n):
 if n==1:return frozenset([(0,())])
 out={(1,(c,)) for c in plane(n-1)}
 for parts in ordered(n-1):
  for ch in itertools.product(*(plane(k) for k in parts)):out.add((0,tuple(sorted(ch))))
 return frozenset(out)
trees=sorted((t for n in range(1,6) for t in plane(n)),key=lambda t:(count(t),t))
assert [len(plane(n)) for n in range(1,6)]==[1,2,5,13,37]
def matrix(m,convert=F):return [[convert(x) for x in row] for row in m]
def vec(v,convert=F):return [convert(x) for x in v]
def dot(a,b):return sum((x*y for x,y in zip(a,b) if x and y),F(0))
def mv(a,v):return [dot(row,v) for row in a]
def tw(A,G):
 D={}
 n=len(A)
 for t in trees:
  if t[0]:w=mv(G,D[t[1][0]])
  else:
   q=[mv(A,D[x]) for x in t[1]]
   w=[math.prod(v[i] for v in q) for i in range(n)]
  D[t]=w
 return D
def target(t):return F(0) if colors(t) else F(1,tf(t))
chain=(0,())
for _ in range(4):chain=(0,(chain,))
def audit(A,G,b,bh,expected_delta=F(0),exact=False):
 V=tw(A,G);r=[dot(b,V[t])-target(t) for t in trees];rh=[dot(bh,V[t])-target(t) for t in trees]
 if exact:
  assert not any(r)
  assert rh==[expected_delta if t==chain else F(0) for t in trees]
 return {'main_max':float(max(map(abs,r))),'embedded_le4_max':float(max(abs(v) for t,v in zip(trees,rh) if count(t)<=4)),'embedded_grade5_max':float(max(abs(v) for t,v in zip(trees,rh) if count(t)==5)),'main_max_by_order':[float(max(abs(v) for t,v in zip(trees,r) if count(t)==n)) for n in range(1,6)],'main_fat_max':float(max(abs(v) for t,v in zip(trees,r) if colors(t))),'main_residuals':[str(v) for v in r],'embedded_residuals':[str(v) for v in rh]}
# direct vector Taylor algebra, unrelated to tree enumeration
N=5;zero=[F(0)]*(N+1)
def add(a,b):return [x+y for x,y in zip(a,b)]
def scale(a,s):return [x*s for x in a]
def mul(a,b):return [sum((a[j]*b[i-j] for j in range(i+1)),F(0)) for i in range(N+1)]
def shift(a):return [F(0)]+a[:-1]
def const(a):return [F(a)]+zero[1:]
def f(v):
 x,y=v; xx=mul(x,x); yy=mul(y,y);xy=mul(x,y)
 return [add(add(add(add(const(1),x),xy),mul(yy,y)),mul(xx,xx)),add(add(add(const(2),scale(x,-1)),scale(yy,2)),add(mul(xx,x),scale(mul(x,yy),-1)))]
def comb(rows,w):
 return [[sum((a*v[j][k] for a,v in zip(w,rows) if a),F(0)) for k in range(N+1)] for j in range(2)]
def action(T,u):return [[sum((T[i][j]*u[j][k] for j in range(2)),F(0)) for k in range(N+1)] for i in range(2)]
def jet(A,L,b,bh,g,T):
 y0=[const(F(1,5)),const(F(-1,7))]
 ks=[]
 for i in range(len(A)):
  a=comb(ks,A[i][:i]);d=comb(ks,L[i][:i])
  r=[add(x,shift(scale(v,g))) for x,v in zip(map(shift,f([add(x,z) for x,z in zip(y0,a)])),action(T,d))]
  u=[list(zero),list(zero)]
  for k in range(1,N+1):
   for j in range(2):u[j][k]=r[j][k]+g*sum(T[j][l]*u[l][k-1] for l in range(2))
  ks.append(u)
 out=[add(x,z) for x,z in zip(y0,comb(ks,b))]
 emb=[add(x,z) for x,z in zip(y0,comb(ks,bh))]
 gold=[v[:] for v in y0]
 for k in range(1,N+1):
  q=f(gold)
  for j in range(2):gold[j][k]=q[j][k-1]/k
 assert out==gold and all(x[:5]==y[:5] for x,y in zip(emb,gold))
 return {'gamma':str(g),'T':[[str(v) for v in row] for row in T],'main_taylor_through5_exact':True,'embedded_through4_exact':True,'embedded_degree5_defect':[str(x[5]-y[5]) for x,y in zip(emb,gold)]}
def poly_mul(a,b):
 c=[F(0)]*(len(a)+len(b)-1)
 for i,x in enumerate(a):
  for j,y in enumerate(b):c[i+j]+=x*y
 return c
def poly_pow(a,n):
 r=[F(1)]
 for _ in range(n):r=poly_mul(r,a)
 return r
def numerator(A,G,b,g,d):
 n=len(A);Nmat=[[A[i][j]+G[i][j]-(g if i==j else 0) for j in range(n)] for i in range(n)]
 u=[F(1)]*n;P=poly_pow([1,-g],d)
 for k in range(d):
  q=dot(b,u);p=poly_pow([1,-g],d-1-k)
  for j,v in enumerate(p):P[j+k+1]+=q*v
  u=mv(Nmat,u)
 assert u==[0]*n
 return P
def main():
 q=json.loads((P/'TABLE_EXACT.json').read_text());r=json.loads((P/'TABLE_F64.json').read_text());A=matrix(q['alpha']);L=matrix(q['L']);b=vec(q['b']);bh=vec(q['bhat'])
 assert r['source_sha256']==hashlib.sha256((P/'TABLE_EXACT.json').read_bytes()).hexdigest()
 assert set(tuple_tree(x['tree']) for x in q['trees'])==set(trees)
 exact=audit(A,L,b,bh,F(1,1000),True)
 # Verify all stored raw transform identities exactly; independent fraction arithmetic.
 raw=q['raw_scaled'];Ar=matrix(raw['A_scaled']);Cr=matrix(raw['C_scaled']);br=vec(raw['b_scaled']);bhr=vec(raw['bhat_scaled']);cols=list(zip(*L))
 for i in range(len(A)):
  assert [dot(Ar[i],c) for c in cols]==A[i]
  assert [dot(Cr[i],c) for c in cols]==[x-(i==j) for j,x in enumerate(L[i])]
 assert [dot(br,c) for c in cols]==b and [dot(bhr,c) for c in cols]==bh
 g=F.from_float(r['gamma']);Af=matrix(r['alpha'],lambda x:F.from_float(float(x)));Gf=matrix(r['Gamma'],F.from_float);bf=vec(r['b'],F.from_float);bhf=vec(r['bhat'],F.from_float)
 f64=audit(Af,Gf,bf,bhf)
 p=numerator(Af,Gf,bf,g,5);ph=numerator(Af,Gf,bhf,g,5)
 # Exact rational interval polynomial signs for algebraic gamma, both main and embedded.
 x,z,t=sp.symbols('x z t',real=True);gpoly=sp.Poly(sum(sp.Integer(a)*x**i for i,a in enumerate(q['gamma']['polynomial_low_to_high'])),x)
 iv=tuple(sp.Rational(v) for v in q['gamma']['isolating_interval']);assert gpoly.count_roots(*iv)==1
 co=[sp.expand(sum(sp.binomial(5,j)*(-x)**j/sp.factorial(k-j) for j in range(k+1))) for k in range(6)]
 assert sp.Poly(120*co[5],x)==gpoly
 Q=sum(co[k]*z**k for k in range(5))
 def mul_iv(a,b):
  v=[i*j for i in a for j in b];return min(v),max(v)
 def evaluate(poly):
  a=(sp.S.Zero,sp.S.Zero)
  for k in sp.Poly(poly,x).rem(gpoly).all_coeffs():
   u,v=mul_iv(a,iv);a=(u+k,v+k)
  return a
 st={}
 for name,pol in [('main',Q),('embedded',Q+sp.Rational(1,1000)*z**5)]:
  D=sp.Poly(sp.expand((1+x*x*t*t)**5-pol.subs(z,sp.I*t)*pol.subs(z,-sp.I*t)),t)
  # lower coefficients vanish modulo the algebraic root polynomial
  assert all(sp.Poly(D.nth(k),x).rem(gpoly).is_zero for k in range(11) if k not in [6,8,10])
  vals=[evaluate(D.nth(k)) for k in [6,8,10]]
  assert all(a>0 for a,b in vals)
  st[name]={'positive_defect_bounds':[[str(a),str(b)] for a,b in vals],'midpoints':[float((a+b)/2) for a,b in vals],'scalar_A_stable':True,'scalar_L_stable':name=='main'}
 # actual represented f64 scalar polynomial defect coefficients (not certify A/L stability)
 def imag_def(poly):
  prod=poly_mul([v*F((-1)**(i//2)) for i,v in enumerate(poly) if i%2==0],[F(1)]) if False else None
  # complex polynomial product P(iy)*P(-iy) even coefficients
  W=poly_pow([F(1),g*g],5);out=[]
  for k in range(6):
   v=sum((poly[i]*poly[2*k-i]*((-1)**(k+i)) for i in range(len(poly)) if 0<=2*k-i<len(poly)),F(0))
   out.append(W[k]-v)
  return out
 dyadic={'main_numerator_degree5':str(p[5]),'main_stiff_limit':float(p[5]/(-g)**5),'embedded_stiff_limit':float(ph[5]/(-g)**5),'main_imag_defect':[str(x) for x in imag_def(p)],'embedded_imag_defect':[str(x) for x in imag_def(ph)],'main_numerator':[str(x) for x in p],'embedded_numerator':[str(x) for x in ph]}
 old=[]
 for id in ['D5F_r01','D6L_r04']:
  v=json.loads((ROOT/'research/production_loop_20261116/level_tableau/candidates'/f'{id}.json').read_text());a=matrix(v['alpha']);g0=matrix(v['Gamma']);w=vec(v['b']);wh=vec(v['bhat'])
  o=audit(a,g0,w,wh)
  # independent merge of all unary color variants yields ordinary exact-J weights
  def erase(t):return (0,tuple(sorted(erase(c) for c in t[1])))
  @lru_cache(None)
  def symmetry(t):
   from collections import Counter
   return math.prod(symmetry(c) for c in t[1])*math.prod(math.factorial(m) for m in Counter(t[1]).values())
  V=tw(a,g0);m={}
  for t in trees:
   k=erase(t);m[k]=m.get(k,F(0))+F(symmetry(k),symmetry(t))*dot(w,V[t])
  merge=max(abs(v-target(k)) for k,v in m.items());assert merge<F(1,10**25)
  old.append({'id':id,'ordinary_merged_max':float(merge),'W_main_max':o['main_max'],'W_fat_max':o['main_fat_max'],'W_embedded_le4_max':o['embedded_le4_max'],'W_by_order':o['main_max_by_order']})
 jets=[jet(A,L,b,bh,g0,T) for g0,T in [(F(0),[[F(2),F(-1)],[F(3),F(4)]]),(F(1,4),[[F(2),F(-1)],[F(3),F(4)]]),(F(2,7),[[F(-3),F(5)],[F(1),F(0)]])]]
 out={'exact':exact,'f64':f64,'raw_transform_exact':True,'independent_jet':jets,'scalar_stability':st,'dyadic_scalar':dyadic,'historical':old,'tree_counts':[len(plane(i)) for i in range(1,6)]}
 (P/'VERIFICATION.json').write_text(json.dumps(out,indent=2)+'\n')
 print('EXACT',exact['main_max'],exact['embedded_le4_max'],exact['embedded_grade5_max'],'jets',len(jets))
 print('F64',f64['main_max'],f64['embedded_le4_max'],'raw exact',True,'stiff limit rounded',dyadic['main_stiff_limit'],'defect coeff',list(map(float,map(F,dyadic['main_imag_defect']))))
 print('STABILITY',[(k,v['midpoints']) for k,v in st.items()]);print('HISTORICAL',old)
def tuple_tree(t):return (t[0],tuple(tuple_tree(c) for c in t[1]))
if __name__=='__main__':main()
