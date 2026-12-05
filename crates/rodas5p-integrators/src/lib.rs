#![forbid(unsafe_code)]

#[cfg(feature = "audit2-bateman-authority")]
mod audit2_bateman_real_client_research;
#[cfg(feature = "audit2-research")]
mod audit2_matrix_free_research;
#[cfg(feature = "audit2-research")]
pub mod audit2_research;
#[cfg(feature = "audit2-research")]
mod audit2_reusable_transaction_research;
#[cfg(feature = "audit2-stage-certificate")]
pub mod audit2_stage_certificate_research;

#[cfg(feature = "research-gates")]
mod a1_two_arm_receipt;
mod adaptive;
mod adaptive_exponential;
mod adaptive_output;
pub mod affine_event_certificate;
pub mod affine_transport;
mod bdf;
mod block;
mod bound_collective;
mod bound_pr101;
pub mod physical_error_budget;
mod pr101_verified;
pub use pr101_verified::{
    Pr101Bound, Pr101Model, Pr101Output, Pr101Run, Pr101VerifiedError, Pr101VerifiedSegment,
};
mod affine_error;
#[cfg(feature = "research-gates")]
mod candidates;
mod causal_majorant;
mod certification;
mod certified_budget;
mod client_stage;
pub mod collective_direct;
pub mod collective_model;
pub mod collective_rodas5p;
#[cfg(feature = "research-gates")]
mod common_w_gate;
mod comparator_fidelity;
pub mod conservative_remap;
mod controller_telemetry;
mod dense_output_v2;
pub mod directional_quadratic;
pub use directional_quadratic::{
    DirectionalQuadraticProposal, DirectionalQuadraticStatistics, DirectionalQuadraticWorkspace,
    try_directional_quadratic,
};
mod dopri5;
mod dopri5_dense;
pub mod dopri5_stiffness;
pub use dopri5_stiffness::{
    DOPRI5_REAL_AXIS_BOUNDARY, DOPRI5_Y7_MINUS_Y6, NonlinearStiffCalibration,
    NonnormalLinearCalibration, OffRegistryBrusselatorCalibration, ScalarLinearCalibration,
    SecantCalibrationReport, SecantClassification, SecantScreenGuard, SecantStatus,
    calibrate_secant_screen, dopri5_secant_h_lambda, dopri5_secant_h_lambda_guarded,
    dopri5_stability_limited,
};
mod quotient_flow;
pub use quotient_flow::{
    DampedRotationAffineWorkspace, DampedRotationBlock, DampedRotationFlow, LawsonDopri5Result,
    LawsonDopri5Workspace, QuotientWork, integrate_affine_lawson_dopri5_observed,
    integrate_affine_lawson_dopri5_observed_with_norm, integrate_lawson_dopri5_observed,
    integrate_lawson_dopri5_observed_with_norm,
};
pub mod conditioned_polynomial;
pub use conditioned_polynomial::{
    CertificateStatus, ChebyshevClusterGenerator, ChebyshevInterval, GeneratedChebyshevPolynomial,
    SpectralSource, compute_skew_metric, gershgorin_intervals,
};
mod exponential;
pub mod fixed_point_continuation;
pub mod fourier_path_candidate;
pub mod fourier_path_certificate;
pub mod frg_adapters;
pub mod frg_attempt;
pub mod frg_discrete_goal;
pub mod frg_guard;
pub mod frg_inner_budget;
pub mod frg_observation;
pub mod frg_reconstruction_goal;
pub mod frg_stage_dual;
pub mod frg_stage_enclosure;
#[cfg(feature = "research-gates")]
mod g1_transactional_gate;
#[cfg(feature = "research-gates")]
mod g2_exponential_gate;
#[cfg(feature = "research-gates")]
mod g3_fused_adaptive_gate;
#[cfg(feature = "research-gates")]
mod g4_prefix_kernel_gate;
mod g4_s5b0_inner_tolerance;
#[cfg(feature = "research-gates")]
mod g4_s5b0_regime_atlas;
#[cfg(feature = "research-gates")]
mod g4_s5b0_trace_authority;
#[cfg(feature = "research-gates")]
mod g4_s5b3_attempt_geometry;
pub mod gray_scott;
mod homotopy;
mod homotopy_experiments;
mod homotopy_order_policy;
mod homotopy_policy;
mod integrate;
#[cfg(feature = "research-gates")]
pub mod n01_frozen_source_bundle;
#[cfg(feature = "research-gates")]
pub mod n01_mass_action_client;
#[cfg(feature = "research-gates")]
mod native_gates;
mod nonlinear;
mod output;
mod outward_certificate;
pub mod packet_trajectory;
pub mod packet_window;
pub mod packet_work;
mod parallel;
mod path_controller;
#[cfg(feature = "research-gates")]
mod policy_redesign_v25;
pub mod polynomial_resolvent;
pub mod ppsw1;
mod problem;
mod problems;
pub mod ptsw2b;
mod radau;
mod raw_stage_target;
#[cfg(feature = "research-gates")]
mod rhs_telemetry;
mod rodas5p_fast;
mod rodas5p_fast_dense;
mod rodas5p_fast_small;
mod rodas5p_fast_small_batch;
mod rodas5p_lagged;
mod rodas5p_matrix_free_fast;
mod routing;
mod sabr;
#[cfg(feature = "research-gates")]
mod scientific_corpus_v2;
#[cfg(feature = "research-gates")]
mod scientific_validity_v2_gate;
mod sequential;
#[expect(clippy::neg_cmp_op_on_partial_ord, clippy::needless_range_loop)]
#[cfg_attr(test, expect(clippy::items_after_test_module))]
pub mod source_owned_graph_schur;
mod stage_batch;
mod stage_chart_candidate;
mod stage_target;
pub mod transaction;
mod transactional_q1_q2;
#[cfg(feature = "research-gates")]
mod unified_gates;
#[cfg(feature = "research-gates")]
mod unified_screen;
#[cfg(feature = "research-gates")]
mod v38d_performance_tournament;
mod w5_frozen;

// Constructive low-depth exact-J ROW drivers (Dual-Track G2), opt-in.
pub mod low_depth_row;
pub use low_depth_row::{
    LowDepthRowConfig, LowDepthRowDepthStats, LowDepthRowFastWorkspace, LowDepthRowKind,
    LowDepthRowResult, LowDepthRowTableau, integrate_low_depth_row_mf_observed,
};

// Causal composite fastlane (Dual-Track G3), opt-in.
pub mod g3_composite_fastlane;
pub use g3_composite_fastlane::{
    G3CompositeConfig, G3CompositeDiagnostics, G3CompositeResult,
    integrate_g3_composite_fastlane_observed,
};

