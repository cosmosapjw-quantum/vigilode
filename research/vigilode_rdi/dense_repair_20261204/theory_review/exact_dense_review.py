#!/usr/bin/env python3
"""Independent coefficient/formula probes; NOT a native-kernel execution claim.
Uses only stdlib. Baseline source is obtained by immutable git show. Decimal
RODAS probes reconstruct transformed coefficients at 70 digits from their
binary64 input values; this separates mathematics from native rounding.
"""
import argparse, ast, hashlib, json, math, re, struct, subprocess
from decimal import Decimal, getcontext
from fractions import Fraction as F
from pathlib import Path
getcontext().prec=70
BASE='a5851be45950459db82a86d5e3c225573a2e3aed'
PARSER=argparse.ArgumentParser(); PARSER.add_argument('--repo',type=Path,default=Path(__file__).resolve().parents[4]); PARSER.add_argument('--rev',default=BASE); PARSER.add_argument('--out',type=Path,default=Path(__file__).with_name('EXACT_CHECKS.json')); ARGS=PARSER.parse_args()
source_hashes={}
def source(path):
 data=subprocess.check_output(['git','show',f'{ARGS.rev}:{path}'],cwd=ARGS.repo); source_hashes[path]=hashlib.sha256(data).hexdigest(); return data.decode()
def expr(node):
 if isinstance(node,ast.Expression):return expr(node.body)
 if isinstance(node,ast.Constant):return F(str(node.value))
 if isinstance(node,ast.List):return [expr(v) for v in node.elts]
 if isinstance(node,ast.UnaryOp) and isinstance(node.op,ast.USub):return -expr(node.operand)
 if isinstance(node,ast.BinOp):
  a,b=expr(node.left),expr(node.right)
  if isinstance(node.op,ast.Div):return a/b
  if isinstance(node.op,ast.Add):return a+b
  if isinstance(node.op,ast.Sub):return a-b
 raise ValueError(ast.dump(node))
def rust_array(src,name):
 pattern=rf'\b{name}\s*:[^=]*=\s*(\[.*?\]);'
 body=re.search(pattern,src,re.S).group(1)
 body=re.sub(r'//[^\n]*','',body)
 body=re.sub(r'\[(0\.0);\s*(\d+)\]',lambda m:'['+','.join(['0']*int(m[2]))+']',body)
 body=re.sub(r'\b(\d+)\.0\b',r'\1',body)
 return expr(ast.parse(body,mode='eval'))
def trim(p):
 p=list(p)
 while len(p)>1 and p[-1]==0:p.pop()
 return p
def add(a,b):return trim([(a[i] if i<len(a) else 0)+(b[i] if i<len(b) else 0) for i in range(max(len(a),len(b)))])
def scale(a,b):return trim([x*b for x in a])
def mul(a,b):
 p=[F(0)]*(len(a)+len(b)-1)
 for i,x in enumerate(a):
  for j,y in enumerate(b):p[i+j]+=x*y
 return trim(p)
def power(a,n):
 p=[F(1)]
 for _ in range(n):p=mul(p,a)
 return p
def deriv(p):return [i*p[i] for i in range(1,len(p))] or [F(0)]
def val(p,t):
 out=F(0)
 for x in reversed(p):out=out*t+x
 return out
def hermite(y0,y1,hf0,hf1):
 return add(add(scale([1,0,-3,2],y0),scale([0,0,3,-2],y1)),add(scale([0,1,-2,1],hf0),scale([0,0,-1,1],hf1)))
def zero(p):return all(x==0 for x in p)
def jsonpoly(p):return [str(x) for x in p]
def rowsum(a):return [sum(row) for row in a]
def decimal(x):
 if isinstance(x,F):return Decimal(x.numerator)/Decimal(x.denominator)
 return Decimal(str(x))
