# K1 | Shared resolvent and physical stage space

Authority H1 cd5b293330b238322ab49acca40497a537f6d3e7, exact ports verified.
K1 is independent of P/T branches. Identity mass, real dimensionless
finite-dimensional operators, fixed linear L=J with explicit owner permission.
Baseline MatrixFreeKrylovImexLinear resets rank-8 CurrentWProjection on
each prepare_shifted; within attempt it orthogonalizes (V,C) pairs with
C approximately W V and C^T C approximately I, and verifies candidate
r=b-Wx with a live action before exact exit or preverified warm start.
StagedGmresWorkspace::solve_column_tested_preverified_into consumes the
current candidate/image/residual, not a stale projected norm. Physical
right-PC solve stores physical updates; its vector space is not an
unpreconditioned polynomial Krylov space. Existing SharedBasis stores Q,JQ
and solves a weighted projected problem; its reset contract is per-step
and its convergence test differs. Do not substitute its weighted estimate
for the existing native absolute true residual. Existing resolvent_transport
implements Cayley transport of a stored factor of zI-J; not a permission
to regard stale inverse as current. Actual clients stage_clients/krylov.rs,
rodas5p_matrix_free_fast.rs, rodas5p_lagged.rs and imex_rosenbrock.rs traced.

R1/R3/R5. W_s=I-s J, R_s=W_s^-1 for nonsingular W_s. Multiplying on both
sides gives R_s-R_t=R_s(W_t-W_s)R_t=(s-t)R_s J R_t.
If J changes, general identity R_s(J_new)-R_t(J_old)=
R_s(J_new)(s J_new-t J_old)R_t(J_old). No norm or invertibility
consequence follows just from a previous solve. For s != 0, polynomial
K_m(W_s,b)=K_m(J,b) by the nonsingular triangular binomial coefficient
change of basis; s=0 degenerates to span(b). Distinct RHS need not share
the same span. A right preconditioner P_s^-1 gives W_s P_s^-1, not generally
a polynomial in J; even a fixed noncommuting P changes the recurrence.
Physical columns Z_j=P_j^-1 q_j and current images W_s Z_j remain valid
as a trial space after a PC change only if actual physical coordinates
are retained and the current images/residual are recomputed; coordinates
q alone cannot be reinterpreted as physical columns under a changed PC.

R4: for fixed declared J and positive old shift t, V independent physical
columns, C_t=W_t V. Then
    C_s=(1-s/t)V+(s/t) C_t.
No new JVP in this algebraic transport. It differs from refreshing
C_s by applying W_s to each column; the latter costs rank current actions.
Alternative store J V directly; it costs an extra rank n buffer or
reconstruction from cancellation-prone (V-C_t)/t. Use existing V,C
buffers instead. Reorthogonalize image via 2-pass MGS, applying the same
column operations to V. If C_s=Q H with full column rank and triangular
H invertible, C'=Q, V'=V H^-1, W_s V'=Q. Then x=V' Q^T b minimizes
||b-W_s x||_2 over the retained physical space. Under finite precision
C_s is only an approximate image and MGS can lose rank; existing
conditioning guard, rank rejection and live W_s x are indispensable.
With exact W_t and fixed J, old image error E_t transports as (s/t)E_t
before MGS; rounding and amplification in H^-1 are additional. Limit
shift ratio [1/4,4], periodically live refresh/reset, never assert
transported image is a current exact action. Exact exit only from live
residual, warm start only if live residual reduces norm; same native
GMRES tolerance, no new authority. Polynomial approximation to resolvent
e.g. Cayley series available if dissipativity and factor exist; not
implemented as a third candidate. For dissipative J and positive z,
C=(zI-J)^-1(zI+J) contractive in the declared Hilbert norm. Existing
CayleyTransport uses omega=2z_p/(z+z_p), kappa=(z-z_p)/(z+z_p).
No such contraction is inferred from eigenvalues alone.

R6: exact witnesses in exact.py: shift invariance with nonzero shift and
same RHS; noncommuting variable right-PC example with distinct rank-2 spans;
nonnormal resolvent amplification and singular target shift; stale J
counterexample where transported image differs from actual image and
candidate fails true residual. Zero RHS exact zero; if a singular image
column vanishes, rank drop, not inverse certificate. Invertible W_s can be
ill-conditioned so a residual is not forward error without gain.
R7: two native variants in actual MatrixFreeKrylovImexLinear, shifted
sequence exact represented x and independent current residual; original
historical IMEX5/6 full IVP with independent H0 Radau/BDF proxy, no new
holdout. Include refresh work in operator counts, actual JVP counts,
orthogonalization, setups, retained bytes, timing.
R8/R9: no hidden assembly. Current W token unique per prepare; owner
declares fixed L and must call invalidate_shift_reuse before changing
operator, metric or coordinate identity. Fixed Euclidean norm, identity
right PC in this actual backend; no cross-PC cache promotion. Time-dependent
L unsupported, no sharing across object/model ownership. First four
rank columns survive, cap8, periodic full reset 16 prepares, transport
live refresh every 8, same shift reuse, excessive ratio reset. Reuse across
rejected attempts legal only because L is fixed, not accepted-state authority.
New vectors inserted only from current native GMRES confirmed image.
Scratch reuses current x,wx with ownership restored even on error; no
new vector memory. Scope bounded n<=8192 opt-in. No automatic production
activation, preserve prior defaults and all source refs.
R10: publish scoped data and module for K2 or explicit null if no economy.
