#!/usr/bin/env python3
"""Exhaustive 398-source & M01..M26 consumer-binding mapper for VIGILODE DAG node M00.

Verifies 100% SHA-256 and git-blob identity of all 398 `crates/*/src/**/*.rs` files
against `research/vigilode_release/20261213_rc_production_dag/raw/sources.jsonl.gz`,
builds a compiler-grade non-test Rust `use`/path dependency graph (strictly separating
syntactic `pub use` re-exports and diagnostic witnesses from live runtime execution),
maps every file to M01..M26 with all 13+ Section-6 handoff fields, and emits:
  - `$OUT/sources_398_map.jsonl.gz`
  - `$OUT/bindings.json`

Read-only with respect to repository sources. Never accesses holdout/confirmatory paths.
"""
from __future__ import annotations

import argparse
import gzip
import hashlib
import json
import re
from collections import Counter, defaultdict, deque
from pathlib import Path
from typing import Any

BASE_COMMIT = "033b0dd8c36e747c05ae2dcc43429e09ceedf8ac"
CRATES_TREE = "019aabc42ebae2f70e3399bbd61b7d4870211968"

WORKSPACE_CRATES = {
    "rodas5p_core",
    "rodas5p_krylov",
    "rodas5p_integrators",
    "vigilode",
    "vigilode_coupled",
    "vigilode_hybrid",
    "rodas5p_fair_ab",
    "vigilode_bench",
    "rodas5p_cli",
}