def df64(x):return Decimal.from_float(float(x))
def matmul(a,b):return [[sum(x*y for x,y in zip(row,col)) for col in zip(*b)] for row in a]
def dstr(x):return format(x,'.22E')
def order(errors):return [math.log2(float(a/b)) for a,b in zip(errors,errors[1:]) if a>0 and b>0]
checks={}; notes=[]
q=[F(0),F(0),F(1),F(-2),F(1)]; c=F(2,3); qp=val(deriv(q),c)
checks['bubble']={'q_c':str(val(q,c)),'qprime_c':str(qp),'ratio':str(val(q,c)/qp),'endpoints_and_slopes_zero':all(val(x,t)==0 for x in [q,deriv(q)] for t in [F(0),F(1)])}
tau=[F(-1),F(1)]; tau2=power(tau,2);tau3=power(tau,3);tau4=power(tau,4)
own_weights=[add([1,0,-3,2],scale(q,-9)),add([0,0,3,-2],scale(q,9)),add([0,1,-2,1],scale(q,F(-9,4))),[F(0),F(0),F(-1),F(1)],scale(q,F(-27,4))]
sundials_weights=[add(add(scale(tau2,-6),scale(tau3,-16)),scale(tau4,-9)),add([F(1)],add(add(scale(tau2,6),scale(tau3,16)),scale(tau4,9))),scale(add(add(scale(tau2,-5),scale(tau3,-14)),scale(tau4,-9)),F(1,4)),add(add(tau,scale(tau2,2)),tau3),scale(add(add(tau4,scale(tau3,2)),tau2),F(-27,4))]
assert all(zero(add(a,scale(b,-1))) for a,b in zip(own_weights,sundials_weights))
checks['sundials_v7_2_1_quartic_equivalence']={'source_url':'https://sundials.readthedocs.io/en/v7.2.1/arkode/Mathematics_link.html#hermite-interpolation-module','coordinate_change':'tau = theta - 1','collocation_c':'2/3','all_five_coefficient_polynomials_exactly_equal':True,'basis':['y_old','y_new','h*f_old','h*f_new','h*f_a'],'coefficient_polynomials_theta':[jsonpoly(p) for p in own_weights]}

poly_records=[]
for m in range(7):
 t0=F(3,10); h=F(2,5); exact=power([t0,h],m); h3=hermite(val(exact,F(0)),val(exact,F(1)),val(deriv(exact),F(0)),val(deriv(exact),F(1)))
 delta=(val(deriv(exact),c)-val(deriv(h3),c))/qp; h4=add(h3,scale(q,delta)); err=add(h4,scale(exact,-1))
 if m<=4:assert zero(err)
 poly_records.append({'solution_degree':m,'error_polynomial':jsonpoly(err),'exact_through_degree4':zero(err) if m<=4 else None})
checks['hermite_time_polynomial']=poly_records
pr=[]
for lam in [F(0),F(-2),F(-100),F(-10000)]:
 t0=F(3,10);h=F(2,5); exact=power([t0,h],4); h3=hermite(val(exact,F(0)),val(exact,F(1)),val(deriv(exact),F(0)),val(deriv(exact),F(1)))
 delta=(h*lam*(val(h3,c)-val(exact,c))+val(deriv(exact),c)-val(deriv(h3),c))/qp; actual=add(add(h3,scale(q,delta)),scale(exact,-1)); expected=scale(q,-lam*h**5*val(q,c)/qp)
 assert zero(add(actual,scale(expected,-1)))
 pr.append({'lambda':str(lam),'h':str(h),'z':str(lam*h),'exact_error_identity':'H4-phi = +lambda*h^5*q(theta)/3 (c=2/3)','verified':True,'max_error':str(abs(lam*h**5)/48)})
checks['PR_quartic_identity']=pr

nonlinear=[]
for mode in ['cubic','quartic_c2_3']:
 hs=[F(1,5)/(2**j) for j in range(5)];errors=[]
 for hh in hs:
  hp=hermite(F(1),1/(1-hh),hh,hh/(1-hh)**2)
  if mode=='quartic_c2_3':
   delta=(hh*val(hp,c)**2-val(deriv(hp),c))/qp;hp=add(hp,scale(q,delta))
  errors.append(max(abs(val(hp,th)-1/(1-hh*th)) for th in [F(1,5),F(37,100),F(73,100)]))
 nonlinear.append({'mode':mode,'h':[str(h) for h in hs],'max_interior_error':[float(e) for e in errors],'halving_orders':order(errors),'endpoint_data':'exact y=1/(1-t), f=y^2','arithmetic':'exact rational'})
