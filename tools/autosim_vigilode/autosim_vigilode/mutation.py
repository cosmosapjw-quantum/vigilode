"""Typed deterministic mutation operators (`M01..M15`) over the 24-axis candidate DSL.

Every operator preserves mode safety invariants:
- `Numerical` never alters FP semantics (`alter_fp_semantics = False`) or skips mass residual guards.
- `Closure` never allows false-success relaxation.
- `Discovery` ALWAYS keeps `fallback.quarantined = True` and never inherits approval.
"""

from __future__ import annotations

import copy
from fractions import Fraction
import random
from typing import Any

from .canonicalize import candidate_id, canonical_rational_str
from .grammar import BROKEN_SCALAR_SPLIT_EXACT, DOPRI5_EXACT, KUTTA38_ROSW43L_EXACT
from .registry import MODULE_META

ALL_MODULES = [f"M{i:02d}" for i in range(1, 27)]
CORE_MODULES = {"M01", "M02", "M09", "M23", "M25", "M26"}
MF_OPTIONAL_MODULES = ["M03", "M04", "M06", "M07", "M08", "M10", "M11", "M12", "M13", "M14", "M20", "M22", "M24"]
SPATIAL_MODULES = ["M19", "M20", "M21"]
PROJECTION_DIMS = [0, 4, 6, 8, 10, 12, 16]
POLY_DEGREES = [1, 2, 3, 4]
COSINES = [0.05, 0.10, 0.15, 0.20, 0.25, 0.35, 0.50]
CONTRACTION_GATES = [0.25, 0.40, 0.50, 0.65, 0.80]
AMPLIFICATIONS = [32.0, 64.0, 128.0, 256.0, 500.0, 1000.0]
STAGE_SAFETIES = [1e-5, 5e-5, 1e-4, 5e-4, 1e-3, 5e-3]
TIGHT_GUARDS = [0.0, 1e-8, 1e-7, 1e-6]
RESTART_CAPS = [8, 12, 16, 24, 32, 40]
THETAS = [0.5, 0.65, 0.75, 0.85, 1.0]


def _finalize(
    child: dict[str, Any],
    parent_ids: list[str],
    op_id: str,
    seed: int,
) -> dict[str, Any]:
    child["parent_ids"] = list(dict.fromkeys(parent_ids))
    child["mutation_operator"] = op_id
    child["seed"] = int(seed)
    # Enforce hard safety invariants unconditionally
    child["mass_policy"]["skip_residual_guard"] = False
    if child["mode"] == "Numerical":
        child["storage"]["alter_fp_semantics"] = False
    if child["mode"] == "Closure":
        child["fallback"]["allow_false_success"] = False
    if child["mode"] == "Discovery":
        child["fallback"]["quarantined"] = True
    child["module_mask"] = sorted(set(child["module_mask"]) | CORE_MODULES)
    child["candidate_id"] = candidate_id(child)
    return child


def _compatible_optional_pool(spec: dict[str, Any]) -> list[str]:
    fam = spec["stage_family"]
    if fam in ("F01_G3FrgHybrid", "G3CurrentW", "FrgCurrentW", "ProtectedJfRodas5p", "F05_Portfolio"):
        return list(MF_OPTIONAL_MODULES)
    if fam == "F07_R2Spatiotemporal":
        return ["M04", "M06", "M07", "M10", "M19", "M20", "M21", "M22"]
    if fam in ("F02_Kutta38RosW43L", "F03_RosImex43LStableSA", "F04_UnifiedDopri5"):
        return ["M03", "M05", "M11", "M14", "M17", "M18", "M22", "M24"]
    return ["M05", "M18", "M22", "M24"]


