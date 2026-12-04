# Wave01 R2: Primary Literature & Full 26-Group / 376-File Module Inventory Audit

- Audited all **376** Rust `src` files across **9 crates** (`SOURCE_CATALOG.json`) and all **26** mathematical module groups (`M01–M26`).
- Direct/contract consumed groups in `wave01`: **9**; baseline/theory-informed: **2**; explicitly unused with documented scope rationale: **15**.

| Group | Status | Wave01 Consumer Call / Unused Reason |
|---|---|---|
| `M01` Stage algebra·계수·방향 구간 | `CONSUMED_DIRECT` | rodas5p_core::{rodas5p_coefficients, directed::Interval, frg_imex_algebra::ARK4_3_6L2SA_TABLEAU}; evo_wave01::ResidualLiftWorkspace |
| `M02` 기존 IVP drivers·dense·controller | `CONSUMED_DIRECT` | ImexRosenbrockWorkspace::integrate_sampled_dense_observed; Rodas5pMfFastWorkspace; integrate_dopri5_observed |
| `M03` 낮은 stage depth·Peer·혼합 변형 | `NOT_CONSUMED_OUT_OF_WAVE01_SCOPE` | Unused: Peer/low-depth ROW/H2 Richardson graphs are distinct method families (H2 Richardson already refuted for stiff LHP in RDI H2; Peer deferred to wave03+). |
| `M04` Krylov·재활용·예측 | `CONSUMED_DIRECT` | rodas5p_krylov::{solve_gmres, GmresConfig, GcrodrConfig::validate}; evo_wave01::KrylovTransportImexLinear |
| `M05` Sparse·banded·bordered·graph Schur | `CONTROL_BASELINE_ONLY` | SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold) |
| `M06` Resolvent transport·shared shift·invariant reduction | `THEORY_AND_DESIGN_INFORMED` | Checked against resolvent_transport::CayleyTransport contract in R2/R5 |
| `M07` Polynomial quotient·conditioned resolvent | `NOT_CONSUMED_OUT_OF_WAVE01_SCOPE` | Unused: Polynomial quotient / cubic pencil resolvents require declared algebraic operator polynomials not present in wave01 grammars. |
| `M08` Exponential·phi action·polynomial bases | `NOT_CONSUMED_OUT_OF_WAVE01_SCOPE` | Unused: Exponential/phi polynomial actions (Leja/Laguerre/Taylor) belong to wave04 PHI_POLY grammar, not wave01. |
| `M09` Current-target residual·source ownership | `CONSUMED_CONTRACT` | Epoch/operator invalidation checks in KrylovTransportImexLinear::invalidate_operator_epoch and live residual verification |
| `M10` Stage perturbation·dual·inner allocation | `CONSUMED_DIRECT` | Stage-to-output sensitivity law tol_i = clamp(eta * (gamma / ||b||_1) * rtol) * max(||b_i||_2, atol) |
| `M11` Continuous residual·전체 오차 예산 | `NOT_CONSUMED_OUT_OF_WAVE01_SCOPE` | Unused: Whole-tube continuous residual certification belongs to wave02 DENSE_DEFECT / certified-tube waves; wave01 retains local/empirical reference validation. |
| `M12` Source-declared 좌표·modal·Lawson | `NOT_CONSUMED_OUT_OF_WAVE01_SCOPE` | Unused: Coordinate charts / modal / Lawson transforms belong to wave05 CHART_MODAL grammar. |
| `M13` Collective·packet·저랭크 물리 source | `NOT_CONSUMED_OUT_OF_WAVE01_SCOPE` | Unused: Collective/packet low-rank models are source-owned specialized physics models outside general wave01 grammars. |
| `M14` Coupled nonlinear stage·continuation·homotopy | `CONSUMED_CONTRACT` | rodas5p_integrators::raw_stage_target::raw_stage_allowance; evo_wave01::ResidualLiftWorkspace |
| `M15` RETRO dictionary·Green·temporal CRT·jets | `NOT_CONSUMED_OUT_OF_WAVE01_SCOPE` | Unused: RETRO dictionary / temporal CRT / Green jets belong to wave06 RETRO_TEMPORAL grammar. |
| `M16` Fourier–Volterra path·실제 nonlinear invariant | `NOT_CONSUMED_OUT_OF_WAVE01_SCOPE` | Unused: Fourier-Volterra path certificates target specialized noncyclic nonlinear convolution trajectories outside wave01. |
| `M17` Dense event·hybrid reset | `NOT_CONSUMED_OUT_OF_WAVE01_SCOPE` | Unused: Dense events / hybrid resets are outside smooth continuous IVP wave01 scope. |
| `M18` DAE·mass·constrained evolution | `NOT_CONSUMED_OUT_OF_WAVE01_SCOPE` | Unused: DAE / singular mass evolution is explicitly excluded by wave01 identity-mass contract. |
| `M19` Method of lines·물리 격자 | `NOT_CONSUMED_OUT_OF_WAVE01_SCOPE` | Unused: MOL spatial discretizations are used solely through frozen corpus fixtures (H07/H08/H09); no spatial discretization changes in wave01. |
| `M20` Separable spatial linear algebra | `NOT_CONSUMED_OUT_OF_WAVE01_SCOPE` | Unused: Separable FFT periodic diffusion backend was completed in P0 cost lane (regression-tested only in wave01; wave02 SHIFTED_STRUCTURE extends it). |
| `M21` Spatial goal/adjoint/replay | `NOT_CONSUMED_OUT_OF_WAVE01_SCOPE` | Unused: Spatial adjoint / goal-oriented replay targets scalar terminal functionals rather than full-state requested-time L2 norm. |
| `M22` Composite/route/automata·budget policy | `NOT_CONSUMED_OUT_OF_WAVE01_SCOPE` | Unused: Composite routing / hybrid automata are selector layers; wave01 contract forbids label/routing-selector-only changes. |
| `M23` Transaction·parallel prefix·native client boundary | `CONSUMED_DIRECT` | rodas5p_integrators::{OutputSchedule, raw_stage_target::raw_stage_allowance}; transactional rollback on rejected/failed attempts |
| `M24` Native hybrid companion | `NOT_CONSUMED_OUT_OF_WAVE01_SCOPE` | Unused: vigilode-hybrid companion crate is a separate driver wrapper, not a stage-level wave01 grammar target. |
| `M25` 정확도·공정 비용·외부 adapter | `CONSUMED_DIRECT` | research/vigilode_rdi/profile_policy_20261204/profile_campaign.py; external_adversarial_20261204 repaired v2 harness; tools/vigilode_evolution/evolution.py |
| `M26` 기반 수치·인프라·역사적 연구 gate | `CONSUMED_DIRECT` | rodas5p_core::{CoreError, CoreResult, LinearOperator, IdentityPreconditioner, WorkCounters, safe_l2, scaled_error_component} |
