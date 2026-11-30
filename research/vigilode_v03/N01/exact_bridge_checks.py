#!/usr/bin/env python3
"""Finite exact checks of N01 representation identities; no convergence claim.

The public decimal snapshot is interpreted as exact decimal rationals solely
for these algebraic fixtures. It is not claimed to contain original exact
method coefficients or to enclose the Rust floating computations.
"""
from pathlib import Path
import argparse
import hashlib
import json
import platform
import sys
import time
import sympy as s

HERE = Path(__file__).resolve().parent
R = s.Rational
SNAPSHOT_SHA = '211255f6125b648c6955833c3da537d9c031ec78168b2918563c29fa88c8bce6'
checks = []


def matrix(value):
    return s.Matrix([[R(x) for x in row] for row in value])


def vector(value):
    return s.Matrix([R(x) for x in value])


def check(family, name, condition):
    if not bool(condition):
        raise AssertionError(f'{family}: {name}')
    checks.append({'family': family, 'assertion': name, 'passed': True})


def zero(value):
    return all(s.cancel(x) == 0 for x in value)


def mix(row, stages, n, stop=None):
    end = len(stages) if stop is None else stop
    return sum((row[j] * stages[j] for j in range(end)), s.zeros(n, 1))


def tableau(data, actual=False):
    gamma = R(data['gamma'])
    aa, cc = matrix(data['A']), matrix(data['C'])
    gg = (s.eye(aa.rows) / gamma - cc).inv()
    return {'gamma': gamma, 'a': aa, 'c': vector(data['c']), 'C': cc,
            'Gamma': gg, 'alpha': aa * gg, 'd': gg * s.ones(aa.rows, 1),
            'b': vector(data['b_code' if actual else 'b_raw']), 'H': matrix(data['H'])}


def stages(tab, mass, jac, q, ft, y, t, h, coordinate, omit_mass=False):
    n, count = len(y), len(tab['c'])
    gg, gamma = tab['Gamma'], tab['gamma']
    op = mass - h * gamma * jac if coordinate == 'K' else mass / (h * gamma) - jac
    result = []
    for i in range(count):
        row = tab['alpha'].row(i) if coordinate == 'K' else tab['a'].row(i)
        point = y + mix(row, result, n, i)
        f = jac * point + q + (t + tab['c'][i] * h) * ft
        if coordinate == 'K':
            rhs = h * f + h * jac * mix(gg.row(i), result, n, i) + h*h * tab['d'][i] * ft
        else:
            coupling_mass = s.eye(n) if omit_mass else mass
            rhs = f + coupling_mass * mix(tab['C'].row(i), result, n, i) / h + h * tab['d'][i] * ft
        result.append(op.inv() * rhs)
    return result


def residuals(tab, mass, jac, q, ft, y, t, h, kk, uu):
    n = len(y)
    d_op = mass - h * tab['gamma'] * jac
    g_op = mass / (h * tab['gamma']) - jac
    rk, rg, rd = [], [], []
    for i in range(len(kk)):
        fk = jac * (y + mix(tab['alpha'].row(i), kk, n, i)) + q + (t+tab['c'][i]*h)*ft
        fu = jac * (y + mix(tab['a'].row(i), uu, n, i)) + q + (t+tab['c'][i]*h)*ft
        coupling = mass * mix(tab['C'].row(i), uu, n, i)
        rk.append(h*fk+h*jac*mix(tab['Gamma'].row(i), kk, n, i)+h*h*tab['d'][i]*ft-d_op*kk[i])
        rg.append(fu+coupling/h+h*tab['d'][i]*ft-g_op*uu[i])
        rd.append(h*tab['gamma']*fu+tab['gamma']*coupling+h*h*tab['gamma']*tab['d'][i]*ft-d_op*uu[i])
    return rk, rg, rd


