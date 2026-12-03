# V1: scientific verification of the frozen fixed-L candidate

## R1–R4: object and scope

The object is existing ARK4(3)6L2SA with K1 physical-image transport, frozen by H2 at source b3522ac3fc9e72c213e883e52099519c9e662078. The method coefficients, controller, linear tolerance and projection policy are unchanged. H2's new Richardson mixed graph was rejected in its own scope; this node evaluates the explicitly narrower inherited kernel. The current user asks closure through V1/V2/Z1, which expands the prior one-node execution selection while retaining the 12-node graph and release authority.

All variables and coefficients are dimensionless. The semidiscrete initial-value problem is y'=F(t,y)+G(t,y), identity mass, real binary64, regular ODE. The supported candidate requires G=Ly with a declared immutable homogeneous linear L and n<=8192. Smooth nonlinear/nonautonomous F is legal. New H06 has time-varying G and H10 nonlinear G; both remain unsupported candidate rows while their full equations are independently referenced. No continuum, spatial convergence, DAE, event, positivity-preserving or global stability theorem follows from finite trajectories.

The original G0, A20/G84/IMEX18, ten historical adversarial cases, and the ten new RDI cases are different cohorts. Their identity and original outcomes are preserved. The original G0 order threshold >=4.8 already excludes claiming generic G0 success from a classical fourth-order ARK main formula.

## R5: independent references

For H02/H03/H04, A=F_y is constant and y(t)=exp((L+A)t)y0. H02 is diagonal. H03 is upper triangular and noncommuting because [L,S] is nonzero. H04 consists of 2x2 blocks with damping and rotations. These exact finite-dimensional formulas are evaluated with SciPy expm and checked against independently integrated Radau and BDF at two tolerances. The initial vector is the represented binary64 vector consumed by the native driver.

For tracking problems define g_i(t)=1+0.2 sin(omega t+0.11 i), q_i=1+0.3 sin(0.19 i), and e=y-g. Substituting F=g'-L(t)g-q(y^3-g^3), G=L(t)y gives

    e'=L(t)e-q[(g+e)^3-g^3].

Thus e=0 gives the exact manufactured solution. Primary H05/H06 have e0_i=0.015 cos(0.23i); using g as the primary reference would be incorrect. The independent reference integrates g'+L(t)(y-g)-q(y^3-g^3), reducing cancellation relative to separate F+G evaluation. Its analytic Jacobian is L(t)-diag(3q_i y_i^2). H10 has Jacobian diag(-40(1+i/n)(1-y_i^2))+0.3S. Periodic reaction-diffusion references use the independently assembled finite-volume/centered-difference L, reaction derivatives, and the skew centered advection operator when present.

For each nonlinear problem use independent SciPy Radau and BDF at rtol 2e-11 and 3e-14 with atol=0.01 rtol and analytic sparse Jacobians. The primary reference is tight Radau; the empirical proxy d is the maximum tight Radau/BDF disagreement (including expm comparisons where exact linear formulas exist). Coarse/tight differences are stored separately. This proxy measures agreement, not a rigorous error bound. A target requires d<=0.01 target. Missing, capped, inconsistent or nonfinite references remain explicit.

Historical nonlinear formulas are reused from the locked independent Python implementation without importing JAX or Diffrax. Native exported declared CSC operators and represented initial values are inputs; F/Jv parity at a nontrivial state/time independently checks the equation mapping. Historical supplied solution arrays are not reused as independent truth.

## R6: structural and failure checks

For periodic diffusion, each directed face flux is a_ij(y_j-y_i)/dx^2 with positive a_ij=a_ji. Hence 1^T L=0, L1=0, and y^T Ly=-sum_edges a_ij(y_j-y_i)^2/dx^2<=0. Centered periodic advection is skew and has zero row/column sum. Reaction terms destroy simple mass conservation; the correct discrete mass balance is sum(y')=sum(F_reaction). No invariant is incorrectly asserted for the full nonlinear problem. H03's Euclidean amplification is measured independently from expm rather than inferred from negative eigenvalues.

Native outputs must have exactly the requested 12 times and n finite components at each time, exact initial vector and completed final time. A status string alone cannot establish completion. Deliberately truncated, NaN, missing-final-time and corrupted-clock observations must fail the independent checker. Native shifted-solve tests must reject a singular system or report a residual exceeding tolerance; a small residual for a singular consistent system alone does not establish invertibility.

## R7–R10: fixed and adaptive interpretation

The preregistered fixed ladder uses h=T/2^k, k=3..9. Endpoint E_end and off-grid E_dense are separate; p=log2(E_h/E_h/2) is reported only with the actual two errors and reference floor. H05EXACT fixes L and e0=0. H05HL uses L_k=(2^k/512)L and e0=0, so h L_k is constant across the ladder; the family of problems changes with k. This diagnostic cannot be interpreted as the classical h->0 limit for one fixed ODE. Cubic continuous output need not inherit the endpoint's fourth order on stiff tracking tests.

Adaptive measurements reuse V2's preregistered calibration trajectories only after independent metric and clock checks. RDI error is max_requested ||y-yref||2/max(||yref||2,1e-30), with endpoint separately. The old historical norm floor1 and its old clock are not substituted. V1 assesses support, failure and observed accuracy, not economy. Native timing is diagnostic; V2 owns paired timing and strict matching.

No heldout result alters the candidate, tolerance policy, case list, reference rule or output clock. The finite node concludes with available support and all failures; numerical absence of universal success is not a new impossibility theorem.

## Observer dependency repair

The initial adaptive harness used the endpoint-clipped observed API and thus changed the adaptive mesh at every requested time. This is an implementation/observation-contract failure, not evidence of physical solver failure. The frozen H2 candidate requires endpoint-only integration using integrate_dense_observed and native cubic evaluation at the requested clock. Corrected source00366d6a restores that exact call path without changing candidate code/configuration. All300candidate adaptive runs and metrics were recomputed; references, fixed-step accepted-interval dense observations and structural checks retain their original evidence. Old data and claims are preserved under OBSERVATION_CLIPPED and excluded from current ports.
