"""24-axis typed candidate DSL specification and schema validation."""

from __future__ import annotations

from dataclasses import asdict, dataclass, field
from typing import Any

from .canonicalize import candidate_id, canonicalize_candidate_semantics

VALID_MODES = ("Numerical", "Closure", "Discovery")
VALID_STAGE_FAMILIES = (
    "F01_G3FrgHybrid",
    "G3CurrentW",
    "FrgCurrentW",
    "ProtectedJfRodas5p",
    "F02_Kutta38RosW43L",
    "F03_RosImex43LStableSA",
    "F04_UnifiedDopri5",
    "F05_Portfolio",
    "F06_BandDenseZeroAlloc",
    "F07_R2Spatiotemporal",
)

REQUIRED_24_AXES = (
    "mode",
    "stage_family",
    "stage_count",
    "dependency_graph",
    "explicit_tableau",
    "implicit_tableau",
    "jacobian_policy",
    "W_policy",
    "mass_policy",
    "linear_solver",
    "preconditioner",
    "projection",
    "correction",
    "estimator",
    "controller",
    "dense_output",
    "storage",
    "fallback",
    "module_mask",
    "feature_set",
    "exact_coefficients",
    "parent_ids",
    "mutation_operator",
    "seed",
)


@dataclass
class CandidateSpec:
    """Full 24-axis typed VigilODE candidate representation."""

    mode: str
    stage_family: str
    stage_count: int
    dependency_graph: dict[str, Any]
    explicit_tableau: dict[str, Any]
    implicit_tableau: dict[str, Any]
    jacobian_policy: dict[str, Any]
    W_policy: dict[str, Any]
    mass_policy: dict[str, Any]
    linear_solver: dict[str, Any]
    preconditioner: dict[str, Any]
    projection: dict[str, Any]
    correction: dict[str, Any]
    estimator: dict[str, Any]
    controller: dict[str, Any]
    dense_output: dict[str, Any]
    storage: dict[str, Any]
    fallback: dict[str, Any]
    module_mask: list[str]
    feature_set: list[str]
    exact_coefficients: dict[str, Any]
    parent_ids: list[str] = field(default_factory=list)
    mutation_operator: str = "seed"
    seed: int = 0

    def to_dict(self) -> dict[str, Any]:
        d = asdict(self)
        d["candidate_id"] = candidate_id(d)
        return d

    def canonical_semantics(self) -> dict[str, Any]:
        return canonicalize_candidate_semantics(asdict(self))

    @property
    def cid(self) -> str:
        return candidate_id(asdict(self))


def validate_candidate_dict(raw: dict[str, Any]) -> tuple[bool, list[str]]:
    """Type-check all 24 required axes and mode invariants; returns `(ok, errors)`."""
    errors: list[str] = []
    if not isinstance(raw, dict):
        return False, ["candidate must be a JSON object"]
    for axis in REQUIRED_24_AXES:
        if axis not in raw:
            errors.append(f"missing required axis: {axis}")
    if errors:
        return False, errors

    for axis in REQUIRED_24_AXES[3:18] + ("exact_coefficients",):
        if not isinstance(raw[axis], dict):
            errors.append(f"expected object for {axis}")
    if errors:
        return False, errors
    mode = raw["mode"]
    if mode not in VALID_MODES:
        errors.append(f"invalid mode {mode!r}; expected one of {VALID_MODES}")

    fam = raw["stage_family"]
    if fam not in VALID_STAGE_FAMILIES:
        errors.append(f"invalid stage_family {fam!r}")

    sc = raw["stage_count"]
    if not isinstance(sc, int) or isinstance(sc, bool) or not (1 <= sc <= 16):
        errors.append(f"invalid stage_count {sc!r}; must be int in 1..16")

    proj = raw["projection"]
    if isinstance(proj, dict):
        pd = proj.get("projection_dim", 0)
        if not isinstance(pd, int) or isinstance(pd, bool) or not (0 <= pd <= 16):
            errors.append(f"projection_dim out of bounds: {pd!r}")
        pdeg = proj.get("poly_degree", 1)
        if not isinstance(pdeg, int) or isinstance(pdeg, bool) or not (1 <= pdeg <= 4):
            errors.append(f"poly_degree out of bounds: {pdeg!r}")
        cos = proj.get("min_projection_cosine", 0.25)
        if not isinstance(cos, (int, float)) or isinstance(cos, bool) or not (0.0 <= float(cos) <= 1.0):
            errors.append(f"min_projection_cosine out of [0,1]: {cos!r}")
        gate = proj.get("contraction_gate", 0.5)
        if gate != "INACTIVE_POLY1":
            if not isinstance(gate, (int, float)) or isinstance(gate, bool) or not (0.0 < float(gate) < 1.0):
                errors.append(f"contraction_gate out of (0,1): {gate!r}")

    # Mode-specific invariants (Section 5.1-5.3)
    if mode == "Numerical":
        if raw["storage"].get("alter_fp_semantics", False):
            errors.append("Numerical mode forbids floating-point semantic changes (FMA/fast-math)")
        if raw["mass_policy"].get("skip_residual_guard", False):
            errors.append("skipping mass residual guard is unconditionally forbidden")

    if mode == "Closure":
        if raw["fallback"].get("allow_false_success", False):
            errors.append("Closure mode forbids relaxing false-success rejection")

    if mode == "Discovery":
        if not raw["fallback"].get("quarantined", True):
            errors.append("Discovery candidates MUST remain quarantined and never inherit approval")

    if not isinstance(raw["module_mask"], list) or not all(isinstance(m, str) for m in raw["module_mask"]):
        errors.append("module_mask must be list[str]")
    if not isinstance(raw["parent_ids"], list) or not all(isinstance(p, str) for p in raw["parent_ids"]):
        errors.append("parent_ids must be list[str]")
    if not isinstance(raw["seed"], int) or isinstance(raw["seed"], bool):
        errors.append("seed must be an integer")

    return len(errors) == 0, errors