def encode_vector(v):
    return [str(s.N(x, 50)) for x in v]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--snapshot', type=Path, default=HERE.parents[2]/'fixtures/rodas5p_coefficients_snapshot.json')
    parser.add_argument('--output', type=Path, default=HERE/'EXACT_BRIDGE_RESULTS.json')
    args = parser.parse_args()
    started = time.perf_counter()
    raw = args.snapshot.read_bytes()
    assert hashlib.sha256(raw).hexdigest() == SNAPSHOT_SHA
    spec = json.loads((HERE/'BRIDGE_FIXTURE_SPEC.json').read_text())
    syn = tableau(spec['synthetic_tableau'])
    actual = tableau(json.loads(raw), actual=True)
    ap = spec['affine_problem']
    mass, jac = matrix(ap['M']), matrix(ap['L'])
    q, ft, y, t = vector(ap['q']), vector(ap['time_slope']), vector(ap['y0']), R(ap['t0'])
    check('BR01', 'declared exact Gamma', syn['Gamma'] == matrix(spec['synthetic_tableau']['expected_Gamma']))
    check('BR01', 'noncommuting mass and Jacobian', not zero(mass*jac-jac*mass))
    for htext in ap['h']:
        h = R(htext)
        kk = stages(syn, mass, jac, q, ft, y, t, h, 'K')
        uu = stages(syn, mass, jac, q, ft, y, t, h, 'U')
        transformed = [mix(syn['Gamma'].row(i), kk, 2) for i in range(3)]
        check('BR01', f'independent K and U solves h={h}', all(zero(a-b) for a,b in zip(uu, transformed)))
        wrong = stages(syn, mass, jac, q, ft, y, t, h, 'U', omit_mass=True)
        check('BR01', f'missing mass negative h={h}', any(not zero(a-b) for a,b in zip(uu, wrong)))
        check('BR01', f'extra h stage negative h={h}', any(not zero(a-h*b) for a,b in zip(uu, transformed)))

    kk = [s.Matrix([R(i+1,7),(-1)**i*R(i+2,11)]) for i in range(8)]
    uu = [mix(actual['Gamma'].row(i), kk, 2) for i in range(8)]
    bk = actual['Gamma'].T * actual['b']
    maink, mainu = mix(bk, kk, 2), mix(actual['b'], uu, 2)
    ek, eu = mix(actual['Gamma'].row(7), kk, 2), uu[-1]
    dk = actual['H'] * actual['Gamma']
    check('BR02', 'main readout', zero(maink-mainu))
    check('BR02', 'embedded difference readout', zero(ek-eu))
    check('BR02', 'embedded row is not full embedded solution weights', not zero(mix(bk-actual['Gamma'].row(7).T, kk, 2)-ek))
    check('BR02', 'actual raw main tail is 1,1,1', list(actual['b'][-3:]) == [1,1,1])
    for row in range(3):
        check('BR02', f'dense row {row}', zero(mix(dk.row(row), kk, 2)-mix(actual['H'].row(row), uu, 2)))
    for h in [R(1,64),R(1,8),R(1,3)]:
        check('BR02', f'extra h main negative h={h}', not zero(maink-h*mainu))
        check('BR02', f'extra h embedded negative h={h}', not zero(ek-h*eu))

    h = R(1,3)
    kbad = [s.Matrix([R(i+1,7),-R(i+2,9)]) for i in range(3)]
    ubad = [mix(syn['Gamma'].row(i), kbad, 2) for i in range(3)]
    rk, rg, rd = residuals(syn,mass,jac,q,ft,y,t,h,kbad,ubad)
    for i in range(3):
        check('BR04', f'raw G residual at stage {i}', zero(rk[i]-h*rg[i]))
        check('BR04', f'scaled D residual at stage {i}', zero(rk[i]-rd[i]/syn['gamma']))
        check('BR04', f'wrong raw scaling at stage {i}', not zero(rk[i]-h*syn['gamma']*rg[i]))
        check('BR04', f'wrong scaled scaling at stage {i}', not zero(rk[i]-h*rd[i]))
        check('BR04', f'wrong residual sign at stage {i}', not zero(rk[i]+h*rg[i]))

    mm, ll, z = s.diag(2,3),s.Matrix([[-1,1],[0,-2]]),R(1,4)
    pp, eqmap = s.Matrix([[1,1]]), s.Matrix([[2,1]])
    dop, db = mm-z*ll, R(23,4)
    x, xb, b, bb = s.Matrix([R(1,3),-R(1,5)]),R(2,7),s.Matrix([1,2]),R(7,6)
    ed = eqmap*dop-db*pp
    rho, rhob = b-dop*x,bb-db*xb
    lhs = (pp*x)[0]-xb
    rhs = ((eqmap*b)[0]-bb-(ed*x)[0]-(eqmap*rho)[0]+rhob)/db
    check('BR05', 'typed connection exact -16/105', lhs == rhs == -R(16,105))
    readout = (s.Matrix([[2,-1]])*x)[0]-3*xb
    check('BR05', 'physical readout includes readout defect', readout == 3*lhs+((s.Matrix([[2,-1]])-3*pp)*x)[0] == R(1,105))
    wrong = ((eqmap*b)[0]-bb-(ed*x)[0]-(pp*rho)[0]+rhob)/db
    check('BR05', 'inconsistent equation map negative', wrong-rhs == R(4,115))

    ww, lift, bbv = s.diag(2,3),s.Matrix([1,0]),s.Matrix([2,3])
    for value in [0,1]:
        xx=lift*value; physical=bbv-ww*xx; projected=(lift.T*(ww*xx-bbv))[0]
        check('BR06', f'projected sign z={value}', projected == -(lift.T*physical)[0])
        if value==1: check('BR06','zero projected leaves off-image residual', projected==0 and physical==s.Matrix([0,3]))

    dm, dl = s.Matrix([[R(1,9),R(1,11)],[0,R(1,13)]]),s.Matrix([[R(1,5),-R(1,8)],[R(1,10),R(1,6)]])
    dq, dft = s.Matrix([R(1,17),-R(1,19)]),s.Matrix([R(1,23),R(1,29)])
    rtarget,_,_ = residuals(syn,mass+dm,jac+dl,q+dq,ft+dft,y,t,h,kbad,ubad)
    for i in range(3):
        point=y+mix(syn['alpha'].row(i),kbad,2,i)
        deltaf=dl*point+dq+(t+syn['c'][i]*h)*dft
        terms=[h*deltaf,-dm*kbad[i],h*dl*mix(syn['Gamma'].row(i),kbad,2,i+1),h*h*syn['d'][i]*dft]
        expected=sum(terms,s.zeros(2,1))
        check('BR07',f'target-used identity stage {i}',zero(rtarget[i]-rk[i]-expected))
        for j,term in enumerate(terms):
            check('BR07',f'omitting defect {j} at stage {i}',not zero(rtarget[i]-rk[i]-(expected-term)))

    theta=s.Symbol('theta'); delta=R(5,16); old=s.Matrix([R(1,3),-R(2,5)]); new=old+mainu
    hu=[mix(actual['H'].row(j),uu,2) for j in range(3)]
    kd=[mix(dk.row(j),kk,2) for j in range(3)]
    def curve(rows):return (1-theta)*old+theta*(new+(1-theta)*(rows[0]+theta*rows[1]+theta*theta*rows[2]))
    cu,ck=curve(hu),curve(kd)
    check('BR08','same quartic polynomial',zero(cu-ck))
    check('BR08','nonzero quartic coefficient',any(s.expand(v).coeff(theta,4)!=0 for v in cu))
    for tv in [0,R(1,3),R(1,2),1]:
        check('BR08',f'dense value theta={tv}',zero(cu.subs(theta,tv)-ck.subs(theta,tv)))
        check('BR08',f'physical derivative theta={tv}',zero(cu.diff(theta).subs(theta,tv)/delta-ck.diff(theta).subs(theta,tv)/delta))
    check('BR08','left endpoint',zero(cu.subs(theta,0)-old))
    check('BR08','right endpoint',zero(cu.subs(theta,1)-new))
    check('BR08','missing inverse interval negative',not zero(cu.diff(theta).subs(theta,R(1,3))/delta-cu.diff(theta).subs(theta,R(1,3))))

    # Independent exact affine oracles for the actual native Rust BR03 fixture.
    oracles=[]
    for h in [R(1,8),R(1,3)]:
        sk=stages(actual,s.eye(2),jac,q,ft,y,t,h,'K')
        su=stages(actual,s.eye(2),jac,q,ft,y,t,h,'U')
        assert all(zero(su[i]-mix(actual['Gamma'].row(i),sk,2)) for i in range(8))
        final=y+mix(actual['b'],su,2)
        rows=[mix(actual['H'].row(j),su,2) for j in range(3)]
        dense=[]
        for tv in [R(1,4),R(1,2),R(3,4)]:
            value=(1-tv)*y+tv*(final+(1-tv)*(rows[0]+tv*rows[1]+tv*tv*rows[2]))
            dense.append({'theta':float(tv),'state':encode_vector(value)})
        oracles.append({'h':float(h),'y_new':encode_vector(final),'embedded_difference':encode_vector(su[-1]),'dense':dense})
    result={'status':'PASS','assertion_tested':spec['assertion_tested'],'arithmetic':'SymPy Rational; supplied decimal strings are exact-decimal models, not original exact method coefficients','snapshot_sha256':SNAPSHOT_SHA,'python':platform.python_version(),'sympy':s.__version__,'fixture_families_exact':sorted({c['family'] for c in checks}),'native_BR03_status':'ORACLES_GENERATED_RUNTIME_SEPARATE','assertions':len(checks),'checks':checks,'native_affine_oracles':oracles,'runtime_seconds':time.perf_counter()-started,'nonclaims':spec['nonclaims']}
    args.output.parent.mkdir(parents=True,exist_ok=True);args.output.write_text(json.dumps(result,ensure_ascii=False,indent=2)+'\n')
    print(json.dumps({k:result[k] for k in ['status','fixture_families_exact','assertions','snapshot_sha256','runtime_seconds']},indent=2))


if __name__=='__main__':
    main()
