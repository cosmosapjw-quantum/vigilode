# W4 R2 — Pinned Sources & 26-Module-Group Consumer Audit

| Group | Status | Consumers | Rationale |
|---|---|---|---|
| `G01_exact_stage_algebra` | `USED` | SP-03, SS-04, CC-11 | ARK4(3)6L[2]SA exact rational tableau (gamma=1/4, A, At, b, b_hat, D1..D3) |
| `G02_rodas5p_core_directed` | `USED` | CC-11 | directed::Interval outward physical-coordinate reconstruction rounding bound |
| `G03_rodas5p_fast_dense` | `RETAINED_CONTROL` | rodas-mf | Protected baseline reference; unmodified |
| `G04_imex_rosenbrock` | `USED` | SS-04, SP-03, CC-11 | ImexSplitProblem, ImexStiffLinear, ImexRosenbrockWorkspace, ImexDenseSegments |
| `G05_sparse_direct_lu` | `USED` | SS-seed, CC-seed, CC-11 | SparseDirectImexLinear (SparseLuPath::FlopThreshold) seed/chart baseline |
| `G06_bordered_band_imex` | `RETAINED_CONTROL` | SS-07 (#10) | Already built in wave02 as ShiftedStructureBandLinear; retained as control arm |
| `G07_krylov_gmres_gcrodr` | `RETAINED_CONTROL` | rodas-mf | Matrix-free GMRES G0 baseline; KRYLOV_TRANSPORT outside W4 grammars |
| `G08_leja_polynomial_action` | `USED` | SP-03 | rodas5p_core::polynomial_action / rational phi_1 resolvent probe on cold/post-reject steps |
| `G09_taylor_phi_total` | `NOT_USED_THIS_WAVE` | none | PHI_SOURCE grammar covered in W2/W3; W4 uses shifted rational phi_1 without spectral radius cap |
| `G10_mol_cartesian` | `USED` | SP-03, SP-seed, C7 | CartesianGrid, CartesianLaplacian (1D/2D/3D, Periodic/NeumannZero/DirichletZero) |
| `G11_mol_sphere` | `USED` | C6/C7, #09 refutation | SphereGrid, SphereLaplacian (2D surface; pole 1st-order vs interior 2nd-order & area conservation) |
| `G12_mol_line_tridiagonal` | `USED` | SP-03, SP-seed | LineLayout & O(n) Thomas / cyclic Sherman-Morrison 1D line factorization |
| `G13_mol_reaction_advection` | `NOT_USED_THIS_WAVE` | none | Multi-species reaction-diffusion operators deferred beyond W4 scalar/1D source-lift focus |
| `G14_spatial_diffusion_grid` | `USED` | SS-04, C7 | DiffusionGrid::periodic_box (1D/2D/3D) and DiffusionGrid::sphere |
| `G15_spatial_separable_fft` | `USED` | SS-04 | SeparableImexLinear::from_checked_sparse_periodic_diffusion + DeclaredKernel paired-real FFT |
| `G16_spatial_longitude` | `USED_VIA_SPHERE` | C7 sphere | Longitude periodic transform exercised via DiffusionGrid::sphere comparison |
| `G17_oscillatory_chart` | `USED` | CC-11 contract tests | ExponentialChirpChart physical_error_bound and declared carrier validation |
| `G18_cofactor_chart` | `USED` | CC-11 contract tests | ExponentialCofactor exp_m1 primitive and exact slow-coordinate reconstruction |
| `G19_retro_nonlinear_jet` | `USED` | CC-11 | retro_nonlinear::JetTable::new(1, 3) (verified TABLE_SHA256) for degree-3 chart basis |
| `G20_retro_temporal` | `NOT_USED_THIS_WAVE` | none | Restricted to fixed-step period-repeating linear affine recurrences (MAX_N=64) |
| `G21_packet_trajectory` | `NOT_USED_THIS_WAVE` | none | Restricted to mean-field CollectiveModel oscillators; not general split IVPs |
| `G22_chart_transport` | `NOT_USED_THIS_WAVE` | none | Model-specific y=x^2(w+1/kappa) pilot; general physical-bound pattern ported via directed::Interval |
| `G23_split_forcing` | `NOT_USED_THIS_WAVE` | none | Multi-thread Rayon precomputation disallowed under numerical_threads=1 |
| `G24_lawson_dopri5` | `NOT_USED_THIS_WAVE` | none | Explicit nonstiff damped-rotation blocks; unsuitable for stiff L~10^5 |
| `G25_goal_adjoint_dae` | `DEFERRED_TO_W5` | none | GOAL_CONSTRAINT grammar belongs to W5 |
| `G26_routing_prepared_sparse` | `RETAINED_P0_REGRESSION` | P0 tests | PreparedSparse WFilteredEnforce verified unchanged via regression suite |
