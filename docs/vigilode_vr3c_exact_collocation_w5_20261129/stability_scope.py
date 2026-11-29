"""Exact post-measurement scalar scope: approximate-J obstruction and dyadic table."""
from pathlib import Path
from fractions import Fraction as F
import json,sympy as s
P=Path(__file__).resolve().parent
q=json.loads((P/'GAUSS_EXACT.json').read_text());g=s.symbols('g',real=True)
gp=s.Poly(sum(s.Integer(v)*g**k for k,v in enumerate(q['gamma']['polynomial_low_to_high'])),g)
iv=tuple(s.Rational(x)for x in q['gamma']['isolating_interval']);assert gp.count_roots(*iv)==1
def mul(a,b):
 v=[x*y for x in a for y in b];return min(v),max(v)
def evaluate(poly):
 a=(s.S.Zero,s.S.Zero)
 for v in s.Poly(poly,g).rem(gp).all_coeffs():
  l,u=mul(a,iv);a=(l+v,u+v)
 return a
def div(a,b):
 assert b[0]*b[1]>0
 v=[x/y for x in a for y in b];return min(v),max(v)
rows=[]
for theta in [s.Rational(4,5),s.Rational(9,10),s.S.One,s.Rational(11,10),s.Rational(6,5)]:
 c5=sum(s.binomial(5,j)*(-theta*g)**j/s.factorial(5-j)for j in range(6))
 interval=div(evaluate(c5),evaluate((-theta*g)**5))
 if theta==s.Rational(4,5):assert interval[1]<-2
 if theta==1:assert interval==(0,0)
 rows.append({'theta':str(theta),'limit_interval':[str(v)for v in interval],'limit_midpoint':float(sum(interval)/2),'stiff_amplification_gt_one_certified':bool(interval[1]<-1 or interval[0]>1)})
v=json.loads((P/'INDEPENDENT.json').read_text())
dy={}
for a,z in v.items():
 dy[a]={}
 for name in ['main','embedded']:
  d=list(map(F,z[name+'_dyadic_imag_defect']))
  # R=P/(1-gamma z)^5, gamma>0, finite limit; nonnegative coefficients prove entire imaginary axis and left half-plane.
  signs=[(x>0)-(x<0)for x in d]
  dy[a][name]={'coefficient_signs':signs,'scalar_A_stability_of_exact_represented_rational_table':all(x>=0 for x in d),'failure_near_origin_proved':next((x for x in d if x),F(0))<0,'strict_L_stable':all(x>=0 for x in d) and z[name+'_dyadic_stiff_limit']==0}
assert dy['RADAU']['main']['scalar_A_stability_of_exact_represented_rational_table']
assert dy['GAUSS']['main']['failure_near_origin_proved'] and dy['GAUSS']['embedded']['failure_near_origin_proved'] and dy['RADAU']['embedded']['failure_near_origin_proved']
out={'scope':'standard depth<=5 one-step common-shift W5, scalar T=theta J, exact solves; no statement on general matrix approximation or all ROW classes','formula':'R_theta=P5(z)/(1-theta*gamma*z)^5, P5=trunc_5[exp(z)(1-theta*gamma*z)^5] by scalar order5','theta_limits':rows,'dyadic_exact_rational':dy,'warning':'A-stability of represented rational table is not finite arithmetic stability; exact algebraic L-stability differs from rounded tiny nonzero stiff limit.'}
(P/'STABILITY_SCOPE.json').write_text(json.dumps(out,indent=2)+'\n');print('LIMITS',[(x['theta'],x['limit_midpoint'],x['stiff_amplification_gt_one_certified'])for x in rows]);print('DYADIC',dy)
