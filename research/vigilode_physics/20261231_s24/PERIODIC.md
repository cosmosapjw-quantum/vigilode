# Positive moment-matched diffusion on a periodic box

This is a follow-up to the first three branches. It targets the continuous, constant-coefficient periodic heat equation at a specified final time. It does not approximate the matrix exponential of the radius-two FV4/SBP generator. The code uses the native Cartesian layout. There is no cellwise clipping and no negative Euler stage.

Write $R=Dt/h^2$ with $h$ the physical mesh spacing. In one substep let the dimensionless diffusion time be $r=R/m$ and let jumps $j=0,\pm1,\pm2,\pm3$ have symmetric probabilities $p_{|j|}$. Match the Gaussian moments $\mathbb E[j^{2a}]=(2a)!r^a/a!$ for $a=0,1,2,3$. Solving the Vandermonde system gives

$$
\begin{aligned}
p_0&=(18-49r+84r^2-60r^3)/18,\\
p_1&=r(6-13r+10r^2)/4,\\
p_2&=r(r-r^2-3/20),\\
p_3&=r(2-15r+30r^2)/180.
\end{aligned}
$$

All weights are positive on $[1/5,2/5]$. The two quadratic factors for $p_1,p_3$ have negative discriminants, $r-r^2$ is at least $4/25$, and $p_0$ decreases to a positive endpoint. The signal is a convex combination of periodic translations. It preserves the sum, is nonnegative for nonnegative input and is contractive in the supremum norm in exact arithmetic. The Cartesian generators commute, so one can group all substeps for a given axis. Storage is linear in the number of cells and work scales with axes times cells times substeps.

For $R\ge1/5$ the choice $m=\lceil5R/2\rceil$ has $1/5\le r\le2/5$. This is immediate for $R\le2/5$, and follows from $m\le5R/2+1$ otherwise. For the short S23 impulses, $R=0.01$. Matching even the fourth moment is impossible there on the integer lattice because $j^4\ge j^2$ implies $12R^2\ge2R$. The seven-point implementation rejects $R<1/5$ and documents the native Markov alternative. The latter evolves a different semidiscrete target.

For fixed nonzero final time the error in each step is $O(h^8)$ for eight bounded spatial derivatives. Summing under contraction over $O(h^{-2})$ steps yields $O(h^6)$ global error. The eighth-moment defect is

$$-12r(140r^3-140r^2+49r-6).$$

The cubic is strictly increasing and has one admissible root $r_*\simeq0.34897666100984154$. The second implementation rounds $R/r_*$ to the nearest integer within the feasible step interval. As $h\to0$ the nearest integer is feasible and $r-r_*=O(1/R)=O(h^2)$. Hence the eighth-order term per step falls to $O(h^{10})$. With ten bounded spatial derivatives the final-time error becomes $O(h^8)$ in exact arithmetic. Finite precision, singular initial data and repeated short calls are excluded from this claim. Mesh-dependent rounding makes individual two-grid slopes irregular. No optimality claim follows from these tests.

The symbolic identities are in derive.wl. An independent numerical check solves the moment system again in Python, evaluates the Fourier multiplier and compares both normalized field errors and projected amplitudes. k=0 in the periodic result tables is a unit impulse, not a constant field. k=1 or 2 means a product of equal-wavenumber cosines shifted by a unit background, with perturbation amplitude 1/2. T=0.4 and D=1/d. The 48 calls comprise both kernels, both dimensions, four meshes and three data types.
