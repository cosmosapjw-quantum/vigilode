"""Canonical JSON & exact-rational normalization for content-addressed candidate/job IDs."""

from __future__ import annotations

from fractions import Fraction
import hashlib
import json
import math
from typing import Any


def canonical_rational_str(val: Any) -> str:
    """Normalize an integer, exact rational string, or Fraction to reduced `'p/q'` or `'p'`."""
    if isinstance(val, bool):
        raise ValueError("boolean cannot be converted to exact rational")
    if isinstance(val, Fraction):
        q = val
    elif isinstance(val, int):
        q = Fraction(val, 1)
    elif isinstance(val, str):
        q = Fraction(val.strip())
    elif isinstance(val, float):
        if not math.isfinite(val):
            raise ValueError(f"non-finite float cannot be rationalized: {val!r}")
        q = Fraction(val).limit_denominator(10**9)
    else:
        raise ValueError(f"unsupported rational value: {val!r}")
    return f"{q.numerator}" if q.denominator == 1 else f"{q.numerator}/{q.denominator}"


def canonicalize_value(val: Any) -> Any:
    """Recursively sort dict keys and reject NaN/Inf floats for deterministic hashing."""
    if isinstance(val, bool) or val is None or isinstance(val, (int, str)):
        return val
    if isinstance(val, float):
        if not math.isfinite(val):
            raise ValueError(f"non-finite float forbidden in canonical payload: {val!r}")
        # Collapse -0.0 to 0.0 for canonical stability
        return 0.0 if val == 0.0 else float(f"{val:.15g}")
    if isinstance(val, Fraction):
        return canonical_rational_str(val)
    if isinstance(val, (list, tuple)):
        return [canonicalize_value(x) for x in val]
    if isinstance(val, dict):
        return {str(k): canonicalize_value(v) for k, v in sorted(val.items(), key=lambda kv: str(kv[0]))}
    raise TypeError(f"cannot canonicalize type {type(val).__name__}")


def canonical_json(obj: Any) -> str:
    """Compact deterministic UTF-8 JSON with sorted keys and allow_nan=False."""
    return json.dumps(canonicalize_value(obj), sort_keys=True, separators=(",", ":"), allow_nan=False)


def sha256_text(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def sha256_obj(obj: Any) -> str:
    return sha256_text(canonical_json(obj))


def canonicalize_candidate_semantics(spec: dict[str, Any]) -> dict[str, Any]:
    """Strip lineage/seed metadata and neutralize algebraically dead parameters so
    mathematically identical candidates always map to the exact same `candidate_id`."""
    semantic = {
        k: v
        for k, v in spec.items()
        if k not in ("candidate_id", "parent_ids", "mutation_operator", "seed", "generation")
    }
    norm = canonicalize_value(semantic)
    # Normalize exact_coefficients rationals if present
    ec = norm.get("exact_coefficients")
    if isinstance(ec, dict):
        norm_ec = {}
        for k, v in sorted(ec.items()):
            if isinstance(v, list):
                if v and isinstance(v[0], list):
                    norm_ec[k] = [[canonical_rational_str(x) for x in row] for row in v]
                else:
                    norm_ec[k] = [canonical_rational_str(x) for x in v]
            elif v is not None:
                norm_ec[k] = canonical_rational_str(v)
        norm["exact_coefficients"] = norm_ec

    # Proven equivalence rule E_EQ_01 (M45): when poly_degree == 1, contraction_gate is dead.
    proj = norm.get("projection")
    if isinstance(proj, dict):
        if proj.get("poly_degree") == 1 and "contraction_gate" in proj:
            proj["contraction_gate"] = "INACTIVE_POLY1"
        if proj.get("projection_dim") == 0 and "min_projection_cosine" in proj:
            proj["min_projection_cosine"] = "INACTIVE_PROJ0"

    # Normalize sorted unique module_mask & feature_set
    if isinstance(norm.get("module_mask"), list):
        norm["module_mask"] = sorted(set(norm["module_mask"]))
    if isinstance(norm.get("feature_set"), list):
        norm["feature_set"] = sorted(set(norm["feature_set"]))

    return norm


def candidate_id(spec: dict[str, Any]) -> str:
    """Content-addressed SHA-256 identity of the mathematical/algorithmic candidate."""
    return sha256_obj(canonicalize_candidate_semantics(spec))


def job_id(
    cand_id: str,
    evaluator_version: str,
    execution_route: str,
    source_sha: str,
    binary_sha: str,
    suite_sha: str,
    cpu_id: str,
    seed: int,
) -> str:
    """Distinct execution job identity separating a candidate from its runtime evaluation."""
    return sha256_obj(
        {
            "candidate_id": cand_id,
            "evaluator_version": evaluator_version,
            "execution_route": execution_route,
            "source_sha": source_sha,
            "binary_sha": binary_sha,
            "suite_sha": suite_sha,
            "cpu_id": cpu_id,
            "seed": int(seed),
        }
    )