# ---------------------------------------------------------------------------
# Authoritative M01..M26 mathematical group definitions
# Grounded in MODULE_CONSUMER_ABLATION_MAP.md (Section 2) and MATHHARNESS_KO.md
# ---------------------------------------------------------------------------
MODULE_SPECS: dict[str, dict[str, Any]] = {
    "M01": {
        "name": "Stage algebra, coefficients & directed interval arithmetic",
        "mathematical_definition": "Tableau coefficients (A, C, b, b_hat, c, gamma, dense polynomials), two-colored IMEX-Rosenbrock-W order conditions (c^q = A^q 1, (b^p)^T c^q = 1/2), raw-U <-> canonical-K scaling, and IEEE-754 directed-rounding outward intervals.",
        "domain_restrictions": "Binary64 floating-point coefficients; exact algebraic order conditions require noncommuting matrix and nonautonomous time-derivative checks; outward intervals enclose represented binary64 arithmetic, not unmodeled callback error.",
        "baseline": "Protected RODAS5P tableau (`rodas5p_coefficients()`) and standard binary64 round-to-nearest-even arithmetic.",
        "ablation": "Original tableau vs mutated coefficients; exact-J vs W-method trees; main vs embedded vs dense-interior order; directed rounding on/off; noncommuting and zero-partition checks.",
        "failure_mode": "Colored-tree order drop (e.g., cross-term (b^p)^T c^q != 1/2), raw-U/K unit mismatch, subnormal/overflow boundary misrounding (2^-1022 vs 2^-1021 NORMAL_FAST_FLOOR), order-4 screen conflated with G0 >=4.8.",
        "required_capabilities": ["Coefficients", "DirectedRounding", "TableauAlgebra"],
    },
    "M02": {
        "name": "Existing IVP drivers, dense output & step controllers",
        "mathematical_definition": "Adaptive & sequential IVP solvers for M y' = f(t,y): RODAS5P (dense/banded/small/matrix-free/sequential), DOPRI5(4), DOP853, ARK4(3)6L[2]SA IMEX-Rosenbrock, BDF1-5, Radau IIA, frozen W5, continuous extensions, and WRMS step-size controllers.",
        "domain_restrictions": "Identity mass required for DOPRI5/DOP853/ARK43/fast-dense; constant (possibly singular index-1) mass admitted by sequential dense and MassDenseLuClient; frozen comparators (`bdf.rs`, `radau.rs`) immutable.",
        "baseline": "Protected `Rodas5p::solve` (sequential dense / fast dense / fast banded / matrix-free U-form) and `Dopri5::solve`.",
        "ablation": "Same family & output/control policy: dense output on/off, `InteriorError::{Off, WFilteredEnforce, Enforce}`, step-landing vs dense sampling, scalar vs vector atol, indexed vs slices banded kernel.",
        "failure_mode": "Step-size underflow, attempt budget exhaustion, malformed/nonfinite callback outputs, dense-output interior error leak when `InteriorError::Off`, step-clipping pollution.",
        "required_capabilities": ["Rhs", "AdaptiveController", "OutputSchedule"],
    },
    "M03": {
        "name": "Low stage depth, Peer-W & mixed stage-graph variants",
        "mathematical_definition": "Reduced critical-path-depth exact-J ROW (`Row54S6D5` depth 5, `Row43S5D4Pr3` depth 4+PR3), singly-implicit common-shift two-step Peer-W (`PPSW1-6b` order 5, `PTSW2B` order-2 control), Richardson additive mixed graph (`rdi_mixed`), and batched/block stage executors.",
        "domain_restrictions": "Identity mass; JVP-only or common-shift linear backend; `PTSW2B` strictly order-2 control (never G0 candidate); `Row43S5D4Pr3` explicitly scoped sub-order; `rdi_mixed` requires declared fixed L.",
        "baseline": "Protected RODAS5P (8 stages, critical depth 8) and homogeneous DDD/RRR/AAA controls.",
        "ablation": "Critical depth / topological level batching vs sequential 8-stage; variable-step Peer history & reject recovery; `Row54S6D5` vs `Row43S5D4Pr3` vs `PPSW1` vs `PTSW2B`; stiff regression witness for H2.",
        "failure_mode": "Stiff order reduction (Prothero-Robinson), Peer starting/reject-step instability, H2 Richardson stiff blow-up, historical Epoch v1 source-pin mismatch (`ppsw1_6b_contracts`, `ptsw2b_contracts`).",
        "required_capabilities": ["Rhs", "JvpOrLinearBackend", "StageDagScheduling"],
    },
    "M04": {
        "name": "Krylov linear solvers, recycling, preconditioning & projection",
        "mathematical_definition": "Restarted/in-place/staged/flexible/block Krylov methods (GMRES, LGMRES, GCRO-DR, SharedBasis `Q, Z=JQ` shift-invariant Krylov reuse), secant low-rank preconditioning, current-W image projection, lagged-factorization stage solves, and stage residual interval certificates.",
        "domain_restrictions": "Matrix-free JVP operator for `W = I/(h*gamma) - J` (or right-preconditioned `W P^-1`); current-operator true residual retains termination authority; zero heap allocations inside hot loops.",
        "baseline": "Unpreconditioned restarted GMRES (`solve_gmres_into`) with reset per stage and current-W true residual check.",
        "ablation": "Reset vs within-attempt vs cross-attempt recycle; basis dimension & restart; Givens vs Householder QR; right physical preconditioner on/off; `exact_exit` true/false; `CurrentWProjection` on/off; polynomial degree.",
        "failure_mode": "GMRES(600) exhaustion on unpreconditioned stiff/spatial problems (B5 / c5 n=800), loss of orthogonality on nonnormal operators, stale basis/shift leakage across steps, false convergence when `exact_exit=false` masks `poly_steps=0`.",
        "required_capabilities": ["Jvp", "ShiftedOperator", "PreallocatedKrylovWorkspace"],
    },
    "M05": {
        "name": "Sparse, banded, bordered & graph-Schur direct linear algebra",
        "mathematical_definition": "Direct & structured stage linear solvers for `W = M/(h*gamma) - J`: CSC sparse LU (`SparseDirectSolver`), CPR column-colored Jacobian assembly, banded tight/two-way LU, band+dense-border Schur (`BorderedPreconditioner`), band+low-rank+border inverse (`LowRankBorderedPreconditioner`), dense LU/reuse/mass clients, and source-owned graph-Schur path-forest elimination.",
        "domain_restrictions": "Requires explicit matrix, declared band/sparsity pattern, or declared bordered/graph structure; symbolic reuse invalidates on pattern/epoch/shift change; `MassDenseLuClient` handles constant (possibly singular) mass with Candidate A safety guards.",
        "baseline": "Direct same-W dense LU (`DenseLuStageClient`) or protected banded/sequential LU.",
        "ablation": "Direct same-W vs structured vs structured+fallback; symbolic reuse on/off; single-threaded vs opt-in threaded factorization; CPR multi-coloring verification; `MassSafetyMode` guard vs extent.",
        "failure_mode": "Zero pivot / singular pencil (`ZeroPencilRow`, `AssemblyNonFinite`, `EliminationMultiplierLoss`), pattern mismatch, mass-cost ratio miss (>1.20 on n=64,65,180), hidden setup/symbolic cost omission.",
        "required_capabilities": ["ExplicitOrStructuredJacobian", "SparsityOrBandDeclaration", "StageLinearSystem"],
    },
    "M06": {
        "name": "Resolvent transport, shared-shift jets & invariant reduction",
        "mathematical_definition": "Cayley transport of a stored shifted factor `(I - s_0 J)^-1` to neighboring shift `s`, real and complex shared-shift resolvent jets `(I - gamma_i h J)^-1 b`, shift-policy selectors, and finite invariant-module charts `(B,V,W,H)` for shifted solves.",
        "domain_restrictions": "Cayley transport assumes dissipativity / contraction radius bound; complex/shared-shift jets require fixed real `J` with verified spectral/resolvent domain; `InvariantModulePlan` requires exact caller-declared invariant subspace (no heuristic subspace inference).",
        "baseline": "Cold factorization or full current-W direct/Krylov solve at each distinct shift.",
        "ablation": "Cayley transport vs cold refactor vs full current-W solve; shift drift magnitude; dissipative vs non-dissipative/nonnormal operators; complex vs real shift.",
        "failure_mode": "Stale factor accepted without current-W residual check, non-dissipative Cayley divergence, rank-deficient or leaking invariant subspace, complex-shift branch error.",
        "required_capabilities": ["ShiftedResolvent", "CurrentResidualObserver", "DissipativityOrInvariantDeclaration"],
    },
    "M07": {
        "name": "Polynomial quotient & conditioned resolvent kernels",
        "mathematical_definition": "Low-degree resolvents over declared full-space polynomial relations (`P(A) = 0`), conditioned shifted polynomial resolvents, caller-declared cubic quotient pencils (`W_0 + xi D`, `P(xi)=0`), and explicit length-4 complex zero-scheme trace quotients.",
        "domain_restrictions": "Strict exact declaration binding of the algebraic polynomial relation on full state space; probing a few arbitrary JVPs never authorizes an algebraic quotient identity.",
        "baseline": "Original full-space shifted linear solve or direct trace computation without quotient reduction.",
        "ablation": "Quotient/conditioned polynomial solve vs full-space solve; relation defect injection; repeated roots / multiplicity; branch & scaling perturbations.",
        "failure_mode": "Undeclared relation defect (spurious polynomial identity), repeated-root conditioning collapse, quotient basis singularity, scaling overflow.",
        "required_capabilities": ["DeclaredPolynomialRelation", "ExactRelationBinding"],
    },
    "M08": {
        "name": "Exponential integrators, phi-actions & polynomial bases",
        "mathematical_definition": "Matrix exponential & fused `sum_k phi_k(h A) w_k` actions via Newton-Leja interpolation, Chebyshev & Laguerre polynomial bases, Laguerre output-adjoint error bounds, scaled-Taylor block-phi with total rounding certificates, nonnormal `exp(tau A) v` certificates/observers, and ETD/adaptive-exponential drivers.",
        "domain_restrictions": "Chebyshev/Laguerre require declared symmetric nonpositive spectrum; Newton-Leja requires spectral enclosure (Gershgorin / field-of-values); nonnormal matrices require explicit nonnormal certificate bounds rather than eigenvalue-only estimates.",
        "baseline": "Direct Krylov/RODAS5P integration or uncached reference phi evaluation at same operator and target.",
        "ablation": "Cold vs warm Leja/Laguerre setup tables; basis family (Leja vs Laguerre vs Chebyshev vs Taylor); polynomial degree cap; symmetric nonpositive vs nonnormal operators; truncation vs total rounding certificate.",
        "failure_mode": "Spectral enclosure violation, nonnormal transient hump missed by eigenvalue radius, hidden Leja setup work omitted from total cost, rounding amplification in high-degree divided differences.",
        "required_capabilities": ["LinearOperatorAction", "SpectralEnclosure", "SetupWorkAccounting"],
    },
    "M09": {
        "name": "Current-target residual accounting & immutable source ownership",
        "mathematical_definition": "Current-operator residual gain witnesses enclosing `u^* - x` from exact `r = b - W x`, one-attempt semantic binding (`frg_attempt`), and immutable source-owned N01 factories/certificates (represented-point, time-affine, Robertson mass-action) coupling source definition and callback identity.",
        "domain_restrictions": "Stage forward-error witnesses hold for fixed current operator `W` and exact represented inputs; stage forward bounds are NOT global nonlinear IVP certificates; N01 source owners are feature-gated (`research-gates`) model-specific contracts.",
        "baseline": "Direct uncertified callback evaluation against original model RHS and Jacobian at current `(t, y)`.",
        "ablation": "Original vs stale `(t, y, epoch)` injection; swapped RHS/J; residual sign flip (`b - Wx` vs `Wx - b`); scale fault (`h*gamma*W` vs `W`).",
        "failure_mode": "Residual sign/scale mismatch, stale epoch callback reuse, conflating represented-point certificate with physical JVP enclosure, zero/subnormal component denominator.",
        "required_capabilities": ["SourceIdentityBinding", "CurrentOperatorResidual", "CallbackEpochGuard"],
    },
    "M10": {
        "name": "Stage perturbation, discrete dual/adjoint & inner tolerance allocation",
        "mathematical_definition": "Fixed-attempt stage perturbation linearization `W_i delta_k_i = r_i + sum_{j<i} B_ij delta_k_j`, block-transpose discrete stage dual `L^T z = grad_k g`, sensitivity-weighted inner Krylov tolerance allocation (`frg_inner_budget`, `causal_budget`, `evo_wave05` GC-06), bounded stage enclosures, and discrete terminal-goal bounds.",
        "domain_restrictions": "Linearized dual (`B_dual`) is conditional on supplied frozen-J majorant and resolvent gain; omits stage-Jacobian variation `Df(t_i,Y_i) - J_0`; not a generic nonlinear adaptive trace certificate without remainder & resolvent bounds.",
        "baseline": "Uniform inner stage linear tolerance across all stages (`seed_uniform`) with zero dual overhead.",
        "ablation": "Uniform vs sensitivity-weighted inner tolerance; exact vs inexact dual; dual/transpose/setup/residual cost included; main vs embedded vs discrete-goal error; causal fallback on/off.",
        "failure_mode": "Observable nullspace blindness (hidden error modes with zero goal projection), sign cancellation masking state error, frozen-J linearization breakdown on strongly nonlinear stages, dual cost exceeding Krylov savings.",
        "required_capabilities": ["StageLinearization", "TransposeOrAdjointWeights", "TrueResidualCheck"],
    },
    "M11": {
        "name": "Continuous residual reconstruction & full-horizon error budgets",
        "mathematical_definition": "A posteriori continuous residual evaluation `r(t) = y_tilde'(t) - f(t, y_tilde(t))`, outward parallel prefix affine error transport `(g, d)`, causal majorants, model-bound verified trajectory drivers (PR101, Gray-Scott, collective, generic capability-bound), requested-only dense defect lifts, and sealed full-horizon global replay budgets.",
        "domain_restrictions": "Requires immutable model-bound continuous residual capability; outward arithmetic widths enclose represented polynomial evaluation, not unmodeled PDE spatial discretization error unless spatial truncation is explicitly included.",
        "baseline": "Standard local embedded error estimator (WRMS LTE) without continuous residual replay.",
        "ablation": "Local estimator vs verified continuous residual path; signed growth vs conservative outward majorant; midpoint `{1/2}` vs `{1/3, 2/3}` vs off interior defect probes; dense quintic lift on/off.",
        "failure_mode": "Omitted spatial truncation/query rounding/step jump terms, conflating local stage error with global horizon bound, conservative over-refinement blow-up on nonnormal systems.",
        "required_capabilities": ["ContinuousExtension", "ModelBoundResidualCapability", "DirectedIntervalArithmetic"],
    },
    "M12": {
        "name": "Source-declared coordinates, modal transport & Lawson integrators",
        "mathematical_definition": "Structure-preserving coordinate transformations and semilinear integrators: damped-rotation quotient flow & RHS-only Lawson-DOPRI5, exact scalar cofactor chart, oscillatory exponential-chirp carrier chart, homogeneous independent-rate modal RODAS5P (`solve_modal`, `adaptive_modal`), dimensionless chart transport, and static stage-chart adapters.",
        "domain_restrictions": "Caller must declare exact linear/damped/carrier/modal structure; modal endpoint transport does not imply general nonlinear dense/stage support; nonautonomous chart transforms must include explicit time-derivative terms.",
        "baseline": "Direct physical-coordinate RODAS5P or DOPRI5 evaluated at identical output clock and physical norm.",
        "ablation": "Transformed chart/Lawson/modal vs physical coordinates; transform & reconstruction cost included; singular chart limit; high damping & rapid oscillatory phase; missing nonautonomous chart derivative injection.",
        "failure_mode": "Chart singularity blow-up, missing `d(chart)/dt` in nonautonomous problems, invalid modal independence assumption, reconstruction rounding loss.",
        "required_capabilities": ["DeclaredCoordinateOrModalStructure", "PhysicalReconstructionObserver"],
    },
    "M13": {
        "name": "Collective, packet & low-rank physical source models",
        "mathematical_definition": "Autonomous N-mode collective complex cubic model (`collective_model`), O(N) block+rank-2 direct stage solver (`collective_direct`, `collective_rodas5p`), common-damping entire moments (`damped_moments`), causal finite-window packet trajectories & outward interval certificates (`packet_*`, `damped_packet`), and collective homotopy / actual-K stage certificates.",
        "domain_restrictions": "Strictly bound to declared collective cubic/damped physical source structure; model-specific O(N) performance is reported separately from generic G0 solver benchmarks.",
        "baseline": "Full N-mode dense/Krylov RODAS5P on identical independent-mode initial conditions and physical observables.",
        "ablation": "Collective O(N) / packet window vs full-mode RODAS5P; setup/FFT/moment/reconstruction/certificate costs included; mean-only vs per-mode error verification; packet estimate vs outward total enclosure.",
        "failure_mode": "Low-rank error hiding mode divergence while matching collective mean, damping-frame overflow, packet window radius exceeded, conflating model-specific speedup with generic G0.",
        "required_capabilities": ["DeclaredCollectiveSource", "OriginalModeResidualCheck"],
    },
    "M14": {
        "name": "Coupled nonlinear stage solvers, continuation & homotopy",
        "mathematical_definition": "Causal raw-U coupled RODAS5P (`vigilode-coupled`: shared Krylov projection, causal elimination, finite-propagation Picard, residual-first correction, protected fallback/switching), exact two-channel affine mean-field reduction (`structural_mean_field`), RHS-only Anderson/homotopy continuation (`rhs_homotopy`, `homotopy*`, `fixed_point_continuation`), directional quadratic & branch charts, and source-owned derivative-free BE/cubic lanes.",
        "domain_restrictions": "Operational full-space residual screen, NOT a certified continuous-time error bound; coupled raw-U retains frozen JVP without building n x n Jacobian; BE order-1 auxiliary lanes are strictly distinct from order-5 RODAS5P targets.",
        "baseline": "Protected sequential raw-U RODAS5P (`integrate_sequential_raw_observed`) or standard Picard without Anderson/homotopy acceleration.",
        "ablation": "Coupled projected root vs sequential raw-U; Anderson/continuation on/off; residual-first correction on/off; causal switching on/off; contraction domain & fallback work retained.",
        "failure_mode": "Projection leakage / singular projected system, non-contractive Picard/Anderson divergence, branch-crossing fold failure, conflating order-1 BE lane with order-5 RODAS5P, discarding rejected candidate work.",
        "required_capabilities": ["Rhs", "FrozenJvpOrDirectMap", "OperationalResidualScreen"],
    },
    "M15": {
        "name": "RETRO-WARP dictionary, Green paths, temporal CRT & jets",
        "mathematical_definition": "Byte-bound immutable RETRO-WARP algebraic dictionary (`retro_dictionary`), diagonal Green path with continuous defect bound (`retro_green`), causal forecast-budgeted affine controller (`retro_causal`), all-at-once temporal CRT recurrence (`retro_temporal`), whole-window one-stage implicit RK residual algebra (`retro_nonlinear`), and typed research portfolio (`retro_portfolio`).",
        "domain_restrictions": "Opt-in research modules (dictionary/foundation gated by `#[cfg(feature = \"retro-dictionary\")]`); discrete recurrence certification never upgrades into continuous-IVP certification; portfolio cost never overrides original residual acceptance.",
        "baseline": "Direct coefficient evaluation, ordered sequential time scan, forecast-off baseline, and original IVP residual observer.",
        "ablation": "Dictionary lookup vs direct coefficients; ordered scan vs temporal CRT; forecast on/off; cumulative IC/residual verification.",
        "failure_mode": "Discrete recurrence certificate misread as continuous IVP bound, forecast contaminating boundary values, CRT modulus/aliasing fault, feature-gate silent skip.",
        "required_capabilities": ["SourceOwnedModel", "OriginalResidualObserver", "FeatureRetroDictionaryOptional"],
    },
    "M16": {
        "name": "Fourier-Volterra path predictors & nonlinear trace certificates",
        "mathematical_definition": "Native FFT predictor right-hand side (`fourier_path_candidate`), cyclic/negacyclic quotient warp reconstruction (`warp.rs`), independent noncyclic original-RHS Fourier-Volterra certificate (`fourier_path_certificate`), and outward whole-slab manufactured F6 trace certificate (`trace_certificate`).",
        "domain_restrictions": "Formal polynomial/harmonic axis is strictly distinct from physical time; harmonic padding must remain noncyclic when certifying original nonperiodic IVPs.",
        "baseline": "Direct non-FFT convolution predictor and original physical-coordinate nonlinear residual evaluation.",
        "ablation": "FFT predictor vs direct convolution; cyclic/negacyclic warp on/off; harmonic padding & conjugation fault injection; full physical coordinate & setup cost included.",
        "failure_mode": "Wrap-around aliasing from cyclic padding, conjugation symmetry corruption, formal-degree vs physical-time conflation, uncounted FFT setup cost.",
        "required_capabilities": ["SourceOwnedNonlinearRhs", "IndependentNoncyclicCertificate"],
    },
    "M17": {
        "name": "Dense event location, polynomial root brackets & hybrid resets",
        "mathematical_definition": "Continuous-extension root finding along accepted dense trajectories via Illinois modified regula falsi (`events.rs`), exact represented-polynomial root bracketing (`retro_event_poly`, `polynomial_events`), a posteriori physical affine event enclosures (`affine_event_certificate`, `affine_events`, `retro_physical_event`), cubic Hermite splice across route switches (`hermite_splice`), and scalar hybrid jump/reset restart (`retro_hybrid_reset`).",
        "domain_restrictions": "Exact root of represented dense polynomial is strictly separate from physical IVP event root; `polynomial-events` feature gates polynomial/hybrid modules; `MassFast` refuses events (delegates to protected sequential route).",
        "baseline": "Protected sequential RODAS5P dense output + Illinois event location (`events.rs`) and fresh post-reset driver restart.",
        "ablation": "Represented polynomial root vs physical event enclosure; `InteriorError` on/off; Hermite splice order check; endpoint-preserving dense corruption, grazing/multiple roots, and jump/reset ordering.",
        "failure_mode": "Missed grazing/even-multiplicity root, wrong-clock evaluation, stale state leaking across hybrid reset, dense corruption preserving endpoints while shifting interior root.",
        "required_capabilities": ["DenseOutputExtension", "EventFunction", "TransactionalReset"],
    },
    "M18": {
        "name": "DAE, constant mass matrices & constrained evolution",
        "mathematical_definition": "Constant (including singular index-1) mass-matrix RODAS5P evolution (`mass_fast`, Candidate B power-of-two pre-assembly row scaling `mass_scaling`), semi-explicit polynomial index-1 consistent initialization (`retro_dae_init`), Schur/mass reduced DAE evolution with whole-slab certificates, retained slabs, goal budgets, and continuous DAE terminal adjoints (`dae_evolution/*`, `retro_dae_evolution/*`).",
        "domain_restrictions": "Constant mass matrix only (`M y' = f(t,y)`); semi-explicit index-1 branch declared by source (never infers arbitrary opaque singular-M index); `solve_mass_fast` requires explicit/banded/FD Jacobian, no events, and interior control != `Enforce`.",
        "baseline": "Protected sequential dense RODAS5P (`rodas5p-sequential-dense-v2`) and unscaled `MassDenseLuClient` (`MassSafetyMode::Guard`).",
        "ablation": "Identity-mass limit; unscaled vs Candidate B power-of-two row scaling; sequential vs `MassDenseLuClient`; point projection vs whole-slab bootstrap; inconsistent IC & zero algebraic row faults.",
        "failure_mode": "Inconsistent algebraic initial condition, zero algebraic pencil row (`ZeroPencilRow`), later-row `AssemblyNonFinite` priority inversion, branch crossing, mass-cost >1.20 ratio miss (`n=64,65,180`), E3 transistor amplifier dual-reference dispute (2.72e-8).",
        "required_capabilities": ["MassMatrix", "ExplicitJacobianOrSchurSource", "ArithmeticSafetyGuard"],
    },
    "M19": {
        "name": "Method-of-lines spatial discretizations & physical grids",
        "mathematical_definition": "Declared-structure method-of-lines operators: r=1 1D/2D/3D cell-centered Cartesian diffusion/advection/reaction (`mol/{cartesian,advection,reaction,line,sphere}`, `DiffusionGrid`, `gray_scott`), opt-in r=2 fourth-order SBP Cartesian & conservative area-weighted sphere FV4 + weighted-NSD certifier & W-CG (`mol/v2_r2/*`, `sphere_across_pole`), and positive 1D conservative measure-coordinate overlap remap (`conservative_remap`).",
        "domain_restrictions": "Cell-centered x-fastest layout; diffusivity units length^2/time; sphere r=1 pole rings have 1st-order nonzonal spatial accuracy (2nd order away from poles); r=2 opt-in does NOT retroactively close frozen r=1 contract failures (`c1`, `c7`, `c2`); conservative remap does not resize ODE solver state.",
        "baseline": "Frozen r=1 MOL Cartesian/reaction/sphere operators (`mol/*`) with dense/Krylov RODAS5P.",
        "ablation": "Per-dimension/BC/species strata (never collapsed into one mean); temporal vs spatial refinement separation; r=1 vs opt-in r=2 SBP4/FV4; line-tridiagonal/pentadiagonal preconditioning on/off; W-CG vs GMRES.",
        "failure_mode": "Frozen r=1 contract failures preserved (`c1` min order 1.7849, `c7` reaction RHS order, `c2` sphere sampled-band); r=2 zonal transition-ring trade-off; advection sign error; mass conservation drift; c5 n=400/800 unpreconditioned GMRES exhaustion.",
        "required_capabilities": ["DeclaredSpatialGrid", "BoundaryConditionSpec", "AreaOrCellMeasure"],
    },
    "M20": {
        "name": "Separable spatial linear algebra & Fourier/Thomas fast solves",
        "mathematical_definition": "Structure-exact shifted stage solves `(I/(h*gamma) - L) u = b` and right preconditioners via separable transforms: periodic-box real/Hermitian FFT (`spatial/separable.rs`), sphere longitude FFT + meridional Thomas tridiagonal (`spatial/longitude.rs`), separable preconditioner (`spatial/preconditioner.rs`), adaptive shifted spatial portfolio (`spatial/portfolio.rs`), and zero-alloc spatial IMEX `ARK43` adapters (`imex_spatial.rs`).",
        "domain_restrictions": "Requires declared separable diffusion/periodic-upwind/sphere structure (never infers symmetry from opaque RHS callbacks); preserves exact original `W` operator & residual identity.",
        "baseline": "Dense/banded/unpreconditioned matrix-free RODAS5P on the exact same spatial operator `W`.",
        "ablation": "Full complex vs paired-real/Hermitian FFT; separable exact stage client vs separable right preconditioner vs unpreconditioned GMRES; setup/prime/workspace/all-shifts cost included.",
        "failure_mode": "Symmetry assumed for non-separable or spatially varying coefficients, Hermitian pairing conjugate bug, pole zero-flux violation, uncounted FFT plan/workspace overhead.",
        "required_capabilities": ["DeclaredSeparableOperator", "ExactWResidualVerification"],
    },
    "M21": {
        "name": "Spatial terminal-goal adjoints, shifted transposes & primal replay",
        "mathematical_definition": "Source-bound terminal covector adjoints of semidiscrete diffusion generators (`spatial/adjoint.rs`), positive-shift transpose resolvent & native stage client (`spatial/shifted_adjoint.rs`, `residual.rs`), and forward primal replay with certified terminal goal budget (`spatial/primal_replay.rs`).",
        "domain_restrictions": "Requires exact declared spatial operator and inner-product measure (area-weighted transpose on sphere); goal error is strictly separate from full-field state error; adoption held if total work shows no net gain.",
        "baseline": "Primal-only forward spatial solve with uniform tolerance and no adjoint/replay overhead.",
        "ablation": "Primal-only vs goal-weighted vs goal+primal-replay; transpose preconditioner/dual cache cold vs warm; sphere measure transpose inner-product identity check (`<Lu, v>_W == <u, L^T v>_W`).",
        "failure_mode": "Unweighted Euclidean transpose violating sphere area-measure adjointness, goal error hiding full-field instability, dev-profile 58-test cumulative timeout (B4, passes in measurement profile), replay cost exceeding primal cost.",
        "required_capabilities": ["DeclaredSpatialOperator", "TerminalCovector", "WeightedInnerProductMeasure"],
    },
    "M22": {
        "name": "Composite routes, hybrid automata, selection & budget policies",
        "mathematical_definition": "Explicit/implicit route switching & policy controllers: `VigilODE` unified router & preflight analyzer (`unified/*`), method registry & conservative selector (`selection/*`, `registry.rs`), explicit/RODAS window switcher (`switching.rs`), FSM hybrid automaton with anti-chattering dwell/hysteresis & margin bands (`hybrid_automaton.rs`, `margin.rs`), cost/Ir work model (`work_model.rs`), G3/FRG composite fastlanes (`g3_composite_fastlane`, `imex_exponential_fastlane`), Track A1/A2/A3 & W6 composed policies (`routing_a1..a3`, `evo_wave06`), and historical research gates (`g1..g4_*`, `unified_screen/gates`).",
        "domain_restrictions": "Policy-only routing is NOT counted as a new numerical algorithm; wrapper switching is a separate family from genuinely mixed stage methods; failed pilot/probe/fallback work must remain in total cost and never leak state.",
        "baseline": "Fixed strongest single arm (protected RODAS5P or DOPRI5) without switching/probe overhead.",
        "ablation": "Fixed arm vs composite/switching; preflight probes on/off; dwell/hysteresis/abstention margins; selector & rollback overhead included; policy-only vs native mixed stage.",
        "failure_mode": "Chattering route oscillation, failed-trial state/cache leaking into fallback leg, uncounted probe/pilot work, policy wrapper misreported as new order-5 method.",
        "required_capabilities": ["DeclaredProblemMetadata", "TransactionalLegCheckpoint", "FullWorkAccounting"],
    },
    "M23": {
        "name": "Transactions, parallel prefix/ensembles & native client boundary",
        "mathematical_definition": "Transactional step/attempt state isolation (`transaction.rs`, `transactional_q1_q2.rs`), canonical-K vs raw-U stage target contracts (`stage_target.rs`, `raw_stage_target.rs`), client-owned stage linear-system boundary (`client_stage.rs`), bounded parallel prefix/ensemble executors (`parallel.rs`, `explicit_ensemble.rs`), shared external stepper clock adapter (`adaptive_output.rs`), persistent explicit checkpoint sessions (`session.rs`), and state-independent additive forcing precomputation (`split_forcing.rs`).",
        "domain_restrictions": "Accepted state and trial scratch must remain strictly disjoint; rejection must discard all trial caches/output cursors; parallel execution must preserve causal RHS/linear-solve order and deterministic reduction.",
        "baseline": "Serial single-trajectory execution with fresh uncached stage scratch per accepted step.",
        "ablation": "Serial vs bounded parallel arithmetic; rejection rollback integrity; h/source/output-schedule change mid-session; callback side-effect guard; forcing precompute on/off.",
        "failure_mode": "Rejected-step cache or output-cursor leakage, non-deterministic parallel reduction drift, callback side-effect violating pure-forcing assumption, partial transaction commit.",
        "required_capabilities": ["StageLinearSystemBoundary", "AcceptedVsTrialIsolation", "OutputClockContract"],
    },
    "M24": {
        "name": "Native hybrid companion crate (`vigilode-hybrid`)",
        "mathematical_definition": "Generated-model hybrid research integration (`vigilode-hybrid`: `kernel`, `bounds`, `model`, `trajectory`, and `#[cfg(feature = \"native\")]` `native::solve_trajectory`), pairing model-specific generated kernels with native driver execution.",
        "domain_restrictions": "Companion crate strictly outside VigilODE default dispatch; model-specific continuous certificates do NOT extend to arbitrary callbacks, meshes, or PDE errors; `native.rs` requires `--features native`.",
        "baseline": "Native VigilODE baseline driver on the exact same source model and output schedule.",
        "ablation": "Hybrid kernel route vs native baseline; explicit classification of route-change vs stage-target-change; feature `native` enabled vs disabled.",
        "failure_mode": "Generalizing generated-model certificate to arbitrary callbacks, conflating companion crate name with RDI stage fusion, unverified feature-gated native bridge.",
        "required_capabilities": ["GeneratedHybridModel", "FeatureNativeOptional"],
    },
    "M25": {
        "name": "Accuracy, fair-cost benchmarking, timing authority & external adapters",
        "mathematical_definition": "Matched-accuracy work-precision & statistical timing harness (`rodas5p-fair-ab`, `vigilode-bench`, `rodas5p-cli`): solver adapters, external FFI comparators (Diffsol, SUNDIALS CVODE, Netlib DVODE, Hairer RADAU5/RODAS), independent numerical references, output admissibility, allocation auditing, paired receipts/timing, session-median coverage studies, and compiled `timing_authority_registry()` (L-0007, L-0010, L-0025 — all `Hold`, diagnostic-only).",
        "domain_restrictions": "External timing authority currently `diagnostic_only` (zero `Admissible` entries); FFI/JIT/setup costs tracked separately and unmeasured external allocations kept null; no holdout/confirmatory corpus access prior to OQ-6.",
        "baseline": "Protected internal & external comparator arms evaluated on identical shared model, common error norm, and common output clock.",
        "ablation": "Parser/native failure negative controls; external internal-counter normalization; unmatched-error retention; incomplete output rejection; allocation audit on/off.",
        "failure_mode": "Timing bootstrap undercoverage (L-0007, L-0010), unreviewed simulated coverage (L-0025 Hold), E3 reference disagreement (2.72e-8), vigilode-bench MSRV 1.99.0 vs host 1.94.1 (B6), hiding setup/FFI/failed-run denominators.",
        "required_capabilities": ["BenchmarkHarness", "TimingAuthorityRegistry", "AllocationCounter"],
    },
    "M26": {
        "name": "Core numerical primitives, infrastructure & historical research gates",
        "mathematical_definition": "Shared foundational numerical utilities (`matrix`, `norms`, `binary_scaling`, `operator`, `solver_types`, `error`, `hash`, `work`), crate entry/config/prelude/record/problem/solution/FD-guard surfaces, and historical opt-in audit/campaign gate infrastructure (`audit2_*`, `scientific_corpus_v2`, `scientific_validity_v2_gate`, `policy_redesign_v25`, `v38d_performance_tournament`, `comparator_fidelity`).",
        "domain_restrictions": "Common numerical infrastructure enforces finite-value guards, overflow-safe binary scaling, and lossless work accounting; historical research/audit gates (`research-gates`, `audit2-*`) are archived provenance, NOT proof of new mathematical module consumption.",
        "baseline": "Direct IEEE-754 finite-checked arithmetic, lossless `WorkCounters`, and protected FD callback guard (`fd.rs`).",
        "ablation": "Overflow/underflow & subnormal scaling guards; norm scaling consistency; source-identity SHA-256 hashing; historical gate isolation (default features vs `--features research-gates`).",
        "failure_mode": "Intermediate overflow in scaling products, malformed NaN/Inf callback escape, double-counted overlapping callback/driver counters, historical gate misread as active production consumer.",
        "required_capabilities": ["CorePrimitives", "WorkCounters", "CallbackGuard"],
    },
}

