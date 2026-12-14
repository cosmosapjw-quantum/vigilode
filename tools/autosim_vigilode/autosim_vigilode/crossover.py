"""Mathematically admissible crossover (`M13_algebraic_convex_crossover`) between two parents.

Only crosses compatible parameter subspaces (never mixes incompatible stage families
or violates exact-rational order conditions).
"""

from __future__ import annotations

import copy
from fractions import Fraction
import random
from typing import Any

from .canonicalize import candidate_id, canonical_rational_str
from .mutation import CORE_MODULES


def crossover_candidates(
    parent_a: dict[str, Any],
    parent_b: dict[str, Any],
    seed: int,
) -> dict[str, Any]:
    """Perform typed, mathematically admissible crossover (`M13_algebraic_convex_crossover`)."""
    rng = random.Random(int(seed))
    pid_a = parent_a.get("candidate_id") or candidate_id(parent_a)
    pid_b = parent_b.get("candidate_id") or candidate_id(parent_b)

    child = copy.deepcopy(parent_a)
    fam_a = parent_a["stage_family"]
    fam_b = parent_b["stage_family"]

    mf_fams = {"F01_G3FrgHybrid", "G3CurrentW", "FrgCurrentW", "ProtectedJfRodas5p", "F05_Portfolio"}
    rdi_fams = {"F02_Kutta38RosW43L", "F03_RosImex43LStableSA"}

    if fam_a in mf_fams and fam_b in mf_fams:
        # Cross projection / preconditioner / correction / restart knobs across matrix-free families
        child["mode"] = "Closure"
        if fam_a != fam_b:
            child["stage_family"] = "F01_G3FrgHybrid"
        for k in ("projection_dim", "min_projection_cosine", "poly_degree", "contraction_gate"):
            if rng.random() < 0.5 and k in parent_b.get("projection", {}):
                child["projection"][k] = copy.deepcopy(parent_b["projection"][k])
        for k in ("max_basis_amplification", "transpose_adaptive_tol", "stage_safety", "tight_g3_rtol_guard"):
            if rng.random() < 0.5 and k in parent_b.get("correction", {}):
                child["correction"][k] = copy.deepcopy(parent_b["correction"][k])
        if rng.random() < 0.5:
            child["preconditioner"] = copy.deepcopy(parent_b["preconditioner"])
        if rng.random() < 0.5:
            child["linear_solver"]["restart_cap"] = parent_b["linear_solver"]["restart_cap"]
    elif fam_a in rdi_fams and fam_b in rdi_fams:
        # Convex midpoint crossover of exact-rational embedded weights b_hat (preserves order 2!)
        child["mode"] = "Discovery"
        child["fallback"]["quarantined"] = True
        ec_a = parent_a.get("exact_coefficients", {})
        ec_b = parent_b.get("exact_coefficients", {})
        if ec_a.get("gamma") == ec_b.get("gamma") and ec_a.get("b") == ec_b.get("b"):
            bh_a = [Fraction(x) for x in ec_a.get("b_hat", [])]
            bh_b = [Fraction(x) for x in ec_b.get("b_hat", [])]
            if len(bh_a) == len(bh_b) and bh_a:
                bh_mid = [(bh_a[i] + bh_b[i]) * Fraction(1, 2) for i in range(len(bh_a))]
                child["exact_coefficients"]["b_hat"] = [canonical_rational_str(x) for x in bh_mid]
        if rng.random() < 0.5:
            child["implicit_tableau"]["stiffly_accurate_dae_projection"] = parent_b["implicit_tableau"].get(
                "stiffly_accurate_dae_projection", False
            )
    else:
        # Incompatible stage families -> union safe compatible module masks only, keeping parent_a's engine
        pass

    child["module_mask"] = sorted(
        set(parent_a.get("module_mask", [])) | set(parent_b.get("module_mask", [])) | CORE_MODULES
    )
    child["mass_policy"]["skip_residual_guard"] = False
    if child["mode"] == "Numerical":
        child["storage"]["alter_fp_semantics"] = False
    if child["mode"] == "Closure":
        child["fallback"]["allow_false_success"] = False
    if child["mode"] == "Discovery":
        child["fallback"]["quarantined"] = True

    child["parent_ids"] = list(dict.fromkeys([pid_a, pid_b]))
    child["mutation_operator"] = "M13_algebraic_convex_crossover"
    child["seed"] = int(seed)
    child["candidate_id"] = candidate_id(child)
    return child