// Partitioned IMEX-Rosenbrock ARK4(3)6L[2]SA driver (WS-3), opt-in.
/// Opt-in VIGILODE-EVO-v1.0 wave01 native consumers (RESIDUAL_LIFT and KRYLOV_TRANSPORT).
pub mod evo_wave01;
pub mod evo_wave02;
pub mod evo_wave03;
pub mod imex_rosenbrock;
/// Opt-in RDI K2 fixed declared band/low-rank IMEX kernel.
pub mod rdi_bordered_imex;
/// Opt-in H2 shared-start additive graph research.
pub mod rdi_mixed;
pub use imex_rosenbrock::{
    CustomCallbackImexLinear, IMEX_ARK43_6L2SA_DRIVER_ID, ImexApplyLFn, ImexDenseSamplingStats,
    ImexDenseSegments, ImexDenseStorageStats, ImexPrepareShiftedFn, ImexRosenbrockConfig,
    ImexRosenbrockResult, ImexRosenbrockWorkspace, ImexSolveShiftedFn, ImexSplitProblem,
    ImexStiffLinear, LinearJvpFn, MatrixFreeKrylovImexLinear, SparseDirectImexLinear,
};

// Pre-certified FRG composite fastlane (WS-3), opt-in.
pub mod imex_exponential_fastlane;
pub use imex_exponential_fastlane::{
    FrgCompositeConfig, FrgCompositeDiagnostics, FrgCompositeResult, FrgCompositeWorkspace,
    FrgPhiAdmissionDecision, FrgPhiAdmissionGate, FrgProbeScratch,
    integrate_frg_composite_fastlane_observed,
};

// Frozen-matrix W-method driver (plan VIGILODE-UC-20261201, node UC-W1), opt-in.
pub use w5_frozen::{
    W5_D6_GAMMA, W5_D6_STAGES, W5_FROZEN_DRIVER_ID, W5_FROZEN_KAPPA_MAX, W5_FROZEN_MAX_AGE,
    W5_MONITOR_RATIO, W5_MONITOR_WINDOW, W5D6Table, W5FrozenControl, W5FrozenResult, W5FrozenStop,
    W5FrozenWork, W5StepMonitor, integrate_w5_frozen_observed, w5_d6_table,
};

// Loop L1 (2026-11-16) opt-in modules.
pub mod mol;
pub mod stage_clients;

// Loop L1 node V22 (owner decision OD-L1-9): banded entry points that take the kernel.
pub use rodas5p_fast::{
    FastArenaPlan, FastArenaReceipt, FastArenaRun, FastFlatArenaRun, FastFlatOutputArena,
    FastOutputArena, ReusableFastClientWorkspace,
    integrate_rodas5p_fast_banded_observed_with_atol_and_kernel,
};
pub use rodas5p_fast_dense::{
    FastCheckpointCapture, FastCheckpointDensity, FastDenseCapture, FastGoalMonitor,
};
pub use rodas5p_fast_dense::{
    RODAS5P_FAST_BANDED_DENSE_FIXED2_DRIVER_ID, RODAS5P_FAST_BANDED_DENSE_SLICES_DRIVER_ID,
    integrate_rodas5p_fast_banded_dense_observed_with_atol_and_kernel,
    integrate_rodas5p_fast_banded_dense_observed_with_kernel,
};

// Loop L1 node V24 (owner decision OD-L1-11): policy of the matrix-free stage solve.
pub use rodas5p_matrix_free_fast::{
    DefectCorrectionStatistics, FrgCurrentWConfig, G3CurrentWConfig, G3CurrentWStats,
    MfPreconditionedOptions, MfStageSolvePolicy, MfStageSolveRecord, MfStageSolveStatistics,
    PhysicalKrylovConfig, PhysicalKrylovStatistics, RODAS5P_MF_FAST_ADAPTIVE_DRIVER_ID,
    RODAS5P_MF_FAST_PRECONDITIONED_DRIVER_ID, Rodas5pMfPreconditionedProbeResult,
    Rodas5pMfPreconditionedResult, Stage0ProbeReceipt, Stage0ProbeStatistics, StagePreconditioner,
    StagePreconditionerWork, integrate_rodas5p_mf_fast_observed_preconditioned,
    integrate_rodas5p_mf_fast_observed_preconditioned_with_probe,
    integrate_rodas5p_mf_fast_observed_with_stage_solve_policy,
};
pub use stage_clients::{VerifiedCurrentSparseClient, VerifiedCurrentSparseStats};