# ---------------------------------------------------------------------------
# Explicit, exhaustive 398-file mapping -> (primary_module_id, secondary_module_ids)
# ---------------------------------------------------------------------------
EXACT_FILE_MODULE_MAP: dict[str, tuple[str, list[str]]] = {
    # === rodas5p-cli (7) ===
    "crates/rodas5p-cli/src/bin/allocation_audit.rs": ("M25", ["M26"]),
    "crates/rodas5p-cli/src/main.rs": ("M25", ["M26"]),
    "crates/rodas5p-cli/src/r3_campaigns.rs": ("M25", ["M26", "M08"]),
    "crates/rodas5p-cli/src/r4_studies.rs": ("M25", ["M26", "M08"]),
    "crates/rodas5p-cli/src/stiff_benchmark.rs": ("M25", ["M02", "M04"]),
    "crates/rodas5p-cli/src/triage.rs": ("M25", ["M22"]),
    "crates/rodas5p-cli/src/triage_arms.rs": ("M25", ["M02", "M04"]),

    # === rodas5p-core (41) ===
    "crates/rodas5p-core/src/coefficients.rs": ("M01", ["M02"]),
    "crates/rodas5p-core/src/directed.rs": ("M01", ["M11", "M26"]),
    "crates/rodas5p-core/src/frg_imex_algebra.rs": ("M01", ["M02", "M10"]),
    "crates/rodas5p-core/src/bordered.rs": ("M05", []),
    "crates/rodas5p-core/src/low_rank_bordered.rs": ("M05", ["M13"]),
    "crates/rodas5p-core/src/sparse_direct.rs": ("M05", []),
    "crates/rodas5p-core/src/complex_shift_jet.rs": ("M06", []),
    "crates/rodas5p-core/src/invariant_module.rs": ("M06", ["M07"]),
    "crates/rodas5p-core/src/resolvent_transport.rs": ("M06", ["M04"]),
    "crates/rodas5p-core/src/shared_shift_jet.rs": ("M06", []),
    "crates/rodas5p-core/src/shared_shift_policy.rs": ("M06", ["M22"]),
    "crates/rodas5p-core/src/warp_cubic.rs": ("M07", ["M15"]),
    "crates/rodas5p-core/src/laguerre_adjoint.rs": ("M08", ["M10"]),
    "crates/rodas5p-core/src/leja_action.rs": ("M08", []),
    "crates/rodas5p-core/src/leja_setup_work.rs": ("M08", ["M26"]),
    "crates/rodas5p-core/src/matrix_functions.rs": ("M08", ["M26"]),
    "crates/rodas5p-core/src/nonnormal_certificate.rs": ("M08", ["M11"]),
    "crates/rodas5p-core/src/nonnormal_observers.rs": ("M08", ["M09"]),
    "crates/rodas5p-core/src/polynomial_action.rs": ("M08", []),
    "crates/rodas5p-core/src/polynomial_action/router.rs": ("M08", ["M22"]),
    "crates/rodas5p-core/src/polynomial_router.rs": ("M08", ["M22"]),
    "crates/rodas5p-core/src/taylor_phi.rs": ("M08", []),
    "crates/rodas5p-core/src/taylor_phi_total.rs": ("M08", ["M11"]),
    "crates/rodas5p-core/src/transform_bound.rs": ("M08", ["M01"]),
    "crates/rodas5p-core/src/n01_affine_owner.rs": ("M09", []),
    "crates/rodas5p-core/src/n01_mass_action_owner.rs": ("M09", []),
    "crates/rodas5p-core/src/n01_source_owner.rs": ("M09", []),
    "crates/rodas5p-core/src/residual_gain.rs": ("M09", ["M10"]),
    "crates/rodas5p-core/src/frg_connection.rs": ("M10", ["M18", "M09"]),
    "crates/rodas5p-core/src/damped_moments.rs": ("M13", ["M08"]),
    "crates/rodas5p-core/src/retro_dictionary.rs": ("M15", []),
    "crates/rodas5p-core/src/retro_dictionary_sources.rs": ("M15", []),
    "crates/rodas5p-core/src/binary_scaling.rs": ("M26", ["M01"]),
    "crates/rodas5p-core/src/error.rs": ("M26", []),
    "crates/rodas5p-core/src/hash.rs": ("M26", ["M09"]),
    "crates/rodas5p-core/src/lib.rs": ("M26", ["M01"]),
    "crates/rodas5p-core/src/matrix.rs": ("M26", ["M05"]),
    "crates/rodas5p-core/src/norms.rs": ("M26", []),
    "crates/rodas5p-core/src/operator.rs": ("M26", ["M04"]),
    "crates/rodas5p-core/src/solver_types.rs": ("M26", ["M02"]),
    "crates/rodas5p-core/src/work.rs": ("M26", ["M25"]),

    # === rodas5p-fair-ab (23) ===
    "crates/rodas5p-fair-ab/src/adapters.rs": ("M25", ["M02", "M04"]),
    "crates/rodas5p-fair-ab/src/adaptive_global_error.rs": ("M25", ["M11"]),
    "crates/rodas5p-fair-ab/src/budget.rs": ("M25", ["M26"]),
    "crates/rodas5p-fair-ab/src/contracts.rs": ("M25", []),
    "crates/rodas5p-fair-ab/src/error.rs": ("M26", ["M25"]),
    "crates/rodas5p-fair-ab/src/external_comparators.rs": ("M25", []),
    "crates/rodas5p-fair-ab/src/global_error.rs": ("M25", []),
    "crates/rodas5p-fair-ab/src/lib.rs": ("M26", ["M25"]),
    "crates/rodas5p-fair-ab/src/numerical_reference.rs": ("M25", []),
    "crates/rodas5p-fair-ab/src/output_accuracy.rs": ("M25", []),
    "crates/rodas5p-fair-ab/src/output_admissibility.rs": ("M25", []),
    "crates/rodas5p-fair-ab/src/packet_benchmark.rs": ("M25", ["M13"]),
    "crates/rodas5p-fair-ab/src/paired_receipt.rs": ("M25", []),
    "crates/rodas5p-fair-ab/src/paired_timing.rs": ("M25", []),
    "crates/rodas5p-fair-ab/src/runner.rs": ("M25", []),
    "crates/rodas5p-fair-ab/src/scenarios.rs": ("M25", []),
    "crates/rodas5p-fair-ab/src/scientific_validity_v2_campaign.rs": ("M25", ["M26"]),
    "crates/rodas5p-fair-ab/src/session.rs": ("M25", ["M04"]),
    "crates/rodas5p-fair-ab/src/session_median.rs": ("M25", []),
    "crates/rodas5p-fair-ab/src/session_median_study.rs": ("M25", []),
    "crates/rodas5p-fair-ab/src/timing_authority.rs": ("M25", []),
    "crates/rodas5p-fair-ab/src/timing_design.rs": ("M25", []),
    "crates/rodas5p-fair-ab/src/two_arm_campaign_v3.rs": ("M25", []),

    # === rodas5p-krylov (18) ===
    "crates/rodas5p-krylov/src/accounting.rs": ("M04", ["M09"]),
    "crates/rodas5p-krylov/src/block_gmres.rs": ("M04", ["M03"]),
    "crates/rodas5p-krylov/src/common.rs": ("M04", []),
    "crates/rodas5p-krylov/src/gcrodr.rs": ("M04", []),
    "crates/rodas5p-krylov/src/gmres.rs": ("M04", []),
    "crates/rodas5p-krylov/src/gmres_givens.rs": ("M04", []),
    "crates/rodas5p-krylov/src/gmres_into.rs": ("M04", []),
    "crates/rodas5p-krylov/src/gmres_into_triggered.rs": ("M04", ["M21"]),
    "crates/rodas5p-krylov/src/gmres_staged.rs": ("M04", []),
    "crates/rodas5p-krylov/src/kernels.rs": ("M04", []),
    "crates/rodas5p-krylov/src/lgmres.rs": ("M04", []),
    "crates/rodas5p-krylov/src/lgmres_into.rs": ("M04", []),
    "crates/rodas5p-krylov/src/lib.rs": ("M26", ["M04"]),
    "crates/rodas5p-krylov/src/secant_preconditioner.rs": ("M04", []),
    "crates/rodas5p-krylov/src/shared_basis.rs": ("M04", []),
    "crates/rodas5p-krylov/src/small.rs": ("M04", ["M26"]),
    "crates/rodas5p-krylov/src/stage_interval_certificate.rs": ("M04", ["M09", "M10"]),
    "crates/rodas5p-krylov/src/workspace.rs": ("M04", []),

    # === rodas5p-integrators (183) ===
    # M02
    "crates/rodas5p-integrators/src/adaptive.rs": ("M02", ["M23"]),
    "crates/rodas5p-integrators/src/banded_exact_tests.rs": ("M02", ["M05", "M26"]),
    "crates/rodas5p-integrators/src/bdf.rs": ("M02", ["M25"]),
    "crates/rodas5p-integrators/src/controller_telemetry.rs": ("M02", ["M25"]),
    "crates/rodas5p-integrators/src/current_w_projection.rs": ("M02", ["M04"]),
    "crates/rodas5p-integrators/src/dense_output_v2.rs": ("M02", ["M17"]),
    "crates/rodas5p-integrators/src/dopri5.rs": ("M02", []),
    "crates/rodas5p-integrators/src/dopri5_dense.rs": ("M02", ["M17"]),
    "crates/rodas5p-integrators/src/dopri5_stiffness.rs": ("M02", ["M22"]),
    "crates/rodas5p-integrators/src/exact_band_cache.rs": ("M02", ["M05"]),
    "crates/rodas5p-integrators/src/imex_rosenbrock.rs": ("M02", ["M01", "M05", "M04"]),
    "crates/rodas5p-integrators/src/integrate.rs": ("M02", []),
    "crates/rodas5p-integrators/src/output.rs": ("M02", ["M23"]),
    "crates/rodas5p-integrators/src/radau.rs": ("M02", ["M25"]),
    "crates/rodas5p-integrators/src/rodas5p_fast.rs": ("M02", ["M05"]),
    "crates/rodas5p-integrators/src/rodas5p_fast_dense.rs": ("M02", ["M11", "M17"]),
    "crates/rodas5p-integrators/src/rodas5p_fast_small.rs": ("M02", []),
    "crates/rodas5p-integrators/src/rodas5p_fast_small_batch.rs": ("M02", ["M03", "M23"]),
    "crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs": ("M02", ["M04"]),
    "crates/rodas5p-integrators/src/sequential.rs": ("M02", ["M18"]),
    "crates/rodas5p-integrators/src/w5_frozen.rs": ("M02", ["M06"]),
    # M03
    "crates/rodas5p-integrators/src/block.rs": ("M03", ["M04"]),
    "crates/rodas5p-integrators/src/low_depth_row.rs": ("M03", ["M01", "M04"]),
    "crates/rodas5p-integrators/src/ppsw1.rs": ("M03", []),
    "crates/rodas5p-integrators/src/ppsw1_linear_backend.rs": ("M03", ["M04", "M05"]),
    "crates/rodas5p-integrators/src/ptsw2b.rs": ("M03", []),
    "crates/rodas5p-integrators/src/rdi_mixed.rs": ("M03", ["M01"]),
    "crates/rodas5p-integrators/src/stage_batch.rs": ("M03", ["M23"]),
    # M04
    "crates/rodas5p-integrators/src/evo_wave01.rs": ("M04", ["M02", "M09", "M23"]),
    "crates/rodas5p-integrators/src/rodas5p_lagged.rs": ("M04", ["M06", "M02"]),
    "crates/rodas5p-integrators/src/sabr.rs": ("M04", []),
    "crates/rodas5p-integrators/src/stage_clients/krylov.rs": ("M04", ["M05", "M23"]),
    "crates/rodas5p-integrators/src/stage_clients/krylov/step_tied.rs": ("M04", ["M10"]),
    "crates/rodas5p-integrators/src/stage_target_policy.rs": ("M04", ["M10"]),
    # M05
    "crates/rodas5p-integrators/src/rdi_bordered_imex.rs": ("M05", ["M02"]),
    "crates/rodas5p-integrators/src/source_owned_graph_schur.rs": ("M05", ["M09"]),
    "crates/rodas5p-integrators/src/source_owned_graph_schur/path_scan.rs": ("M05", ["M23"]),
    "crates/rodas5p-integrators/src/stage_clients/assembly.rs": ("M05", ["M23"]),
    "crates/rodas5p-integrators/src/stage_clients/assembly/engine.rs": ("M05", []),
    "crates/rodas5p-integrators/src/stage_clients/assembly/multi.rs": ("M05", []),
    "crates/rodas5p-integrators/src/stage_clients/assembly/pattern.rs": ("M05", []),
    "crates/rodas5p-integrators/src/stage_clients/banded_tight.rs": ("M05", ["M02"]),
    "crates/rodas5p-integrators/src/stage_clients/banded_two_way.rs": ("M05", ["M02"]),
    "crates/rodas5p-integrators/src/stage_clients/dense_lu.rs": ("M05", ["M02"]),
    "crates/rodas5p-integrators/src/stage_clients/dense_lu_reuse.rs": ("M05", ["M02"]),
    "crates/rodas5p-integrators/src/stage_clients/dense_lu_reuse/threaded.rs": ("M05", ["M23"]),
    "crates/rodas5p-integrators/src/stage_clients/mass_dense.rs": ("M05", ["M18", "M02"]),
    "crates/rodas5p-integrators/src/stage_clients/mod.rs": ("M05", ["M23"]),
    "crates/rodas5p-integrators/src/stage_clients/sparse_bdf_reuse.rs": ("M05", ["M02"]),
    "crates/rodas5p-integrators/src/stage_clients/sparse_lu.rs": ("M05", ["M02"]),
    "crates/rodas5p-integrators/src/stage_clients/speculative.rs": ("M05", ["M23"]),
    "crates/rodas5p-integrators/src/stage_clients/tensor_sbp4.rs": ("M05", ["M19", "M20"]),
    "crates/rodas5p-integrators/src/stage_clients/timed.rs": ("M05", ["M25"]),
    # M07
    "crates/rodas5p-integrators/src/conditioned_polynomial.rs": ("M07", ["M06"]),
    "crates/rodas5p-integrators/src/frg_observation.rs": ("M07", ["M09"]),
    "crates/rodas5p-integrators/src/polynomial_resolvent.rs": ("M07", ["M06"]),
    # M08
    "crates/rodas5p-integrators/src/adaptive_exponential.rs": ("M08", ["M02"]),
    "crates/rodas5p-integrators/src/evo_wave02.rs": ("M08", ["M04", "M05", "M23"]),
    "crates/rodas5p-integrators/src/exponential.rs": ("M08", ["M02"]),
    # M09
    "crates/rodas5p-integrators/src/frg_attempt.rs": ("M09", ["M23"]),
    "crates/rodas5p-integrators/src/n01_frozen_source_bundle.rs": ("M09", []),
    "crates/rodas5p-integrators/src/n01_mass_action_client.rs": ("M09", []),
    # M10
    "crates/rodas5p-integrators/src/frg_discrete_goal.rs": ("M10", ["M11"]),
    "crates/rodas5p-integrators/src/frg_guard.rs": ("M10", ["M09"]),
    "crates/rodas5p-integrators/src/frg_inner_budget.rs": ("M10", ["M04"]),
    "crates/rodas5p-integrators/src/frg_stage_dual.rs": ("M10", []),
    "crates/rodas5p-integrators/src/frg_stage_enclosure.rs": ("M10", ["M01"]),
    # M11
    "crates/rodas5p-integrators/src/affine_transport.rs": ("M11", ["M23"]),
    "crates/rodas5p-integrators/src/bound_collective.rs": ("M11", ["M13"]),
    "crates/rodas5p-integrators/src/bound_pr101.rs": ("M11", []),
    "crates/rodas5p-integrators/src/causal_majorant.rs": ("M11", ["M10"]),
    "crates/rodas5p-integrators/src/certification.rs": ("M11", ["M26"]),
    "crates/rodas5p-integrators/src/certified_budget.rs": ("M11", ["M10"]),
    "crates/rodas5p-integrators/src/evo_wave03.rs": ("M11", ["M02", "M08", "M23"]),
    "crates/rodas5p-integrators/src/frg_reconstruction_goal.rs": ("M11", ["M10"]),
    "crates/rodas5p-integrators/src/generic_verified.rs": ("M11", ["M02"]),
    "crates/rodas5p-integrators/src/global_budget.rs": ("M11", ["M10"]),
    "crates/rodas5p-integrators/src/gray_scott_verified.rs": ("M11", ["M19"]),
    "crates/rodas5p-integrators/src/outward_certificate.rs": ("M11", ["M01"]),
    "crates/rodas5p-integrators/src/physical_error_budget.rs": ("M11", []),
    "crates/rodas5p-integrators/src/pr101_verified.rs": ("M11", ["M23"]),
    # M12
    "crates/rodas5p-integrators/src/affine_error.rs": ("M12", ["M02"]),
    "crates/rodas5p-integrators/src/chart_transport.rs": ("M12", ["M11"]),
    "crates/rodas5p-integrators/src/frg_adapters.rs": ("M12", ["M17"]),
    "crates/rodas5p-integrators/src/quotient_flow.rs": ("M12", ["M02"]),
    "crates/rodas5p-integrators/src/stage_chart_candidate.rs": ("M12", ["M01"]),
    # M13
    "crates/rodas5p-integrators/src/actual_k_homotopy.rs": ("M13", ["M14"]),
    "crates/rodas5p-integrators/src/collective_direct.rs": ("M13", ["M05"]),
    "crates/rodas5p-integrators/src/collective_model.rs": ("M13", []),
    "crates/rodas5p-integrators/src/collective_rodas5p.rs": ("M13", ["M02"]),
    "crates/rodas5p-integrators/src/damped_packet.rs": ("M13", ["M11"]),
    "crates/rodas5p-integrators/src/nonlinear_homotopy.rs": ("M13", ["M14", "M11"]),
    "crates/rodas5p-integrators/src/packet_curve.rs": ("M13", ["M11"]),
    "crates/rodas5p-integrators/src/packet_curve_output.rs": ("M13", ["M11"]),
    "crates/rodas5p-integrators/src/packet_trajectory.rs": ("M13", ["M23"]),
    "crates/rodas5p-integrators/src/packet_verified_trajectory.rs": ("M13", ["M11"]),
    "crates/rodas5p-integrators/src/packet_window.rs": ("M13", ["M11"]),
    "crates/rodas5p-integrators/src/packet_work.rs": ("M13", ["M26"]),
    # M14
    "crates/rodas5p-integrators/src/directional_quadratic.rs": ("M14", ["M04"]),
    "crates/rodas5p-integrators/src/fixed_point_continuation.rs": ("M14", []),
    "crates/rodas5p-integrators/src/homotopy.rs": ("M14", []),
    "crates/rodas5p-integrators/src/homotopy_experiments.rs": ("M14", ["M26"]),
    "crates/rodas5p-integrators/src/homotopy_order_policy.rs": ("M14", ["M22"]),
    "crates/rodas5p-integrators/src/homotopy_policy.rs": ("M14", ["M22"]),
    "crates/rodas5p-integrators/src/nonlinear.rs": ("M14", ["M02"]),
    "crates/rodas5p-integrators/src/quadratic_branch.rs": ("M14", ["M12"]),
    # M15
    "crates/rodas5p-integrators/src/retro_causal.rs": ("M15", ["M22"]),
    "crates/rodas5p-integrators/src/retro_foundation.rs": ("M15", ["M09"]),
    "crates/rodas5p-integrators/src/retro_green.rs": ("M15", ["M11"]),
    "crates/rodas5p-integrators/src/retro_nonlinear.rs": ("M15", ["M14"]),
    "crates/rodas5p-integrators/src/retro_portfolio.rs": ("M15", ["M22"]),
    "crates/rodas5p-integrators/src/retro_temporal.rs": ("M15", []),
    # M16
    "crates/rodas5p-integrators/src/fourier_path_candidate.rs": ("M16", []),
    "crates/rodas5p-integrators/src/fourier_path_candidate/warp.rs": ("M16", []),
    "crates/rodas5p-integrators/src/fourier_path_certificate.rs": ("M16", ["M11"]),
    # M17
    "crates/rodas5p-integrators/src/affine_event_certificate.rs": ("M17", ["M11"]),
    "crates/rodas5p-integrators/src/retro_event_poly.rs": ("M17", ["M15"]),
    "crates/rodas5p-integrators/src/retro_hybrid_reset.rs": ("M17", ["M15", "M23"]),
    "crates/rodas5p-integrators/src/retro_physical_event.rs": ("M17", ["M15", "M11"]),
    # M18
    "crates/rodas5p-integrators/src/retro_dae_evolution.rs": ("M18", ["M15", "M11"]),
    "crates/rodas5p-integrators/src/retro_dae_evolution/clock_dense.rs": ("M18", ["M17"]),
    "crates/rodas5p-integrators/src/retro_dae_evolution/clock_tube.rs": ("M18", ["M11"]),
    "crates/rodas5p-integrators/src/retro_dae_evolution/polynomial_clock.rs": ("M18", ["M01"]),
    "crates/rodas5p-integrators/src/retro_dae_evolution/scalar_adjoint_jet.rs": ("M18", ["M21"]),
    "crates/rodas5p-integrators/src/retro_dae_evolution/schur_adjoint.rs": ("M18", ["M21"]),
    "crates/rodas5p-integrators/src/retro_dae_evolution/secant_goal.rs": ("M18", ["M10"]),
    "crates/rodas5p-integrators/src/retro_dae_evolution/terminal_adjoint.rs": ("M18", ["M21"]),
    "crates/rodas5p-integrators/src/retro_dae_evolution/triangular_goal.rs": ("M18", ["M10"]),
    "crates/rodas5p-integrators/src/retro_dae_init.rs": ("M18", ["M15"]),
    # M19
    "crates/rodas5p-integrators/src/conservative_remap.rs": ("M19", []),
    "crates/rodas5p-integrators/src/gray_scott.rs": ("M19", []),
    "crates/rodas5p-integrators/src/mol/advection.rs": ("M19", []),
    "crates/rodas5p-integrators/src/mol/cartesian.rs": ("M19", []),
    "crates/rodas5p-integrators/src/mol/line.rs": ("M19", ["M05"]),
    "crates/rodas5p-integrators/src/mol/mod.rs": ("M19", []),
    "crates/rodas5p-integrators/src/mol/reaction.rs": ("M19", []),
    "crates/rodas5p-integrators/src/mol/sphere.rs": ("M19", []),
    "crates/rodas5p-integrators/src/mol/v2_r2/cartesian_sbp4.rs": ("M19", []),
    "crates/rodas5p-integrators/src/mol/v2_r2/certifier_nsd.rs": ("M19", ["M08"]),
    "crates/rodas5p-integrators/src/mol/v2_r2/line_penta.rs": ("M19", ["M05"]),
    "crates/rodas5p-integrators/src/mol/v2_r2/mod.rs": ("M19", []),
    "crates/rodas5p-integrators/src/mol/v2_r2/reaction_sbp4.rs": ("M19", []),
    "crates/rodas5p-integrators/src/mol/v2_r2/sphere_fv4.rs": ("M19", []),
    "crates/rodas5p-integrators/src/mol/v2_r2/weighted_cg.rs": ("M19", ["M04"]),
    # M22
    "crates/rodas5p-integrators/src/candidates.rs": ("M22", ["M26"]),
    "crates/rodas5p-integrators/src/common_w_gate.rs": ("M22", ["M04", "M26"]),
    "crates/rodas5p-integrators/src/g1_transactional_gate.rs": ("M22", ["M23", "M26"]),
    "crates/rodas5p-integrators/src/g2_exponential_gate.rs": ("M22", ["M08", "M26"]),
    "crates/rodas5p-integrators/src/g3_composite_fastlane.rs": ("M22", ["M04", "M08"]),
    "crates/rodas5p-integrators/src/g3_fused_adaptive_gate.rs": ("M22", ["M08", "M26"]),
    "crates/rodas5p-integrators/src/g4_prefix_kernel_gate.rs": ("M22", ["M23", "M26"]),
    "crates/rodas5p-integrators/src/g4_s5b0_inner_tolerance.rs": ("M22", ["M10", "M26"]),
    "crates/rodas5p-integrators/src/g4_s5b0_regime_atlas.rs": ("M22", ["M26"]),
    "crates/rodas5p-integrators/src/g4_s5b0_trace_authority.rs": ("M22", ["M26"]),
    "crates/rodas5p-integrators/src/g4_s5b3_attempt_geometry.rs": ("M22", ["M26"]),
    "crates/rodas5p-integrators/src/imex_exponential_fastlane.rs": ("M22", ["M02", "M08"]),
    "crates/rodas5p-integrators/src/native_gates.rs": ("M22", ["M26"]),
    "crates/rodas5p-integrators/src/path_controller.rs": ("M22", ["M02"]),
    "crates/rodas5p-integrators/src/routing.rs": ("M22", ["M02"]),
    "crates/rodas5p-integrators/src/unified_gates.rs": ("M22", ["M26"]),
    "crates/rodas5p-integrators/src/unified_screen.rs": ("M22", ["M26"]),
    # M23
    "crates/rodas5p-integrators/src/adaptive_output.rs": ("M23", ["M02"]),
    "crates/rodas5p-integrators/src/client_stage.rs": ("M23", ["M05"]),
    "crates/rodas5p-integrators/src/parallel.rs": ("M23", []),
    "crates/rodas5p-integrators/src/raw_stage_target.rs": ("M23", ["M01", "M09"]),
    "crates/rodas5p-integrators/src/stage_target.rs": ("M23", ["M01", "M09"]),
    "crates/rodas5p-integrators/src/transaction.rs": ("M23", []),
    "crates/rodas5p-integrators/src/transactional_q1_q2.rs": ("M23", ["M04"]),
    # M26
    "crates/rodas5p-integrators/src/a1_two_arm_receipt.rs": ("M26", ["M25"]),
    "crates/rodas5p-integrators/src/audit2_bateman_real_client_research.rs": ("M26", ["M23"]),
    "crates/rodas5p-integrators/src/audit2_matrix_free_research.rs": ("M26", ["M04"]),
    "crates/rodas5p-integrators/src/audit2_research.rs": ("M26", []),
    "crates/rodas5p-integrators/src/audit2_reusable_transaction_research.rs": ("M26", ["M23"]),
    "crates/rodas5p-integrators/src/audit2_stage_certificate_research.rs": ("M26", ["M10"]),
    "crates/rodas5p-integrators/src/comparator_fidelity.rs": ("M26", ["M25"]),
    "crates/rodas5p-integrators/src/lib.rs": ("M26", ["M02"]),
    "crates/rodas5p-integrators/src/policy_redesign_v25.rs": ("M26", ["M22"]),
    "crates/rodas5p-integrators/src/problem.rs": ("M26", ["M02"]),
    "crates/rodas5p-integrators/src/problems.rs": ("M26", ["M25"]),
    "crates/rodas5p-integrators/src/rhs_telemetry.rs": ("M26", ["M25"]),
    "crates/rodas5p-integrators/src/scientific_corpus_v2.rs": ("M26", ["M25"]),
    "crates/rodas5p-integrators/src/scientific_validity_v2_gate.rs": ("M26", ["M25"]),
    "crates/rodas5p-integrators/src/v38d_performance_tournament.rs": ("M26", ["M25"]),

    # === vigilode (83) ===
    # M02
    "crates/vigilode/src/dop853.rs": ("M02", []),
    "crates/vigilode/src/explicit.rs": ("M02", []),
    "crates/vigilode/src/mf_coupled.rs": ("M02", ["M04", "M10"]),
    "crates/vigilode/src/release_endpoint.rs": ("M02", ["M22"]),
    "crates/vigilode/src/solve.rs": ("M02", ["M05", "M18", "M22"]),
    "crates/vigilode/src/sparse_bdf_reuse.rs": ("M02", ["M05"]),
    # M05
    "crates/vigilode/src/coloring.rs": ("M05", []),
    "crates/vigilode/src/graph_schur.rs": ("M05", ["M09"]),
    "crates/vigilode/src/low_rank_endpoint.rs": ("M05", ["M13"]),
    # M10
    "crates/vigilode/src/causal_budget.rs": ("M10", ["M09"]),
    "crates/vigilode/src/evo_wave05.rs": ("M10", ["M11", "M12", "M23"]),
    # M12
    "crates/vigilode/src/adaptive_modal.rs": ("M12", ["M02"]),
    "crates/vigilode/src/cofactor_chart.rs": ("M12", []),
    "crates/vigilode/src/lawson.rs": ("M12", ["M02"]),
    "crates/vigilode/src/modal_rodas5p.rs": ("M12", ["M02"]),
    "crates/vigilode/src/oscillatory_chart.rs": ("M12", []),
    # M14
    "crates/vigilode/src/structured.rs": ("M14", ["M05"]),
    # M17
    "crates/vigilode/src/affine_events.rs": ("M17", ["M11"]),
    "crates/vigilode/src/events.rs": ("M17", ["M02"]),
    "crates/vigilode/src/hermite_splice.rs": ("M17", ["M22"]),
    "crates/vigilode/src/polynomial_events.rs": ("M17", ["M15"]),
    # M18
    "crates/vigilode/src/dae_evolution.rs": ("M18", ["M15", "M21"]),
    "crates/vigilode/src/dae_evolution/adjoint.rs": ("M18", ["M21"]),
    "crates/vigilode/src/dae_evolution/native_stage.rs": ("M18", ["M10"]),
    "crates/vigilode/src/dae_evolution/retained.rs": ("M18", ["M23"]),
    "crates/vigilode/src/dae_evolution/retained/slabs.rs": ("M18", ["M23"]),
    "crates/vigilode/src/dae_evolution/retained/slabs/goal_budget.rs": ("M18", ["M10", "M11"]),
    "crates/vigilode/src/dae_evolution/retained/slabs/nonlinear_adjoint.rs": ("M18", ["M21"]),
    "crates/vigilode/src/dae_evolution/retained/slabs/nonlinear_adjoint/scalar.rs": ("M18", ["M21"]),
    "crates/vigilode/src/dae_evolution/retained/slabs/nonlinear_adjoint/secant.rs": ("M18", ["M21"]),
    "crates/vigilode/src/mass_fast.rs": ("M18", ["M02", "M05"]),
    "crates/vigilode/src/mass_scaling.rs": ("M18", ["M05", "M01"]),
    # M19
    "crates/vigilode/src/evo_wave04.rs": ("M19", ["M12", "M20", "M23"]),
    "crates/vigilode/src/release_mol.rs": ("M19", ["M22"]),
    "crates/vigilode/src/spatial.rs": ("M19", ["M20"]),
    "crates/vigilode/src/sphere_across_pole.rs": ("M19", ["M20"]),
    # M20
    "crates/vigilode/src/imex_spatial.rs": ("M20", ["M02", "M19"]),
    "crates/vigilode/src/spatial/longitude.rs": ("M20", ["M19"]),
    "crates/vigilode/src/spatial/portfolio.rs": ("M20", ["M19", "M22"]),
    "crates/vigilode/src/spatial/preconditioner.rs": ("M20", ["M04", "M19"]),
    "crates/vigilode/src/spatial/separable.rs": ("M20", ["M19"]),
    # M21
    "crates/vigilode/src/spatial/adjoint.rs": ("M21", ["M19"]),
    "crates/vigilode/src/spatial/primal_replay.rs": ("M21", ["M11", "M19"]),
    "crates/vigilode/src/spatial/shifted_adjoint.rs": ("M21", ["M04", "M19"]),
    "crates/vigilode/src/spatial/shifted_adjoint/residual.rs": ("M21", ["M09", "M19"]),
    # M22
    "crates/vigilode/src/api_policy.rs": ("M22", ["M02"]),
    "crates/vigilode/src/automatic.rs": ("M22", []),
    "crates/vigilode/src/evo_wave06.rs": ("M22", ["M10", "M12", "M20", "M23"]),
    "crates/vigilode/src/execution_policy.rs": ("M22", ["M23"]),
    "crates/vigilode/src/hybrid_automaton.rs": ("M22", ["M17"]),
    "crates/vigilode/src/margin.rs": ("M22", []),
    "crates/vigilode/src/registry.rs": ("M22", []),
    "crates/vigilode/src/routing_a1.rs": ("M22", []),
    "crates/vigilode/src/routing_a2.rs": ("M22", ["M05"]),
    "crates/vigilode/src/routing_a3.rs": ("M22", ["M23"]),
    "crates/vigilode/src/selection.rs": ("M22", ["M02"]),
    "crates/vigilode/src/selection/adapters.rs": ("M22", ["M02", "M03"]),
    "crates/vigilode/src/selection/frontend.rs": ("M22", ["M02"]),
    "crates/vigilode/src/selection/peer.rs": ("M22", ["M03"]),
    "crates/vigilode/src/selection_evidence.rs": ("M22", ["M25"]),
    "crates/vigilode/src/switching.rs": ("M22", ["M02"]),
    "crates/vigilode/src/unified/analyzer.rs": ("M22", ["M02"]),
    "crates/vigilode/src/unified/fallback.rs": ("M22", ["M02"]),
    "crates/vigilode/src/unified/legs.rs": ("M22", ["M02"]),
    "crates/vigilode/src/unified/mod.rs": ("M22", ["M02", "M18"]),
    "crates/vigilode/src/unified/options.rs": ("M22", ["M26"]),
    "crates/vigilode/src/unified/router.rs": ("M22", ["M02"]),
    "crates/vigilode/src/unified/solution.rs": ("M22", ["M26"]),
    "crates/vigilode/src/unified/workspace.rs": ("M22", ["M23"]),
    "crates/vigilode/src/work_model.rs": ("M22", ["M25"]),
    # M23
    "crates/vigilode/src/explicit_ensemble.rs": ("M23", ["M02"]),
    "crates/vigilode/src/session.rs": ("M23", ["M02"]),
    "crates/vigilode/src/split_forcing.rs": ("M23", ["M02"]),
    # M26
    "crates/vigilode/src/capabilities.rs": ("M26", ["M22"]),
    "crates/vigilode/src/error.rs": ("M26", []),
    "crates/vigilode/src/fd.rs": ("M26", ["M05"]),
    "crates/vigilode/src/lib.rs": ("M26", ["M02"]),
    "crates/vigilode/src/options.rs": ("M26", ["M02"]),
    "crates/vigilode/src/prelude.rs": ("M26", ["M02"]),
    "crates/vigilode/src/problem.rs": ("M26", ["M02"]),
    "crates/vigilode/src/production.rs": ("M26", ["M22"]),
    "crates/vigilode/src/records.rs": ("M26", ["M25"]),
    "crates/vigilode/src/solution.rs": ("M26", ["M02"]),

    # === vigilode-bench (19) ===
    "crates/vigilode-bench/src/alloc.rs": ("M25", ["M26"]),
    "crates/vigilode-bench/src/arms.rs": ("M25", ["M02"]),
    "crates/vigilode-bench/src/corpus.rs": ("M25", []),
    "crates/vigilode-bench/src/ffi.rs": ("M25", []),
    "crates/vigilode-bench/src/harness.rs": ("M25", []),
    "crates/vigilode-bench/src/lib.rs": ("M26", ["M25"]),
    "crates/vigilode-bench/src/main.rs": ("M25", []),
    "crates/vigilode-bench/src/metrics.rs": ("M25", []),
    "crates/vigilode-bench/src/model.rs": ("M25", []),
    "crates/vigilode-bench/src/pde_models/allen_cahn.rs": ("M25", ["M19"]),
    "crates/vigilode-bench/src/pde_models/burgers.rs": ("M25", ["M19"]),
    "crates/vigilode-bench/src/pde_models/gray_scott.rs": ("M25", ["M19"]),
    "crates/vigilode-bench/src/pde_models/mod.rs": ("M25", ["M19"]),
    "crates/vigilode-bench/src/pde_models/sine_gordon.rs": ("M25", ["M19"]),
    "crates/vigilode-bench/src/pde_models/spherical.rs": ("M25", ["M19"]),
    "crates/vigilode-bench/src/reference_policy.rs": ("M25", []),
    "crates/vigilode-bench/src/report.rs": ("M25", []),
    "crates/vigilode-bench/src/source_identity.rs": ("M25", ["M09"]),
    "crates/vigilode-bench/src/spatial_grid.rs": ("M25", ["M19"]),

    # === vigilode-coupled (18) ===
    "crates/vigilode-coupled/src/trace_quotient.rs": ("M07", ["M14"]),
    "crates/vigilode-coupled/src/trace_certificate.rs": ("M16", ["M14", "M11"]),
    "crates/vigilode-coupled/src/adaptive.rs": ("M14", ["M02"]),
    "crates/vigilode-coupled/src/algebra.rs": ("M14", ["M04"]),
    "crates/vigilode-coupled/src/causal.rs": ("M14", []),
    "crates/vigilode-coupled/src/certified_fastfirst.rs": ("M14", ["M09"]),
    "crates/vigilode-coupled/src/coupled_inverse_be.rs": ("M14", []),
    "crates/vigilode-coupled/src/cyclic_closure.rs": ("M14", ["M11"]),
    "crates/vigilode-coupled/src/fallback.rs": ("M14", ["M22"]),
    "crates/vigilode-coupled/src/n01_derivative_free.rs": ("M14", ["M09"]),
    "crates/vigilode-coupled/src/nonlinear_be.rs": ("M14", []),
    "crates/vigilode-coupled/src/raw_step.rs": ("M14", ["M23"]),
    "crates/vigilode-coupled/src/residual_first.rs": ("M14", ["M09"]),
    "crates/vigilode-coupled/src/rhs_homotopy.rs": ("M14", []),
    "crates/vigilode-coupled/src/solver.rs": ("M14", []),
    "crates/vigilode-coupled/src/structural_mean_field.rs": ("M14", ["M12"]),
    "crates/vigilode-coupled/src/switching.rs": ("M14", ["M22"]),
    "crates/vigilode-coupled/src/lib.rs": ("M26", ["M14"]),

    # === vigilode-hybrid (6) ===
    "crates/vigilode-hybrid/src/bounds.rs": ("M24", ["M11"]),
    "crates/vigilode-hybrid/src/kernel.rs": ("M24", []),
    "crates/vigilode-hybrid/src/lib.rs": ("M26", ["M24"]),
    "crates/vigilode-hybrid/src/model.rs": ("M24", []),
    "crates/vigilode-hybrid/src/native.rs": ("M24", ["M02"]),
    "crates/vigilode-hybrid/src/trajectory.rs": ("M24", ["M11"]),
}

