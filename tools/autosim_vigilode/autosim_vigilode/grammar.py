"""Typed seed candidates and grammar axis definitions for F01-F07 and baselines."""

from __future__ import annotations

from typing import Any

from .candidate import CandidateSpec

KUTTA38_ROSW43L_EXACT: dict[str, Any] = {
    "gamma": "1/2",
    "c_exp": ["0", "1/3", "2/3", "1"],
    "c_imp": ["0", "1/3", "2/3", "1"],
    "d_t": ["1/2", "-1/2", "1/2", "-1/2"],
    "a_exp": [
        ["0", "0", "0", "0"],
        ["1/3", "0", "0", "0"],
        ["-1/3", "1", "0", "0"],
        ["1", "-1", "1", "0"],
    ],
    "a_imp": [
        ["0", "0", "0", "0"],
        ["1/3", "0", "0", "0"],
        ["-1/3", "1", "0", "0"],
        ["1", "-1", "1", "0"],
    ],
    "gamma_mat": [
        ["0", "0", "0", "0"],
        ["-1", "0", "0", "0"],
        ["3/4", "-3/4", "0", "0"],
        ["3/4", "1/4", "-2", "0"],
    ],
    "b": ["1/8", "3/8", "3/8", "1/8"],
    "b_hat": ["0", "1/2", "1/2", "0"],
}

DOPRI5_EXACT: dict[str, Any] = {
    "gamma": "0",
    "c_exp": ["0", "1/5", "3/10", "4/5", "8/9", "1", "1"],
    "c_imp": ["0", "1/5", "3/10", "4/5", "8/9", "1", "1"],
    "d_t": ["0", "0", "0", "0", "0", "0", "0"],
    "a_exp": [
        ["0", "0", "0", "0", "0", "0", "0"],
        ["1/5", "0", "0", "0", "0", "0", "0"],
        ["3/40", "9/40", "0", "0", "0", "0", "0"],
        ["44/45", "-56/15", "32/9", "0", "0", "0", "0"],
        ["19372/6561", "-25360/2187", "64448/6561", "-212/729", "0", "0", "0"],
        ["9017/3168", "-355/33", "46732/5247", "49/176", "-5103/18656", "0", "0"],
        ["35/384", "0", "500/1113", "125/192", "-2187/6784", "11/84", "0"],
    ],
    "a_imp": [
        ["0", "0", "0", "0", "0", "0", "0"],
        ["1/5", "0", "0", "0", "0", "0", "0"],
        ["3/40", "9/40", "0", "0", "0", "0", "0"],
        ["44/45", "-56/15", "32/9", "0", "0", "0", "0"],
        ["19372/6561", "-25360/2187", "64448/6561", "-212/729", "0", "0", "0"],
        ["9017/3168", "-355/33", "46732/5247", "49/176", "-5103/18656", "0", "0"],
        ["35/384", "0", "500/1113", "125/192", "-2187/6784", "11/84", "0"],
    ],
    "gamma_mat": [["0"] * 7 for _ in range(7)],
    "b": ["35/384", "0", "500/1113", "125/192", "-2187/6784", "11/84", "0"],
    "b_hat": ["5179/57600", "0", "7571/16695", "393/640", "-92097/339200", "187/2100", "1/40"],
}

BROKEN_SCALAR_SPLIT_EXACT: dict[str, Any] = {
    **KUTTA38_ROSW43L_EXACT,
    "c_exp": ["0", "1/2", "1/2", "1"],
    "a_exp": [
        ["0", "0", "0", "0"],
        ["1/2", "0", "0", "0"],
        ["0", "1/2", "0", "0"],
        ["0", "0", "1", "0"],
    ],
}