#[cfg(feature = "audit2-bateman-authority")]
pub use audit2_bateman_real_client_research::{
    AUDIT2_BATEMAN_AUTHORITY_MANIFEST_SHA256, AUDIT2_BATEMAN_AUTHORITY_PROOF_SHA256,
    AUDIT2_BATEMAN_AUTHORITY_VERIFIER_SHA256, AUDIT2_BATEMAN_CHANGED_W_CASE_ID,
    AUDIT2_BATEMAN_CLIENT_ID, AUDIT2_BATEMAN_FROZEN_W_SCHEMA, AUDIT2_BATEMAN_NOMINAL_CASE_ID,
    AUDIT2_BATEMAN_SCENARIO_IDS, Audit2BatemanOperatorAuthority, Audit2BatemanPartialFailure,
    Audit2BatemanRealClientAuthority, Audit2BatemanRealClientManifest,
    Audit2BatemanRuntimeBindingReceipt, Audit2BatemanScenarioDisposition,
    Audit2BatemanScenarioKind, Audit2BatemanScenarioPlan, Audit2BatemanScenarioReceipt,
    Audit2BatemanSixCaseReport, Audit2BatemanStepReceipt,
    admit_audit2_bateman_real_client_authority, audit2_bateman_real_client_manifest,
    audit2_bateman_six_case_plan, audit2_bateman_verify_runtime_operator_bindings_candidate_free,
    run_audit2_bateman_local_six_case_suite,
};
#[cfg(feature = "audit2-research")]
pub use audit2_matrix_free_research::{
    Audit2MatrixFreeBatchFailure, Audit2MatrixFreeBatchOutcome, Audit2MatrixFreeBatchSuccess,
    Audit2MatrixFreeCommonWConfig, Audit2MatrixFreeCommonWSession,
    Audit2MatrixFreeCorrectionFailure, Audit2MatrixFreeCorrectionFailurePhase,
    Audit2MatrixFreeCorrectionOutcome, Audit2MatrixFreeCorrectionSuccess,
    Audit2MatrixFreeCorrectionWork, Audit2MatrixFreeFailurePhase,
    Audit2MatrixFreeSessionSetupFailure, Audit2MatrixFreeSessionSnapshot,
    run_audit2_matrix_free_common_w_correction,
};
#[cfg(feature = "audit2-research")]
pub use audit2_reusable_transaction_research::{
    AUDIT2_REUSE_CERTIFICATE_MAX_DIMENSION, AUDIT2_TRANSACTION_COMMIT_RULE_CAUSAL,
    AUDIT2_TRANSACTION_COMMIT_RULE_REFERENCE_GATED, Audit2ExternalOutputReference,
    Audit2FrozenWSemanticIdentity, Audit2IndependentBudgetReceipt, Audit2IndependentStepBudget,
    Audit2ReferenceAwareOutputAssessment, Audit2ReferenceUncertaintyTreatment,
    Audit2ReusablePreconditionerBinding, Audit2ReusablePreconditionerCache,
    Audit2ReusablePreconditionerCacheSnapshot, Audit2ReusablePreconditionerIdentity,
    Audit2ReuseCertificate, Audit2TransactionCommitRule, Audit2TransactionalAttemptConfig,
    Audit2TransactionalAttemptFailure, Audit2TransactionalAttemptOutcome,
    Audit2TransactionalAttemptSuccess, Audit2TransactionalCandidateReceipt,
    Audit2TransactionalFailurePhase, Audit2TransactionalSelection,
    assess_audit2_reference_aware_output, audit2_conservative_l2_difference_upper,
    audit2_conservative_output_budget_lower, audit2_preconditioner_reuse_certificate,
    run_audit2_reusable_preconditioner_transactional_attempt,
};
#[cfg(feature = "audit2-stage-certificate")]
pub use audit2_stage_certificate_research::{
    Audit2StageCertificateError, FrozenJsonDocument, StageCertificateDecision,
    StageCertificateInput, StageCertificateNorm, StageCertificatePartialFailure,
    StageCertificateProvenance, StageCertificateReceipt, StageCertificateReceiptAuthority,
    StageCertificateStageSolve, StageCertificateStageTrace, StageCertificateTrace,
    StageCertificateWork, audit2_stage_certificate_decision_input_digest,
    audit2_stage_certificate_digest_f64_bits, audit2_stage_certificate_rhs_digest,
    audit2_upper_add, audit2_upper_mul, canonical_json_sha256, evaluate_audit2_stage_certificate,
    retain_completed_stage_traces,
};

