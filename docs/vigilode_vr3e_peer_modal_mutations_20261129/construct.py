"""Exact symbolic coefficient polynomial and finite immutable ratio bank."""
from pathlib import Path
from fractions import Fraction as F
import json,math,hashlib,struct
import sympy as s
P=Path(__file__).resolve().parent;n=6;R=s.Rational;sg,g=s.symbols('sigma g')
pol=s.Poly(720*g**6-7920*g**5+32760*g**4-64200*g**3+62130*g**2-28098*g+4683,g)
roots=pol.intervals(eps=R(1,10**85));assert len(roots)==6
D=s.zeros(n)
for j in range(1,n):D[j-1,j]=j
Pas=s.Matrix(n,n,lambda i,j:s.binomial(j,i) if i<=j else 0)
Q=json.loads((P/'SEARCH.json').read_text());SC=json.loads((P/'SC_SEARCH.json').read_text())['selected']
nodes=[[R(str(x))for x in c]for c in Q['nodes']]
specs=[('P6B',nodes[0],None,[R(0)]*5,roots[1][0]),('P6C',nodes[0],None,[R(0)]*5,roots[2][0]),('R110',nodes[0],R(11,10),[R(0)]*5,None)]
for i,r in enumerate(Q['selected'],1):specs.append((f'M{i}',nodes[r['node_index']],R(r['genome'][0],20),[R(x,8)for x in r['genome'][1:6]],None))
specs.append(('SC1',nodes[0],R(SC['gamma_exact']),list(map(R,SC['mu_exact'])),None))
ratios=list(map(R,['1/2','3/4','4/5','1','5/4']))
def polycoef(v):
 p=s.Poly(s.expand(v),sg,g);assert p.degree(sg)<=5 and p.degree(g)<=1
 return [[str(p.coeff_monomial(sg**k*g**j))for j in [0,1]]for k in range(6)]
def mat(m,fn):return [[fn(m[i,j])for j in range(n)]for i in range(n)]
def bit(v):return struct.unpack('<Q',struct.pack('<d',float(v)))[0]
def lit(v):return f'f64::from_bits(0x{bit(v):016x})'
def mul(a,b):v=[x*y for x in a for y in b];return min(v),max(v)
def add(a,b):return a[0]+b[0],a[1]+b[1]
def exactpair(x):
 p=s.Poly(s.expand(x),g);assert p.degree()<=1
 return [str(p.nth(0)),str(p.nth(1))]
def roundpair(pair,G):
 a,b=map(F,pair);lo,hi=add((a,a),mul((b,b),G));v=float((lo+hi)/2);f=F.from_float(v)
 l=(f+F.from_float(math.nextafter(v,-math.inf)))/2;u=(f+F.from_float(math.nextafter(v,math.inf)))/2
 assert l<lo<=hi<u,(pair,v)
 return v
