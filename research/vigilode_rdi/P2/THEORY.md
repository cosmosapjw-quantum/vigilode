# P2: residual propagation and output-sensitive budget

P1 consumed as exact Git parent 941bc2b09fccdeed5dc5f402c0d52832d4a482a1.
P1's sampled commutator is not a solver admission rule. Identity mass, regular
ODE F(t,y)=Ay+b(t), G=Ly, A,L fixed declared real matrices or actions.
For nonlinear F a known Lipschitz tube may yield a bound, but this implementation
does not assert one. Time-varying/nonlinear G, unknown norms, DC enabled, and
opaque RHS are outside the controller domain. Historical nonlinear IMEX5/6
retain the original solver. No new holdout.

R1/R2. Keep exact-stage discrete map, iterative linear solve contamination,
splitting error, embedded temporal estimate, and interpolation truncation
separate. Read H1 raw-to-causal map, P1 contracts, pinned frg_imex_algebra.rs
allocate_transpose_stage_tolerances, residual_gain.rs LinearTargetId and
ResidualGainWitness, rodas5p_matrix_free_fast.rs constructor (heuristic
normalized 1..2.5 eta weights), imex_rosenbrock.rs attempt and dense output,
and frg_stage_dual/inner_budget existing work. Existing compensated DC probe
and sweeps have different stage equations; switch stays off. Primary
GARK-ROS/W arXiv:2008.01612 and ARK Kennedy-Carpenter NASA TM-2001-211038 are
inherited from H1; no new external novelty claim.

R3/R5. Work in state increments I_i=h L Y_i, E_i=h F_i, U_i=Y_i-y.
For i>=1, D=I-h gamma L, R=D^-1,
p_i=gamma h L y+sum_{j<i}(aI_ij I_j+aE_ij E_j).
Native solve D Uhat_i=phat_i-r_i, define r_i=phat_i-D Uhat_i (RHS minus LHS).
Native zero-matvec recovery Ihat_i=h L y+(Uhat_i-phat_i)/gamma.
Therefore Ihat_i=h L(y+Uhat_i)-r_i/gamma. The correction sign matters:
delta U_i=R(delta p_i+r_i),
delta I_i=(R-I)delta p_i/gamma+R r_i/gamma,
delta E_i=h A delta U_i.
Stage zero exact (up to arithmetic), delta p_i=sum_{j<i}(aI delta I+aE delta E).
These formulas are exact for affine F and represented coefficients, absent
floating-point arithmetic errors. Ignoring the recovery term r_i/gamma is
not a valid sensitivity estimate for the actual implementation.
Let q_i=||delta I_i||_2+||delta E_i||_2. If k>=||R||_2, d>=||R-I||_2,
a>=||A||_2, then
q_i <= sum_{j<i} beta_ij q_j + g ||r_i||_2,
beta_ij=(d/gamma+h*a*k) max(|aI_ij|,|aE_ij|),
g=k*(1/gamma+h*a).
For dissipative L in Euclidean metric, R and I-R are nonexpansive:
x=Rv, v=x-h gamma L x; <x,-Lx>>=0 implies
||v||^2>=||x||^2+||v-x||^2. Thus k=1 and
d<=min(1,h gamma ||L||). For explicitly declared 2x2 nonnormal L,
use existing directed shifted infinity gain witness and ||R||_2<=sqrt(n)||R||inf,
d<=min(k+1,h gamma ||L|| k). No sampled norm certification.
Use exact analytical norm bounds on declared generated operators, no hidden
matrix assembly. Arithmetic in P2's scalar majorant is ordinary f64 with
a safety margin, not a full interval enclosure of all native roundoff.

For readout weights c_i, delta output=sum c_i(delta I_i+delta E_i).
Bound ||delta output||_2 <= sum_i omega_i||r_i||_2,
omega_i=g*s_i, s_j=|c_j|+sum_{i>j} beta_ij s_i. Reuse existing transpose
allocator's backward q recurrence with kappa=1 (gain already in beta).
Separate c=b, b_hat, b-b_hat, and dense c(theta)=theta d1+theta^2 d2+theta^3 d3.
Use |d1|+|d2|+|d3| as envelope for every theta in [0,1].
Take omega=max over these four readouts. Original stage-0 omitted because
there is no shifted solve. Uniform tolerance budget B/sum omega;
weighted B/(m omega_i) for m active stages is log-cost optimal for equal
slopes in the ideal unconstrained model. Zero sensitivity receives no
additional restriction; both rules cap at native tolerance; guard aggregate
budget after allocation; never relax the original request. B=.05 sqrt(n) atol,
so contamination in frozen absolute WRMS is <=.05 in exact arithmetic.
This is conservative and intentionally NOT an attempt to loosen tolerances.

For the block system T delta=r (in actual U,p or augmented increments),
delta output=B_nu T^-1 r. A signed goal covector ell gives
T^T z=B_nu^T ell and ell^T delta output=z^T r, not a full-state bound.
For nonlinear F the omitted Taylor remainder needs bounds on the segment;
stale W/shift/metric or epoch is not admissible. Non-normal R can amplify
small residual even with negative eigenvalues. Zero sensitivity for one
goal does not imply zero state error. Signed cancellation can conceal
large individual residual contributions. Norm budget includes all readouts.

R6/R7. Independent exact dyadic block reconstruction in oracle.py using
native emitted coefficients and residual traces, including deliberate
perturbations of direct solves for a diagnostic only. Compare clean and
perturbed outputs at main and dense points to exact linear map; reconstruct
embedded/defect separately, verify true residual sign, dual identity and
majorant. Independently exact reference g(t) for training affine IVPs.
Use H0 independent reference for historical cases, not manufactured IC.
R8/R9: measured native baseline, uniform, weighted and direct controls
under original adaptive driver; no new correction sweep. Fallback on
unavailable bound; reject a failed current residual before trial commit.
Local stage-0 call/prepare stamp resets each attempt; true residual uses
current same operator. Only original tolerance cap retained if no economy.
R10: publish scoped results and null controller if economic evidence fails.
