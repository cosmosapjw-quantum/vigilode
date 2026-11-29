# VigilODE 0.2.0 scoped endpoint source candidate
Not a tagged or published release. This is a limited first-distribution contract, not a guarantee for every public research symbol.

## Supported usage candidate
Use Rust 1.94.1 with the original workspace lock. Forward finite representable time interval, finite initial state, identity mass, no dense interpolation or events. Scalar positive rtol/atol. Inspect native success and actual final time before interpreting a state as the requested endpoint.
- ReleaseEndpoint::solve: RHS-only explicit by default; exact supplied analytic dense/band with explicit derivative permission. Declared stiff or small dimension uses direct. Unknown larger dimension uses existing adaptive method only with explicit replay-safe declaration. Autonomous primary scope; time-dependent supplied partial_t is tested only on the documented scalar reference. No inferred autonomy.
- Exact declared banded sparse JVP (CPR coloring): original sparsity must be correct; complete finite JVP vector writes. Charged jvp_vectors for this route are actual entered color probes including failed probes; driver_counters are the native driver record, not an additional count. jvp_calls can be zero on compressed assembly; do not add those counters as independent work.
- ReleaseEndpoint::solve_mol: native Cartesian/Sphere diffusion and source-owned scalar Allen-Cahn within the previously tested line, band and separable geometries. Explicitly declare the physical source; no arbitrary separability inference. Existing generic custom MolOperator and generic P1 remain experimental, even if they return success.
- Declared constant LowRankLinearSource::solve: source-owned linear tridiagonal phase with rank and border <=8; original residual acceptance and same-W fallback. Declared Lawson residual N with known constant damped-rotation carrier. The latter is local-error controlled, not stiffness-uniform or globally certified; previous three tight goal misses retained.
- Local tolerance is not a global error bound. No claim of positivity or exact conservation for every nonlinear problem. No performance promise beyond documented diagnostic measured domains.
- Zero duration returns initial endpoint when inputs are valid. For numerical stop or fatal user callback, inspect typed unsuccessful result and available partial accepted state/work. Native unclassified Err can lack a receipt; do not retry or reinterpret it as successful. No guarantee for arbitrary callback panic, invalid custom source or exhausted resources. Partial result is not requested endpoint. Do not depend on undocumented counters or attempt to replay stateful callbacks.

## Excluded
Opaque generic JVP, FD, JVP8, generic/custom MOL or P1, dense trajectory/events/DAE, certified global state and goal-only paths, experimental tableaus. Ordinary existing APIs remain but are outside this candidate. Original G0 and production default remain HOLD. No crates.io distribution; path-only dependency manifests frozen.

## Reproduce from source package
    cargo run --locked --offline --profile measurement -p vigilode --example scoped_endpoint_quickstart
    cargo test --locked --offline --profile measurement -p vigilode --test scoped_release_qualification --test release_endpoint_contracts --test release_mol_contracts --test low_rank_endpoint_contracts --test release_sparse_jvp_failure --test release_time_aware
Or use the existing tools/cargo-offline.sh --vendor-dir PATH with --frozen, after authenticating the vendor against the Cargo.lock. The package is a limited source workspace, not the whole historical repository. Its listed tests are the extracted-package contract, not full production CI.

## Final review addendum (after tested RC2 export)
The original finite-ladder spatial qualification C1/C2/C7 remains FAIL. The candidate concerns temporal integration of declared semi-discrete sources, not universal second-order continuum spatial accuracy. See the mandatory companion [RELEASE_REVIEW.md](RELEASE_REVIEW.md). The unchanged tested RC2 archive predates this addendum and must be accompanied by that review before any scoped distribution. Owner scope acceptance pending.