pub use adaptive::{
    AdaptiveControllerState, AdaptiveFailureKind, AdaptiveObservedIntegrationResult,
    AdaptiveRunDiagnostics, AdaptiveStepConfig, CLIPPED_SAMPLE_INFORMATIVE_RATIO, ControllerKind,
    RODAS5P_ESTIMATOR_ORDER, StepDoublingEstimate, adaptive_next_step_after_attempt,
    rodas_next_step_after_attempt, step_doubling_divisor, step_doubling_wrms_error,
    step_doubling_wrms_error_for_halves,
};
pub use adaptive_exponential::{
    AdaptiveEarlyFlowDefectAttempt, AdaptiveEarlyFlowDefectOutcome,
    AdaptiveFusedExponentialDiagnostics, AdaptiveFusedExponentialResult,
    integrate_pexprb54s4_fused_adaptive_observed,
    integrate_pexprb54s4_fused_adaptive_observed_with_telemetry_mode,
    integrate_pexprb54s4_fused_adaptive_observed_with_tolerance_scaled_telemetry,
};
pub use adaptive_output::{AdaptiveOutputSession, AdaptiveOutputTrial};
pub use affine_error::AffineErrorNorm;
pub use bdf::{
    BDF_STARTUP_BDF1_BDF1_ESTIMATOR_ID, BDF_STARTUP_BDF1_BDF2_ESTIMATOR_ID,
    BDF2_ZERO_STABILITY_RATIO_MAX, BdfConfig, BdfHistory, BdfIntegrationResult, BdfOrder,
    BdfStepReport, VariableBdf2Coefficients, bdf_startup_divisor, bdf_step, bdf_step_variable,
    bdf1_predictor_correction_lte_factor, bdf2_predictor_correction_lte_factor,
    integrate_bdf_adaptive_observed, integrate_bdf_fixed, integrate_bdf_fixed_observed,
    variable_bdf2_coefficients, variable_bdf2_predictor,
};
pub use block::{
    BlockMethod, BlockPreconditioner, BlockSolveReport, NonlinearRemainderSnapshot,
    StructuredBlockSystem, flatten, unflatten,
};
pub use bound_collective::BoundCollectiveProblem;
pub use bound_pr101::{
    BoundPr101Problem, Pr101Error, Pr101OutputEnclosure, Pr101SegmentCertificate,
};
#[cfg(feature = "research-gates")]
pub use candidates::{
    CandidateCatalog, CandidateExecution, CandidateFamily, CandidateRecycleLifetime, CandidateSpec,
    CandidateStatus, HomotopyPredictorVariant, SabrBlockVariant, SabrPredictorVariant,
};
pub use causal_majorant::{
    AffineMajorant, BoxEvaluation, MajorantEntries, PathEvaluation, PathSumWork, RadiusBox,
    RadiusProposal, causal_radius_box, evaluate_radius_box, residual_seeded_common_radius,
    upper_causal_solve, upper_path_sum, upper_path_sum_action, upper_path_sum_matrix,
    validate_strict_lower_block,
};
pub use certification::{
    CorrectionDiagnostic, RefinedRootCertificate, RefinedRootConfig, certify_second_correction,
    refine_target_root,
};
pub use certified_budget::{
    CertifiedBudget, CertifiedBudgetDecision, CertifiedBudgetStatus, step_power_enclosure,
};
pub use client_stage::StageLinearSystem;
pub use collective_model::{
    CollectiveAdmissionError, CollectiveModel, verify_collective_admission,
};
#[cfg(feature = "research-gates")]
pub use common_w_gate::{
    MatrixFreeCommonWCase, MatrixFreeCommonWProfile, MatrixFreeCommonWReport, MatrixFreeCommonWRow,
    run_matrix_free_common_w_gate,
};
pub use comparator_fidelity::{
    ComparativeReading, ComparatorFidelity, RelativePerformanceVerdict,
    relative_performance_verdict,
};
pub use controller_telemetry::{ControllerDecision, ControllerEvents, ControllerTelemetry};
pub use dense_output_v2::{
    AdaptiveDenseSegmentRun, ContinuousResidualProvider, ContinuousResidualVerificationError,
    ContinuousResidualVerificationResult, ContinuousResidualWorkspace, ContinuousSegmentErrorBound,
    DenseErrorControl, DenseErrorReport, DenseErrorSample, DenseOutputError, DenseOutputResult,
    DenseSegmentWork, InteriorSampling, InterpolantAudit, InterpolantAuditSample,
    RODAS5P_SEQUENTIAL_DENSE_DRIVER_ID, Rodas5pDenseSegment, Rodas5pQuarticSegment,
    bdf_dense_output, integrate_adaptive_dense_observed_with_config,
    integrate_adaptive_dense_observed_with_dense_error_control,
    integrate_adaptive_dense_observed_with_partial,
    integrate_adaptive_dense_observed_with_segments,
    integrate_adaptive_dense_observed_with_segments_and_control,
    integrate_bdf_adaptive_dense_observed, integrate_bdf_fixed_dense_observed,
    integrate_fixed_dense_observed, integrate_homotopy_adaptive_dense_observed,
    integrate_radau_adaptive_dense_observed, integrate_radau_fixed_dense_observed,
    integrate_sequential_matrix_free_adaptive_dense_fixed_inner_observed,
    integrate_sequential_matrix_free_adaptive_dense_observed,
    integrate_sequential_matrix_free_adaptive_dense_with_interpolant_audit,
    integrate_sequential_matrix_free_adaptive_dense_with_interpolant_audit_and_evaluator,
    integrate_transactional_q1_q2_adaptive_dense_observed, radau_dense_output,
    rodas5p_dense_interior_defect_estimate, rodas5p_dense_interior_error_estimate,
    rodas5p_dense_output, rodas5p_dense_wfiltered_interior_error_estimate,
    rodas5p_wfiltered_iteration_matrix,
};
pub use dopri5::{
    DOPRI5_A, DOPRI5_ADAPTIVE_METHOD, DOPRI5_B, DOPRI5_B_EMBEDDED, DOPRI5_C, Dopri5Attempt,
    Dopri5AttemptErrorNorm, Dopri5Config, Dopri5IntegrationResult, Dopri5Session,
    Dopri5SpectralDiagnosis, Dopri5StopReason, Dopri5Workspace, DopriStageKernel, DopriStageWork,
    NativeSessionAdvance, NativeSessionCheckpoint, NativeSessionIdentity, NativeSessionMethod,
    NativeSessionTelemetry, StabilityModeClass, integrate_dopri5_dense_observed,
    integrate_dopri5_dense_observed_with_kernel, integrate_dopri5_dense_observed_with_norm,
    integrate_dopri5_observed, integrate_dopri5_observed_with_kernel,
    integrate_dopri5_observed_with_norm,
};
pub use dopri5_dense::DOPRI5_DENSE_P;
pub use exponential::{
    EarlyFlowDefectDiagnosticWork, EarlyFlowDefectTelemetry, EarlyFlowDefectTelemetryMode,
    ExponentialKrylovConfig, ExponentialStepReport, FusedExponentialStepReport,
    FusedOrthogonalization, FusedPhiActionReport, FusedPhiKrylovConfig, FusedPhiPrefixPrediction,
    FusedPhiPrefixSession, FusedPhiSubstepReport, FusedPhiTerm,
    Pexprb54s4AccountedBudgetedLevel2PrefixOutcome, Pexprb54s4BudgetExhaustedPrefixReport,
    Pexprb54s4BudgetedLevel2PrefixOutcome, Pexprb54s4FailedPrefixReport, Pexprb54s4Level1Prefix,
    Pexprb54s4Level1PrefixReport, Pexprb54s4Level2ContinuationLedger,
    Pexprb54s4Level2ContinuationOutcome, Pexprb54s4Level2Prefix, Pexprb54s4Level2PrefixReport,
    Pexprb54s4QuadraticRemainderDrift, Pexprb54s4RemainderVectorGeometry, Pexprb54s4Tableau,
    PhiActionReport, PhiConvergenceBasis, PhiTransformStatus, exprb2_fused_step, exprb2_step,
    exprb43_fused_step, exprb43_step, fused_phi_action, fused_phi_action_incremental,
    fused_phi_linear_combination, krylov_phi_action, pexprb54s4_fused_step,
    pexprb54s4_fused_step_resume_level1, pexprb54s4_fused_step_resume_level2,
    pexprb54s4_fused_step_resume_level2_accounted,
    pexprb54s4_fused_step_resume_level2_accounted_jvp_budget,
    pexprb54s4_fused_step_with_telemetry_mode,
    pexprb54s4_fused_step_with_tolerance_scaled_telemetry,
    pexprb54s4_level1_prefix_with_tolerance_scaled_telemetry,
    pexprb54s4_level2_prefix_resume_level1,
    pexprb54s4_level2_prefix_with_tolerance_scaled_telemetry_jvp_budget,
    pexprb54s4_level2_prefix_with_tolerance_scaled_telemetry_jvp_budget_accounted,
    pexprb54s4_quadratic_remainder_drift, pexprb54s4_remainder_vector_geometry, pexprb54s4_step,
    pexprb54s4_tableau,
};
#[cfg(feature = "research-gates")]
pub use g1_transactional_gate::{
    G1TransactionalCase, G1TransactionalGateProfile, G1TransactionalGateReport,
    G1TransactionalGateSummary, G1TransactionalRow, run_g1_transactional_gate,
};
#[cfg(feature = "research-gates")]
pub use g2_exponential_gate::{
    ExponentialCoefficientAuthority, ExponentialOrderConditionRow, ExponentialOrderRow,
    G2ExponentialGateProfile, G2ExponentialGateReport, G2ExponentialGateSummary,
    OscillatoryExponentialRow, PhiOracleRow, StiffLinearExponentialRow, run_g2_exponential_gate,
};
#[cfg(feature = "research-gates")]
pub use g3_fused_adaptive_gate::{
    G3AdaptiveRow, G3DenseReferenceStatus, G3FreshJvpRow, G3FusedAdaptiveProfile,
    G3FusedAdaptiveReport, G3FusedAdaptiveSummary, G3PhiFusionComparison, G3PhiFusionRow,
    compare_fused_phi_to_dense_reference, g3_gate_status, run_g3_fused_adaptive_gate,
};
#[cfg(feature = "research-gates")]
pub use g4_prefix_kernel_gate::{
    G4PrefixKernelProfile, G4PrefixKernelReport, G4PrefixKernelRow, G4PrefixKernelSummary,
    run_g4_prefix_kernel_gate,
};
pub use g4_s5b0_inner_tolerance::{
    G4_S5B0_COMMITTED_LINEAR_TOLERANCE_ARM, G4S5B0InnerToleranceLane, G4S5B0InnerTolerancePolicy,
    G4S5B0LinearToleranceArm, RODAS5P_INNER_FORCING_CLAIM_SCOPE,
    RODAS5P_INNER_FORCING_ERROR_EXPONENT, RODAS5P_INNER_FORCING_ETA_MAX,
    RODAS5P_INNER_FORCING_FLOOR, RODAS5P_INNER_RESIDUAL_HEURISTIC_FRACTION,
    Rodas5pInnerForcingClaimScope, Rodas5pInnerForcingTarget,
    committed_g4_s5b0_linear_tolerance_arm, rodas5p_inner_forcing_error_limit,
    rodas5p_inner_forcing_target,
};
#[cfg(feature = "research-gates")]
pub use g4_s5b0_regime_atlas::{
    G4S5B0ActualLevel1PrefixReport, G4S5B0ActualLevel1PrefixRow, G4S5B0ActualLevel2PrefixReport,
    G4S5B0ActualLevel2PrefixRow, G4S5B0AttemptTraceReport, G4S5B0AttemptWork, G4S5B0Family,
    G4S5B0FrozenFullEShadowEconomicsReport, G4S5B0FrozenFullEShadowHardGates,
    G4S5B0FrozenFullEShadowReport, G4S5B0FrozenFullEShadowRow, G4S5B0PrefixProbePolicy,
    G4S5B0Profile, G4S5B0Report, G4S5B0RjfAttemptRow, G4S5B0RjfParitySummary, G4S5B0ShadowWallArm,
    G4S5B0ShadowWallCalibrationRow, G4S5B0ShadowWallPair, G4S5B0ShadowWallReport,
    G4S5B0StageGrowthSafetyReport, G4S5B0StageGrowthSafetyRow, G4S5B0StepRow,
    G4S5B0TrajectorySummary, G4S5B0V37ContinuationTransactionHardGates,
    G4S5B0V37ContinuationTransactionReport, G4S5B0V37ContinuationTransactionRow,
    V36_FROZEN_ZETA34_TAU, V37_CONTINUATION_JVP_CAP, enforced_prefix_jvp_cap,
    frozen_full_e_shadow_recommended, g4_s5b0_policy_constants, g4_s5b0_replayed_k1_decision,
    run_g4_s5b0_actual_level1_prefix_family, run_g4_s5b0_actual_level2_prefix_family,
    run_g4_s5b0_enforced_prefix_budget_family, run_g4_s5b0_frozen_full_e_shadow,
    run_g4_s5b0_frozen_full_e_shadow_economics, run_g4_s5b0_frozen_full_e_shadow_family,
    run_g4_s5b0_regime_atlas, run_g4_s5b0_rjf_attempt_trace, run_g4_s5b0_rjf_attempt_trace_family,
    run_g4_s5b0_rjf_only, run_g4_s5b0_rjf_only_family,
    run_g4_s5b0_stage_growth_safety_audit_family, run_g4_s5b0_v37_continuation_transaction,
    run_g4_s5b0_v37_continuation_transaction_family,
    run_g4_s5b0_v37_continuation_transaction_family_with_cap,
};
#[cfg(feature = "research-gates")]
pub use g4_s5b0_trace_authority::{
    g4_s5b0_rjf_trace_digest, run_g4_s5b0_rjf_attempt_trace_family_with_linear_tolerance_arm,
};
#[cfg(feature = "research-gates")]
pub use g4_s5b3_attempt_geometry::{
    G4S5B3AttemptGeometryReport, G4S5B3AttemptRow, G4S5B3CalibrationRow, G4S5B3HardGateSummary,
    G4S5B3OverheadArm, G4S5B3OverheadPair, G4S5B3OverheadReport, G4S5B3Profile,
    G4S5B3TrajectorySummary, run_g4_s5b3_attempt_geometry, run_p1_00_tolerance_scaled_early_defect,
};
pub use gray_scott::gray_scott_2d;
pub use homotopy::{
    AffineOutputCertificate, AffinePartialCouplingOracle, HomotopyDesignCheckReport,
    HomotopyPathConfig, HomotopyPathPoint, HomotopyPathReport, HomotopyPredictor,
    HomotopyRoundSpec, HomotopyScheduleConfig, HomotopyStepConfig, HomotopyStepReport,
    HomotopyWorkLedger, NonlinearOutputCertificate, NonnormalConditionRow,
    PartialCouplingParameters, PowerNormRow, ScheduledHomotopyPathReport,
    ScheduledHomotopyRoundPoint, TruncationScreenRow, certify_nonlinear_target, homotopy_step,
    run_fixed_homotopy_path, run_homotopy_design_check, run_scheduled_homotopy_path,
};
pub use homotopy_experiments::{
    HomotopyCandidateRow, HomotopyControlRow, HomotopyExperimentCase, HomotopyExperimentProfile,
    HomotopyExperimentReport, HomotopyExperimentSummary, HomotopyOrderScreenRow, HomotopyQSummary,
    run_homotopy_experiment_screen,
};
pub use homotopy_order_policy::{
    HomotopyOrderPolicyReport, PolicyExecutionMetadata, PolicyFamilyWinner, PolicyReplayRow,
    PolicySplitSummary, PolicyTrajectoryGate, PolicyTrajectoryRow, output_policy_grid,
    run_homotopy_order_policy_screen,
};
pub use homotopy_policy::{OutputBudgetDecision, OutputBudgetPolicy};
pub use integrate::{
    IntegrationMethod, IntegrationResult, SequentialAccountingResult,
    TransactionalQ1Q2AdaptiveResult, integrate_adaptive, integrate_adaptive_observed,
    integrate_adaptive_observed_with_config, integrate_fixed, integrate_fixed_observed,
    integrate_homotopy_adaptive_observed, integrate_sequential_matrix_free_adaptive_observed,
    integrate_sequential_matrix_free_adaptive_observed_with_residual_accounting,
    integrate_transactional_q1_q2_adaptive_observed,
    integrate_transactional_q1_q2_adaptive_observed_with_admission,
};
#[cfg(feature = "research-gates")]
pub use native_gates::{
    NativeIntegratorGateReport, NativeIntegratorGateRow, run_native_integrator_gates,
};
pub use nonlinear::{
    BDF_NEWTON_TOLERANCE_FACTOR, NewtonConfig, NewtonReport, NewtonTolerancePolicy,
    radau_newton_tolerance_factor, solve_dense_newton,
};
pub use output::{
    MaxStepPolicy, ObservedIntegrationResult, OutputSamplingPlan, OutputSchedule,
    PRODUCTION_CLOCK_POLICY, RESEARCH_REPLAY_CLOCK_POLICY, represented_adaptive_end_step,
};
pub use outward_certificate::{
    BlockedCertificateWork, BlockedDoublingCertificate, BoxCertificate,
    CERTIFICATE_STRUCTURE_UNSUPPORTED, CertificateKind, DIAGONAL_STRUCTURED, DiagonalMajorant,
    DiagonalStageProblem, DoublingCertificate, InverseWitness, PastStepData, QuadraticStageProblem,
    RadiusAttempt, StageCertificate, UnverifiedWitness, WITNESS_NOT_VERIFIED, WitnessIdentity,
    WitnessWork, blocked_action_doubling_certificate_with_execution,
    blocked_box_certificate_with_execution, blocked_doubling_certificate_with_execution,
    candidate_digest, certificate_binding, certify_stage_target, certify_stage_target_diagonal,
    doubling_certificate, doubling_certificate_with_execution, doubling_levels,
    predict_state_radius,
};
pub use packet_trajectory::{
    OutputPolicy, PacketTrajectoryResult, TrajectoryConfig, TrajectoryStep, run_packet_trajectory,
};
pub use packet_window::{
    CausalWeights, CompiledPacket, OutwardPacketOutput, OutwardPacketRequest, PacketCandidate,
    PacketCertificate, PacketError, compile_packet, compute_certificate, evaluate_mode_at,
    generate_candidate, reconstruct_modes, reconstruct_outward_at_times,
};
pub use packet_work::PacketWorkCounters;
pub use parallel::ParallelExecution;
pub use path_controller::{
    PathControllerCase, PathControllerControlRow, PathControllerProfile, PathControllerReport,
    PathControllerRow, PathControllerScheduleSummary, PathControllerSummary,
    run_path_controller_screen,
};
pub use problem::{
    JacobianIntoFn, ModelEpochFn, OdeProblem, ProblemStructure, SparseLinearPart,
    StructureDeclaration, StructureError,
};
pub use problems::{
    complex_dahlquist_problem, constant_affine_mass_problem, manufactured_mass_nonlinear_problem,
    manufactured_vector_problem, oscillatory_prothero_robinson_problem, prothero_robinson_problem,
    robertson_problem, scalar_linear_problem, semilinear_advection_diffusion_problem,
    stiff_van_der_pol_problem,
};
pub use radau::{
    RadauConfig, RadauIia3TransformOracle, RadauIiaStages, RadauIntegrationResult,
    RadauStageSolveArchitecture, RadauStepReport, RadauTransformLimitation,
    integrate_radau_adaptive_observed, integrate_radau_fixed, integrate_radau_fixed_observed,
    radau_iia3_tableau, radau_iia3_transform_oracle, radau_step,
};
pub use raw_stage_target::{
    RAW_STAGE_TARGET_ID, RawStageAllowance, RawStageReceipt, raw_absolute_residual_budget,
    raw_coefficient_digest, raw_relative_residual_budget, raw_residual_transport_bound,
    raw_stage_allowance, residual_scale_digest, sequential_gamma,
};
#[cfg(feature = "research-gates")]
pub use rhs_telemetry::{
    BackendRecommendationSummary, CommonWBackendChoice, HomotopyRhsTelemetryCase,
    HomotopyRhsTelemetryProfile, HomotopyRhsTelemetryReport, RhsBatchAnalysis,
    RhsBatchTelemetryRow, RhsSubspaceComparison, RhsTelemetryFailure, RhsTelemetryRisk,
    analyze_rhs_batch, analyze_rhs_directions, compare_rhs_subspaces, recommend_common_w_backend,
    run_homotopy_rhs_telemetry_screen,
};
pub use rodas5p_fast::{
    AcceptControl, AcceptedStepView, BandedJacobian, BandedJacobianFn, BandedKernel, BandedStageLu,
    BandedWork, DriverPartial, DriverStopReason, FastLuPolicy, RODAS5P_FAST_BANDED_DRIVER_ID,
    RODAS5P_FAST_BANDED_FIXED2_DRIVER_ID, RODAS5P_FAST_BANDED_FIXED2_EXACT_CACHE_DRIVER_ID,
    RODAS5P_FAST_BANDED_SLICES_DRIVER_ID, RODAS5P_FAST_CLIENT_DRIVER_ID,
    RODAS5P_FAST_COLEXT_DRIVER_ID, RODAS5P_FAST_COLEXT64_DRIVER_ID, RODAS5P_FAST_DRIVER_ID,
    RODAS5P_FAST_SMALL_LU_MAX, RODAS5P_FAST_SPARSE_DENSITY_MAX, Rodas5pFastBandedResult,
    Rodas5pFastLu, Rodas5pFastOptions, Rodas5pFastResult, Rodas5pFastSession,
    Rodas5pFastSessionResult, Rodas5pSessionFailure, Rodas5pSessionFailureKind,
    Rodas5pSessionTermination, integrate_rodas5p_fast_banded_observed,
    integrate_rodas5p_fast_banded_observed_with_atol,
    integrate_rodas5p_fast_banded_observed_with_atol_and_control,
    integrate_rodas5p_fast_banded_observed_with_kernel,
    integrate_rodas5p_fast_banded_observed_with_options,
    integrate_rodas5p_fast_client_observed_with_atol,
    integrate_rodas5p_fast_client_observed_with_atol_and_control, integrate_rodas5p_fast_observed,
    integrate_rodas5p_fast_observed_with_atol, integrate_rodas5p_fast_observed_with_options,
    integrate_rodas5p_fast_observed_with_partial, integrate_rodas5p_fast_observed_with_telemetry,
    lu_research, rodas5p_fast_banded_solve, rodas5p_fast_step,
};
pub use rodas5p_fast_dense::{
    FastDenseSegments, FastInteriorControl, FastInteriorWork, RODAS5P_FAST_BANDED_DENSE_DRIVER_ID,
    RODAS5P_FAST_DENSE_DRIVER_ID, Rodas5pFastDenseResult,
    integrate_rodas5p_fast_banded_dense_observed,
    integrate_rodas5p_fast_banded_dense_observed_with_atol,
    integrate_rodas5p_fast_client_dense_observed,
    integrate_rodas5p_fast_client_dense_observed_with_interior,
    integrate_rodas5p_fast_dense_observed, integrate_rodas5p_fast_dense_observed_with_atol,
    integrate_rodas5p_fast_dense_with_control,
};
pub use rodas5p_fast_small::{
    RODAS5P_FAST_SMALL_DRIVER_ID, Rodas5pFastSmallOptions, Rodas5pFastSmallResult, SmallProblem,
    integrate_rodas5p_fast_small_observed, integrate_rodas5p_fast_small_observed_with_options,
    integrate_rodas5p_fast_small_observed_with_small_options, rodas5p_fast_small_static_tables,
};
pub use rodas5p_fast_small_batch::{
    BatchProblem, RODAS5P_FAST_SMALL_BATCH_DRIVER_ID, SmallBatchMember,
    integrate_rodas5p_fast_small_batch,
};
pub use rodas5p_lagged::{
    BoundLinearStageModel, LaggedWork, LinearStageAssessment, LinearStageAssessmentWork,
    LinearStageTargetPlan, RODAS5P_LAGGED_CONTRACTION_MAX, RODAS5P_LAGGED_DRIVER_ID,
    RODAS5P_LAGGED_GMRES_BOUNDED_DRIVER_ID, RODAS5P_LAGGED_GMRES_DIAGONAL_DRIVER_ID,
    RODAS5P_LAGGED_GMRES_DRIVER_ID, RODAS5P_LAGGED_GMRES_RESOLVENT_DRIVER_ID,
    RODAS5P_LAGGED_GMRES_RESTART, RODAS5P_LAGGED_MAX_ITERATIONS,
    RODAS5P_LAGGED_RICHARDSON_BOUNDED_DRIVER_ID, RODAS5P_LAGGED_RICHARDSON_DIAGONAL_DRIVER_ID,
    RODAS5P_LAGGED_RICHARDSON_RESOLVENT_DRIVER_ID, RODAS5P_LAGGED_STALENESS_Q_MAX,
    RODAS5P_LAGGED_THETA, RODAS5P_NONSTIFF_STAGE_SENSITIVITIES, Rodas5pLaggedOptions,
    Rodas5pLaggedResult, StageBoundCalculus, StageSolver, StalenessRule, StalenessWork,
    integrate_rodas5p_lagged_observed, rodas5p_diagonal_staleness_bound,
    rodas5p_lagged_stage_targets, rodas5p_resolvent_staleness_bound, rodas5p_staleness_bound,
};
pub use rodas5p_lagged::{
    LaggedRelaxation, RODAS5P_LAGGED_RICHARDSON_CAYLEY_DRIVER_ID,
    RODAS5P_LAGGED_RICHARDSON_TRANSPORT_DRIVER_ID, RODAS5P_LAGGED_TRANSPORT_MAX_TERMS,
    integrate_rodas5p_lagged_relaxed_observed,
};
pub use rodas5p_matrix_free_fast::{
    AttemptCharge, AttemptLgmresSnapshot, AttemptResidualOutcome, AttemptResidualRecord,
    AttemptWorkTotals, COUPLED_TARGET_ERROR_REFERENCE, COUPLED_TARGET_INITIAL_ERROR,
    COUPLED_TARGET_ORDER_EXPONENT, COUPLED_TARGET_ROUNDOFF, COUPLED_TARGET_THETA,
    COUPLED_TARGET_U8_FRACTION, FallbackBranch, FallbackEvaluation, GcrodrRecyclePolicy,
    KrylovWorkspaceBytes, KrylovWorkspaceGrowth, KrylovWorkspaceOptions, L2_COUPLED_FACTOR,
    L2_COUPLED_RTOL_CAP, MfAttemptObserver, MfFastInnerRun, OperatorEpoch, ProductionFallbackRule,
    RODAS5P_MF_FAST_DRIVER_ID, ResidualMetric, Rodas5pMfAccountingResult, Rodas5pMfFastResult,
    Rodas5pMfFastWorkspace, Rodas5pMfStageTargetResult, Rodas5pMfStageTelemetryResult,
    StageResidualRecord, StageResidualTelemetry, StageSolveLogEntry, StageSolveStatistics,
    StageTargetOptions, StageTargetPolicy, StageTransferConstants, coupled_target_u8_cap,
    gcrodr_stage_solve, integrate_rodas5p_mf_fast_observed,
    integrate_rodas5p_mf_fast_observed_gmres_into,
    integrate_rodas5p_mf_fast_observed_gmres_into_ls_workspace,
    integrate_rodas5p_mf_fast_observed_traced,
    integrate_rodas5p_mf_fast_observed_with_gcrodr_policy,
    integrate_rodas5p_mf_fast_observed_with_residual_accounting,
    integrate_rodas5p_mf_fast_observed_with_stage_target,
    integrate_rodas5p_mf_fast_observed_with_stage_telemetry, rodas5p_stage_transfer_constants,
};
pub use routing::{
    BAND_VERIFICATION_SEED, BAND_VERIFICATION_TOLERANCE, BAND_VERIFICATION_VECTORS, BandReference,
    BandVerification, ROUTER_DENSE_SMALL_MAX, RoutedDriver, RoutedResult, RoutedRun, RoutingError,
    RoutingFallback, RoutingOptions, RoutingReason, RoutingRecord,
    integrate_rodas5p_routed_observed, integrate_rodas5p_routed_observed_with_options,
    route_problem, verify_declared_band,
};
pub use sabr::{PredictorKind, SabrConfig, StageHistory, sabr_step};
#[cfg(feature = "research-gates")]
pub use scientific_corpus_v2::{
    CorpusPartition, ScientificCaseSpec, ScientificCorpusV2, ScientificFamily,
    ScientificProblemCase, ScientificProblemSegment, ScientificSourceProvenance,
    v2_diversity_multiplier,
};
#[cfg(feature = "research-gates")]
pub use scientific_validity_v2_gate::{
    V2_THRESHOLD_DERIVATION_ID, V2CalibrationFreezeEnvelope, V2CalibrationFreezePayload,
    V2CampaignBinding, V2EvidenceAuthority, V2GateProfile, V2GateRow, V2GateRowStatus,
    V2OregonatorReplayEnvelope, V2OregonatorReplayPayload, V2OregonatorReplayRow,
    V2RowEvidenceBinding, freeze_v2_calibration, replay_v2_oregonator_holdout,
    v2_calibration_payload_checksum, v2_oregonator_replay_payload_checksum,
    verify_v2_calibration_freeze, verify_v2_oregonator_replay,
};
pub use sequential::{
    InnerForcedStageSolveData, InnerForcedStepResult, InnerForcingResolution, KrylovState,
    StageInnerForcingReport, StageSolveAccounting, StageSolveData, StepCertificate, StepContext,
    StepResult, build_step_context, build_step_context_matrix_free, finish_step,
    sequential_matrix_free_step, sequential_matrix_free_step_with_inner_forcing,
    sequential_matrix_free_step_with_inner_forcing_and_frg_observer,
    sequential_matrix_free_step_with_inner_forcing_and_residual_accounting,
    sequential_matrix_free_step_with_residual_accounting, sequential_stages,
    sequential_stages_with_inner_forcing, sequential_step,
    sequential_step_with_residual_accounting,
};
pub use stage_batch::{
    StageBatchFeasibilityCase, StageBatchFeasibilityProfile, StageBatchFeasibilityReport,
    StageBatchFeasibilityRow, run_stage_batch_feasibility,
};
pub use stage_chart_candidate::{
    ChartCandidate, ChartStatus, ChartWork, StageChart, stage_chart_candidate, stage_residual,
};
pub use stage_target::{
    CoefficientLeakage, STAGE_TARGET_SEQUENTIAL, STAGE_TARGET_STRICT_LOWER_PROJECTION, StageTarget,
    StageTargetBits, block_sequential_allowance, native_coefficient_leakage,
};
pub use transaction::{
    Admission, AdmissionConfig, AdmissionError, AdmissionRule, AttemptRecord, Budget,
    BudgetExhausted, CandidateCosts, RegimeBin, RegimeTelemetry, RitzSummary, Transaction,
    TransactionLedger, Trial, TrialOutcome,
};
pub use transactional_q1_q2::{
    CERTIFICATE_CAPABILITY_UNAVAILABLE, DiagonalQuadraticModel, ModelBinding,
    NATIVE_TARGET_CERTIFICATE_ADMISSION, OPERATIONAL_DIAGNOSTIC_ADMISSION, OperationalGateReport,
    PREPARED_STRUCTURED_CERTIFICATE_ADMISSION, PreparedQ2Certificate, PreparedStageProblem,
    Q2Admission, Q2CertificateAdmission, Q2CertificateSource, QuadraticModel,
    TransactionalQ1Q2Config, TransactionalQ1Q2Lane, TransactionalQ1Q2RunDiagnostics,
    TransactionalQ1Q2StepReport, WitnessCapability, transactional_q1_q2_step,
    transactional_q1_q2_step_with_admission, transactional_q1_q2_step_with_execution,
};
#[cfg(feature = "research-gates")]
pub use unified_gates::{
    CandidateGateReport, CandidateGateVerdict, CandidateOrderGateRow, CandidateStiffGateRow,
    UnifiedScientificGateReport, run_unified_scientific_gates,
};
#[cfg(feature = "research-gates")]
pub use unified_screen::{
    ReferenceCertificateSource, UnifiedCandidateOutcome, UnifiedCandidateRow,
    UnifiedCaseDescriptor, UnifiedNonlinearScreen, UnifiedNonlinearSummary, UnifiedScreenProfile,
    run_unified_nonlinear_screen,
};