def mutate_candidate(
    parent: dict[str, Any],
    op_id: str,
    seed: int,
    *,
    counterexample_hint: str | None = None,
) -> dict[str, Any]:
    """Apply one of the 15 typed mutation operators (`M01..M15`, except `M13` crossover
    which delegates to `crossover.py` if two parents are needed)."""
    rng = random.Random(int(seed))
    child = copy.deepcopy(parent)
    pid = parent.get("candidate_id") or candidate_id(parent)
    pool = _compatible_optional_pool(child)
    mask = set(child.get("module_mask", []))

    if op_id == "M01_toggle_single_module":
        m = rng.choice(pool)
        if m in mask and m not in CORE_MODULES:
            mask.remove(m)
        else:
            mask.add(m)
        child["module_mask"] = sorted(mask)
        return _finalize(child, [pid], op_id, seed)

    if op_id == "M02_substitute_compatible_module":
        active_opt = [m for m in mask if m in pool and m not in CORE_MODULES]
        inactive_opt = [m for m in pool if m not in mask]
        if active_opt and inactive_opt:
            out_m = rng.choice(active_opt)
            in_m = rng.choice(inactive_opt)
            mask.remove(out_m)
            mask.add(in_m)
        elif inactive_opt:
            mask.add(rng.choice(inactive_opt))
        child["module_mask"] = sorted(mask)
        return _finalize(child, [pid], op_id, seed)

    if op_id == "M03_pair_combine":
        a, b = rng.sample(pool, min(2, len(pool)))
        # Only add pairs whose MODULE_META does not declare incompatibility
        if b not in MODULE_META.get(a, {}).get("incompatible_modules", []):
            mask.add(a)
            mask.add(b)
        child["module_mask"] = sorted(mask)
        return _finalize(child, [pid], op_id, seed)

    if op_id == "M04_typed_hyperedge_combine":
        k = min(3, len(pool))
        chosen = rng.sample(pool, k)
        for m in chosen:
            mask.add(m)
        child["module_mask"] = sorted(mask)
        return _finalize(child, [pid], op_id, seed)

    if op_id == "M05_stage_add_remove":
        if child["stage_family"] in ("F02_Kutta38RosW43L", "F03_RosImex43LStableSA"):
            cur = bool(child["implicit_tableau"].get("stiffly_accurate_dae_projection", False))
            child["implicit_tableau"]["stiffly_accurate_dae_projection"] = not cur
            child["stage_family"] = "F03_RosImex43LStableSA" if not cur else "F02_Kutta38RosW43L"
            child["mode"] = "Discovery"
            child["fallback"]["quarantined"] = True
        else:
            # Toggle stage_safety / projection activation
            child["projection"]["projection_dim"] = 0 if child["projection"]["projection_dim"] > 0 else 8
        return _finalize(child, [pid], op_id, seed)

    if op_id == "M06_stage_dependency_rewire":
        if child["stage_family"] in ("F01_G3FrgHybrid", "G3CurrentW", "FrgCurrentW"):
            fams = ["F01_G3FrgHybrid", "G3CurrentW", "FrgCurrentW"]
            child["stage_family"] = rng.choice([f for f in fams if f != child["stage_family"]])
            child["dependency_graph"] = {
                "kind": f"{child['stage_family'].lower()}_8stage_dag",
                "critical_depth": 8,
            }
        elif child["stage_family"] in ("F02_Kutta38RosW43L", "F03_RosImex43LStableSA"):
            child["dependency_graph"] = {
                "kind": "kutta38_rosw43l_4stage_rewired",
                "critical_depth": 4,
            }
        return _finalize(child, [pid], op_id, seed)

    if op_id == "M07_constraint_preserving_tableau_perturb":
        # Exact rational perturbation in Discovery mode:
        # Either exact Kutta38-RosW43L with exact rational embedded weight family
        # (b_hat = [t, 1/2 - 3t/2 + ..., ...] preserving sum b_hat = 1, b_hat^T c = 1/2, b_hat^T beta 1 = 1/2)
        # OR deliberate diagnostic perturbation that AS-G0..G3 catches!
        child["mode"] = "Discovery"
        child["fallback"]["quarantined"] = True
        if child["stage_family"] not in ("F02_Kutta38RosW43L", "F03_RosImex43LStableSA", "F04_UnifiedDopri5"):
            child["stage_family"] = "F03_RosImex43LStableSA"
            child["stage_count"] = 4
            child["exact_coefficients"] = copy.deepcopy(KUTTA38_ROSW43L_EXACT)
        ec = copy.deepcopy(child.get("exact_coefficients") or KUTTA38_ROSW43L_EXACT)
        if child["stage_family"] == "F04_UnifiedDopri5":
            ec = copy.deepcopy(DOPRI5_EXACT)
        else:
            # Exact-order-2-preserving embedded weight family for Kutta38-RosW43L:
            # c = [0, 1/3, 2/3, 1], beta*1 = [1/2, -1/6, 2/3, 1/2].
            # Solving sum b_hat = 1, b_hat.c = 1/2, b_hat.(beta*1) = 1/2 with parameter alpha = b_hat[0]:
            # Wait: check exact nullspace of [[1,1,1,1],[0,1/3,2/3,1],[1/2,-1/6,2/3,1/2]]:
            # v = (1, -3, 3, -1): 1-3+3-1=0, 0-1+2-1=0, 1/2+1/2+2-1/2 = 5/2 != 0!
            # Exact nullspace vector w = (w0, w1, w2, w3):
            # w0+w1+w2+w3=0, w1+2w2+3w3=0 => w2 = -2w3 - w1, w0 = w3 - w1? Check:
            # w1+2w2+3w3=0 => w1 = -2w2 - 3w3; w0 = -(w1+w2+w3) = w2 + 2w3.
            # Plug into 3*w0 - w1 + 4*w2 + 3*w3 = 0:
            # 3(w2+2w3) - (-2w2-3w3) + 4w2 + 3w3 = 9w2 + 12w3 = 0 => w2 = -4/3 w3!
            # Set w3 = 3 => w2 = -4, w1 = -2(-4)-9 = -1, w0 = -4+6 = 2!
            # Verify nullspace vector w = (2, -1, -4, 3):
            #   sum = 2-1-4+3 = 0
            #   w.c = 0 - 1/3 - 8/3 + 3 = 0
            #   w.(beta*1) = 1 + 1/6 - 8/3 + 3/2 = (6+1-16+9)/6 = 0 !! EXACT!
            variant = rng.choice(["order_preserving_emb_1", "order_preserving_emb_2", "order_preserving_emb_3", "diagnostic_broken_split"])
            if variant == "diagnostic_broken_split":
                ec = copy.deepcopy(BROKEN_SCALAR_SPLIT_EXACT)
                child["implicit_tableau"]["broken_scalar_split"] = True
            else:
                alpha_map = {
                    "order_preserving_emb_1": Fraction(1, 32),
                    "order_preserving_emb_2": Fraction(-1, 32),
                    "order_preserving_emb_3": Fraction(1, 16),
                }
                # Exact nullspace vector w = (1, -1, -1, 1) of [[1,1,1,1],[0,1/3,2/3,1],[1/2,-1/6,7/6,1/2]]:
                # preserves sum(b_hat)=1, b_hat.c=1/2, b_hat.(beta*1)=1/2 for all alpha != 1/8!
                alpha = alpha_map[variant]
                base_bh = [Fraction(0), Fraction(1, 2), Fraction(1, 2), Fraction(0)]
                null_w = [Fraction(1), Fraction(-1), Fraction(-1), Fraction(1)]
                new_bh = [base_bh[i] + alpha * null_w[i] for i in range(4)]
                ec["b_hat"] = [canonical_rational_str(x) for x in new_bh]
                child["implicit_tableau"]["broken_scalar_split"] = False
        child["exact_coefficients"] = ec
        return _finalize(child, [pid], op_id, seed)

    if op_id == "M08_imex_partition_shift":
        if child["stage_family"] in ("F02_Kutta38RosW43L", "F03_RosImex43LStableSA"):
            child["jacobian_policy"]["reuse"] = rng.choice(["per_step", "stiff_part_only"])
            child["implicit_tableau"]["stiffly_accurate_dae_projection"] = rng.choice([True, False])
            child["stage_family"] = (
                "F03_RosImex43LStableSA"
                if child["implicit_tableau"]["stiffly_accurate_dae_projection"]
                else "F02_Kutta38RosW43L"
            )
        else:
            child["jacobian_policy"]["reuse"] = rng.choice(["per_step", "reuse_within_step"])
        return _finalize(child, [pid], op_id, seed)

    if op_id == "M09_projection_degree_tune":
        child["projection"]["projection_dim"] = rng.choice(PROJECTION_DIMS)
        child["projection"]["poly_degree"] = rng.choice(POLY_DEGREES)
        child["projection"]["min_projection_cosine"] = rng.choice(COSINES)
        child["projection"]["contraction_gate"] = rng.choice(CONTRACTION_GATES)
        return _finalize(child, [pid], op_id, seed)

    if op_id == "M10_pc_jacobian_cross":
        enabled = rng.choice([True, True, False])
        child["preconditioner"]["enabled"] = enabled
        child["preconditioner"]["kind"] = "diagonal_shift" if enabled else "none"
        child["preconditioner"]["theta"] = rng.choice(THETAS) if enabled else 0.0
        child["preconditioner"]["exact_exit"] = rng.choice([False, False, True])
        child["linear_solver"]["restart_cap"] = rng.choice(RESTART_CAPS)
        return _finalize(child, [pid], op_id, seed)

    if op_id == "M11_estimator_swap":
        child["correction"]["stage_safety"] = rng.choice(STAGE_SAFETIES)
        child["correction"]["max_basis_amplification"] = rng.choice(AMPLIFICATIONS)
        child["correction"]["transpose_adaptive_tol"] = rng.choice([False, True])
        child["correction"]["tight_g3_rtol_guard"] = rng.choice(TIGHT_GUARDS)
        child["estimator"]["strict_residual_accounting"] = rng.choice([False, True])
        return _finalize(child, [pid], op_id, seed)

    if op_id == "M12_dense_formula_mutate":
        cur_kind = child["dense_output"].get("kind", "w_filtered_quintic")
        if child["mode"] == "Discovery":
            child["dense_output"]["kind"] = "c1_cubic_hermite"
            child["dense_output"]["enabled"] = True
        else:
            child["dense_output"]["kind"] = (
                "w_filtered_quintic" if cur_kind != "w_filtered_quintic" else "rodas5p_hermite_off"
            )
            child["dense_output"]["enabled"] = child["dense_output"]["kind"] == "w_filtered_quintic"
        return _finalize(child, [pid], op_id, seed)

    if op_id == "M14_counterexample_repair":
        # Targeted repair driven by diagnosed failure modes (e.g., FRG osc_stiff floor,
        # broken IMEX split, or nonnormal amplification blowup).
        hint = counterexample_hint or "frg_osc_stiff_floor"
        if hint == "broken_scalar_split" or child["implicit_tableau"].get("broken_scalar_split"):
            child["exact_coefficients"] = copy.deepcopy(KUTTA38_ROSW43L_EXACT)
            child["implicit_tableau"]["broken_scalar_split"] = False
            child["implicit_tableau"]["stiffly_accurate_dae_projection"] = True
            child["stage_family"] = "F03_RosImex43LStableSA"
        else:
            child["stage_family"] = "F01_G3FrgHybrid"
            child["mode"] = "Closure"
            child["projection"]["projection_dim"] = rng.choice([8, 10, 12])
            child["projection"]["poly_degree"] = 1
            child["projection"]["min_projection_cosine"] = rng.choice([0.25, 0.35])
            child["correction"]["max_basis_amplification"] = rng.choice([64.0, 128.0])
            child["correction"]["stage_safety"] = rng.choice([5e-5, 1e-4])
            child["correction"]["transpose_adaptive_tol"] = False
            child["correction"]["tight_g3_rtol_guard"] = 1e-7
            child["preconditioner"]["enabled"] = True
            child["preconditioner"]["exact_exit"] = False
        return _finalize(child, [pid], op_id, seed)

    if op_id == "M15_bridge_synthesis":
        target = rng.choice(["F05_Portfolio", "F07_R2Spatiotemporal", "F06_BandDenseZeroAlloc"])
        if target == "F05_Portfolio":
            child["mode"] = "Closure"
            child["stage_family"] = "F05_Portfolio"
            child["module_mask"] = sorted(mask | {"M04", "M06", "M07", "M10", "M22", "M24"})
        elif target == "F07_R2Spatiotemporal":
            child["mode"] = "Closure"
            child["stage_family"] = "F07_R2Spatiotemporal"
            child["module_mask"] = sorted(mask | {"M04", "M06", "M19", "M20", "M21", "M22"})
        else:
            child["mode"] = "Numerical"
            child["stage_family"] = "F06_BandDenseZeroAlloc"
            child["storage"]["alter_fp_semantics"] = False
            child["module_mask"] = sorted(mask | {"M05", "M18"})
        return _finalize(child, [pid], op_id, seed)

    raise ValueError(f"unsupported mutation operator: {op_id}")