MUTATION_OPERATORS: list[dict[str, str]] = [
    {"id": "M01_toggle_single_module", "kind": "module", "description": "Activate or deactivate one compatible M01..M26 module"},
    {"id": "M02_substitute_compatible_module", "kind": "module", "description": "Substitute one compatible module within a capability slot"},
    {"id": "M03_pair_combine", "kind": "module", "description": "Activate a compatible module pair"},
    {"id": "M04_typed_hyperedge_combine", "kind": "module", "description": "Activate a typed >=3-way compatible module hyperedge"},
    {"id": "M05_stage_add_remove", "kind": "discovery", "description": "Toggle stiffly-accurate projection stage or explicit-limit stage mode"},
    {"id": "M06_stage_dependency_rewire", "kind": "discovery", "description": "Rewire stage dependency / critical-depth DAG edge"},
    {"id": "M07_constraint_preserving_tableau_perturb", "kind": "discovery", "description": "Exact-rational order-preserving or diagnostic tableau perturbation"},
    {"id": "M08_imex_partition_shift", "kind": "discovery", "description": "Shift explicit/implicit partition or Jacobian splitting policy"},
    {"id": "M09_projection_degree_tune", "kind": "closure", "description": "Adjust Current-W projection_dim, poly_degree, min_projection_cosine, or contraction_gate"},
    {"id": "M10_pc_jacobian_cross", "kind": "closure", "description": "Cross preconditioner family, theta weight, exact_exit, and restart_cap"},
    {"id": "M11_estimator_swap", "kind": "closure", "description": "Swap embedded estimator / stage_safety / transpose_adaptive_tol / tight_g3_rtol_guard"},
    {"id": "M12_dense_formula_mutate", "kind": "closure", "description": "Mutate dense output interpolation mode (Hermite cubic vs W-filtered quintic)"},
    {"id": "M13_algebraic_convex_crossover", "kind": "crossover", "description": "Mathematically admissible parameter crossover between two elite parents"},
    {"id": "M14_counterexample_repair", "kind": "repair", "description": "Targeted repair from counterexample diagnosis (e.g. tightening cosine/amplification/exact_exit)"},
    {"id": "M15_bridge_synthesis", "kind": "bridge", "description": "Compose an opt-in multi-module bridge (e.g. F07 r=2 SBP4 + LinePenta + F01 hybrid)"},
]


