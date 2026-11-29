from pathlib import Path
import json,math,struct,hashlib,sys
import sympy as s
from fractions import Fraction as F
P=Path(__file__).resolve().parent;old=P.parent/'vigilode_vr3c_exact_collocation_w5_20261129';pr=P.parent/'vigilode_vr3b_offline_w5_tableau_20261129'
sys.path.insert(0,str(pr))
# import previous independent plane-tree enumeration, not previous construction.
from verify_exact import trees,count,colors,tf
from sympy.polys.domains import QQ
R=s.Rational
def q(v,D):return R(v[0])+R(v[1])*s.sqrt(D)
def mm(v,D):return s.Matrix([[q(x,D)for x in r]for r in v])
def vv(v,D):return s.Matrix([q(x,D)for x in v])
def pair(v,field):
 a=field.from_sympy(s.sympify(v)).to_list()
 return [str(a[-1]) if a else '0',str(a[-2]) if len(a)>1 else '0']
def mat(M,field):return [[pair(M[i,j],field)for j in range(M.cols)]for i in range(M.rows)]
def vec(v,field):return [pair(x,field)for x in v]
src=json.loads((old/'GAUSS_EXACT.json').read_text());D=15;field=QQ.algebraic_field(s.sqrt(D));Q=mm(src['Q'],D);c=vv(src['nodes'],D);w=vv(src['quadrature'],D)
n=16;g=R(1,3);z,x=s.symbols('z x',real=True)
# Compute moments from actual algebraic collocation data.
mom=[s.simplify((w.T*Q**k*s.ones(3,1))[0])for k in range(6)]
assert mom==[1/s.factorial(k+1)for k in range(6)]
m=[s.expand(sum(s.binomial(k,j)*(-g)**(k-j)*mom[j]for j in range(k+1)))for k in range(6)]
base=s.Poly(s.expand((1-g*z)**6*sum(z**k/s.factorial(k)for k in range(7))),z)
beta=-base.nth(6)/m[5];assert beta==R(-1,69)
P5=sum(base.nth(k)*z**k for k in range(6));eta=R(1,2);Ph=P5+eta*m[4]*z**5*(1-g*z)
# Exact direct unrolled scalar rational identity, not just order-series matching.
direct=s.expand((1-g*z)**6+sum(m[k]*z**(k+1)*(1-g*z)**(5-k)for k in range(6))+beta*m[5]*z**6)
assert s.expand(direct-P5)==0
st={}
for name,p in [('main',P5),('embedded',Ph)]:
 de=s.Poly(s.expand((1+g*g*x*x)**6-p.subs(z,s.I*x)*p.subs(z,-s.I*x)),x)
 assert all(de.nth(k)>=0 for k in range(13));assert all(de.nth(k)>0 for k in [6,8,10,12])
 st[name]={'num':[str(s.expand(p).coeff(z,k))for k in range(7)],'defect':[str(de.nth(k))for k in [6,8,10,12]],'stiff_limit':str(s.expand(p).coeff(z,6)/g**6),'scalar_A_stable':True,'scalar_L_stable':name=='main'}
# actual numerator with T=theta J, independent of problem at scalar level.
th=[]
for t in [R(4,5),R(9,10),R(1),R(11,10),R(6,5)]:
 a=t*g;mm5=sum(s.binomial(5,j)*(-a)**(5-j)*mom[j]for j in range(6));p6=sum(s.binomial(6,j)*(-a)**j/s.factorial(6-j)for j in range(7))
 v=s.cancel((p6+beta*mm5)/a**6);th.append({'theta':str(t),'limit':str(v),'float':float(v)})
assert th[0]['float']<-1 and th[2]['float']==0
A=s.zeros(n);L=s.eye(n);b=s.zeros(n,1);bh=s.zeros(n,1)
for i in range(3):A[i+1,0]=c[i];L[i+1,0]=-1
for l in range(2,6):
 i0=1+3*(l-1);j0=i0-3
 for i in range(3):
  for j in range(3):A[i0+i,j0+j]=Q[i,j]
  L[i0+i,j0+i]=-1
for i in range(3):b[13+i]=(1+beta)*w[i];b[10+i]=-beta*w[i]
bh=b.copy()
for i in range(3):bh[10+i]+=eta*w[i];bh[7+i]-=eta*w[i]
def ver(A,L,b,bh,D):
 f=QQ.algebraic_field(s.sqrt(D));aa=[[f.from_sympy(v)for v in A.row(i)]for i in range(A.rows)];ll=[[f.from_sympy(v)for v in L.row(i)]for i in range(A.rows)]
 def dot(a,b):return sum((x*y for x,y in zip(a,b)),f.zero)
 w=[f.from_sympy(x)for x in b];wh=[f.from_sympy(x)for x in bh];V={}
 for t in trees:
  if t[0]:v=[dot(r,V[t[1][0]])for r in ll]
  else:
   v=[f.one]*len(w)
   for ch in t[1]:v=[u*dot(r,V[ch])for u,r in zip(v,aa)]
  V[t]=v;tar=f.from_sympy(R(0) if colors(t) else R(1,tf(t)))
  assert dot(w,v)==tar,(t,'main')
  if count(t)<=4:assert dot(wh,v)==tar,(t,'embedded')
 return len(V)
