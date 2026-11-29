"""Offline exact collocation tableau construction in quadratic number fields."""
from pathlib import Path
import json,math,sys,hashlib,struct
import sympy as s
import numpy as np
P=Path(__file__).resolve().parent;prior=P.parent/'vigilode_vr3b_offline_w5_tableau_20261129';sys.path.insert(0,str(prior))
from construct import T,IX,black,density,size,CHAIN
from sympy.polys.domains import QQ
R=s.Rational
def construct(rad):
 D=6 if rad else 15
 r=s.sqrt(D);field=QQ.algebraic_field(r)
 c=[(4-r)/10,(4+r)/10,s.S.One] if rad else [R(1,2)-r/10,R(1,2),R(1,2)+r/10]
 x=s.symbols('x')
 pol=[s.Poly(s.expand(s.prod((x-c[k])/(c[j]-c[k]) for k in range(3) if k!=j)),x,extension=r).as_expr() for j in range(3)]
 integ=[s.integrate(p,x) for p in pol]
 Q=[[s.simplify(v.subs(x,t)-v.subs(x,0)) for v in integ] for t in c];w=[s.simplify(v.subs(x,1)-v.subs(x,0)) for v in integ]
 assert all(s.simplify(sum(Q[i])-c[i])==0 for i in range(3))
 assert all(s.simplify(sum(w[i]*c[i]**k for i in range(3))-R(1,k+1))==0 for k in range(5))
 n=13;A=s.zeros(n);L=s.eye(n);b=s.zeros(n,1);bh=s.zeros(n,1)
 for i in range(3):A[i+1,0]=c[i];L[i+1,0]=-1
 for l in range(2,5):
  i0=1+3*(l-1);j0=i0-3
  for i in range(3):
   for j in range(3):A[i0+i,j0+j]=Q[i][j]
   L[i0+i,j0+i]=-1
 for i in range(3):b[10+i]=w[i];bh[10+i]=R(3,2)*w[i];bh[7+i]=-R(1,2)*w[i]
 def f(v):return field.from_sympy(s.sympify(v))
 aa=[[f(A[i,j]) for j in range(n)]for i in range(n)];ll=[[f(L[i,j]) for j in range(n)]for i in range(n)];bb=[f(v)for v in b];be=[f(v)for v in bh]
 def dot(a,b):return sum((x*y for x,y in zip(a,b)),field.zero)
 V=[]
 for t in T:
  if t[0]:v=[dot(row,V[IX[t[1][0]]]) for row in ll]
  else:
   v=[field.one]*n
   for ch in t[1]:v=[u*dot(row,V[IX[ch]]) for u,row in zip(v,aa)]
  V.append(v)
 main=[dot(bb,v)-f(0 if black(t) else R(1,density(t))) for t,v in zip(T,V)]
 emb=[dot(be,v)-f(0 if black(t) else R(1,density(t))) for t,v in zip(T,V)]
 assert all(x==field.zero for x in main);assert all(v==field.zero for t,v in zip(T,emb) if size(t)<=4)
 assert emb[IX[CHAIN]]==f(R(1,240)) # K5-K4 pure f fifth moment 1/120; extrap half
 # scalar exact-J polynomial coefficients: k=0..4 moments of (Q-gI)^k
 g,z,y=s.symbols('g z y',real=True);G=s.Poly(1-25*g+200*g*g-600*g**3+600*g**4-120*g**5,g);iv=G.intervals(eps=R(1,10**80))[2][0]
 # identity via exact quadrature moments, independently check Q powers
 Qs=s.Matrix(Q);ws=s.Matrix([w]);ones=s.ones(3,1)
 for k in range(5):assert s.simplify((ws*Qs**k*ones)[0]-R(1,math.factorial(k+1)))==0
 m4=sum(s.binomial(4,j)*(-g)**(4-j)/s.factorial(j+1) for j in range(5));delta=m4/2
 den=(1-g*z)**5;p=s.expand(sum(z**k*sum(s.binomial(5,j)*(-g)**j/s.factorial(k-j) for j in range(k+1)) for k in range(5)))
 # numerator from unrolled recurrence
 direct=s.expand(den+sum(z**(k+1)*(1-g*z)**(4-k)*sum(s.binomial(k,j)*(-g)**(k-j)/s.factorial(j+1) for j in range(k+1)) for k in range(5)))
 assert all(s.Poly(s.expand(direct-p).coeff(z,i),g).rem(G).is_zero for i in range(6))
 def ivmul(a,b):
  v=[i*j for i in a for j in b];return min(v),max(v)
 def bound(poly):
  a=(s.S.Zero,s.S.Zero)
  for q in s.Poly(poly,g).rem(G).all_coeffs():
   l,u=ivmul(a,iv);a=(l+q,u+q)
  return a
 stability={}
 for label,num in [('main',p),('embedded',p+delta*z**5)]:
  defect=s.Poly(s.expand((1+g*g*y*y)**5-num.subs(z,s.I*y)*num.subs(z,-s.I*y)),y)
  assert all(s.Poly(defect.nth(i),g).rem(G).is_zero for i in range(11) if i not in [6,8,10])
  boxes=[bound(defect.nth(i)) for i in [6,8,10]];assert all(l>0 for l,u in boxes)
  stability[label]={'a_b_c_bounds':[[str(l),str(u)]for l,u in boxes],'midpoints':[float((l+u)/2)for l,u in boxes],'A_stable':True,'L_stable':label=='main'}
 # Save exact field values as explicit pair rational a+b sqrt(D).
 def pair(v):
  p=field.from_sympy(s.sympify(v)).to_list()
  if len(p)==1:return [str(p[0]),'0']
  if len(p)==0:return ['0','0']
  assert len(p)==2
  return [str(p[1]),str(p[0])]
 def mat(m):return [[pair(m[i,j])for j in range(m.cols)]for i in range(m.rows)]
 def vec(v):return [pair(x)for x in v]
 inv=L.inv();Ar=A*inv;Cr=s.eye(n)-inv;br=b.T*inv;bhr=bh.T*inv
 # Reduce all symbolic identities in field.
 for v in Ar*L-A:assert f(v)==field.zero
 for v in Cr*L-(L-s.eye(n)):assert f(v)==field.zero
 for v in br*L-b.T:assert f(v)==field.zero
 for v in bhr*L-bh.T:assert f(v)==field.zero
 name='RADAU' if rad else 'GAUSS'
 q={'schema':'vigilode-exact-collocation-W5-v1','method':name+'-W5-D5-13','status':'EXACT_ALGEBRAIC_CLASSICAL_W5_4_SCALAR_STABILITY','field_D':D,'widths':[1,3,3,3,3],'depth':5,'stages':13,'gamma':{'polynomial_low_to_high':[1,-25,200,-600,600,-120],'isolating_interval':[str(t)for t in iv]},'nodes':vec(c),'Q':mat(Qs),'quadrature':vec(w),'alpha':mat(A),'L':mat(L),'b':vec(b),'bhat':vec(bh),'raw_scaled':{'A':mat(Ar),'C':mat(Cr),'b':vec(br),'bhat':vec(bhr),'convention':'divide all by gamma'},'stability':stability,'embedded_chain5_delta_normalized':str(R(1,240)),'embedded_scalar_delta_interval':[str(x)for x in bound(delta)],'tree_count':len(T),'embedded_order4_count':sum(size(t)<=4 for t in T)}
 fn=P/(name+'_EXACT.json');fn.write_text(json.dumps(q,indent=2)+'\n')
 gm=s.N(sum(iv)/2,90)
 def num(v):return float(s.N(v,90))
 def nm(m):return [[num(m[i,j])for j in range(m.cols)]for i in range(m.rows)]
 ft={'schema':'vigilode-offline-W5-4-f64-v1','method':q['method'],'status':'FROZEN_ROUNDED_RESEARCH_ONLY','source_sha256':hashlib.sha256(fn.read_bytes()).hexdigest(),'runtime_rebuild':False,'widths':q['widths'],'gamma':float(gm),'alpha':nm(A),'Gamma':nm(gm*L),'b':[num(x)for x in b],'bhat':[num(x)for x in bh],'raw_A':nm(Ar/gm),'raw_C':nm(Cr/gm),'raw_b':[num(x/gm)for x in br],'raw_bhat':[num(x/gm)for x in bhr]}
 fp=P/(name+'_F64.json');fp.write_text(json.dumps(ft,separators=(',',':'),allow_nan=False)+'\n')
 print(name,'exact58/21 verified','gamma',ft['gamma'],'delta',float(sum(bound(delta))/2),'stability',[v['midpoints']for v in stability.values()],flush=True)
for rad in [False,True]:construct(rad)