def seed_candidates() -> list[CandidateSpec]:
    """Return the canonical baseline + F01..F07 seed candidates."""
    base_common = dict(
        dependency_graph={"kind": "rodas5p_8stage_lower_tri", "critical_depth": 8},
        explicit_tableau={"kind": "none"},
        implicit_tableau={"kind": "rodas5p_raw_u", "order": 5, "embedded": 4},
        jacobian_policy={"kind": "jvp_matrix_free", "reuse": "per_step"},
        W_policy={"kind": "shifted_current_w", "gamma": "1/4"},
        mass_policy={"kind": "identity", "skip_residual_guard": False},
        linear_solver={"kind": "gmres_into", "restart_cap": 16, "maxiter": 400},
        preconditioner={"kind": "diagonal_shift", "theta": 0.75, "enabled": True, "exact_exit": False},
        projection={"projection_dim": 8, "min_projection_cosine": 0.25, "poly_degree": 1, "contraction_gate": 0.5},
        correction={"max_basis_amplification": 128.0, "transpose_adaptive_tol": False, "stage_safety": 1e-4, "tight_g3_rtol_guard": 1e-7},
        estimator={"kind": "rodas5p_embedded_u8", "strict_residual_accounting": False},
        controller={"kind": "predictive_pi", "safety": 0.9},
        dense_output={"kind": "w_filtered_quintic", "enabled": False},
        storage={"kind": "preallocated_workspace", "alter_fp_semantics": False},
        fallback={"kind": "protected_jf_rodas5p", "transactional": True, "quarantined": False},
        feature_set=["default"],
        exact_coefficients={},
        parent_ids=[],
        mutation_operator="seed",
        seed=0,
    )

    # 0. Protected baseline
    s_prot = CandidateSpec(
        mode="Closure",
        stage_family="ProtectedJfRodas5p",
        stage_count=8,
        **{
            **base_common,
            "linear_solver": {"kind": "gmres_into", "restart_cap": 40, "maxiter": 400},
            "preconditioner": {"kind": "none", "theta": 0.0, "enabled": False, "exact_exit": False},
            "projection": {"projection_dim": 0, "min_projection_cosine": 0.0, "poly_degree": 1, "contraction_gate": 0.5},
            "module_mask": ["M01", "M02", "M04", "M09", "M23", "M25", "M26"],
        },
    )

    # 1. G3 reference
    s_g3 = CandidateSpec(
        mode="Closure",
        stage_family="G3CurrentW",
        stage_count=8,
        **{
            **base_common,
            "module_mask": ["M01", "M02", "M04", "M06", "M07", "M09", "M23", "M25", "M26"],
        },
    )

    # 2. FRG reference
    s_frg = CandidateSpec(
        mode="Closure",
        stage_family="FrgCurrentW",
        stage_count=8,
        **{
            **base_common,
            "preconditioner": {"kind": "diagonal_shift", "theta": 0.75, "enabled": True, "exact_exit": True},
            "projection": {"projection_dim": 8, "min_projection_cosine": 0.20, "poly_degree": 2, "contraction_gate": 0.5},
            "correction": {"max_basis_amplification": 500.0, "transpose_adaptive_tol": True, "stage_safety": 5e-4, "tight_g3_rtol_guard": 0.0},
            "module_mask": ["M01", "M02", "M04", "M06", "M07", "M09", "M10", "M23", "M25", "M26"],
        },
    )

    # 3. F01 G3-FRG Hybrid
    s_f01 = CandidateSpec(
        mode="Closure",
        stage_family="F01_G3FrgHybrid",
        stage_count=8,
        **{
            **base_common,
            "projection": {"projection_dim": 10, "min_projection_cosine": 0.25, "poly_degree": 1, "contraction_gate": 0.5},
            "correction": {"max_basis_amplification": 128.0, "transpose_adaptive_tol": False, "stage_safety": 1e-4, "tight_g3_rtol_guard": 1e-7},
            "module_mask": ["M01", "M02", "M04", "M06", "M07", "M09", "M10", "M23", "M25", "M26"],
        },
    )

    # 4. F02 Kutta38-RosW43L (Discovery, quarantined)
    s_f02 = CandidateSpec(
        mode="Discovery",
        stage_family="F02_Kutta38RosW43L",
        stage_count=4,
        **{
            **base_common,
            "dependency_graph": {"kind": "kutta38_rosw43l_4stage", "critical_depth": 4},
            "explicit_tableau": {"kind": "kutta38_rk4", "order": 4},
            "implicit_tableau": {"kind": "rosw_order3_lstable", "order": 3, "embedded": 2, "r_inf": "0"},
            "jacobian_policy": {"kind": "arbitrary_w_or_exact_j", "reuse": "per_step"},
            "W_policy": {"kind": "M_minus_h_gamma_W", "gamma": "1/2"},
            "linear_solver": {"kind": "small_pivoted_lu_verified", "restart_cap": 1, "maxiter": 1},
            "preconditioner": {"kind": "none", "theta": 0.0, "enabled": False, "exact_exit": False},
            "projection": {"projection_dim": 0, "min_projection_cosine": 0.0, "poly_degree": 1, "contraction_gate": 0.5},
            "estimator": {"kind": "dyadic_w_order2", "strict_residual_accounting": True},
            "dense_output": {"kind": "c1_cubic_hermite", "enabled": True},
            "fallback": {"kind": "protected_jf_rodas5p", "transactional": True, "quarantined": True},
            "module_mask": ["M01", "M02", "M03", "M09", "M11", "M18", "M23", "M25", "M26"],
            "exact_coefficients": KUTTA38_ROSW43L_EXACT,
        },
    )

    # 5. F03 RosImex43LStableSA (Discovery, quarantined)
    s_f03 = CandidateSpec(
        mode="Discovery",
        stage_family="F03_RosImex43LStableSA",
        stage_count=4,
        **{
            **base_common,
            "dependency_graph": {"kind": "rosimex_4stage_sa_proj", "critical_depth": 4},
            "explicit_tableau": {"kind": "kutta38_explicit_part", "order": 4},
            "implicit_tableau": {"kind": "rosimex_lstable_order3_sa", "order": 3, "embedded": 2, "stiffly_accurate_dae_projection": True},
            "jacobian_policy": {"kind": "stiff_part_j_imp_only", "reuse": "per_step"},
            "W_policy": {"kind": "M_minus_h_gamma_JI", "gamma": "1/2"},
            "mass_policy": {"kind": "singular_index1_dae_supported", "skip_residual_guard": False},
            "linear_solver": {"kind": "small_pivoted_lu_verified", "restart_cap": 1, "maxiter": 1},
            "preconditioner": {"kind": "none", "theta": 0.0, "enabled": False, "exact_exit": False},
            "projection": {"projection_dim": 0, "min_projection_cosine": 0.0, "poly_degree": 1, "contraction_gate": 0.5},
            "estimator": {"kind": "dyadic_w_order2", "strict_residual_accounting": True},
            "dense_output": {"kind": "c1_cubic_hermite", "enabled": True},
            "fallback": {"kind": "protected_jf_rodas5p", "transactional": True, "quarantined": True},
            "module_mask": ["M01", "M02", "M03", "M09", "M11", "M18", "M23", "M24", "M25", "M26"],
            "exact_coefficients": KUTTA38_ROSW43L_EXACT,
        },
    )

    # 6. F04 Unified DOPRI5 specialization (Discovery verification seed)
    s_f04 = CandidateSpec(
        mode="Discovery",
        stage_family="F04_UnifiedDopri5",
        stage_count=7,
        **{
            **base_common,
            "dependency_graph": {"kind": "dopri5_7stage_fsal", "critical_depth": 7},
            "explicit_tableau": {"kind": "dopri5_order5", "order": 5, "embedded": 4},
            "implicit_tableau": {"kind": "none", "order": 0},
            "jacobian_policy": {"kind": "none", "reuse": "none"},
            "W_policy": {"kind": "identity", "gamma": "0"},
            "linear_solver": {"kind": "explicit_direct", "restart_cap": 1, "maxiter": 1},
            "preconditioner": {"kind": "none", "theta": 0.0, "enabled": False, "exact_exit": False},
            "projection": {"projection_dim": 0, "min_projection_cosine": 0.0, "poly_degree": 1, "contraction_gate": 0.5},
            "fallback": {"kind": "protected_jf_rodas5p", "transactional": True, "quarantined": True},
            "module_mask": ["M01", "M02", "M09", "M23", "M25", "M26"],
            "exact_coefficients": DOPRI5_EXACT,
        },
    )

    # 7. F05 Adaptive Structured Deterministic Portfolio
    s_f05 = CandidateSpec(
        mode="Closure",
        stage_family="F05_Portfolio",
        stage_count=8,
        **{
            **base_common,
            "projection": {"projection_dim": 10, "min_projection_cosine": 0.25, "poly_degree": 1, "contraction_gate": 0.5},
            "module_mask": ["M01", "M02", "M04", "M06", "M07", "M09", "M10", "M22", "M23", "M24", "M25", "M26"],
        },
    )

    # 8. F06 Numerical-mode Zero-Allocation Band-to-Dense & H30 Mass
    s_f06 = CandidateSpec(
        mode="Numerical",
        stage_family="F06_BandDenseZeroAlloc",
        stage_count=8,
        **{
            **base_common,
            "jacobian_policy": {"kind": "banded_preallocated_dense_workspace", "reuse": "workspace"},
            "mass_policy": {"kind": "h30_safe_mass_dense_lu", "skip_residual_guard": False},
            "linear_solver": {"kind": "mass_dense_lu_h30", "restart_cap": 1, "maxiter": 1},
            "preconditioner": {"kind": "none", "theta": 0.0, "enabled": False, "exact_exit": False},
            "projection": {"projection_dim": 0, "min_projection_cosine": 0.0, "poly_degree": 1, "contraction_gate": 0.5},
            "storage": {"kind": "zero_alloc_band_dense_workspace", "alter_fp_semantics": False},
            "module_mask": ["M01", "M02", "M05", "M09", "M18", "M23", "M25", "M26"],
        },
    )

    # 9. F07 Spatial-Temporal Opt-In r=2 Co-design
    s_f07 = CandidateSpec(
        mode="Closure",
        stage_family="F07_R2Spatiotemporal",
        stage_count=8,
        **{
            **base_common,
            "preconditioner": {"kind": "mol_r2_line_penta", "theta": 1.0, "enabled": True, "exact_exit": False},
            "projection": {"projection_dim": 10, "min_projection_cosine": 0.25, "poly_degree": 1, "contraction_gate": 0.5},
            "module_mask": ["M01", "M02", "M04", "M06", "M07", "M09", "M19", "M20", "M23", "M25", "M26"],
        },
    )

    return [s_prot, s_g3, s_frg, s_f01, s_f02, s_f03, s_f04, s_f05, s_f06, s_f07]
