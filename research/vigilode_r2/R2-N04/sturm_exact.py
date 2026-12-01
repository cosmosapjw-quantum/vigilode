"""Independent polynomial arithmetic over Q. No SymPy in the sign certificate."""
from fractions import Fraction as F
from math import comb,factorial
from pathlib import Path
import json
N=Path(__file__).resolve().parent
def trim(p):
 p=list(map(F,p))
 while len(p)>1 and p[-1]==0:p.pop()
 return p or [F(0)]
def add(a,b):return trim([(a[i] if i<len(a) else 0)+(b[i] if i<len(b) else 0) for i in range(max(len(a),len(b)))])
def scale(a,x):return trim([v*x for v in a])
def sub(a,b):return add(a,scale(b,-1))
def mul(a,b):
 c=[F(0)]*(len(a)+len(b)-1)
 for i,x in enumerate(a):
  for j,y in enumerate(b):c[i+j]+=x*y
 return trim(c)
def power(a,n):
 b=[F(1)]
 for _ in range(n):b=mul(b,a)
 return b
def rem(a,b):
 a=trim(a);b=trim(b);assert b!=[0]
 while a!=[0] and len(a)>=len(b):
  k=len(a)-len(b);a=sub(a,[F(0)]*k+scale(b,a[-1]/b[-1]))
 return a
def gcd(a,b):
 while b!=[0]:a,b=b,rem(a,b)
 return scale(a,1/a[-1])
def derivative(a):return trim([i*a[i] for i in range(1,len(a))])
def val(p,x):
 y=F(0)
 for a in reversed(p):y=y*x+a
 return y
def sign(x):return int(x>0)-int(x<0)
def sturm(p):
 a=trim(p);b=derivative(a);r=[a]
 if b==[0]:return r
 r.append(b)
 while True:
  c=scale(rem(a,b),-1)
  if c==[0]:return r
  # positive scale keeps Sturm signs; primitive rational normalization
  c=scale(c,1/abs(c[-1]));r.append(c);a,b=b,c
def variations(r,x):
 z=[sign(p[-1]) if x is None else sign(val(p,x)) for p in r]
 z=[v for v in z if v]
 return sum(a!=b for a,b in zip(z,z[1:]))
def roots(p,a,b):
 assert val(p,a)!=0 and (b is None or val(p,b)!=0)
 r=sturm(p)
 return variations(r,a)-variations(r,b)
def monomial(n):return [F(0)]*n+[F(1)]
def shift(p,k):
 if k>=0:return [F(0)]*k+p
 assert all(x==0 for x in p[:-k])
 return p[-k:]
def theta(p,t):return [v*t**i for i,v in enumerate(p)]
# P_j(g) coefficients of exp(z)(1-gz)^6 through j.
def pj(j):return [F(comb(6,k)*(-1)**k,factorial(j-k))for k in range(j+1)]
P=pj(6);M=[F(comb(5,k)*(-1)**k,factorial(6-k)) for k in range(6)]
# m5(g) coefficient g^k = (-1)^k C(5,k)/(6-k)!
assert gcd(P,M)==[1]
N0=sub(mul(theta(P,F(4,5)),M),mul(P,theta(M,F(4,5))))
D=mul(scale(monomial(6),F(4,5)**6),M)
L=shift(sub(N0,D),-1);U=shift(add(N0,D),-1)
# Imaginary-axis defect in exact-J L-stable family.
p=[pj(j) for j in range(6)]
df=[]
for k in range(7):
 x=scale(monomial(2*k),comb(6,k))
 for i in range(6):
  j=2*k-i
  if 0<=j<6:x=sub(x,scale(mul(p[i],p[j]),(-1)**(k+i)))
 df.append(x)
assert all(x==[0] for x in df[:3]) and df[3]==scale(P,-2)
def H(u):
 x=[F(0)]
 for k in range(3,7):x=add(x,scale(shift(df[k],10-2*k),u**(2*k)))
 return x
H1,H2=H(F(1,2)),H(F(1))
I=[(F(a,1000),F(b,1000)) for a,b in [(62,63),(101,102),(173,174),(334,335),(841,842),(4487,4488)]]
assert len(P)==7 and gcd(P,derivative(P))==[1] and roots(P,F(0),None)==6 and all(roots(P,a,b)==1 for a,b in I)
assert val(P,F(0))>0 and P[-1]>0
# Six distinct roots, degree six: P<=0 only in [r1,r2], [r3,r4], [r5,r6].
# All these intervals lie in (0,67/200] union [21/25,9/2].
assert I[3][1]<=F(67,200) and I[4][0]>=F(21,25) and I[5][1]<=F(9,2)
bounds=[('L',(F(0),F(67,200)),L,F(1,3),1),('U',(F(0),F(67,200)),U,F(1,3),1),('H_half',(F(21,25),F(1)),H1,F(1),-1),('H_one',(F(1),F(9,2)),H2,F(1),-1)]
cert=[]
for name,(a,b),v,x,sgn in bounds:
 assert roots(v,a,b)==0 and sign(val(v,x))==sgn and a<=x<=b
 cert.append({'polynomial':name,'interval':[str(a),str(b)],'variation_endpoints':[variations(sturm(v),a),variations(sturm(v),b)],'roots':0,'sample':str(x),'sample_exact':str(val(v,x)),'sign':sgn,'degree':len(v)-1})
# L,U positive => (N-D)(N+D)>0 for every g in low interval; |N/D|>1
# if M!=0. If M=0 exact-J L condition impossible by gcd.
# At high g, H_half or H_one strictly negative => imaginary-axis |R|>1.
out={'status':'PASS_SCOPED_EXACT_OBSTRUCTION','family':'D6 Gauss fixed sweeps main wK6+beta*w(K6-K5), g>0, exact-J L condition','theta':'4/5','polynomials_low_to_high':{k:[str(x) for x in p] for k,p in [('p6',P),('m5',M),('N',N0),('D',D),('L',L),('U',U),('H_half',H1),('H_one',H2)]},'imaginary_defect':[list(map(str,x))for x in df],'gcd_p6_m5':'1','p6_roots_total':6,'p6_root_intervals':[[str(a),str(b)]for a,b in I],'p6_root_counts':[roots(P,a,b)for a,b in I],'certificates':cert,'conclusion':'No g>0 in this family simultaneously has exact-J scalar A/L-stability and |R_theta(-infinity)|<=1 at theta=4/5. Not all W or Peer schemes; no performance theorem.'}
(N/'STURM_CERTIFICATE.json').write_text(json.dumps(out,indent=2)+'\n')
print('Sturm independent exact',out['status'],cert)
