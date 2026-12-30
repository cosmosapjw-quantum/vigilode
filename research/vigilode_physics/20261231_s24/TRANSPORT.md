# Low-order error with polarized Thomson scattering

## Equations and convention

For a single Fourier mode on flat space use $\tau=kc\,t$, with physical wavenumber $k>0$, $\nu=n_e\sigma_T/k$, and $\mu$ the cosine to the wavevector. The electrons are cold and at rest. There is no expansion, gravitational forcing, redistribution in frequency or magnetic rotation. Linearize about a positive isotropic bath with perturbation $(I,Q)=(1+qP_2,0)$ at zero phase. $I$ is a signed Fourier amplitude, $Q=I_\theta-I_\phi$ in the meridian basis. The azimuthal symmetry leaves no $U,V$ Stokes signal. Initial quadrupole information is part of the input.

Use normalized measure $d\mu/2$. Expand $I$ in $\sqrt{2l+1}P_l$ and $Q$ in $\sqrt{(2l+1)(l-2)!/(l+2)!}\,P_l^2$ for $l\ge2$. The latter enforces the required zero of the polarized field on the axis. Multiplication by $\mu$ links $l$ and $l+1$ with the coefficient

$$b_{l,s}=\sqrt{\frac{(l+1)^2-s^2}{(2l+1)(2l+3)}},\qquad s=0,2.$$

The change $u_{l,s}=i^l\langle \phi_{l,s},f_s\rangle$ gives lower entries $+b_{l,s}$ and upper entries $-b_{l,s}$. Streaming is skew. This uses the spin hierarchy of [Hu and White, 1997](https://arxiv.org/abs/astro-ph/9702170), in particular the Thomson discussion on PDF page 14 and the quadrupole collision coupling. The normalization and sign above fix the convention in this implementation. See [Jones reference](JONES.md) for the separate angular calculation.

Averaging the squared transverse overlaps gives the intensity monopole projector plus a rank-one gain $\frac12|v\rangle\langle v|$ where $v=(P_2,P_2-1)$. Indeed $\phi_{2,2}=\sqrt{15/8}(1-\mu^2)$, so the quadrupole coordinates of $v$ are $(1,-\sqrt6)/\sqrt5$. The gain matrix there is $(1,-\sqrt6)^T(1,-\sqrt6)/10$. Its eigenvalues are 0 and 0.7. After subtracting the identity, the loss is nonnegative with null space the intensity monopole. All shells of degree at least 3 damp at rate $\nu$. This proves contraction for the full and truncated systems. It also proves the energy test used in Rust. The low coordinates tested are $(u_{0,0},u_{1,0},-u_{2,0},-u_{2,2})$.

## How a deleted mode can reach the observer

Here is the bound used by the order selector. It is a sufficient bound derived for this system, with no claim of novelty or optimality. Let $P$ project onto degrees through 2, $A$ be the full generator, $A_L$ its compression through $L\ge2$, and $M$ bound the norm of a known initial state in $P$. Any omitted initial component of norm at most $\eta$ contributes at most $\eta$ by contraction. Write $r=L-1$ and $B_L=\prod_{j=2}^L b_{j,0}^2$. Then

$$\sup_{0\le\tau\le T}\|P(u(\tau)-u_L(\tau))\|_2
\le \eta+M B_L\min\left(\frac{T^{2r}}{(2r)!},\frac{T}{\nu^{2r-1}}\right).$$

Discard the second term inside the minimum if $\nu=0$. For $\nu T\le1$ the first term is always sufficient. The bound applies to the exact-in-time projection. It excludes floating-point, time integration, physical approximations and uncertainty in parameters.

**Proof.** For each $j\ge3$, the subsystem consisting of all shells at or above $j$ is damped skew evolution with one input from $j-1$. Its solution norm is bounded by the convolution of $b_{j-1,0}e^{-\nu t}$ with the norm at $j-1$, because the polarized crossing never has larger norm. Initialize the low block with unit norm. Iterating this argument to degree $a\ge2$ bounds that shell by

$$\left(\prod_{j=2}^{a-1}b_{j,0}\right)
\min\left(\frac{t^{a-2}}{(a-2)!},\nu^{-(a-2)}\right).$$

This holds for the truncated forward evolution and for the full adjoint, whose skew part merely reverses sign. Extend the truncated solution by zeros. Its only residual lies in shell $L+1$ and has magnitude at most $b_{L,0}\|u_L^{[L]}\|$, where the superscript denotes the last shell. Apply variation of constants and test against an arbitrary unit vector in $P$. The forward path to $L$ has $r-1$ crossings. The adjoint path to $L+1$ has $r$. Including the residual edge gives $B_L$. Integrating the product of the two factorial bounds yields $T^{2r}/(2r)!$ by the beta integral. Integrating the product of the damped bounds yields $T/\nu^{2r-1}$. Finally add the missing initial norm. The argument is valid for the infinite hierarchy since streaming and the constant collision operator are bounded here.

**Consequences.** The selector looks for the first certified order from 2 to 64. An order is refused when the declared missing state already consumes the accuracy budget. An absent measurement is not a zero measured value. The benchmark explicitly supplies $q$, so $M^2=21/20$ and $\eta=0$. On this grid the Python audit independently squares the bound, evaluates rational numbers exactly and checks every smaller candidate. The generic Rust evaluator uses ordinary floating point. For general data arbitrarily close to a threshold, repeat with outward rounding or exact comparisons.

A fixed unpolarized closure may incorrectly predict the monopole even when only intensity is required. The diagnostic column scalar_only_E_error drops feedback from Q at order 48. The full directional control uses both polarizations and independent angular quadrature. It is an empirical reference with 80/120-point agreement, not a certified solution of arbitrary transport.