out={};lines=['// Offline exact Peer-W ratio bank; no coefficient rebuild in runtime.','pub const RATIOS:[f64;5]=[0.5,0.75,0.8,1.0,1.25];','pub struct StaticTable {pub id:&\'static str,pub gamma:f64,pub nodes:[f64;6],pub banks:[[ [f64;36];3];5],pub digest:&\'static str}']
for name,cs,gr,mu,iv in specs:
 c=s.Matrix(cs);V=s.Matrix(n,n,lambda i,j:c[i]**j);Vi=V.inv()
 Th=s.diag(*[sg**i for i in range(n)])*Pas;bt=s.zeros(n)
 for i in range(1,n):bt[i,i-1]=(1-mu[i-1])*sg**(i-1)/i
 Am=bt+g*Th;Bm=Th-sg*Am*D
 assert Bm.is_upper and Bm[:,0]==s.eye(n)[:,0] and Bm.diagonal()==s.Matrix([[1]+[mu[i-1]*sg**i for i in range(1,n)]])
 assert bt**6==s.zeros(n)
 assert all(abs(x)*R(5,4)**i<1 for i,x in enumerate(mu,1))
 Theta=V*Th*Vi;A=V*Am*Vi;B=V*Bm*Vi;H=B-Theta
 if gr is not None:
  G=(F(str(gr)),)*2
 else:G=tuple(F(str(x))for x in iv)
 # Exact polynomial identities at all ratios. Multiply sigma powers to remove denominator.
 for k in range(6):
  v=(c-s.ones(n,1)).applyfunc(lambda x:x**k)
  assert all(s.expand(x)==0 for x in Theta*v-sg**k*c.applyfunc(lambda x:x**k))
  rhs=B*v
  if k:rhs+=k*sg*A*(c-s.ones(n,1)).applyfunc(lambda x:x**(k-1))
  assert all(s.expand(x)==0 for x in rhs-sg**k*c.applyfunc(lambda x:x**k))
 # Verify leading projection at fixed sigma. SC and original roots.
 b1=Bm.subs(sg,1);a1=Am.subs(sg,1);l=s.zeros(1,n);l[0]=1
 for j in range(1,n):l[j]=s.expand(sum(l[i]*b1[i,j]for i in range(j))/(1-b1[j,j]))
 old=c-s.ones(n,1);df=Vi*c.applyfunc(lambda x:x**6)-b1*Vi*old.applyfunc(lambda x:x**6)-6*a1*Vi*old.applyfunc(lambda x:x**5)
 lead=s.expand((l*df)[0]/720)
 if gr is None:assert s.Poly(lead,g).rem(pol).is_zero
 elif name=='SC1':assert lead.subs(g,gr)==0
 # Store symbolic polynomial source in sigma,g, and literal nearest-rounded bank.
 poly={'Theta':mat(Theta,polycoef),'A':mat(A,polycoef),'H':mat(H,polycoef)}
 banks=[];words=[];gf=roundpair(['0','1'],G);nf=[roundpair([str(v),'0'],G)for v in cs];words=[gf]+nf
 for r in ratios:
  exact={k:mat(v.subs(sg,r),exactpair)for k,v in [('Theta',Theta),('A',A),('H',H)]}
  rounded={k:[[roundpair(p,G)for p in row]for row in a]for k,a in exact.items()}
  # Independent evaluation from polynomial coefficients in sigma.
  for k,a in exact.items():
   for i in range(n):
    for j in range(n):
     rec=[sum(R(poly[k][i][j][q][u])*r**q for q in range(6))for u in range(2)]
     assert list(map(R,a[i][j]))==rec
  banks.append({'ratio':str(r),'exact':exact,'f64':rounded})
  words.extend(x for k in ['Theta','A','H']for row in rounded[k]for x in row)
 dig=hashlib.sha256(b''.join(struct.pack('<Q',bit(v))for v in words)).hexdigest()
 record={'id':name,'nodes':[str(x)for x in cs],'gamma_rational':str(gr)if gr is not None else None,'gamma_root_polynomial':str(pol.as_expr())if gr is None else None,'gamma_interval':[str(x)for x in iv]if iv else None,'gamma_f64':gf,'mu':[str(x)for x in mu],'ratio_domain':['1/2','5/4'],'B_diag':'1,mu_i*sigma^i','max_parasitic_diagonal':str(max(abs(x)*R(5,4)**i for i,x in enumerate(mu,1))),'stiff_limit_product_nilpotent_length':6,'leading_fixed_defect_projection_polynomial':str(lead),'fixed_principal_cancel_exact':gr is None or lead.subs(g,gr)==0,'symbolic_coefficients':poly,'banks':banks,'bits_sha256':dig,'words':len(words),'runtime_rebuild':False}
 out[name]=record
 lines+=['pub static '+name+':StaticTable=StaticTable{id:"'+name+'",gamma:'+lit(gf)+',nodes:['+','.join(map(lit,nf))+'],digest:"'+dig+'",banks:[']
 for bank in banks:lines+=['['+','.join('['+','.join(lit(x)for row in bank['f64'][k]for x in row)+']'for k in ['Theta','A','H'])+'],']
 lines+= [']};']
 print(name,'gamma',gf,'mu',list(map(str,mu)),'max Bdiag',record['max_parasitic_diagonal'],'principal_cancel',record['fixed_principal_cancel_exact'],'words',len(words),'hash',dig,flush=True)
(P/'EXACT_TABLES.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
(P/'STATIC_TABLES.rs').write_text('\n'.join(lines)+'\n')
