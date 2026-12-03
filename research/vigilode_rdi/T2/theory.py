from pathlib import Path
import json,hashlib,sys
import sympy as s
from fractions import Fraction as Q
import numpy as np
p=Path(__file__).resolve().parent; root=p.parents[2]
t1=root/'research/vigilode_rdi/T1'
sys.path.insert(0,str(t1))
from construct import recipe,conditions,admission,independent_words
z,x=s.symbols('z x')
wh={1:s.Rational(-1,6),2:s.Integer(4),3:s.Rational(-27,2),4:s.Rational(32,3)}
wl={1:s.Rational(1,2),2:s.Integer(-4),3:s.Rational(9,2)}
assert sum(wh.values())==sum(wl.values())==1
assert sum(w/m for m,w in wh.items())==sum(w/m for m,w in wl.items())==0
original=json.loads((t1/'TABLEAU_CANDIDATES.json').read_text())['selected'][0]
graphs=[]
checks=[]
for a in [Q(1,2),Q(1)]:
 stages,hi,lo=recipe((1,2,3,4),a,Q(1),Q(0))
 modes={k:conditions(stages,k=='W') for k in ('W','J')}
 assert all(admission(v) for v in modes.values())
 words={k:{f:independent_words(stages,k=='J',f,order) for f,order in [('b',4),('low',3)]} for k in ('W','J')}
 assert all(r['nonzero']==0 for d in words.values() for rows in d.values() for r in rows)
 g=dict(id='half' if a==Q(1,2) else 'full',a=str(a),branch_counts=[1,2,3,4],high_weights={m:str(v) for m,v in hi.items()},low_weights={m:str(v) for m,v in lo.items()},color_stages=stages,clock_color='F',dense=None)
 g=json.loads(json.dumps(g,default=str))
 if a==Q(1,2): assert g['color_stages']==original['color_stages']
 graphs.append(g)
 checks.append(dict(a=str(a),conditions=modes,ordered_words=words))
R=s.cancel(sum(w*(1-z/m)**(-m) for m,w in wh.items()))
Rh=s.cancel(sum(w*(1-z/m)**(-m) for m,w in wl.items()))
D=s.cancel(z/2*sum(w/m*(1-z/m)**(-m) for m,w in wh.items()))
Dlow=s.cancel(z/2*sum(w/m*(1-z/m)**(-m) for m,w in wl.items()))
Dlin=s.cancel(sum(w/m*(1-z/m)**(-m) for m,w in wh.items()))
assert s.limit(R,z,-s.oo)==s.limit(Rh,z,-s.oo)==0
assert s.limit(D,z,-s.oo)==s.Rational(1,12)
assert s.limit(Dlow,z,-s.oo)==-s.Rational(1,4)
assert D.subs(z,-10)!=0 and Dlin.subs(z,-10)!=0
witness=s.Rational(-1,1000)+s.I
A=s.simplify(s.Abs(R.subs(z,witness))**2)
assert A>1
# Exact rational branch recursion, independent of closed form for g=1 and g=1+t.
def rational_step(a,gg,gd,zz,hh):
 out=Q(0)
 for m,w in wh.items():
  d=hh/Q(m); lam=zz/hh; y=gg(Q(0))
  for j in range(m):
   t=j*d; e=d*(gd(t)-lam*gg(t)); k=d*lam*(y+a*e)/(1-d*lam); y+=e+k
  out+=Q(w)*y
 return out
for z0 in [Q(-1),Q(-10),Q(-100)]:
 h=Q(1,10)
 r=rational_step(Q(1,2),lambda t:Q(1),lambda t:Q(0),z0,h)
 assert r-1==Q(D.subs(z,s.Rational(z0.numerator,z0.denominator)))
 assert rational_step(Q(1),lambda t:Q(1),lambda t:Q(0),z0,h)==1
 r=rational_step(Q(1),lambda t:1+t,lambda t:Q(1),z0,h)
 assert r-(1+h)==h*Q(Dlin.subs(z,s.Rational(z0.numerator,z0.denominator)))
# Non-normal Jordan action; compare direct matrix branch powers independently.
Z=s.Matrix([[-1,100],[0,-1]])
I=s.eye(2)
matrix=sum((w*(I-Z/m).inv()**m for m,w in wh.items()),s.zeros(2))
assert matrix==s.Matrix([[R.subs(z,-1),100*s.diff(R,z).subs(z,-1)],[0,R.subs(z,-1)]])
assert abs(matrix[0,1])>1
# Noncommuting exact two-matrix recurrence vs graph stage equations, h=1/10.
L=s.Matrix([[-2,3],[0,-2]]); B=s.Matrix([[0,1],[-1,0]])
assert L*B!=B*L
h=s.Rational(1,10); y=s.Matrix([2,-1])
for g in graphs:
 K=[]; direct=s.zeros(2,1); a=s.Rational(g['a'])
 for row in g['color_stages']:
  Y=y+sum((s.Rational(w)*K[int(j)] for j,w in row['a'].items()),s.zeros(2,1))
  if row['color']=='F': K.append(h*B*Y)
  else:
   gamma=s.Rational(row['gamma'][str(len(K))])
   K.append((I-h*gamma*L).inv()*h*L*Y)
 out=y+sum((s.Rational(row['b'])*k for row,k in zip(g['color_stages'],K)),s.zeros(2,1))
 for m,w in wh.items():
  d=h/m; M=I+d*B+d*(I-d*L).inv()*L*(I+a*d*B)
  direct+=w*M**m*y
 assert out==direct
 checks[0 if g['id']=='half' else 1]['noncommuting_graph_vs_branch_exact']=True
def pack(val):return {'exact':str(val),'float':float(val)}
out={'source_commit':'46bc0a79124d2f74de37118da254cb48cf047823','tableau_sha256':hashlib.sha256((t1/'TABLEAU_CANDIDATES.json').read_bytes()).hexdigest(),'sympy':s.__version__,'recipes':checks,'pure_implicit':{'R':str(R),'low':str(Rh),'poles':[1,2,3,4],'limits':[0,0],'imaginary_i_abs2':pack(s.simplify(s.Abs(R.subs(z,s.I))**2)),'strict_LHP_witness':str(witness),'strict_LHP_abs2':pack(A)},'constant_PR_half':{'D':str(D),'at_z_minus10':pack(D.subs(z,-10)),'equilibrium_global_error_z_minus10':pack((D/(1-R)).subs(z,-10)),'high_limit':str(s.limit(D,z,-s.oo)),'low_limit':str(s.limit(Dlow,z,-s.oo))},'constant_PR_full':{'D':0},'linear_PR_full':{'D_per_h':str(Dlin),'at_z_minus10':pack(Dlin.subs(z,-10)),'global_error_per_h_z_minus10':pack((Dlin/(1-R)).subs(z,-10))},'nonnormal':{'scaled_matrix':str(Z),'amplification_exact':str(matrix),'spectral_radius':float(abs(matrix[0,0])),'two_norm':float(np.linalg.norm(np.array(matrix,float),2))},'rational_recursion_checks':9,'no_holdout':True}
(p/'EXACT.json').write_text(json.dumps(out,indent=2)+'\n')
(p/'RECIPES.json').write_text(json.dumps(graphs,indent=2)+'\n')
print(json.dumps({k:v for k,v in out.items() if k not in ['recipes','pure_implicit']},indent=2))
print('strict LHP',A,float(A),'exact tree and word checks',len(checks))