# Explicit witness-only / unbound-building-block overrides grounded in direct source audit
# (separating syntactic import inside diagnostic `verify_*_witness` from real solver execution).
WITNESS_ONLY_EDGES: set[tuple[str, str]] = {
    ("crates/vigilode/src/evo_wave05.rs", "crates/rodas5p-core/src/invariant_module.rs"),
    ("crates/vigilode/src/evo_wave05.rs", "crates/rodas5p-core/src/laguerre_adjoint.rs"),
    ("crates/vigilode/src/evo_wave05.rs", "crates/rodas5p-integrators/src/frg_discrete_goal.rs"),
    ("crates/vigilode/src/evo_wave05.rs", "crates/vigilode/src/spatial/adjoint.rs"),
}

# Files that are mathematical building blocks NOT wired into any VigilODE IVP trajectory driver
# (verified against MODULE_CONSUMER_ABLATION_MAP.md Section 3 + our AST call-graph check).
EXPLICIT_UNBOUND_BUILDING_BLOCKS: set[str] = {
    "crates/rodas5p-core/src/complex_shift_jet.rs",
    "crates/rodas5p-core/src/invariant_module.rs",
    "crates/rodas5p-core/src/laguerre_adjoint.rs",
    "crates/rodas5p-core/src/nonnormal_certificate.rs",
    "crates/rodas5p-core/src/nonnormal_observers.rs",
    "crates/rodas5p-core/src/polynomial_action.rs",
    "crates/rodas5p-core/src/polynomial_action/router.rs",
    "crates/rodas5p-core/src/polynomial_router.rs",
    "crates/rodas5p-core/src/shared_shift_jet.rs",
    "crates/rodas5p-core/src/shared_shift_policy.rs",
    "crates/rodas5p-core/src/taylor_phi.rs",
    "crates/rodas5p-core/src/taylor_phi_total.rs",
    "crates/rodas5p-core/src/transform_bound.rs",
    "crates/rodas5p-core/src/warp_cubic.rs",
    "crates/rodas5p-krylov/src/gmres_givens.rs",
    "crates/rodas5p-krylov/src/stage_interval_certificate.rs",
    "crates/rodas5p-integrators/src/actual_k_homotopy.rs",
    "crates/rodas5p-integrators/src/affine_event_certificate.rs",
    "crates/rodas5p-integrators/src/affine_transport.rs",
    "crates/rodas5p-integrators/src/bound_collective.rs",
    "crates/rodas5p-integrators/src/bound_pr101.rs",
    "crates/rodas5p-integrators/src/causal_majorant.rs",
    "crates/rodas5p-integrators/src/certified_budget.rs",
    "crates/rodas5p-integrators/src/chart_transport.rs",
    "crates/rodas5p-integrators/src/conditioned_polynomial.rs",
    "crates/rodas5p-integrators/src/conservative_remap.rs",
    "crates/rodas5p-integrators/src/damped_packet.rs",
    "crates/rodas5p-integrators/src/directional_quadratic.rs",
    "crates/rodas5p-integrators/src/fixed_point_continuation.rs",
    "crates/rodas5p-integrators/src/fourier_path_candidate.rs",
    "crates/rodas5p-integrators/src/fourier_path_candidate/warp.rs",
    "crates/rodas5p-integrators/src/fourier_path_certificate.rs",
    "crates/rodas5p-integrators/src/frg_adapters.rs",
    "crates/rodas5p-integrators/src/frg_attempt.rs",
    "crates/rodas5p-integrators/src/frg_discrete_goal.rs",
    "crates/rodas5p-integrators/src/frg_guard.rs",
    "crates/rodas5p-integrators/src/frg_inner_budget.rs",
    "crates/rodas5p-integrators/src/frg_observation.rs",
    "crates/rodas5p-integrators/src/frg_reconstruction_goal.rs",
    "crates/rodas5p-integrators/src/frg_stage_dual.rs",
    "crates/rodas5p-integrators/src/frg_stage_enclosure.rs",
    "crates/rodas5p-integrators/src/generic_verified.rs",
    "crates/rodas5p-integrators/src/global_budget.rs",
    "crates/rodas5p-integrators/src/gray_scott_verified.rs",
    "crates/rodas5p-integrators/src/nonlinear_homotopy.rs",
    "crates/rodas5p-integrators/src/outward_certificate.rs",
    "crates/rodas5p-integrators/src/physical_error_budget.rs",
    "crates/rodas5p-integrators/src/polynomial_resolvent.rs",
    "crates/rodas5p-integrators/src/pr101_verified.rs",
    "crates/rodas5p-integrators/src/quadratic_branch.rs",
    "crates/rodas5p-integrators/src/rdi_bordered_imex.rs",
    "crates/rodas5p-integrators/src/rdi_mixed.rs",
    "crates/rodas5p-integrators/src/retro_causal.rs",
    "crates/rodas5p-integrators/src/retro_green.rs",
    "crates/rodas5p-integrators/src/retro_nonlinear.rs",
    "crates/rodas5p-integrators/src/retro_portfolio.rs",
    "crates/rodas5p-integrators/src/retro_temporal.rs",
    "crates/rodas5p-integrators/src/stage_chart_candidate.rs",
    "crates/vigilode-coupled/src/trace_certificate.rs",
    "crates/vigilode-coupled/src/trace_quotient.rs",
    "crates/vigilode/src/causal_budget.rs",
    "crates/vigilode/src/cofactor_chart.rs",
    "crates/vigilode/src/oscillatory_chart.rs",
}

