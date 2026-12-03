# K2 native kernel and backend economics

Exact K1 evidence 8385a8ac26143b13b7f7be6299196b1351f7f6e3; consume both
available ports. No use of T2/P2 as formal dependency. K1 correlated shift
sequences 24478 -> 10517 JVPs but IMEX5 loses at tight tolerances; IMEX6
GMRES faster yet sparse direct still stronger. Target actual hot path,
not new integration formula. Native ARK43 coefficient/step control unchanged.

R1-R3/C1-C2: K1 current_w_projection.rs stores physical V,C, confirmed
current residual and existing staged GMRES. K1 prefix4 retains old directions
and leaves at most four fresh columns in rank8, potentially crowding current
RHS. Existing project_physical_with_guard computes orthogonal complement,
then one live action; reuse it, not a parallel new implementation.
Inspect polynomial_action.rs (symmetric nonpositive phi/exponential,
dense represented spectral enclosure, coefficient plan/cache and total
error authority); polynomial_resolvent.rs (declared full-space q(B) relation,
q(1) margin, original residual). Neither supplies a low-degree full-space
relation for general historic L; no hidden assembly, no activation by
analogy. InvariantModulePlan requires explicit lift/restriction, represented
matrix and invariance/dissipativity evidence; K1 sampled basis is not that.
LowRankBorderedPreconditioner factors packed band plus declared UV^T
and border by augmented Schur; existing low_rank_endpoint.rs RODAS
consumer is source-bound, not IMEX. Actual mol line preconditioner uses
Thomas/cyclic correction with layout and values; existing SeparableImexLinear
FFT/Thomas and SparseDirectImexLinear sparse symbolic reuse are strong
controls. Reuse low-rank module directly with explicit CSC fixed L.

R4/R5: candidate A retains two columns, gates first RHS by complement
rho_pred=||b-C C^T b||/||b||<=.5 or <=4tol/||b||, then live residual
rho<=.5 (or exact tol); otherwise drop inherited prefix and run native
zero-start GMRES, preserving tolerance. Subsequent stages unchanged.
This is a cost heuristic not error bound; cache permissions unchanged.
The complement computation costs O(nk), rebase MGS O(nk^2), live
action O(C_J), saved Arnoldi actions and orthogonalization depend on
spectrum and RHS. A break-even inequality is
sum saved (JVP+PC+Arnoldi updates) >
setup+refresh+projection+orthogonalization+failed attempts+fallback.
No fixed cost from iteration count alone; full measured IVP includes all.
Identity PC only; changing PC breaks Krylov invariance as K1 demonstrated.

Candidate B: W=I-sL=A+U V^T; for a tridiagonal L, A=W and r=0;
for cyclic corner entries L_0,n-1 and L_n-1,0, take
A as tridiagonal part of W, U columns -s L_0,n-1 e0 and
-s L_n-1,0 e_(n-1), V columns e_(n-1), e0. Exact decomposition,
no dropped entries. With A invertible and S=I+V^T A^-1 U invertible,
W^-1=A^-1-A^-1 U S^-1 V^T A^-1. Existing augmented system
[[A,U],[-V^T,I]] [x,z]=[b,0] is equivalent; use LowRankBorderedPreconditioner
m=0,r=0 or2. Its strict row dominance check is sufficient not necessary,
and cannot certify full W invertibility or floating-point error.
Factor per represented shift; no preconditioner iteration needed if
direct candidate passes independent live CSC residual. Fall back to
same-W original sparse direct with its own residual check; failure typed.
No relaxed tolerance; no hidden J assembly; declared immutable CSC only.
Memory O(n(3+r)+r^2), work O(n(1+r+r^2)) setup and O(n(1+r)+r^2) apply,
r<=2; account for fallback sparse factors/workspace; actual memory and time
measured. Spectral zero-drift exact 1D periodic diffusion is a preexisting
control, not a third candidate. All arms same mathematical L/N.
R6: exact examples: wrong corner sign, dropped off-band coupling,
nonnormal resolvent amplification, singular Schur despite invertible A,
poor projection (orthogonal current RHS). Residual check not forward-error
certificate. Source invalidation: immutable owned CSC, rebuild object for
different L; failed shift/refactor invalidates previous numeric factors;
current residual checked before committing candidate. Explicit fixed L
permission for adaptive reuse; no variable PC, arbitrary nonlinear G,
or opaque JVP-to-assembled conversion. Zero RHS and invalid shape tested.

R7-R10/C3-C10: frozen two variants; actual correlated shift sequences
and original historical IVP dense trajectories with H0 independent
reference proxy. Report exact residual counts, work incl refresh/PC/setup/
fallback, VmHWM whole-process (not kernel allocation), native retained
projection bytes. Strict attained-error and best-under-ceiling distinct.
Compare to K1 transport, reset GMRES, sparse direct, spectral when legal.
No new holdout, no default change. Deliver only a scoped useful kernel
if actual evidence warrants; otherwise retain K1 and publish null.
