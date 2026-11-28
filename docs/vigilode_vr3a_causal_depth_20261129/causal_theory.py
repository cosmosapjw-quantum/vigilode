"""Independent exact-rational structural checks, not an empirical G0 gate."""
from pathlib import Path
import json, re, sympy as s
import mpmath as mp
P=Path(__file__).resolve().parent
root=P.parent.parent
R=s.Rational
raw=json.loads((root/'fixtures/rodas5p_coefficients_snapshot.json').read_text())
A=s.Matrix([[R(x) for x in r] for r in raw['A']]);C=s.Matrix([[R(x) for x in r] for r in raw['C']])
b=s.Matrix([[R(x) for x in raw['b_code']]]);g=R(raw['gamma'])
edges=[(j+1,i+1) for i in range(8) for j in range(i) if A[i,j]!=0 or C[i,j]!=0]
depth=[1]*8
for j,i in edges:depth[i-1]=max(depth[i-1],depth[j-1]+1)
assert len(edges)==28 and depth==list(range(1,9))
z=s.symbols('z');q=1/g-z
# Scalar U recursion for represented decimal snapshot. Exact coefficients of series.
U=[]
for i in range(8):
 rhs=z+sum((z*A[i,j]+C[i,j])*U[j] for j in range(i))
 U.append(s.cancel(rhs/q))
stab=s.cancel(1+sum(b[i]*U[i] for i in range(8)))
series=[s.expand(s.series(stab,z,0,7).removeO()).coeff(z,i) for i in range(7)]
l=s.limit(stab,z,-s.oo)
print('RODAS raw edges',len(edges),'depth',depth,'linear series errors',[float(series[i]-1/s.factorial(i)) for i in range(7)],'negative infinity',float(l))
# Parse exact literal arithmetic in current pexprb tableau source, no manual coefficients.
src=(root/'crates/rodas5p-integrators/src/exponential.rs').read_text()
part=src.split('pub fn pexprb54s4_tableau() -> Pexprb54s4Tableau {',1)[1].split('\n}',1)[0]
p={}
for k,v in re.findall(r'^\s*(\w+):\s*([^,]+),$',part,re.M):
 p[k]=s.sympify(v,rational=True)
c=[p['c2'],p['c3'],p['c4']]
B=s.Matrix([[0,0],[p['b3_phi3'],p['b3_phi4']],[p['b4_phi3'],p['b4_phi4']]])
Bh=s.Matrix([[p[f'embedded_b{i}_phi3'],p[f'embedded_b{i}_phi4']] for i in range(2,5)])
def moment(M,k):return s.Matrix([[v**k for v in c]])*M
assert moment(B,2)==s.Matrix([[2,0]]) and moment(B,3)==s.Matrix([[0,6]])
assert moment(Bh,2)==s.Matrix([[2,0]]) and moment(Bh,3)==s.Matrix([[0,6]])
at0=s.Matrix([R(1,6),R(1,24)])
assert (moment(B,4)*at0)[0]==R(1,5)
assert p['a32_phi3']*c[0]**2/2==c[1]**3
assert p['a42_phi3']*c[0]**2/2==c[2]**3 and p['a43']==0
# Full stiff moment 3 generally fails: phi3,phi4 weights cannot equal 24phi5.
def phi_derivative_at0(k):return 1/s.factorial(k+1)
defect_slope=(moment(B,4)*s.Matrix([phi_derivative_at0(3),phi_derivative_at0(4)]))[0]-24*phi_derivative_at0(5)
assert defect_slope!=0
# Screen a distinct-shift extrapolation of linearly implicit Euler on exact-J scalar test.
weights=[s.prod(R(1,j)/(R(1,j)-R(1,m)) for j in range(1,6) if j!=m) for m in range(1,6)]
assert sum(weights)==1
assert all(sum(w/R(m)**k for m,w in enumerate(weights,1))==0 for k in range(1,5))
re=s.cancel(sum(w/(1-z/m)**m for m,w in enumerate(weights,1)))
es=s.series(re,z,0,7).removeO()
assert all(es.coeff(z,i)==1/s.factorial(i) for i in range(6))
delta=s.simplify((re.subs(z,s.I)*re.subs(z,-s.I))-1)
assert delta>0 and s.limit(re,z,-s.oo)==0
# Construct the known full moment variant (not new literature or new implementation):
# three parallel remainder nodes, c2=.5, c3=.5, c4=1/3, c5=1.
c2=R(1,2);nodes=[R(1,2),R(1,3),R(1)]
V=s.Matrix([[x**k for x in nodes] for k in [2,3,4]])
B5=V.inv()*s.diag(2,6,24)
B4=B5.copy();B4[:,2]=s.zeros(3,1)
assert V*B5==s.diag(2,6,24)
assert (V*B4)[:2,:]==s.Matrix([[2,0,0],[0,6,0]])
a=[2*x**3/c2**2 for x in nodes]
print('pexprb54s4 moments',moment(B,2),moment(B,3),moment(B,4),'weak 5 defect derivative',defect_slope)
print('extrapolation weights',weights,'z^6 coefficient',es.coeff(z,6),'|R(i)|^2-1',delta,float(delta))
print('full moment reference B5',B5,'a',a)
out={'scope':'exact represented-decimal snapshot, source literal rationals, scalar counterexample, no universal stability or new order proof','rodas':{'edge_count':len(edges),'edges':edges,'depths':depth,'series_error_float':[float(series[i]-1/s.factorial(i)) for i in range(7)],'stiff_limit_float':float(l)},'exp':{'nodes':[str(x) for x in c],'moments':{str(k):[str(v) for v in moment(B,k)] for k in [2,3,4]},'embedded_moments':{str(k):[str(v) for v in moment(Bh,k)] for k in [2,3]},'weak_fifth_moment_at0':str((moment(B,4)*at0)[0]),'full_fifth_moment_defect_derivative_at0':str(defect_slope),'a43':str(p['a43']),'logical_action_groups':[['U2'],['U3','U4'],['main_endpoint','embedded_endpoint']]},'extrapolation':{'weights':[str(x) for x in weights],'stages':15,'depth':5,'distinct_shifts':5,'linear_order':5,'z6':str(es.coeff(z,6)),'imag_axis_counterexample_z':'i','modulus_squared_minus_one':str(delta),'modulus_squared':float(1+delta),'negative_real_infinity_limit':'0','not_A_stable':True},'known_full_moment_variant':{'nodes':[str(c2)]+[str(x) for x in nodes],'a_i2_phi3':[str(x) for x in a],'b_phi3_phi4_phi5':[[str(B5[i,j]) for j in range(3)] for i in range(3)],'embedded_b_phi3_phi4_phi5':[[str(B4[i,j]) for j in range(3)] for i in range(3)],'groups':[['U2'],['U3','U4','U5'],['main_endpoint','embedded_endpoint']],'status':'exact coefficient identity check; known pexprb54s5 structure; not implemented or benchmarked here'}}
(P/'CAUSAL_THEORY.json').write_text(json.dumps(out,indent=2)+'\n')
