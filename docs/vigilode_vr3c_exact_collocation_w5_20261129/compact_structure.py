"""Exact finite-field Jacobian rank lower bounds, and 10-stage embedded direction screen."""
from pathlib import Path
import json,sys,math
from fractions import Fraction as F
import numpy as np
P=Path(__file__).resolve().parent;prior=P.parent/'vigilode_vr3b_offline_w5_tableau_20261129';sys.path.insert(0,str(prior))
from construct import T,IX,black,density,size
from verify_exact import matrix,vec,numerator
q=json.loads((prior/'COMPACT_REFINED.json').read_text());r=json.loads((prior/'COMPACT_F64.json').read_text())
n=10;lev=np.repeat(np.arange(6),q['widths']);ii,jj=np.where(lev[:,None]>lev[None,:]);m=len(ii);nv=2*m+n
def mod(x,p):
 f=F(str(x));return (f.numerator*pow(f.denominator,-1,p))%p
def rank(A,p):
 A=np.array(A,dtype=np.int64)%p;i=0;cols=[]
 for j in range(A.shape[1]):
  ids=np.flatnonzero(A[i:,j])
  if not len(ids):continue
  k=i+int(ids[0]);A[[i,k]]=A[[k,i]]
  A[i]=(A[i]*pow(int(A[i,j]),-1,p))%p
  for k in range(i+1,A.shape[0]):
   if A[k,j]:A[k]=(A[k]-A[k,j]*A[i])%p
  cols.append(j);i+=1
  if i==A.shape[0]:break
 return i,cols
def calc(A,L,b,p,g):
 def mv(M,v,D,offset):
  z=M@v%p;E=M@D%p
  E[ii,offset+np.arange(m)]=(E[ii,offset+np.arange(m)]+v[jj])%p
  return z,E
 V=[];Ds=[]
 for t in T:
  if t[0]:
   k=IX[t[1][0]];v,D=mv(L,V[k],Ds[k],m)
  else:
   v=np.ones(n,dtype=np.int64);D=np.zeros((n,nv),np.int64)
   for c in t[1]:
    k=IX[c];z,E=mv(A,V[k],Ds[k],0)
    D=(D*z[:,None]+v[:,None]*E)%p;v=v*z%p
  V.append(v);Ds.append(D)
 rows=[]
 for v,D in zip(V,Ds):
  z=b@D%p;z[-n:]=(z[-n:]+v)%p;rows.append(z)
 out={'W58_rank_lower_bound':rank(rows,p)[0]}
 if g is not None:
  B=(A+g*L)%p
  x=np.zeros(n,np.int64);l=np.zeros(n,np.int64)
  for i in range(n):x[i]=((1-B[i,:i]@x[:i])*pow(int(g),-1,p))%p
  for i in reversed(range(n)):l[i]=((b[i]-B[i+1:,i]@l[i+1:])*pow(int(g),-1,p))%p
  dz=np.r_[l[ii]*x[jj],g*l[ii]*x[jj],-x]%p
  out['W58_plus_stiff_rank_lower_bound']=rank(rows+[dz],p)[0]
 return out
rows=[];rng=np.random.default_rng(1337)
for p in [1009,1013,1019]:
 roots=[g for g in range(1,p) if (720*g**6-4320*g**5+5400*g**4-2400*g**3+450*g*g-36*g+1)%p==0]
 for kind in ['decimal','alpha31_zero','unrelated']:
  if kind=='unrelated':
   A=np.zeros((n,n),np.int64);L=np.eye(n,dtype=np.int64);A[ii,jj]=rng.integers(0,p,m);L[ii,jj]=rng.integers(0,p,m);b=rng.integers(0,p,n)
  else:
   A=np.array([[mod(v,p)for v in row]for row in q['alpha']],np.int64);L=np.array([[mod(v,p)for v in row]for row in q['L']],np.int64);b=np.array([mod(v,p)for v in q['b']],np.int64)
   if kind=='alpha31_zero':A[2,0]=0
  ans=calc(A,L,b,p,roots[0] if roots else None)
  row={'prime':p,'point':kind,'gamma6_roots_mod_p':roots,**ans};rows.append(row);print(row,flush=True)
