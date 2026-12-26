"""The fixed Rust --eval-candidate ABI. A serialized knob is not an activation witness."""
from __future__ import annotations

import math
from typing import Any

from .canonicalize import canonicalize_candidate_semantics
from .grammar import seed_candidates


def unbound_axes(spec: dict[str, Any]) -> list[str]:
    """Reject edits outside the subset mapped to the selected Rust family.

    Fixed seeds name the implementation. They do not establish that the
    embedded weights or each module in its descriptive mask were exercised.
    """
    fam = spec["stage_family"]
    base = next(s.to_dict() for s in seed_candidates() if s.stage_family == fam)
    actual = canonicalize_candidate_semantics(spec)
    expected = canonicalize_candidate_semantics(base)
    allowed = {}
    if fam in ("F01_G3FrgHybrid", "FrgCurrentW", "G3CurrentW"):
        allowed = {
            "projection": ["projection_dim", "min_projection_cosine", "poly_degree", "contraction_gate"],
            "preconditioner": ["enabled", "exact_exit"],
            "linear_solver": ["restart_cap"],
            "correction": ["max_basis_amplification", "transpose_adaptive_tol", "stage_safety"],
            "estimator": ["strict_residual_accounting"],
        }
        if fam == "F01_G3FrgHybrid":
            allowed["correction"].append("tight_g3_rtol_guard")
    elif fam == "F03_RosImex43LStableSA":
        allowed = {"implicit_tableau": ["stiffly_accurate_dae_projection"]}

    for axis, keys in allowed.items():
        for key in keys:
            a, b = spec[axis].get(key), base[axis][key]
            if isinstance(b, float):
                if type(a) not in (int, float) or not math.isfinite(a):
                    return [axis + "." + key]
            elif type(a) is not type(b):
                return [axis + "." + key]
            expected[axis][key] = actual[axis][key]
    # _finalize explicitly sets this existing Closure invariant.
    if spec["mode"] == "Closure" and actual["fallback"].get("allow_false_success") is False:
        expected["fallback"]["allow_false_success"] = False
    return sorted(k for k in actual.keys() | expected.keys() if actual.get(k) != expected.get(k))


def expected_cells(family, rtols):
    """Expected case, category, tolerance triples from autosim_evolution_bench.rs."""
    if family == "F06_BandDenseZeroAlloc":
        return [(f"f06_band_as_dense_n{n}", "numerical_la_band", 0.) for n in (64, 180)]
    if family == "F07_R2Spatiotemporal":
        methods = ("protected_jf_rodas5p", "g3_composite_proj8_poly1_line_penta",
                   "f01_g3_frg_hybrid_line_penta", "f01_g3_frg_hybrid_line_spd", "wcg_direct_probe")
        return [(f"r2_cart64_{m}", "spatial_r2_sbp4", 1e-6) for m in methods] + [
            ("r2_sphere_fv4_nsd_16x32", "spatial_r2_sphere", 1e-12)]
    if family in ("F02_Kutta38RosW43L", "F03_RosImex43LStableSA", "F04_UnifiedDopri5"):
        cases = [(name, kind, t) for name, kind in (
            ("scalar_linear_decay", "scalar_linear"),
            ("noncommuting_split_e_h0_l_h0", "noncommuting_split")) for t in rtols]
        if family != "F04_UnifiedDopri5":
            cases.append(("nonautonomous_index1_dae", "index1_dae", 1e-6))
        return cases
    return [(f"{k}_n{n}", k, t) for k in ("regular_stiff", "osc_stiff", "nonnormal")
            for n in (24, 64) for t in rtols]


def check_response(req, raw):
    if not isinstance(raw, dict) or any(raw.get(k) != req[k] for k in ("candidate_id", "family", "mode")):
        raise ValueError("request/response identity mismatch")
    expected = expected_cells(req["family"], req["rtols"])
    rows = raw["cases"]
    observed = [(r["case_id"], r["category"], r["rtol"]) for r in rows]
    if len(rows) != len(expected) or set(observed) != set(expected):
        raise ValueError("missing, duplicate or unexpected benchmark cells")
    for r in rows:
        for flag in ("success", "false_success"):
            if type(r[flag]) is not bool:
                raise ValueError("invalid result flag")
        for k in ("endpoint_error", "peak_error", "constraint_defect", "invariant_drift",
                  "positivity_violation", "wall_seconds", "dense_error"):
            if k == "dense_error" and r[k] is None:
                continue
            if type(r[k]) not in (int, float) or not math.isfinite(r[k]) or r[k] < 0:
                raise ValueError(f"invalid {k}")
        for k in ("jvp_calls", "rhs_calls", "linear_solves", "pc_apps", "rejected_steps"):
            if type(r[k]) is not int or r[k] < 0:
                raise ValueError(f"invalid {k}")
    if type(raw["false_success_total"]) is not int or raw["false_success_total"] != sum(r["false_success"] for r in rows):
        raise ValueError("false-success tally mismatch")