checks['hermite_nonlinear_exact_endpoint_convergence']=nonlinear
checks['both_collocation_rules']=[]
for cc in [F(1,3),F(2,3)]:
 ratio=val(q,cc)/val(deriv(q),cc); errors=[]
 for m in range(6):
  exact=power([F(0),F(1)],m); hh=hermite(val(exact,F(0)),val(exact,F(1)),val(deriv(exact),F(0)),val(deriv(exact),F(1)))
  delta=(val(deriv(exact),cc)-val(deriv(hh),cc))/val(deriv(q),cc); err=add(add(hh,scale(q,delta)),scale(exact,-1))
  if m<=4:assert zero(err)
  errors.append({'solution_degree':m,'error_h1_t00':jsonpoly(err)})
 checks['both_collocation_rules'].append({'c':str(cc),'q_over_qprime':str(ratio),'PR_error_lambda_h5_q_coefficient':str(-ratio),'time_polynomial_checks':errors})

src=source('crates/rodas5p-integrators/src/dopri5.rs'); C=rust_array(src,'DOPRI5_C'); A=rust_array(src,'DOPRI5_A'); B=A[-1]
P=rust_array(source('crates/rodas5p-integrators/src/dopri5_dense.rs'),'DOPRI5_DENSE_P')
assert all(sum(row)==b for row,b in zip(P,B));assert all(sum((k+1)*v for k,v in enumerate(row))==(1 if i==6 else 0) for i,row in enumerate(P)); assert all(row[0]==(1 if i==0 else 0) for i,row in enumerate(P))
checks['dopri_endpoint_order_conditions']={'sum_P_equals_B_exact':True,'derivative_at_zero_k1_exact':True,'derivative_at_one_k7_exact':True}
moments=[]
for m in range(1,6):
 pol=[F(0)]+[m*sum(P[i][j]*C[i]**(m-1) for i in range(7)) for j in range(4)]; err=add(pol,scale([F(0)]*m+[F(1)],-1))
 if m<=4:assert zero(err)
 moments.append({'solution_degree':m,'error_polynomial_h1_t00':jsonpoly(err),'zero':zero(err)})
checks['dopri_exact_time_moments']=moments
ss=json.loads(source('fixtures/rodas5p_coefficients_snapshot.json'))
g=df64(ss['gamma']); ar=[[df64(x) for x in row] for row in ss['A']]; cr=[[df64(x) for x in row] for row in ss['C']]; cs=[df64(x) for x in ss['c']]; bh=[df64(x) for x in ss['b_code']]; H=[[df64(x) for x in row] for row in ss['H']]; n=len(cs)
ginv=[[(1/g if i==j else Decimal(0))-cr[i][j] for j in range(n)] for i in range(n)]
G=[[Decimal(0)]*n for _ in range(n)]
for j in range(n):
 for i in range(n):G[i][j]=((Decimal(1) if i==j else Decimal(0))-sum(ginv[i][k]*G[k][j] for k in range(i)))/ginv[i][i]
alpha=matmul(ar,G); dr=matmul(H,G); b=[sum(G[i][j]*bh[i] for i in range(n)) for j in range(n)]; gr=rowsum(G)
def rodas_step(rhs,jac,ft,t0,y0,h):
 stages=[]
 for i in range(n):
  yi=y0+sum(alpha[i][j]*stages[j] for j in range(i)); fi=rhs(t0+cs[i]*h,yi); mix=sum(G[i][j]*stages[j] for j in range(i))
  stages.append((h*fi+h*jac*mix+h*h*gr[i]*ft)/(1-h*g*jac))
 y1=y0+sum(x*k for x,k in zip(b,stages)); d=[sum(x*k for x,k in zip(row,stages)) for row in dr]
 return y1,lambda th:(1-th)*y0+th*(y1+(1-th)*(d[0]+th*(d[1]+th*d[2])))
theta=[Decimal('0.2'),Decimal('0.37'),Decimal('0.73')]; t0=Decimal('0.3'); half=Decimal('0.5'); rpoly=[]
for m in range(6):
 rhs=lambda t,y,m=m:Decimal(m)*t**(m-1) if m else Decimal(0)
 ft=Decimal(m*(m-1))*t0**(m-2) if m>=2 else Decimal(0)
 y0=t0**m; end,evaluate=rodas_step(rhs,Decimal(0),ft,t0,y0,half)
 errs=[abs(evaluate(th)-(t0+th*half)**m) for th in theta]
 rpoly.append({'solution_degree':m,'max_interior_error':dstr(max(errs)),'endpoint_error':dstr(abs(end-(t0+half)**m))})
 if m<=4:assert max(errs)<Decimal('2e-12')
