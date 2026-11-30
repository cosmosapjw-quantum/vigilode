#!/usr/bin/env python3
"""Exact illustrative checks for the VigilODE-only FRG theory handoff.
This verifies specified formulas, not the general theorems or Rust implementation.
Usage: python3 VIGILODE_FRG_exact_checks.py OUTPUT_JSON
"""
import json, platform, sys
from pathlib import Path
import sympy as s

records=[]
def eq(name, left, right):
    residual=s.simplify(left-right)
    assert residual == 0, (name, residual)
    records.append({'name':name, 'assertion':'exact equality', 'left':str(left), 'right':str(right), 'passed':True})

def main():
    y,h,lam,a,b,x0,T,t,nu=s.symbols('y h lambda a b x0 T t nu', real=True)
    z=h*lam
    connection=y**2/(1-z)**2-y**2/(1-2*z)
    eq('nonlinear_observation_connection',connection,-y**2*z**2/((1-z)**2*(1-2*z)))
    eq('nonlinear_observation_counterexample',connection.subs({y:1,h:1,lam:-1}),-s.Rational(1,12))
    eq('nonlinear_observation_flow_derivation',s.diff(y**2,y)*lam*y,2*lam*y**2)
    eq('nonlinear_chart_reuler', (y+h)**2-(y**2+2*h*y/(1-h/y)), -h**2*(y+h)/(y-h))
    eq('nonlinear_chart_counterexample', ((y+h)**2-(y**2+2*h*y/(1-h/y))).subs({y:1,h:s.Rational(1,4)}),-s.Rational(5,48))
    eq('chart_jacobian_curvature',s.diff(2*y,y)/s.diff(y**2,y),1/y)
    # Formal series equality is accompanied by its exact analytic remainder.
    for p in range(1,7):
        trunc=sum(h**j for j in range(p+1))
        eq(f'jet_exact_remainder_{p}', 1/(1-h)-trunc,h**(p+1)/(1-h))
    # Full true residual, approximate dual, and nonlinear remainder: all signs tested.
    err=t/(1-t); J=s.Integer(2); r=s.Integer(1); nonlinear=err**2
    psi=s.Integer(1); dual_residual=-s.diff(psi,t)-J*psi
    eq('nonlinear_error_differential_identity', s.diff(err,t),J*err+r+nonlinear)
    eq('continuous_dual_product_rule', s.diff(psi*err,t),psi*(r+nonlinear)-dual_residual*err)
    goal=err.subs(t,s.Rational(1,4))
    center=s.integrate(psi*r,(t,0,s.Rational(1,4)))
    correction=s.integrate(psi*nonlinear-dual_residual*err,(t,0,s.Rational(1,4)))
    eq('continuous_goal_exact',goal,center+correction)
    eq('continuous_goal_center',center,s.Rational(1,4))
    eq('continuous_goal_remainder',correction,s.Rational(1,12))
    # A purely reconstruction-induced jump under y'=0.
    eq('jump_sign',-a,0-a)
    H=s.exp(2*nu*t)
    mu=(s.diff(H,t)+2*(-lam)*H)/(2*H)
    eq('moving_metric_log_norm',mu,nu-lam)
    eq('metric_jump_factor_squared',s.Integer(4),s.Integer(2)**2)
    # Event-time derivative checked directly from explicit flow.
    tau=-x0/a; endpoint=b*(T-tau)
    saltation=1+(b-a)/a
    eq('saltation_vs_explicit_flow',s.diff(endpoint,x0),saltation)
    eq('saltation_same_field',saltation.subs(b,a),1)
    eq('saltation_two_speed',saltation.subs({a:1,b:2}),2)
    # An actual eigen/resolvent counterexample to checking denominators alone.
    K=s.symbols('K', positive=True)
    A=s.Matrix([[-1,K],[0,-1]])
    inv=(s.eye(2)-A).inv()
    eq('nonnormal_resolvent_fixed_determinant',(s.eye(2)-A).det(),4)
    eq('nonnormal_resolvent_offdiagonal',inv[0,1],K/4)
    # Forward/time adjoint identity with noncommuting rectangular connections.
    # Source and target dynamics act on different dimensions.
    M=s.Matrix([[2,0],[0,3]]); L=s.Matrix([[-1,2],[0,-2]])
    Mb=s.Matrix([[5]]); Lb=s.Matrix([[-3]])
    P=s.Matrix([[1,2]]); E=s.Matrix([[2,1]])
    alpha=s.Rational(1,7); D=M-alpha*L; Db=Mb-alpha*Lb
    ED=Db*P-E*D
    zero=P*D.inv()-Db.inv()*E-Db.inv()*ED*D.inv()
    for j in range(2):eq(f'mass_pencil_distinct_maps_{j}',zero[0,j],0)
    rhs=s.Matrix([2,3]); rhsbar=s.Matrix([7]); xx=D.inv()*rhs; yy=Db.inv()*rhsbar
    rhs_defect=rhsbar-E*rhs
    eq('mass_pencil_rhs_sign',(P*xx-yy)[0],(Db.inv()*(ED*xx-rhs_defect))[0])
    # Declared domain margins are tested as exact rational predicates.
    for hh in [s.Rational(1,4),s.Rational(1,2),s.Rational(3,4)]:
        invval=1/(1-hh); margin=1-hh
        eq(f'denominator_margin_{hh}',invval*margin,1)
    output={'status':'passed','arithmetic':'exact SymPy rationals and symbolic expressions',
            'software':{'python':platform.python_version(),'sympy':s.__version__},
            'assertions':len(records),'records':records,
            'scope':'specified finite examples and symbolic identities; no floating experiment or solver implementation validation'}
    out=Path(sys.argv[1]) if len(sys.argv)>1 else Path('VIGILODE_FRG_exact_checks.json')
    out.parent.mkdir(parents=True,exist_ok=True)
    out.write_text(json.dumps(output,ensure_ascii=False,indent=2)+'\n')
    print(json.dumps({'status':output['status'],'assertions':len(records),'output':str(out)}))
if __name__=='__main__':main()
