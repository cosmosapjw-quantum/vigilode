#!/usr/bin/env python3
"""Finite exact algebra checks for transported W-filtered dense estimator."""
from fractions import Fraction as Q
import json, math

checks = []
for vals in [(0,1,2,3,4),(-3,7,-5,2,11),(0,0,0,0,0)]:
    a,b,c,d,e = map(Q, vals)
    # Expanded coefficients of the actual native polynomial.
    co=[a,b-a+c,d-c,e-d,-e]
    def p(x): return sum(v*x**i for i,v in enumerate(co))
    def dp(x): return sum(i*v*x**(i-1) for i,v in enumerate(co) if i)
    checks.append({'identity':'endpoints and midpoint derivative','inputs':vals,
                   'passed':p(Q(0))==a and p(Q(1))==b and dp(Q(1,2))==b-a+(d+e)/4})
for h,g,j,defect in [(Q(1,10),Q(1,5),Q(-3),Q(7)),(Q(2),Q(1,5),Q(-10000),Q(1,100)),(Q(3,7),Q(1,4),Q(0),Q(2))]:
    w=1/(h*g)-j
    direct=(h*defect/2)/(1-h*g*j)
    transported=((h*defect/2)/w)/(h*g)
    checks.append({'identity':'unscaled W solve transported to scaled W estimate','passed':direct==transported,'h':str(h),'gamma':str(g),'j':str(j)})
gamma=0.21193756319429014
ratios=[]
for z in [-1e-3,-.1,-1.,-10.,-1000.,-1e6]:
    ratio=z/(2*(1-gamma*z)*math.expm1(z/2))
    ratios.append({'z':z,'estimate_over_constant_defect_exact':ratio})
checks.append({'identity':'finite stable scalar filter ratios','passed':all(1<=r['estimate_over_constant_defect_exact']<=1/(2*gamma) for r in ratios)})
# This is an arbitrary interpolant witness, not a generated RODAS step.
# p(theta)=theta^2(1-theta)^2 on y'=0: endpoints and midpoint defect vanish,
# but the midpoint state error is 1/16. Therefore sampling alone is not a bound.
checks.append({'identity':'arbitrary interpolant midpoint-defect non-bound witness','passed':Q(1,2)**2*(1-Q(1,2))**2==Q(1,16),'midpoint_error':'1/16','midpoint_defect':0,'scope':'arbitrary quartic, not a native RODAS counterexample'})
result={'assertion_tested':'Three rational polynomial endpoint/derivative identities, three exact scalar W scaling identities, six finite scalar filter ratios, one arbitrary quartic non-bound witness. No convergence or universal error theorem.', 'checks':checks,'scalar_filter_ratios':ratios,'passed':all(c['passed'] for c in checks)}
print(json.dumps(result,indent=2))
raise SystemExit(0 if result['passed'] else 1)