checks['rodas_snapshot_time_polynomial']=rpoly
slopes=[]
for mode in ['time_power5','nonlinear_y2']:
 hs=[Decimal('0.1')/(2**j) for j in range(4)]; errors=[]; endpoints=[]
 for h in hs:
  if mode=='time_power5':
   end,ev=rodas_step(lambda t,y:5*t**4,Decimal(0),20*t0**3,t0,t0**5,h);ex=lambda th:(t0+th*h)**5;exend=(t0+h)**5
  else:
   end,ev=rodas_step(lambda t,y:y*y,Decimal(2),Decimal(0),Decimal(0),Decimal(1),h);ex=lambda th:1/(1-th*h);exend=1/(1-h)
  errors.append(max(abs(ev(th)-ex(th)) for th in theta));endpoints.append(abs(end-exend))
 slopes.append({'mode':mode,'h':[str(x) for x in hs],'max_interior_error':[dstr(x) for x in errors],'interior_halving_orders':order(errors),'endpoint_error':[dstr(x) for x in endpoints],'endpoint_halving_orders':order(endpoints)})
checks['rodas_snapshot_convergence']=slopes
ark=source('crates/rodas5p-core/src/frg_imex_algebra.rs').split('= PartitionedImexTableau {',1)[1]
ac=expr(ast.parse(re.sub(r'\b(\d+)\.0\b',r'\1',re.search(r'\bc:\s*(\[.*?\])',ark,re.S).group(1)),mode='eval')); ds=[]
for name in ['dense_d1','dense_d2','dense_d3']:
 body=re.search(rf'\b{name}:\s*\[(.*?)\]',ark,re.S).group(1)
 bits=re.findall(r'fb\((0x[0-9a-f_]+)\)',body);ds.append([F.from_float(struct.unpack('!d',bytes.fromhex(x[2:].replace('_','')))[0]) for x in bits])
assert all(len(row)==6 for row in ds)
arkpoly=[]
for m in range(1,5):
 pol=[F(0)]+[m*sum(ds[j][i]*ac[i]**(m-1) for i in range(6)) for j in range(3)]
 err=add(pol,scale([F(0)]*m+[F(1)],-1));mx=max(abs(float(val(err,F(str(th))))) for th in theta)
 arkpoly.append({'solution_degree':m,'max_error_h1_t00':mx})
 if m<=3:assert mx<2e-13
checks['ark436_pinned_bits_time_polynomial']=arkpoly
assert all(4.8 < row['interior_halving_orders'][-1] < 5.3 for row in slopes)
assert 3.8 < nonlinear[0]['halving_orders'][-1] < 4.2
assert 4.8 < nonlinear[1]['halving_orders'][-1] < 5.2
assert arkpoly[-1]['max_error_h1_t00'] > 0.01
assert not moments[-1]['zero']
for path in ['crates/rodas5p-integrators/src/rodas5p_fast_dense.rs','crates/rodas5p-integrators/src/dense_output_v2.rs','crates/rodas5p-integrators/src/imex_rosenbrock.rs','crates/vigilode/examples/imex_adversarial_bench/peers.rs']:
 source(path)
out={'schema':'RDI-dense-independent-theory-review-v1','baseline_commit':ARGS.rev,'implementation_collocation_c':'2/3','scope':'exact algebra and independent coefficient models; native kernels are not executed','arithmetic':{'exact':'Fraction','rodas':'Decimal 70 digits from binary64 input literals; transformed matrices rederived in high precision'},'source_sha256':source_hashes,'rodas_provenance':ss['provenance'],'checks':checks,'all_assertions_passed':True}
ARGS.out.parent.mkdir(parents=True,exist_ok=True);ARGS.out.write_text(json.dumps(out,indent=2)+'\n');print(json.dumps({'out':str(ARGS.out),'all_assertions_passed':True,'rodas_convergence':slopes,'ark_time_polynomial':arkpoly},indent=2))
