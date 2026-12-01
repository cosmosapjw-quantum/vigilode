"""UC-S1 variable-coefficient sphere model in numpy, face-flux and matrix forms (independent of N06 scripts; same face formula as the native fixture)."""
import math, json
import numpy as np
from scipy.sparse import coo_matrix, diags
def faces(nt, np_):
    n = nt * np_; ix = np.arange(n); row = ix // np_; col = ix % np_
    dt = math.pi / nt; dp = math.tau / np_
    theta = (row + .5) * dt; phi = col * dp
    coef = 1 + .8 * np.sin(2 * phi + 1) * np.sin(theta) + .15 * np.cos(3 * theta)
    east = row * np_ + (col + 1) % np_
    si = ix[row + 1 < nt]; sj = si + np_
    eg = .5 * (coef + coef[east]) * dt / (np.sin(theta) * dp)
    sg = .5 * (coef[si] + coef[sj]) * np.sin((row[si] + 1) * dt) * dp / dt
    i = np.concatenate([ix, si]); j = np.concatenate([east, sj]); g = np.concatenate([eg, sg])
    area = 2 * np.sin(theta) * math.sin(dt / 2) * dp
    return dict(nt=nt, np=np_, n=n, i=i, j=j, g=g, area=area, rho=1.5)
def flux(M, v):
    out = np.zeros(M['n']); z = M['g'] * (v[M['i']] - v[M['j']])
    np.add.at(out, M['i'], -z / M['area'][M['i']]); np.add.at(out, M['j'], z / M['area'][M['j']]); return out
def rhs(M, t, u): return flux(M, u) + M['rho'] * u * (1 - u)
def jac(M, u):
    n = M['n']; i, j, g, a = M['i'], M['j'], M['g'], M['area']
    A = coo_matrix((np.concatenate([-g / a[i], g / a[i], g / a[j], -g / a[j]]), (np.concatenate([i, i, j, j]), np.concatenate([i, j, i, j]))), shape=(n, n)).tocsc()
    A.sum_duplicates(); A.sort_indices()
    return A + diags(M['rho'] * (1 - 2 * u), format='csc'), A
def y0(nt, np_, native=None):
    n = nt * np_; i = np.arange(n); theta = np.pi * ((i // np_) + .5) / nt; phi = np.arange(n) % np_ * (2 * np.pi / np_)
    return 1 + .4 * np.cos(theta) + .3 * np.sin(theta) * np.cos(phi + .3) - .1 * np.sin(2 * phi) * np.sin(theta) ** 2