#[cfg(feature = "research-gates")]
pub use v38d_performance_tournament::{
    V38D_EXPLORATORY_PROBE_SCHEMA, V38D_EXPLORATORY_PROBE_STATUS, V38D_MEASURED_REPETITIONS,
    V38D_WARMUP_REPETITIONS, V38dCandidateId, V38dProbeCaseId, V38dProbeReport, V38dProbeSample,
    run_v38d_probe,
};

#[cfg(feature = "research-gates")]
pub use a1_two_arm_receipt::{
    A1_TWO_ARM_RECEIPT_PROFILE, A1_TWO_ARM_RECEIPT_SCHEMA, A1ScientificExecutionIdentity,
    A1ToleranceReceiptCell, A1ToleranceReceiptEventRow, A1ToleranceReceiptRecommendationRow,
    run_a1_two_arm_receipt_cell,
};
#[cfg(feature = "research-gates")]
pub use policy_redesign_v25::{
    CausalRjfStep, PersistenceLatch, PointFeature, PrefixBudget, ProbeAction, causal_feature_value,
};

/// Optional model-specific physical error transport; not a default solver path.
#[cfg(feature = "audit2-research")]
pub mod chart_transport;
pub mod nonlinear_homotopy;
pub use nonlinear_homotopy::{
    NonlinearHomotopyConfig, NonlinearHomotopyError, NonlinearHomotopyWork, VerifiedHomotopyPoint,
    VerifiedNonlinearHomotopy, integrate_nonlinear_homotopy,
};
pub mod damped_packet;