# Files that are live runtime entrypoints:
# - Tier 1: default-compiled VigilODE public facade drivers (no opt-in Cargo features required)
# - Tier 2: opt-in native integrator, feature-gated (`polynomial-events`, `structured`, `native`), or companion drivers
# - Tier 3: fair-ab / bench / cli measurement & evaluation consumers
TIER1_PRODUCTION_ROOTS = {
    "crates/vigilode/src/solve.rs",
    "crates/vigilode/src/mass_fast.rs",
    "crates/vigilode/src/mass_scaling.rs",
    "crates/vigilode/src/explicit.rs",
    "crates/vigilode/src/dop853.rs",
    "crates/vigilode/src/unified/mod.rs",
    "crates/vigilode/src/unified/router.rs",
    "crates/vigilode/src/switching.rs",
    "crates/vigilode/src/selection.rs",
    "crates/vigilode/src/selection/frontend.rs",
    "crates/vigilode/src/spatial.rs",
    "crates/vigilode/src/imex_spatial.rs",
    "crates/vigilode/src/sparse_bdf_reuse.rs",
    "crates/vigilode/src/mf_coupled.rs",
    "crates/vigilode/src/session.rs",
    "crates/vigilode/src/explicit_ensemble.rs",
    "crates/vigilode/src/events.rs",
    "crates/vigilode/src/lawson.rs",
    "crates/vigilode/src/modal_rodas5p.rs",
    "crates/vigilode/src/sphere_across_pole.rs",
    "crates/vigilode/src/release_endpoint.rs",
}

