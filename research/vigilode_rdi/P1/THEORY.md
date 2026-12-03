# P1 | Partition geometry, commutator and cancellation

Authority H1 cd5b293330b238322ab49acca40497a537f6d3e7, actual H1 ports checked.
R1: identity mass, smooth regular ODE f=F+G, with supplied fixed linear G=Ly
and analytic J_F action. A declared split is owner input, not inferred from
samples. Nonlinear/time-varying G requires separate explicit permission and
a compatible solver. No automatic assembly from JVP or opaque RHS.
R2: pinned routing_a3.rs decide_frg_imex_pencil does one JVP and preconditioned
pencil defect; ProbeAdmitted is sampled, not operator-norm certification.
imex_spatial.rs applies the declared L and solves (I-shift L) via FFT or
sphere FFT+Thomas; ImexSplitProblem supplies N and optional nonlinear JVP.
Existing adversarial cases and H0 references are training, not heldout.
Historical master summary reports both wins and losses in 3D and sphere;
this is a reason to measure, not an authority to reroute. Primary GARK-ROS/W
source Sandu, Gunther, Roberts (2021), https://arxiv.org/abs/2008.01612 ,
abstract and journal source sections Additively partitioned systems, Order
conditions and Linear stability checked. H1 exact-J vs W maps remain fixed.

R3/R5: at a common frozen (t,y), A=D_y F, B=D_y G, use [A,B]=AB-BA.
For nonzero v, C_v=h^2 ||[A,B]v||_2/||v||_2, S_v=h(||Av||+||Bv||)/||v||.
Rayleigh diagnostics h v^T A v/(v^Tv), h v^T B v/(v^Tv) are real directional
quantities, not estimates of extrema without coverage assumptions. Each
commutator needs two applications of A and two of B (cache Av,Bv within
one call). For linear operators with bounded norm, C_v<=h^2 ||[A,B]||_2
and <=2h^2||A||||B||. It is not an upper bound on the full norm.
Under a nonorthogonal state rescaling, Euclidean values change; metric must
be declared. Here dimensionless training coordinates and Euclidean norm.
Define separately beta=||F+G||/(||F||+||G||) in [0,1] (undefined if both zero),
eta=h(||F||+||G||)/max(||y||,1e-30). These diagnose cancellation and forcing.
At small beta, finite precision cancellation may amplify individual errors
relative to f. No error certificate follows from beta or eta alone.
The Jacobian commutator differs from the nonlinear vector-field bracket
J_F G-J_G F. Even affine fields can have zero matrix commutator and nonzero
vector-field bracket. Additive RK/ROW local error has more terms than
either bracket, as evidenced by the independent colored conditions of H1/T1.

R4/R5: for any differentiable transferred field H, define F*=F-H,G*=G+H.
Then f*=f, Df*=Df, partial_t f*=partial_t f, with identical (t,y). For
H=Q(t)y, C=D_y H=Q, the two time derivatives change by +/-Q'(t)y.
The exact commutator transforms [A-C,B+C]=[A,B]+[A+B,C].
A scalar transfer Q=rho I leaves it invariant while changing both split
stiffness and cancellation. Therefore it cannot identify a preferred split.
An invariant transfer may be H=UV^Ty. If P=I-h gamma L is invertible,
P*=P-h gamma UV^T has inverse
P^-1 + h gamma P^-1 U(I-h gamma V^T P^-1 U)^-1 V^T P^-1,
conditional on the small inverse existing and owner permission. This is
an exploratory formula only, not a native candidate in P1.
For conservation ell^T f=0, compensation preserves the continuous
invariant; partition subflows need not preserve it separately. For shared
additive stages with equal b weights and same states, ell^T sum_i b_i(F_i+G_i)=0
in exact arithmetic. Different stage states/weights require extra conditions.
For diffusion on the sphere use cell-area weights, not unweighted sums;
for reaction plus diffusion the total may not be conserved. Probe read-only.

R6: exact counterexamples in exact.py. (i) affine PR F=lambda*g, G=-lambda*y,
J_F=0, J_G=-lambda, matrix commutator zero, field bracket nonzero even
at the equilibrium. T1 a=1/2 branch has nonzero defect; T2 already measured
this on a separate branch; P1 constructs its own exact counterexample.
(ii) A=diag(0,1,2), B=-I+M E_23, v=e1, [A,B]v=0 but norm M; B is nonnormal
for nonzero M and its eigenvalues alone do not bound transient response.
(iii) scalar shift Q=rho I gives identical C_v despite changed stiffness.
(iv) direction normalization is scale-safe; zero direction, stale snapshot,
missing JVP or fixed-L permission refuse before callbacks.

R7-R9: finite training 10 historical real cases and two declared manufactured
controls (scalar smooth PR and periodic 12x10x8 3D grid). For each initial
and accepted snapshot, test four h. Actual probe uses existing eval_nonlinear_jvp_into
and apply_l, no newly assembled Jacobian. Verify against original full RHS/JVP,
provided CSC (or independently coded stencil), FD derivative of F at same
state, and nonautonomous partial_t where provided. Count all audit work
separately from shadow probe. H0 references used only for exact matching
initial step; other comparisons use tighter ARK548 peer, empirical proxy only.
Frozen thresholds are exploratory labels; test actual acceptance and endpoint
error independently; unresolved reference stays in denominator. Two variants
(one direction and three); a balance feature is reused from same scan, no extra
native solver candidate. No train/holdout leakage.
R9: stamp (owner,epoch,t,y,h); immutable caller snapshot, no cached results or
cross-owner reuse; new accepted state, split, derivative permission, metric,
time or h invalidates result. Code checks local stamp consistency, not hidden
callback purity. No use on unsupported G. No selected production route.
R10: outputs PARTITION_CONTRACT and COMMUTATOR_PROBES with positive/negative
finite evidence. If prediction/economy insufficient, preserve original declared
split; pass diagnostics to P2, not permission to accept a step.