# Fixed family along saved embedded direction. Exact polynomial coefficients evaluated on stored dyadic table.
A=matrix(r['alpha'],F.from_float);G=matrix(r['Gamma'],F.from_float);b=vec(r['b'],F.from_float);bh=vec(r['bhat'],F.from_float);g=F.from_float(r['gamma'])
pm=numerator(A,G,b,g,6);ph=numerator(A,G,bh,g,6);direction=[x-y for x,y in zip(ph,pm)]
# Use idealized exact scalar polynomial for conditional stability screen, g6 algebraic.
import sympy as s
x,z,y=s.symbols('x z y',real=True);gp=s.Poly(720*x**6-4320*x**5+5400*x**4-2400*x**3+450*x*x-36*x+1,x)
iv=[t for t,m in gp.intervals(eps=s.Rational(1,10**70)) if t[0]>s.Rational(33,100) and t[1]<s.Rational(34,100)][0]
base=sum(z**k*sum(s.binomial(6,j)*(-x)**j/s.factorial(k-j)for j in range(k+1))for k in range(6))
# Rational approximations of leading direction; idealized family only, not identity of exact unknown 10-stage root.
d5=s.Rational(str(float(direction[5])));d6=s.Rational(str(float(direction[6])))
def muliv(a,b):
 v=[u*v for u in a for v in b];return min(v),max(v)
def enclose(poly):
 a=(s.S.Zero,s.S.Zero)
 for k in s.Poly(poly,x).rem(gp).all_coeffs():
  l,u=muliv(a,iv);a=(l+k,u+k)
 return a
grid=np.logspace(-4,5,1001);scans=[]
for t in [F(-1),F(-1,2),F(-1,4),F(1,4),F(1,2),F(1)]:
 pn=[a+t*d for a,d in zip(pm,direction)]
 v=np.polyval(np.array(list(map(float,pn)))[::-1],1j*grid)/(1-float(g)*1j*grid)**6
 N=base+s.Rational(t.numerator,t.denominator)*(d5*z**5+d6*z**6)
 D=s.Poly(s.expand((1+x*x*y*y)**6-N.subs(z,s.I*y)*N.subs(z,-s.I*y)),y)
 boxes=[enclose(D.nth(k))for k in [6,8,10,12]]
 assert all(s.Poly(D.nth(k),x).rem(gp).is_zero for k in range(13) if k not in [6,8,10,12])
 scan={'scale':str(t),'grid_excess':float(max(abs(v))-1),'grid_max_at':float(grid[np.argmax(abs(v))]),'idealized_positive_coeffs':all(l>0 for l,u in boxes),'idealized_defect_midpoints':[float((l+u)/2)for l,u in boxes],'idealized_intervals':[[str(l),str(u)]for l,u in boxes]}
 scans.append(scan);print('EMBED',scan['scale'],scan['grid_excess'],scan['idealized_positive_coeffs'],scan['idealized_defect_midpoints'],flush=True)
best=min(scans,key=lambda r:r['grid_excess'])
out={'status':'finite_field_rank_lower_bounds_not_exact_10_stage_root','rank_rows':rows,'direction_idealized_coeffs':[str(d5),str(d6)],'embedded_scans':scans,'selected':best,'warning':'idealized polynomial fixes exact order4 and exact algebraic gamma; actual 10-stage root remains unproved. Finite grid not an A-stability certificate.'}
(P/'COMPACT_STRUCTURE.json').write_text(json.dumps(out,indent=2)+'\n')
# Preserve selected embedded variant only as a fixed numerical table; never overwrite previous.
t=F(best['scale']);v={**r,'status':'NUMERIC_LEAD_EMBEDDED_REPAIR_DIAGNOSTIC_ONLY','bhat':[float(a+t*(b-a))for a,b in zip(b,bh)],'embedded_direction_scale':str(t),'source_prior':str(prior.name)+'/COMPACT_F64.json'}
(P/'COMPACT_EMBEDDED_VARIANT.json').write_text(json.dumps(v,indent=2)+'\n')