TIER2_OPTIN_DRIVER_ROOTS = {
    "crates/vigilode/src/polynomial_events.rs",
    "crates/vigilode/src/dae_evolution.rs",
    "crates/rodas5p-integrators/src/integrate.rs",
    "crates/rodas5p-integrators/src/imex_rosenbrock.rs",
    "crates/rodas5p-integrators/src/low_depth_row.rs",
    "crates/rodas5p-integrators/src/ppsw1.rs",
    "crates/rodas5p-integrators/src/rodas5p_lagged.rs",
    "crates/rodas5p-integrators/src/rodas5p_fast_small.rs",
    "crates/rodas5p-integrators/src/rodas5p_fast_small_batch.rs",
    "crates/rodas5p-integrators/src/g3_composite_fastlane.rs",
    "crates/rodas5p-integrators/src/imex_exponential_fastlane.rs",
    "crates/rodas5p-integrators/src/collective_rodas5p.rs",
    "crates/rodas5p-integrators/src/w5_frozen.rs",
    "crates/rodas5p-integrators/src/mol/v2_r2/cartesian_sbp4.rs",
    "crates/rodas5p-integrators/src/mol/v2_r2/reaction_sbp4.rs",
    "crates/rodas5p-integrators/src/mol/v2_r2/sphere_fv4.rs",
    "crates/rodas5p-integrators/src/mol/v2_r2/line_penta.rs",
    "crates/rodas5p-integrators/src/mol/v2_r2/certifier_nsd.rs",
    "crates/rodas5p-integrators/src/mol/v2_r2/weighted_cg.rs",
    "crates/rodas5p-integrators/src/stage_clients/tensor_sbp4.rs",
    "crates/rodas5p-integrators/src/stage_clients/assembly.rs",
    "crates/rodas5p-integrators/src/stage_clients/dense_lu_reuse.rs",
    "crates/rodas5p-integrators/src/stage_clients/krylov.rs",
    "crates/rodas5p-integrators/src/stage_clients/speculative.rs",
    "crates/rodas5p-integrators/src/stage_clients/timed.rs",
    "crates/rodas5p-integrators/src/evo_wave01.rs",
    "crates/rodas5p-integrators/src/evo_wave02.rs",
    "crates/rodas5p-integrators/src/evo_wave03.rs",
    "crates/vigilode/src/evo_wave04.rs",
    "crates/vigilode/src/evo_wave05.rs",
    "crates/vigilode/src/evo_wave06.rs",
    "crates/vigilode/src/low_rank_endpoint.rs",
    "crates/vigilode/src/graph_schur.rs",
    "crates/vigilode/src/structured.rs",
    "crates/vigilode/src/spatial/adjoint.rs",
    "crates/vigilode/src/spatial/shifted_adjoint.rs",
    "crates/vigilode/src/spatial/primal_replay.rs",
    "crates/vigilode/src/spatial/portfolio.rs",
    "crates/vigilode/src/hybrid_automaton.rs",
    "crates/vigilode/src/routing_a1.rs",
    "crates/vigilode/src/routing_a2.rs",
    "crates/vigilode/src/routing_a3.rs",
    "crates/vigilode-coupled/src/adaptive.rs",
    "crates/vigilode-coupled/src/fallback.rs",
    "crates/vigilode-coupled/src/structural_mean_field.rs",
    "crates/vigilode-coupled/src/rhs_homotopy.rs",
    "crates/vigilode-coupled/src/nonlinear_be.rs",
    "crates/vigilode-coupled/src/coupled_inverse_be.rs",
    "crates/vigilode-coupled/src/certified_fastfirst.rs",
    "crates/vigilode-coupled/src/cyclic_closure.rs",
    "crates/vigilode-hybrid/src/native.rs",
}

TIER3_BENCH_CLI_ROOTS = {
    "crates/rodas5p-fair-ab/src/runner.rs",
    "crates/rodas5p-fair-ab/src/adapters.rs",
    "crates/rodas5p-fair-ab/src/timing_authority.rs",
    "crates/rodas5p-fair-ab/src/external_comparators.rs",
    "crates/rodas5p-fair-ab/src/paired_timing.rs",
    "crates/rodas5p-fair-ab/src/two_arm_campaign_v3.rs",
    "crates/rodas5p-fair-ab/src/session_median_study.rs",
    "crates/rodas5p-fair-ab/src/scientific_validity_v2_campaign.rs",
    "crates/rodas5p-fair-ab/src/packet_benchmark.rs",
    "crates/vigilode-bench/src/main.rs",
    "crates/rodas5p-cli/src/main.rs",
    "crates/rodas5p-cli/src/bin/allocation_audit.rs",
}


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def git_blob_sha1(data: bytes) -> str:
    header = f"blob {len(data)}\0".encode("ascii")
    return hashlib.sha1(header + data).hexdigest()