mod generic_verified;
pub use generic_verified::{
    VerifiedContinuousProblem, VerifiedResidualDiagnostics, VerifiedResidualError,
    VerifiedResidualOutput, VerifiedResidualRun, VerifiedResidualSegment,
    integrate_verified_residual,
};

pub mod gray_scott_verified;

pub mod global_budget;

pub mod actual_k_homotopy;
pub use actual_k_homotopy::{
    ActualKHomotopyConfig, ActualKHomotopyError, ActualKHomotopyWork, CertifiedActualKHomotopy,
    certify_collective_actual_k_homotopy,
};
pub mod quadratic_branch;

/// Opt-in research: certified diagonal Green slabs.
pub mod retro_green;

/// Opt-in research: future-informed causal budget with native RODAS5P.
pub mod retro_causal;

/// Opt-in research: temporal CRT and ordered affine scan.
pub mod retro_temporal;

/// Opt-in research: nonlinear temporal residual jets.
pub mod retro_nonlinear;

/// Opt-in research: contract-preserving adaptive portfolio.
pub mod retro_portfolio;

/// Opt-in table-backed and prepared numerical research primitives.
#[cfg(feature = "retro-dictionary")]
pub mod retro_foundation;

/// Exact represented dense-polynomial event research, opt-in.
#[cfg(feature = "polynomial-events")]
pub mod retro_event_poly;

/// Source-owned physical root enclosure research, opt-in.
#[cfg(feature = "polynomial-events")]
pub mod retro_physical_event;

/// Source-owned scalar hybrid event reset/restart research, opt-in.
#[cfg(feature = "polynomial-events")]
pub mod retro_hybrid_reset;

/// Source-owned consistent DAE initialization research.
#[cfg(feature = "polynomial-events")]
pub mod retro_dae_init;

/// Original-source constrained DAE evolution certificates.
#[cfg(feature = "polynomial-events")]
pub mod retro_dae_evolution;
