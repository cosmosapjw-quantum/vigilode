"""Thomson plane-wave oracle in two linear polarization populations.

Only input and diagnostics use P2. The evolution operator is built from
the squared real overlaps of transverse unit vectors.
"""
from functools import lru_cache
import math
import numpy as np
from scipy.linalg import expm
from scipy.special import roots_legendre, spherical_jn


def _basis(mu, phi):
    """Shape (2, n, 3), rows e_theta and e_phi."""
    v = np.sqrt((1.0-mu)*(1.0+mu))
    c, s = np.cos(phi), np.sin(phi)
    a = np.ones_like(mu)
    return np.array([[mu*c, mu*s, -v], [-a*s, a*c, 0*a]]).transpose(0,2,1)


@lru_cache(maxsize=12)
def _grid(n, nphi=8):
    if not isinstance(n, (int, np.integer)) or n < 3 or nphi < 5:
        raise ValueError('use n >= 3 and nphi >= 5')
    mu, w = roots_legendre(n)
    w = w/2.0
    dest = _basis(mu, 0.).reshape(2*n, 3)
    phase = np.zeros((2*n, 2*n))
    for j in range(nphi):
        src = _basis(mu, 2*np.pi*j/nphi).reshape(2*n, 3)
        phase += (dest @ src.T)**2
    # sigma_T = 8 pi r_e^2 / 3. Both polarization sums are explicit.
    gain = (1.5/nphi)*phase*np.tile(w,2)[None,:]
    p2 = (3*mu*mu-1)/2
    return mu, w, gain, p2


@lru_cache(maxsize=12)
def _responses(t, nu, n):
    """Return columns for unpolarized 1 and P2 incident fields."""
    mu, w, gain, p2 = _grid(n)
    G = nu*(gain-np.eye(2*n)) - 1j*np.diag(np.tile(mu,2))
    init = np.tile(np.column_stack((np.ones(n), p2)), (2,1))*0.5
    pop = expm(t*G) @ init
    intensity = pop[:n]+pop[n:]
    q_stokes = pop[:n]-pop[n:]
    values = np.stack((w@intensity, (1j*np.sqrt(3.)*mu*w)@intensity,
                       (np.sqrt(5.)*p2*w)@intensity,
                       (np.sqrt(15/8)*(1-mu*mu)*w)@q_stokes))
    if not np.all(np.isfinite(values)) or np.max(np.abs(values.imag)) > 5e-11:
        raise ArithmeticError('expected finite and parity-real moment projections')
    return values.real


def oracle4(t, nu, q, n=80):
    """Return real (E, i sqrt(3) mean(mu I), I2norm, Q2norm)."""
    if not all(math.isfinite(x) for x in (t,nu,q)) or t < 0 or nu < 0:
        raise ValueError('t,nu must be nonnegative and t,nu,q finite')
    y = _responses(t, nu, n)
    return tuple(float(x) for x in y[:,0]+q*y[:,1])


def oracle(t, nu, q, n=80):
    """Return real (E, I2norm, Q2norm), Q = I_theta - I_phi."""
    e,_,i2,q2=oracle4(t,nu,q,n)
    return e,i2,q2


def selftest():
    conservation = azimuth = reciprocity = equilibrium = 0.
    for n in (40,80,120):
        mu, w, gain, _ = _grid(n)
        weights = np.tile(w, 2)
        Wgain = weights[:,None]*gain
        assert gain.min() >= 0
        conservation = max(conservation,float(np.max(abs(weights@gain-weights))))
        equilibrium = max(equilibrium, float(np.max(abs(gain.sum(axis=1)-1))))
        reciprocity = max(reciprocity,float(np.max(abs(Wgain-Wgain.T))))
        azimuth = max(azimuth,float(np.max(abs(gain-_grid(n,13)[2]))))
    assert max(conservation, equilibrium, reciprocity, azimuth) < 5e-13
    print('conservation equilibrium reciprocity azimuth', conservation, equilibrium,
          reciprocity, azimuth)
    free = coarse = fine = 0.
    for q in (-.5,.5):
        np.testing.assert_allclose(oracle4(0.,1.,q),(1.,0.,q/np.sqrt(5.),0.),rtol=0,atol=1e-13)
    print('t nu q E I1norm I2norm Q2norm gap40_80 gap80_120')
    for t in (2.,8.,16.):
        for nu in (0.,1.,10.,100.):
            for q in (-.5,.5):
                a,b,c=(np.array(oracle4(t, nu, q, n)) for n in (40,80,120))
                ab,bc = float(max(abs(a-b))),float(max(abs(b-c)))
                coarse, fine = max(coarse,ab),max(fine,bc)
                if nu == 0:
                    # Integrate P2^2 = 1/5 + 2P2/7 + 18P4/35 analytically.
                    j0,j1,j2,j3,j4 = spherical_jn([0,1,2,3,4],t)
                    exact = [j0-q*j2,np.sqrt(3.)*(j1+q*(2*j1-3*j3)/5),
                             np.sqrt(5.)*(-j2+q*(j0/5-2*j2/7+18*j4/35)),0.]
                    free = max(free,float(max(abs(b-exact))))
                print(t,nu,q,*b,ab,bc)
    print('free max, max gap40_80, max gap80_120',free,coarse,fine)
    assert free < 1e-13 and max(coarse,fine) < 1e-10


if __name__ == '__main__':
    selftest()
