# Independent two-polarization Thomson oracle

## Physical scope

A single scalar Fourier mode propagates in a homogeneous medium of cold stationary electrons. Its wavevector defines the polar axis. There is no expansion, gravitational source, frequency redistribution, absorption, emission, magnetic rotation or bulk electron velocity. The dimensionless time is \(t=kc\,t_{\rm phys}\) with \(k>0\). The constant collision frequency is \(\nu=n_e \sigma_T c/(kc)\). The Fourier convention is \(e^{ikz}\), hence the free-streaming generator is \(-i\mu\), where \(\mu=\cos\theta\). The measured \(E\) is a signed Fourier coefficient. Its evolution with nonzero \(k\) is consistent with collision conservation.

Axisymmetry and reflection symmetry allow a diagonal polarization coherency matrix in the local transverse meridian basis. Use \(I=f_\theta+f_\phi,\ Q=f_\theta-f_\phi\). The other two Stokes components vanish. This sign convention matters when comparing a code that defines Q by the opposite difference. The initial conditions are \(f_\theta=f_\phi=(1+qP_2(\mu))/2\).

## Scattering from real transverse basis overlaps

Hu and Dodelson, [Cosmic Microwave Background Anisotropies, §3.7](https://arxiv.org/pdf/astro-ph/0110414#page=11), give the squared overlap law. For each incident unit polarization, summing the squared overlaps over outgoing polarizations gives \(1-(\hat n\cdot e_{\rm in})^2\), whose solid-angle integral is \(8\pi/3\). Thus the differential probability for one output polarization is \(3|e_{\rm out}\cdot e_{\rm in}|^2/(8\pi)\).

Take the outgoing azimuth to be zero, the incoming one \(\phi\), and write \(s=\sqrt{1-\mu^2}\). With \(e_\theta=(\mu\cos\phi,\mu\sin\phi,-s)\) and \(e_\phi=(-\sin\phi,\cos\phi,0)\), the matrix of real Jones amplitudes is

\[
J=\begin{pmatrix}
\mu\mu'\cos\phi+ss' & -\mu\sin\phi\\
\mu'\sin\phi & \cos\phi
\end{pmatrix}.
\]

The code forms each dot product from the three-vector components, squares it and averages the squared values over eight equally spaced azimuths. The integrands have Fourier degree at most two, so the periodic sum is exact in real arithmetic. The cross-coherency terms cancel by reflection. With normalized Gauss–Legendre weights \(w_j\) summing to one,

\[
S_{ai,bj}=\frac{3}{2}w_j\langle J_{ab}^2\rangle_\phi,\qquad
f(t)=\exp\{t[\nu(S-\mathbb I)-i\,{\rm diag}(\mu,\mu)]\}\, f(0).
\]

No Legendre collision matrix or high-order moment closure enters the evolution. The incident polynomial and readout use \(P_2\) only. The four coordinates returned by oracle4 are the real parts of \(\langle I\rangle,\ i\sqrt{3}\langle\mu I\rangle,\ \langle\sqrt5\,P_2 I\rangle,\ \langle\sqrt{15/8}(1-\mu^2)Q\rangle\), each with measure \(d\mu/2\). The three-output oracle omits the dipole. Reflection combined with complex conjugation forces the imaginary parts of these coordinates to vanish in this setup.

## Replay and validation

Run `OPENBLAS_NUM_THREADS=1 python3 jones.py` with NumPy and SciPy. The test evaluates \(t=2,8,16\), \(\nu=0,1,10,100\), \(q=\pm 1/2\) at 40, 80 and 120 polar nodes. For the collisionless check, \(E=j_0-qj_2\), \(I_{1,\mathrm{norm}}=\sqrt{3}[j_1+q(2j_1-3j_3)/5]\) and \(I_{2,\mathrm{norm}}=\sqrt5[-j_2+q(j_0/5-2j_2/7+18j_4/35)]\) follow from expanding the products of Legendre polynomials. The polarized moment is zero.

| Independent numerical check | Maximum absolute defect, rounded up |
|---|---:|
| Weighted collision conservation | 1.95e−16 |
| Isotropic equilibrium | 9.66e−15 |
| Weighted reciprocity of gain | 2.17e−19 |
| Gain matrix with eight vs thirteen azimuths | 2.09e−17 |
| Free transport vs spherical Bessel moments, 80 nodes | 2.87e−14 |
| 40 vs 80 nodes, all four outputs | 2.04e−13 |
| 80 vs 120 nodes, all four outputs | 1.45e−13 |

An initial layout mistake placed Cartesian coordinates before the node index. The equilibrium test failed. Transposing into (polarization, node, coordinate) before flattening restored conservation and equilibrium, and the entire test suite above was rerun. The figures compare floating-point discretizations. They do not constitute a rigorous continuum error bound. The dense matrix exponential costs cubic work in the polar node count and is intended as an independent reference.
