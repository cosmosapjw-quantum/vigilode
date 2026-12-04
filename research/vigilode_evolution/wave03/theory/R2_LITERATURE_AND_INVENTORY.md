# Wave03 R2: Literature & Complete 26-Group Module Asset Review

- G. Steinebach (2023), BIT Numer. Math. 63:27 — RODAS5P quartic continuous extension & dense vs endpoint error.
- M. Hochbruck & A. Ostermann (2005), SIAM J. Numer. Anal. 43(3):1069-1090 — Strong stiff order-2 ETD2RK conditions (Eq. 5.3) & order-3 conditions.
- S. M. Cox & P. C. Matthews (2002), J. Comput. Phys. 176:430-455 — ETD2RK quadrature structure.
- E. Hairer & G. Wanner (1996), Solving ODEs II — Rosenbrock raw-U <-> canonical-K transform and W-filtered defect estimation.

| Group | Area | W3 Status | Rationale |
|---|---|---|---|
| M01 | Stage algebra / coefficients / directed | `CONSUMED` | rodas5p_coefficients(), directed outward intervals (via evo_wave02), exact Fraction R5-R7 proofs |
| M02 | Existing IVP drivers / dense / controller | `CONSUMED` | rodas5p_fast::{integrate_client, StepSink, Workspace}, rodas5p_fast_dense quartic H-rows & W-filter reference |
| M03 | Low-depth ROW / Peer / mixed | `NOT_SELECTED_SCOPE` | No low-depth or Peer mutation in W3 grammars |
| M04 | Krylov / recycling / shared basis | `CONTROL_ONLY` | rodas5p_mf_fast used as protected matrix-free cross-control (rodas-mf) |
| M05 | Sparse / banded / bordered / graph Schur | `CONSUMED` | stage_clients::SparseLuStageClient (DD-seed/DD-08/DD-off), SparseDirectImexLinear (RL-seed/RL-04/RL-02/SS-seed) |
| M06 | Resolvent transport / shared shift / invariant | `NOT_SELECTED_SCOPE` | Outside W3 dense/phi/residual grammars |
| M07 | Polynomial quotient / conditioned resolvent | `NOT_SELECTED_SCOPE` | Outside W3 scope |
| M08 | Exponential / phi action / polynomial bases | `CONSUMED` | leja_action::leja_points(), evo_wave02::stack_opitz_divided_differences_certified & validate_symmetric_nonpositive_sparse |
| M09 | Current-target residual / source ownership | `CONSUMED` | raw_stage_target::{raw_coefficient_digest, raw_stage_allowance} via evo_wave01::ResidualLiftWorkspace |
| M10 | Stage perturbation / dual / inner allocation | `REVIEWED_REFUTED_W3` | frg_stage_dual reviewed for #05 dual-weighted: scalar goal covector has (n-1) nullspace in full-state W3 scope (reserved for W5) |
| M11 | Continuous residual / global budget | `REVIEWED_BOUNDARY` | generic_verified / dense_output_v2 confirm continuous interval-tube requirement; finite probes in DD-08 are explicitly estimator-only |
| M12 | Source-declared charts / modal / Lawson | `NOT_SELECTED_SCOPE` | Reserved for W4 CAUSAL_CHART |
| M13 | Collective / packet / damped_packet | `REVIEWED_REFUTED_W3` | damped_packet.rs inspected for #09: restricted to CollectiveModel rotating frame (carrier==0) + per-subwindow Vec allocs |
| M14 | Coupled nonlinear stage / continuation | `REVIEWED_SCOPE` | RESIDUAL_LIFT targets original 8-stage RODAS5P linear stage system via evo_wave01::ResidualLiftWorkspace |
| M15 | RETRO dictionary / Green / temporal CRT | `NOT_SELECTED_SCOPE` | Reserved for W4/W5 |
| M16 | Fourier-Volterra path / nonlinear invariant | `NOT_SELECTED_SCOPE` | Outside W3 scope |
| M17 | Dense event / hybrid reset | `NOT_SELECTED_SCOPE` | No event/reset targets in W3 |
| M18 | DAE / mass / constrained evolution | `NOT_SELECTED_SCOPE` | Identity-mass ODE scope in W3; DAE reserved for W5 |
| M19 | Method of lines / physical grids | `BENCHMARK_CORPUS` | Train/diagnostic PDE cases (IMEX-5, IMEX-6, H07, H08, H09) exercise 1D/2D MOL operators |
| M20 | Separable spatial linear algebra | `P0_REGRESSION_ONLY` | Checked periodic Fourier verified as untouched P0 regression |
| M21 | Spatial goal / adjoint / replay | `NOT_SELECTED_SCOPE` | Reserved for W5 GOAL_CONSTRAINT |
| M22 | Composite / routing / automata | `NOT_SELECTED_SCOPE` | No routing-only wrapper substitution permitted |
| M23 | Transaction / native client boundary | `CONSUMED` | StageLinearSystem client recovery on error/partial, transactional step commit & rollback |
| M24 | Native hybrid companion | `NOT_SELECTED_SCOPE` | Outside W3 scope |
| M25 | Fair A/B / external adapters | `CONSUMED` | tools/rdi_local_bench/run_selected_campaign.py 16-job C/Fortran/Python/Julia external comparison |
| M26 | Core numeric / norms / work counters | `CONSUMED` | WorkCounters, safe_l2, scaled_error_component, OutputSchedule |