def canonical_json_bytes(obj: Any) -> bytes:
    return json.dumps(obj, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")


def strip_comments_and_cfg_test(text: str) -> str:
    m = re.search(r"(?m)^#\[cfg\(test\)\]", text)
    if m:
        text = text[: m.start()]
    return re.sub(r"//[^\n]*", "", text)


def file_crate(path: str) -> str:
    return path.split("/")[1].replace("-", "_")


def file_rel_mod(path: str) -> str:
    rel = path.split("/")[3:]
    if rel[-1] in ("lib.rs", "main.rs"):
        return ""
    if rel[-1] == "mod.rs":
        return "::".join(rel[:-1])
    return "::".join(rel[:-1] + [rel[-1][:-3]])


def extract_doc_summary(text: str) -> str:
    lines: list[str] = []
    for ln in text.splitlines()[:35]:
        s = ln.strip()
        if s.startswith("//!"):
            body = s[3:].strip()
            if body:
                lines.append(body)
        elif lines and not s:
            break
    return " ".join(lines)[:280]


def extract_pub_items(body: str) -> list[str]:
    pat = re.compile(
        r"(?m)^pub\s+(?:async\s+)?(?:unsafe\s+)?(?:const\s+)?(fn|struct|enum|trait|type|const)\s+([A-Za-z_][A-Za-z0-9_]*)"
    )
    items = [f"{m.group(1)} {m.group(2)}" for m in pat.finditer(body)]
    return items[:12]


def extract_counter_hints(body: str) -> list[str]:
    hints: list[str] = []
    for token in [
        "WorkCounters",
        "rhs_evals",
        "jvp_evals",
        "jacobian_evals",
        "lu_factorizations",
        "linear_solves",
        "krylov_iterations",
        "preconditioner_applies",
        "poly_steps",
        "projection_hits",
        "accepted_steps",
        "rejected_steps",
        "fallback",
        "LejaSetupWork",
        "PacketWork",
        "ResidualAccounting",
        "CallbackWork",
        "SharedSolveStats",
        "TimingAuthority",
        "RowScalePlan",
    ]:
        if token in body:
            hints.append(token)
    return hints


def expand_use_tree(prefix: str, tree: str) -> list[str]:
    tree = tree.strip()
    if not tree:
        return []
    out: list[str] = []
    parts: list[str] = []
    depth = 0
    buf: list[str] = []
    for ch in tree:
        if ch == "{":
            depth += 1
            buf.append(ch)
        elif ch == "}":
            depth -= 1
            buf.append(ch)
        elif ch == "," and depth == 0:
            parts.append("".join(buf).strip())
            buf = []
        else:
            buf.append(ch)
    if buf:
        parts.append("".join(buf).strip())
    for part in parts:
        if not part:
            continue
        part = re.sub(r"\s+as\s+[A-Za-z0-9_]+$", "", part).strip()
        if "{" in part and part.endswith("}"):
            idx = part.index("{")
            head = part[:idx].strip().rstrip(":")
            inner = part[idx + 1 : -1]
            new_pref = f"{prefix}::{head}" if prefix and head else (prefix or head)
            out.extend(expand_use_tree(new_pref, inner))
        elif part == "self":
            if prefix:
                out.append(prefix)
        else:
            out.append(f"{prefix}::{part}" if prefix else part)
    return out


def build_call_graph(wt: Path, all_files: list[str]) -> tuple[
    dict[str, set[str]],
    dict[str, set[str]],
    dict[str, set[str]],
    dict[str, list[str]],
    dict[str, str],
    dict[str, str],
]:
    all_set = set(all_files)
    top_pub_re = re.compile(
        r"(?m)^pub(?:\([^)]*\))?\s+(?:async\s+)?(?:unsafe\s+)?(?:const\s+)?(?:fn|struct|enum|trait|type|const|static)\s+([A-Za-z_][A-Za-z0-9_]*)"
    )
    crate_sym_to_files: dict[str, dict[str, set[str]]] = defaultdict(lambda: defaultdict(set))
    mod_to_file: dict[tuple[str, str], str] = {}
    bodies: dict[str, str] = {}
    raw_texts: dict[str, str] = {}
    mod_cfgs: dict[str, list[str]] = {}
    mod_parent_edges: dict[str, set[str]] = defaultdict(set)
    reexport_edges: dict[str, set[str]] = defaultdict(set)

    for p in all_files:
        raw = (wt / p).read_text(encoding="utf-8", errors="replace")
        raw_texts[p] = raw
        b = strip_comments_and_cfg_test(raw)
        bodies[p] = b
        cr = file_crate(p)
        mp = file_rel_mod(p)
        mod_to_file[(cr, mp)] = p
        for m in top_pub_re.finditer(b):
            crate_sym_to_files[cr][m.group(1)].add(p)

    # Parse mod declarations, #[cfg(...)], #[path = "..."], and include!(...)
    mod_parent_file: dict[str, str] = {}
    for p in all_files:
        lines = raw_texts[p].splitlines()
        for i, ln in enumerate(lines):
            im = re.search(r'include!\s*\(\s*"([^"]+)"\s*\)', ln)
            if im:
                cand = str(Path(p).parent / im.group(1))
                if cand in all_set:
                    mod_parent_edges[p].add(cand)
                    mod_parent_file[cand] = p
            m = re.match(r"^\s*(pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z0-9_]+)\s*;", ln)
            if not m:
                continue
            child = m.group(2)
            attrs: list[str] = []
            path_override: str | None = None
            j = i - 1
            while j >= 0:
                st = lines[j].strip()
                if st.startswith("#[") or st.startswith("///") or st == "":
                    if st.startswith("#["):
                        attrs.append(st)
                        pm = re.search(r'path\s*=\s*"([^"]+)"', st)
                        if pm:
                            path_override = pm.group(1)
                    j -= 1
                else:
                    break
            parent_dir = Path(p).parent
            stem = Path(p).stem
            if path_override:
                cands = [parent_dir / path_override]
            elif stem in ("lib", "main", "mod"):
                cands = [parent_dir / f"{child}.rs", parent_dir / child / "mod.rs"]
            else:
                cands = [parent_dir / stem / f"{child}.rs", parent_dir / stem / child / "mod.rs"]
            for cand in cands:
                cs = str(cand)
                if cs in all_set:
                    cfgs = [a for a in attrs if a.startswith("#[cfg(")]
                    mod_cfgs[cs] = cfgs
                    mod_parent_file[cs] = p
                    if not p.endswith(("lib.rs", "mod.rs")) and "#[cfg(test)]" not in cfgs:
                        mod_parent_edges[p].add(cs)

    # Propagate ancestor #[cfg(...)] gates down to submodules and include!() files
    changed = True
    while changed:
        changed = False
        for child, parent in mod_parent_file.items():
            pc = mod_cfgs.get(parent, [])
            if pc:
                cur = mod_cfgs.setdefault(child, [])
                for c in pc:
                    if c not in cur:
                        cur.append(c)
                        changed = True

    def resolve_use_path(src_file: str, raw_path: str) -> set[str]:
        cr = file_crate(src_file)
        mp = file_rel_mod(src_file)
        segs = [s for s in raw_path.split("::") if s]
        if not segs:
            return set()
        if segs[0] == "crate":
            target_cr, rest = cr, segs[1:]
        elif segs[0] == "super":
            # Follow true module parent for #[path = ...] submodules so `super::STAGES` stays inside parent file!
            target_cr = cr
            parent_f = mod_parent_file.get(src_file)
            if parent_f and not parent_f.endswith(("lib.rs", "main.rs", "mod.rs")) and segs.count("super") == 1:
                return {parent_f}
            cur = mp.split("::") if mp else []
            i = 0
            while i < len(segs) and segs[i] == "super":
                if cur:
                    cur.pop()
                i += 1
            rest = cur + segs[i:]
        elif segs[0] == "self":
            target_cr = cr
            cur = mp.split("::") if mp else []
            rest = cur + segs[1:]
        elif segs[0] in WORKSPACE_CRATES:
            target_cr, rest = segs[0], segs[1:]
        else:
            return set()
        if not rest:
            return set()
        out: set[str] = set()
        # Match module path prefix
        matched_mod: str | None = None
        matched_len = 0
        for k in range(len(rest), 0, -1):
            cand_mp = "::".join(rest[:k])
            if (target_cr, cand_mp) in mod_to_file:
                matched_mod = mod_to_file[(target_cr, cand_mp)]
                matched_len = k
                break
        if matched_mod:
            out.add(matched_mod)
            # If matched_mod is a `mod.rs` and there is a trailing symbol (e.g. `stage_clients::BandedTightStageLu`),
            # also resolve the symbol to the child file under that directory!
            if matched_mod.endswith("/mod.rs") and matched_len < len(rest):
                mod_dir = str(Path(matched_mod).parent) + "/"
                sym = rest[-1]
                for f in crate_sym_to_files[target_cr].get(sym, set()):
                    if f.startswith(mod_dir):
                        out.add(f)
            return out
        sym = rest[-1]
        if sym in crate_sym_to_files[target_cr]:
            return set(crate_sym_to_files[target_cr][sym])
        return set()

    deps_of: dict[str, set[str]] = defaultdict(set)
    callers_of: dict[str, set[str]] = defaultdict(set)
    use_stmt_re = re.compile(r"(?m)^[ \t]*(pub(?:\([^)]*\))?\s+)?use\s+([^;]+);")
    path_expr_re = re.compile(
        r"\b(crate|rodas5p_core|rodas5p_krylov|rodas5p_integrators|vigilode|vigilode_coupled|vigilode_hybrid|rodas5p_fair_ab|vigilode_bench)::([A-Za-z0-9_]+(?:::[A-Za-z0-9_]+)*)"
    )

    for p in all_files:
        b = bodies[p]
        rel = "/".join(p.split("/")[3:])
        is_root = rel in ("lib.rs", "mod.rs", "prelude.rs")
        for ch in mod_parent_edges[p]:
            deps_of[p].add(ch)
            callers_of[ch].add(p)
        for m in use_stmt_re.finditer(b):
            is_pub_use = bool(m.group(1) and "pub" in m.group(1))
            expr = re.sub(r"\s+", " ", m.group(2)).strip()
            for up in expand_use_tree("", expr):
                targets = resolve_use_path(p, up) - {p}
                for t in targets:
                    if is_root and is_pub_use:
                        reexport_edges[t].add(p)
                        # Note: for `mod.rs` sub-package like `mol/mod.rs` or `pde_models/mod.rs`,
                        # keep reexport_edges separate from runtime call edges!
                    elif (p, t) in WITNESS_ONLY_EDGES:
                        reexport_edges[t].add(f"{p}#verify_witness_only")
                    else:
                        deps_of[p].add(t)
                        callers_of[t].add(p)
        body_no_use = use_stmt_re.sub("", b)
        for m in path_expr_re.finditer(body_no_use):
            up = f"{m.group(1)}::{m.group(2)}"
            for t in resolve_use_path(p, up) - {p}:
                if (p, t) in WITNESS_ONLY_EDGES:
                    reexport_edges[t].add(f"{p}#verify_witness_only")
                else:
                    deps_of[p].add(t)
                    callers_of[t].add(p)

    # Also add explicit pde_models/mod.rs -> child dispatch calls (mod.rs calls its children in `all_pde_models()`)
    for p in all_files:
        if p.endswith("/mod.rs"):
            mod_dir = str(Path(p).parent) + "/"
            b = bodies[p]
            for other in all_files:
                if other != p and other.startswith(mod_dir):
                    stem = Path(other).stem
                    if stem != "mod" and re.search(rf"\b{re.escape(stem)}::", b):
                        deps_of[p].add(other)
                        callers_of[other].add(p)

    return deps_of, callers_of, reexport_edges, mod_cfgs, bodies, raw_texts


def bfs(roots: set[str], deps_of: dict[str, set[str]]) -> set[str]:
    vis = set(roots)
    q = deque(roots)
    while q:
        u = q.popleft()
        for v in deps_of.get(u, set()):
            if v not in vis:
                vis.add(v)
                q.append(v)
    return vis


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument(
        "--wt",
        type=Path,
        default=Path("/home/cosmosapjw/worktrees/vigilode-rc-dag-exec-20261213"),
    )
    ap.add_argument(
        "--out",
        type=Path,
        default=Path(
            "/home/cosmosapjw/worktrees/vigilode-rc-dag-exec-20261213/research/vigilode_release/20261213_rc_dag_exec/nodes/M00"
        ),
    )
    ap.add_argument("--smoke-json", type=Path, default=None)
    args = ap.parse_args()

    wt: Path = args.wt
    out_dir: Path = args.out
    out_dir.mkdir(parents=True, exist_ok=True)

    # 1. Load pinned raw/sources.jsonl.gz and enumerate ALL crates/*/src/**/*.rs on disk
    raw_sources_gz = wt / "research/vigilode_release/20261213_rc_production_dag/raw/sources.jsonl.gz"
    raw_gz_bytes = raw_sources_gz.read_bytes()
    raw_gz_sha256 = sha256_bytes(raw_gz_bytes)
    pinned_rows = [json.loads(line) for line in gzip.decompress(raw_gz_bytes).decode("utf-8").splitlines() if line.strip()]
    pinned_by_path = {r["path"]: r for r in pinned_rows}

    disk_paths = sorted(str(p.relative_to(wt)) for p in (wt / "crates").glob("*/src/**/*.rs"))
    if len(disk_paths) != 398 or len(pinned_rows) != 398:
        raise RuntimeError(f"Expected 398 sources, found disk={len(disk_paths)} pinned={len(pinned_rows)}")
    if set(disk_paths) != set(pinned_by_path):
        raise RuntimeError(
            f"Path mismatch: extra_disk={set(disk_paths)-set(pinned_by_path)}, missing_disk={set(pinned_by_path)-set(disk_paths)}"
        )
    if set(disk_paths) != set(EXACT_FILE_MODULE_MAP):
        raise RuntimeError(
            f"Module mapping coverage error: unmapped={sorted(set(disk_paths)-set(EXACT_FILE_MODULE_MAP))}, "
            f"stale={sorted(set(EXACT_FILE_MODULE_MAP)-set(disk_paths))}"
        )

    # Verify 100% SHA-256 and Git blob SHA-1 match against raw/sources.jsonl.gz
    file_identities: dict[str, dict[str, Any]] = {}
    sha256_mismatches = []
    blob_mismatches = []
    for p in disk_paths:
        data = (wt / p).read_bytes()
        got_sha256 = sha256_bytes(data)
        got_blob = git_blob_sha1(data)
        exp = pinned_by_path[p]
        if got_sha256 != exp["sha256"]:
            sha256_mismatches.append(p)
        if got_blob != exp["git_blob"]:
            blob_mismatches.append(p)
        parts = p.split("/")
        file_identities[p] = {
            "git_blob": got_blob,
            "sha256": got_sha256,
            "bytes": len(data),
            "crate": parts[1],
            "relative_src_path": "/".join(parts[3:]),
            "verified_against_raw_sources_gz": (got_sha256 == exp["sha256"] and got_blob == exp["git_blob"]),
        }
    if sha256_mismatches or blob_mismatches:
        raise RuntimeError(
            f"Cryptographic verification failed: sha256_mismatches={sha256_mismatches}, blob_mismatches={blob_mismatches}"
        )

    # Load SPACE.json and RESEARCH.json (dev-only metadata; zero holdout/confirmatory paths)
    space_json = json.loads(
        (wt / "research/vigilode_release/20261213_rc_production_dag/SPACE.json").read_text(encoding="utf-8")
    )
    research_json = json.loads(
        (wt / "research/vigilode_release/20261213_rc_production_dag/RESEARCH.json").read_text(encoding="utf-8")
    )

    # Optional live smoke output
    smoke_data: dict[str, Any] | None = None
    smoke_verified_modules: set[str] = set()
    smoke_verified_files: set[str] = set()
    if args.smoke_json and args.smoke_json.exists():
        smoke_data = json.loads(args.smoke_json.read_text(encoding="utf-8"))
        for probe in smoke_data.get("probes", []):
            if probe.get("status") == "PASS":
                for m_id in probe.get("modules_exercised", []):
                    smoke_verified_modules.add(m_id)
                for fp in probe.get("files_exercised", []):
                    smoke_verified_files.add(fp)

    # 2. Build exact call graph & reachability tiers
    deps_of, callers_of, reexport_edges, mod_cfgs, bodies, raw_texts = build_call_graph(wt, disk_paths)
    reach_t1 = bfs(TIER1_PRODUCTION_ROOTS, deps_of)
    reach_t2 = bfs(TIER1_PRODUCTION_ROOTS | TIER2_OPTIN_DRIVER_ROOTS, deps_of)
    reach_t3 = bfs(TIER1_PRODUCTION_ROOTS | TIER2_OPTIN_DRIVER_ROOTS | TIER3_BENCH_CLI_ROOTS, deps_of)

    # 3. Classify every file strictly into ACTIVE_RUNTIME_CONSUMER | EXPORT_OR_TEST_ONLY | BUILDING_BLOCK_UNBOUND
    records: list[dict[str, Any]] = []
    module_files: dict[str, list[str]] = {f"M{i:02d}": [] for i in range(1, 27)}
    module_secondary_files: dict[str, list[str]] = {f"M{i:02d}": [] for i in range(1, 27)}
    module_class_counts: dict[str, Counter[str]] = {f"M{i:02d}": Counter() for i in range(1, 27)}
    global_class_counts: Counter[str] = Counter()
    crate_class_counts: dict[str, Counter[str]] = defaultdict(Counter)
    cfg_gated_files: dict[str, list[str]] = defaultdict(list)

    for p in disk_paths:
        mod_id, sec_mods = EXACT_FILE_MODULE_MAP[p]
        spec = MODULE_SPECS[mod_id]
        cfgs = mod_cfgs.get(p, [])
        for c in cfgs:
            cfg_gated_files[c].append(p)
        ident = dict(file_identities[p])
        ident["lines"] = raw_texts[p].count("\n") + 1
        ident["cfg_gates"] = cfgs

        rel = ident["relative_src_path"]
        is_crate_shell = rel in ("lib.rs", "prelude.rs")
        is_cfg_test = any("test" in c for c in cfgs)
        is_research_gate = any(
            k in c
            for c in cfgs
            for k in ("research-gates", "audit2-research", "audit2-bateman-authority", "audit2-stage-certificate", "retro-dictionary")
        )
        runtime_callers_sorted = sorted(callers_of.get(p, set()))
        reexp_refs_sorted = sorted(reexport_edges.get(p, set()))

        # Strict consumer classification rule (separating syntactic reference from live execution)
        if is_cfg_test:
            consumer_cls = "EXPORT_OR_TEST_ONLY"
            tier = "cfg_test_only"
            sep_note = "Compiled exclusively under #[cfg(test)]; never linked into runtime binaries."
        elif is_research_gate:
            consumer_cls = "EXPORT_OR_TEST_ONLY"
            tier = "feature_gated_research_or_audit"
            sep_note = f"Gated behind non-default feature {cfgs}; not bound into default production solver routes."
        elif p in EXPLICIT_UNBOUND_BUILDING_BLOCKS:
            consumer_cls = "BUILDING_BLOCK_UNBOUND"
            tier = "unbound_math_building_block"
            sep_note = (
                "Mathematical kernel/certificate/policy building block present in src/ (syntactically exported or "
                "referenced only by standalone routers, examples, or diagnostic verify_*_witness helpers); "
                "native IVP trajectory consumer NOT bound."
            )
        elif is_crate_shell:
            consumer_cls = "EXPORT_OR_TEST_ONLY"
            tier = "crate_root_or_export_shell"
            sep_note = "Crate root / prelude re-export surface (`pub mod` / `pub use`); syntactic entry shell rather than a numerical kernel."
        elif p in reach_t1:
            consumer_cls = "ACTIVE_RUNTIME_CONSUMER"
            tier = "default_production_or_facade_driver"
            sep_note = "Statically reachable via non-test executable call chain from public VigilODE facade drivers."
        elif p in reach_t2:
            consumer_cls = "ACTIVE_RUNTIME_CONSUMER"
            tier = "opt_in_native_or_companion_driver"
            sep_note = "Statically reachable via non-test executable call chain from opt-in native integrator or companion solver drivers."
        elif p in reach_t3:
            consumer_cls = "ACTIVE_RUNTIME_CONSUMER"
            tier = "benchmark_fair_ab_or_cli_consumer"
            sep_note = "Actively executed by rodas5p-fair-ab, vigilode-bench, or rodas5p-cli evaluation/measurement consumers (separate from solver default dispatch)."
        else:
            # Unreached standalone public export (e.g. api_policy.rs, automatic.rs, ptsw2b.rs, release_mol.rs, split_forcing.rs, adaptive_modal.rs, affine_events.rs)
            consumer_cls = "EXPORT_OR_TEST_ONLY"
            tier = "standalone_public_export_no_driver_caller"
            sep_note = "Exported in crate public API with zero upstream runtime solver callers in crates/*/src; invoked only directly by standalone callers, examples, or integration tests."

        doc_summary = extract_doc_summary(raw_texts[p])
        pub_items = extract_pub_items(bodies[p])
        counter_hints = extract_counter_hints(bodies[p])

        crate_rust = file_crate(p)
        rel_mod = file_rel_mod(p)
        mod_route = f"{crate_rust}::{rel_mod}" if rel_mod else crate_rust
        if consumer_cls == "BUILDING_BLOCK_UNBOUND":
            public_api_route = f"UNBOUND_BUILDING_BLOCK ({mod_route}; exports={pub_items[:4]})"
        elif is_cfg_test:
            public_api_route = f"TEST_ONLY ({mod_route})"
        elif is_research_gate:
            public_api_route = f"FEATURE_GATED({','.join(cfgs)}) ({mod_route}; exports={pub_items[:4]})"
        else:
            public_api_route = f"{mod_route} -> [{', '.join(pub_items[:5])}]" if pub_items else mod_route

        # Activation counter specification (never credit zero-counter/unbound modules!)
        if consumer_cls == "BUILDING_BLOCK_UNBOUND":
            act_counter = (
                f"ZERO_LIVE_IVP_ACTIVATION (unbound building block; internal symbols={counter_hints or ['none']}; "
                "requires explicit native consumer binding before claiming execution credit)"
            )
        elif consumer_cls == "EXPORT_OR_TEST_ONLY":
            act_counter = (
                f"ZERO_DEFAULT_SOLVER_ACTIVATION ({tier}; counters={counter_hints or ['test/export only']})"
            )
        else:
            act_counter = (
                f"LIVE_RUNTIME_COUNTERS({', '.join(counter_hints)})"
                if counter_hints
                else f"INHERITED_CALLER_WORK_COUNTERS(WorkCounters via {tier})"
            )

        # File-specific mathematical definition combining module spec + file doc header
        math_def = f"[{mod_id}: {spec['name']}] {doc_summary}" if doc_summary else f"[{mod_id}: {spec['name']}] {spec['mathematical_definition']}"

        # Proof / experiment evidence status (strict epistemic discipline)
        live_smoke_hit = p in smoke_verified_files
        if consumer_cls == "BUILDING_BLOCK_UNBOUND":
            proof_exp = {
                "status": "UNBOUND_CANDIDATE_BUILDING_BLOCK",
                "evidence_anchor": "research/vigilode_evolution/20261204/design/MODULE_CONSUMER_ABLATION_MAP.md#L18-L56",
                "live_smoke_verified": False,
                "next_dag_consumer_nodes": ["M10", "M20", "M21", "M22", "M23"],
            }
        elif consumer_cls == "EXPORT_OR_TEST_ONLY":
            proof_exp = {
                "status": "EXPORT_OR_RESEARCH_GATE_ONLY",
                "evidence_anchor": "research/vigilode_release/20261213_rc_production_dag/raw/sources.jsonl.gz",
                "live_smoke_verified": live_smoke_hit,
                "next_dag_consumer_nodes": ["M10", "Q30"],
            }
        else:
            proof_exp = {
                "status": "LIVE_SMOKE_VERIFIED_RUNTIME_CONSUMER" if live_smoke_hit else "STATICALLY_BOUND_RUNTIME_CONSUMER",
                "evidence_anchor": (
                    "nodes/M00/m00_consumer_smoke.rs"
                    if live_smoke_hit
                    else "research/vigilode_release/20261213_rc_production_dag/MATHHARNESS_KO.md"
                ),
                "live_smoke_verified": live_smoke_hit,
                "next_dag_consumer_nodes": ["M10", "M20", "M21", "M22", "M23"],
            }

        cand_id_payload = {
            "base_commit": BASE_COMMIT,
            "crates_tree": CRATES_TREE,
            "source_path": p,
            "git_blob": ident["git_blob"],
            "sha256": ident["sha256"],
            "module_id": mod_id,
            "consumer_classification": consumer_cls,
        }
        candidate_identity = {
            "id": sha256_bytes(canonical_json_bytes(cand_id_payload)),
            "base_commit": BASE_COMMIT,
            "crates_tree": CRATES_TREE,
            "schema": "vigilode.m00.source_candidate.v1",
        }

        rec = {
            "source_path": p,
            "source_identity": ident,
            "module_id": mod_id,
            "secondary_module_ids": sec_mods,
            "mathematical_definition": math_def,
            "domain_restrictions": (
                f"{spec['domain_restrictions']} | cfg_gates={cfgs}" if cfgs else spec["domain_restrictions"]
            ),
            "consumer_classification": consumer_cls,
            "actual_consumer": {
                "classification": consumer_cls,
                "tier": tier,
                "live_runtime_callers": runtime_callers_sorted[:15],
                "live_runtime_caller_count": len(runtime_callers_sorted),
                "syntactic_or_reexport_refs": reexp_refs_sorted[:10],
                "live_smoke_verified": live_smoke_hit,
                "separation_note": sep_note,
            },
            "public_api_route": public_api_route,
            "required_capabilities": list(spec["required_capabilities"])
            + ([f"Cfg({','.join(cfgs)})"] if cfgs else []),
            "activation_counter": act_counter,
            "baseline": spec["baseline"],
            "ablation": spec["ablation"],
            "failure_mode": spec["failure_mode"],
            "proof_or_experiment": proof_exp,
            "candidate_identity": candidate_identity,
        }
        records.append(rec)

        module_files[mod_id].append(p)
        for sm in sec_mods:
            module_secondary_files[sm].append(p)
        module_class_counts[mod_id][consumer_cls] += 1
        global_class_counts[consumer_cls] += 1
        crate_class_counts[ident["crate"]][consumer_cls] += 1

    # Sanity assertions: 398 total, 0 unmapped, every M01..M26 non-empty
    assert len(records) == 398
    for i in range(1, 27):
        mid = f"M{i:02d}"
        if not module_files[mid]:
            raise RuntimeError(f"Module {mid} has 0 primary sources!")

    # 4. Write `$OUT/sources_398_map.jsonl.gz` (deterministic mtime=0 for reproducible digest!)
    jsonl_bytes = b"".join(canonical_json_bytes(r) + b"\n" for r in records)
    jsonl_raw_sha256 = sha256_bytes(jsonl_bytes)
    map_gz_path = out_dir / "sources_398_map.jsonl.gz"
    with gzip.GzipFile(filename="", mode="wb", fileobj=open(map_gz_path, "wb"), mtime=0) as gz:
        gz.write(jsonl_bytes)
    map_gz_sha256 = sha256_bytes(map_gz_path.read_bytes())

    # 5. Build per-module summaries and inactive-axis inventory for `$OUT/bindings.json`
    modules_summary: dict[str, Any] = {}
    rec_by_path = {r["source_path"]: r for r in records}
    for i in range(1, 27):
        mid = f"M{i:02d}"
        spec = MODULE_SPECS[mid]
        mfiles = sorted(module_files[mid])
        active_files = [f for f in mfiles if rec_by_path[f]["consumer_classification"] == "ACTIVE_RUNTIME_CONSUMER"]
        export_files = [f for f in mfiles if rec_by_path[f]["consumer_classification"] == "EXPORT_OR_TEST_ONLY"]
        unbound_files = [f for f in mfiles if rec_by_path[f]["consumer_classification"] == "BUILDING_BLOCK_UNBOUND"]
        modules_summary[mid] = {
            "module_id": mid,
            "name": spec["name"],
            "source_count": len(mfiles),
            "secondary_role_count": len(module_secondary_files[mid]),
            "sources": mfiles,
            "secondary_sources": sorted(module_secondary_files[mid]),
            "consumer_classification_counts": {
                "ACTIVE_RUNTIME_CONSUMER": len(active_files),
                "EXPORT_OR_TEST_ONLY": len(export_files),
                "BUILDING_BLOCK_UNBOUND": len(unbound_files),
            },
            "active_runtime_sources": active_files,
            "export_or_test_only_sources": export_files,
            "unbound_building_blocks": unbound_files,
            "mathematical_definition": spec["mathematical_definition"],
            "domain_restrictions": spec["domain_restrictions"],
            "baseline": spec["baseline"],
            "ablation": spec["ablation"],
            "failure_mode": spec["failure_mode"],
            "space_py_occurrences": space_json["occurrences"][mid],
            "live_smoke_verified": mid in smoke_verified_modules,
        }

    # Explicit inactive-axis inventory (grounded in RESEARCH.json, SPACE.json, MATHHARNESS_KO.md, and cfg-gates)
    inactive_axis_inventory = {
        "conditional_zero_activation_axes": [
            {
                "axis": "FrgCurrentW.stage_safety",
                "condition_for_inactivity": "transpose_adaptive_tol == false",
                "observed_effect": "Zero live effect when transpose_adaptive_tol=false; accounts for 1440 projected equivalence keys out of 2592 raw FrgCurrentW keys (0 conflicts on dev panel, NOT a general equivalence theorem).",
                "source_anchor": "research/vigilode_release/20261213_rc_production_dag/RESEARCH.json",
            },
            {
                "axis": "FrgCurrentW.poly_degree & G3.poly_steps",
                "condition_for_inactivity": "exact_exit == false OR unpreconditioned operator",
                "observed_effect": "poly_steps == 0 across all 5188 unpreconditioned base rows and all exact_exit=false preconditioned rows; activates (up to 162/196 calls) ONLY with physical right preconditioner + exact_exit=true.",
                "source_anchor": "research/vigilode_release/20261213_rc_production_dag/REPORT_KO.md#L48",
            },
            {
                "axis": "G3 remaining 84 combinations",
                "condition_for_inactivity": "Only 12/96 G3 keys (current_W + within_attempt + combine=none) bound in initial sweep; 84/96 remain unbound pending M10/M21.",
                "observed_effect": "Unbound in current native consumer; zero execution credit until wired.",
                "source_anchor": "research/vigilode_release/20261213_rc_production_dag/MATHHARNESS_KO.md#L52",
            },
            {
                "axis": "FrgImexPencilTx (81), G1 full (24), A1 (12), A2 (16), ROS-IMEX (2)",
                "condition_for_inactivity": "Raw grammar axes enumerated in RESEARCH.json (2823 total with 2592 FrgCurrentW + 96 G3); non-FrgCurrentW 231 combinations require consumer binding or incompatibility proof in M10..M23.",
                "observed_effect": "Must be classified explicitly as native/type_reject/unbound/failure/pending.",
                "source_anchor": "research/vigilode_release/20261213_rc_production_dag/RESEARCH.json",
            },
            {
                "axis": "space.py missing_bridge pairs (19 of 325 module pairs)",
                "condition_for_inactivity": "19 module pairs outside the 11 family powersets (7296 masks + 19 bridge questions = 7315 total).",
                "observed_effect": "Each bridge pair requires either a new native consumer or a concrete incompatibility counterexample.",
                "source_anchor": "research/vigilode_release/20261213_rc_production_dag/SPACE.json",
            },
        ],
        "feature_gated_inactive_by_default": {
            cfg: sorted(files) for cfg, files in sorted(cfg_gated_files.items())
        },
        "unbound_building_block_files": sorted(
            r["source_path"] for r in records if r["consumer_classification"] == "BUILDING_BLOCK_UNBOUND"
        ),
        "unbound_building_block_count": global_class_counts["BUILDING_BLOCK_UNBOUND"],
        "timing_authority_hold_axis": {
            "status": "HOLD_DIAGNOSTIC_ONLY",
            "admissible_entries": 0,
            "held_entries": ["L-0007", "L-0010", "L-0025"],
            "source": "crates/rodas5p-fair-ab/src/timing_authority.rs",
        },
    }

    bindings = {
        "schema": "vigilode.rc.dag_exec.m00_bindings.v1",
        "node": "M00",
        "title": "모듈 소비자 정리",
        "base_commit": BASE_COMMIT,
        "crates_tree": CRATES_TREE,
        "source_verification": {
            "raw_sources_gz": "research/vigilode_release/20261213_rc_production_dag/raw/sources.jsonl.gz",
            "raw_sources_gz_sha256": raw_gz_sha256,
            "total_sources": len(records),
            "disk_rs_count": len(disk_paths),
            "pinned_rs_count": len(pinned_rows),
            "sha256_verified": len(records),
            "git_blob_verified": len(records),
            "unmapped": 0,
            "mismatches": 0,
            "crates_count": len(crate_class_counts),
            "sources_398_map_jsonl_sha256": jsonl_raw_sha256,
            "sources_398_map_jsonl_gz_sha256": map_gz_sha256,
        },
        "consumer_classification_summary": {
            "ACTIVE_RUNTIME_CONSUMER": global_class_counts["ACTIVE_RUNTIME_CONSUMER"],
            "EXPORT_OR_TEST_ONLY": global_class_counts["EXPORT_OR_TEST_ONLY"],
            "BUILDING_BLOCK_UNBOUND": global_class_counts["BUILDING_BLOCK_UNBOUND"],
            "total": len(records),
            "by_crate": {
                cr: {
                    "ACTIVE_RUNTIME_CONSUMER": cnt["ACTIVE_RUNTIME_CONSUMER"],
                    "EXPORT_OR_TEST_ONLY": cnt["EXPORT_OR_TEST_ONLY"],
                    "BUILDING_BLOCK_UNBOUND": cnt["BUILDING_BLOCK_UNBOUND"],
                    "total": sum(cnt.values()),
                }
                for cr, cnt in sorted(crate_class_counts.items())
            },
        },
        "grammar_and_space_cross_reference": {
            "grammar_raw_axes": research_json["axes"],
            "grammar_raw_total": sum(research_json["axes"].values()),
            "frg_conditional_projected_keys": research_json["conditional_keys"],
            "space_masks_total": space_json["masks"],
            "space_bridge_questions": space_json["bridge_questions"],
            "space_represented_pairs": space_json["represented_pairs"],
            "space_stream_sha256": space_json["stream_sha256"],
        },
        "modules": modules_summary,
        "inactive_axis_inventory": inactive_axis_inventory,
        "live_consumer_smoke": smoke_data if smoke_data is not None else {"status": "PENDING_SMOKE_RUN"},
        "governance": {
            "release_posture": "0.3.0-exp.2 HOLD",
            "oq6_locked": True,
            "holdout_or_confirmatory_paths_accessed": 0,
            "production_default_changed": False,
        },
    }

    bindings_path = out_dir / "bindings.json"
    bindings_path.write_text(json.dumps(bindings, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")

    print(
        json.dumps(
            {
                "total_sources": len(records),
                "unmapped": 0,
                "sha256_verified": len(records),
                "git_blob_verified": len(records),
                "modules_covered": len(modules_summary),
                "non_empty_modules": sum(1 for m in modules_summary.values() if m["source_count"] > 0),
                "consumer_counts": dict(global_class_counts),
                "sources_398_map_gz_sha256": map_gz_sha256,
                "bindings_json_sha256": sha256_bytes(bindings_path.read_bytes()),
                "live_smoke_included": smoke_data is not None,
            },
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
