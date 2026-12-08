#!/usr/bin/env python3
"""DRAFT_NOT_FROZEN — Fresh confirmatory corpus generator specification for Attempt 2 (AF-5e).

DO NOT EXECUTE THIS SCRIPT WITHOUT EXPLICIT OWNER APPROVAL OF OQ-1, OQ-2, AND A FROZEN
PRE-REGISTRATION TEXT (PREREG-AF5-MASS-FAST-DEFAULT-R2-20261208-DRAFT).

Disjointness guarantees:
- Excludes all 48 spent CM1..CM6 instances and CM6I from RL-N18.
- Excludes calibration cases E1, E2, E3.
- Excludes all AF-5a synthetic test problems and seed 0xAF50202612080001
  (dimensions {65, 128, 256}, syn_diag_dae_*, syn_dense_dae_*).
- Exercises orders both <= 64 and > 64 (e.g., n = 96, 192) to cover both the
  in-place small-LU path and the AF-5 preallocated faer in-place LU path.
"""
import argparse
import sys

DRAFT_STATUS = "DRAFT_NOT_FROZEN"
PROPOSED_SEED_DOMAIN = "TBD_BY_OWNER_AT_FREEZE_DISJOINT_FROM_RL_N18_AND_0xAF50202612080001"
EXCLUDED_DIMENSIONS_FOR_SYNTHETIC_MATCH = {65, 128, 256}

PROPOSED_FAMILIES = [
    {"id": "CM1R2_pendulum_index1_alt", "family": "pendulum_index1", "n": 5, "params_note": "new (L, g, theta0) disjoint from RL-N18 CM1"},
    {"id": "CM2R2_linear_dae_diag_n24", "family": "linear_dae", "n": 24, "params_note": "singular diagonal mass, fresh seed"},
    {"id": "CM3R2_linear_dae_transformed_n40", "family": "linear_dae_transformed", "n": 40, "params_note": "orthogonal basis transform, dense singular mass"},
    {"id": "CM4R2a_fem_consistent_mass_n96", "family": "fem_consistent_mass", "n": 96, "params_note": "n > 64 (disjoint from {65,128,256}), non-diagonal mass"},
    {"id": "CM4R2b_fem_consistent_mass_n192", "family": "fem_consistent_mass", "n": 192, "params_note": "n > 64 (disjoint from {65,128,256}), non-diagonal mass"},
    {"id": "CM5R2_mol_dirichlet_dae_n48", "family": "mol_dirichlet_dae", "n": 48, "params_note": "non-autonomous boundary forcing, fresh frequencies"},
    {"id": "CM6R2_vdp_reduced_regular", "family": "vdp_reduced", "n": 2, "params_note": "regular branch, fresh initial state"},
    {"id": "CM6R2I_vdp_reduced_impasse", "family": "vdp_reduced_impasse", "n": 2, "is_impasse": True, "params_note": "impasse test (G-MF-8), fresh initial state"},
]


def main() -> int:
    parser = argparse.ArgumentParser(description="DRAFT_NOT_FROZEN confirmatory corpus generator stub")
    parser.add_argument(
        "--owner-approved-oq1-oq2",
        action="store_true",
        help="Required only AFTER owner resolves OQ-1, approves OQ-2, and freezes the pre-registration.",
    )
    args = parser.parse_args()
    if not args.owner_approved_oq1_oq2 or DRAFT_STATUS != "FROZEN":
        print(
            "BLOCKED: MASS_FAST_PROMOTION_GATE_R2_DRAFT is DRAFT_NOT_FROZEN and awaits owner answers to OQ-1 and OQ-2. "
            "No confirmatory corpus generated.",
            file=sys.stderr,
        )
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