assert ver(A,L,b,bh,D)==58
inv=L.inv();Ar=A*inv;Cr=s.eye(n)-inv;br=b.T*inv;bhr=bh.T*inv;er=(b-bh).T*inv
for x in Ar*L-A:assert field.from_sympy(x)==field.zero
for x in Cr*L-(L-s.eye(n)):assert field.from_sympy(x)==field.zero
for x in er*L-(b-bh).T:assert field.from_sympy(x)==field.zero
e={'method':'GAUSS-W5-D6-16','schema':'vigilode-exact-collocation-W5-v1','status':'EXACT_ALGEBRAIC_CLASSICAL_W5_4_SCALAR_STABILITY','field_D':D,'widths':[1,3,3,3,3,3],'depth':6,'stages':n,'gamma_rational':str(g),'beta':str(beta),'eta':str(eta),'nodes':vec(c,field),'Q':mat(Q,field),'quadrature':vec(w,field),'alpha':mat(A,field),'L':mat(L,field),'b':vec(b,field),'bhat':vec(bh,field),'raw_scaled':{'A':mat(Ar,field),'C':mat(Cr,field),'b':vec(br,field),'bhat':vec(bhr,field),'error':vec(er,field)},'stability':st,'theta_limits':th,'exact_order_checks':58,'embedded_order_checks':21}
(P/'D6_EXACT.json').write_text(json.dumps(e,indent=2)+'\n')
# native tables: actual immutable raw U coefficients, nearest rounding certified with rational boxes.
def bits(v):return struct.unpack('<Q',struct.pack('<d',float(v)))[0]
def lit(v):return f'f64::from_bits(0x{bits(v):016x})'
def mul(a,b):
 v=[x*y for x in a for y in b];return min(v),max(v)
def add(a,b):return a[0]+b[0],a[1]+b[1]
def div(a,b):assert b[0]>0;return mul(a,(1/b[1],1/b[0]))
def emit(name,path):
 q=json.loads(path.read_text());d=q['field_D'];n=q['stages'];sc=10**100;root=math.isqrt(d*sc**2);S=(F(root,sc),F(root+1,sc));f=QQ.algebraic_field(s.sqrt(d))
 if 'gamma_rational'in q:G=(F(q['gamma_rational']),)*2
 else:G=tuple(map(F,q['gamma']['isolating_interval']))
 def box(p):return add((F(p[0]),)*2,mul((F(p[1]),)*2,S))
 def rnd(B):
  v=float(sum(B)/2);a=F.from_float(v);lo=(a+F.from_float(math.nextafter(v,-math.inf)))/2;hi=(a+F.from_float(math.nextafter(v,math.inf)))/2
  assert lo<B[0]<=B[1]<hi
  return v
 raw=q['raw_scaled'];aa=[[rnd(div(box(p),G))for p in row]for row in raw['A']];cc=[[rnd(box(p))for p in row]for row in raw['C']]
 bb=[rnd(div(box(p),G))for p in raw['b']]
 err=[vec((vv(raw['b'],d)-vv(raw['bhat'],d)),f)[i]for i in range(n)]
 ee=[rnd(div(box(p),G))for p in err];gamma=rnd(G)
 # Additional k-form arrays for independent direct prototype.
 aa_k=[[rnd(box(p))for p in row]for row in q['alpha']];gg=[[rnd(mul(box(p),G))for p in row]for row in q['L']]
 bk=[rnd(box(p))for p in q['b']];hk=[rnd(box(p))for p in q['bhat']]
 v={'name':name,'source_sha256':hashlib.sha256(path.read_bytes()).hexdigest(),'gamma':gamma,'widths':q['widths'],'raw_A':aa,'Cscaled':cc,'raw_b':bb,'raw_e':ee,'alpha':aa_k,'Gamma':gg,'b':bk,'bhat':hk,'runtime_rebuild':False}
 (P/(name+'_TABLE.json')).write_text(json.dumps(v,separators=(',',':'),allow_nan=False)+'\n')
 words=[gamma]+[x for mat in [aa,cc] for row in mat for x in row]+bb+ee
 sha=hashlib.sha256(b''.join(struct.pack('<Q',bits(x))for x in words)).hexdigest()
 s0=['// Exact offline construction, nearest rounded raw U constants.','pub const N:usize='+str(n)+';','pub const SHIFT:f64='+lit(gamma)+';','pub const BITS_SHA:&str="'+sha+'";']
 for k,m in [('A',aa),('C',cc)]:
  s0+=['pub static '+k+':[[f64;N];N]=[']+['['+','.join(map(lit,row))+'],'for row in m]+['];']
 for k,v0 in [('B',bb),('E',ee)]:s0+=['pub static '+k+':[f64;N]=['+','.join(map(lit,v0))+'];']
 (P/(name+'_STATIC.rs')).write_text('\n'.join(s0)+'\n')
 print(name,'raw_words',len(words),'digest',sha,flush=True)
 return {'words':len(words),'sha':sha,'exact_sha256':v['source_sha256'],'nearest_rounding_verified':True}
out={name:emit(name,path)for name,path in [('RADAU',old/'RADAU_EXACT.json'),('GAUSS',old/'GAUSS_EXACT.json'),('D6',P/'D6_EXACT.json')]}
(P/'ROUNDING.json').write_text(json.dumps(out,indent=2)+'\n');print('D6 exact',st,th)
