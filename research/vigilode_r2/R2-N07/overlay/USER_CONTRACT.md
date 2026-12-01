# Preview user contract

Use only correct dimensions, finite data, positive tolerances, valid initial
conditions and boundary conditions. Time and state units must be consistent
with the supplied semidiscrete RHS and JVP. A request for endpoint integration
does not imply a continuum accuracy claim or global error certificate.

Use VigilODE::solve_sparse with Jacobian::SparseJvp and a full, correct
sparsity declaration across all states in the modeled domain. Compressed
columns can alias omitted couplings; a nonlinear or incorrect JVP may return
success without the expected accuracy. At representative states independently
check individual columns or directional derivatives, with boundary/seam probes;
prefer analytic/AD comparison, or a finite difference step ladder with error
scales appropriate to cancellation. A random direction is a useful screen, not
proof that every structural entry is present. Do not interpret successful
solver return as validation of the model, JVP or sparsity declaration.

The separable preconditioner is an approximate solver aid, not the physical
operator. Actual JVP residual checks remain; bad shifts can cause rejection.
Check returned status, final time, and failure prefix, and independently compare
accuracy when changing models. Nonzero allocation is normal on the sparse route;
memory use grows with factor storage. No hard real-time guarantee.

Use the bundled offline instructions; run the existing scoped_endpoint_quickstart
and new r2_preview_quickstart. The latter exercises the actual new opt-in public
consumer and migration pattern. RC2 remains the recommended rollback:
restore exact v0.2.0-scoped-rc2 package; do not overwrite it or mix source/lock
between versions. Experimental preview does not claim RC2 replacement or stable
production support.
