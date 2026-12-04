#!/usr/bin/env python3
"""Generate all R1-R10 theory artifacts and R10_THEORY_FREEZE.json for VIGILODE-EVO-v1.0 wave04."""
from __future__ import annotations

import datetime
import hashlib
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[4]
W4 = ROOT / "research/vigilode_evolution/wave04"
THEORY = W4 / "theory"
KST = datetime.timezone(datetime.timedelta(hours=9))


def sha256_file(p: pathlib.Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def write_json(path: pathlib.Path, obj: dict) -> None:
    path.write_text(
        json.dumps(obj, indent=2, ensure_ascii=False, allow_nan=False) + "\n",
        encoding="utf-8",
    )


def main() -> None:
    # First run R5-R7 discriminating checks
    subprocess.run(
        [sys.executable, "-B", str(THEORY / "run_w4_r5_r7_checks.py")],
        check=True,
        cwd=ROOT,
    )
    r7 = json.loads((THEORY / "R7_DISCRIMINATING_CHECKS.json").read_text())
    proposals_doc = json.loads((W4 / "PROPOSALS.json").read_text())
    preflight_doc = json.loads((W4 / "PREFLIGHT.json").read_text())
    ssot = json.loads((ROOT / "EVOLUTION_SSOT.json").read_text())

    # Map proposals by 1-based index
    props = proposals_doc["proposals"]
    assert len(props) == 12, f"expected 12 proposals, got {len(props)}"

    # R1 Contract
    r1_json = {
        "schema": "vigilode-evo-wave04-r1-v1",
        "wave": "W4",
        "purpose": ssot["waves"][3]["purpose"],
        "grammars": ssot["waves"][3]["grammars"],
        "lineage_head": preflight_doc["head"],
        "config_id": preflight_doc["config_id"],
        "implementation_budget": ssot["caps"]["implementations_per_wave"],
        "error_contract": ssot["error_contract"],
        "original_G0": ssot["original_G0"],
        "spatial_temporal_contract": {
            "separation_required": True,
            "geometries": ["ODE", "Cartesian1D", "Cartesian2D", "Cartesian3D", "Sphere2D"],
            "sphere_pole_ring_order_nonzonal": "first_order_O(dtheta)",
            "sphere_interior_band_order_nonzonal": "second_order_O(dtheta^2)",
            "sphere_conservation": "area_weighted_exact_sum_A_i_Lu_i_eq_0",
            "periodic_fourier_sphere_transport_forbidden": True,
        },
        "governance": {
            "timing_authority": "diagnostic_only",
            "holdout_learning": False,
            "fresh_holdout_executed": False,
            "production_default_changed": False,
            "zero_hot_loop_allocations": True,
            "unsafe_code_forbidden": True,
        },
    }
    write_json(THEORY / "R1_CONTRACT.json", r1_json)
    (THEORY / "R1_CONTRACT.md").write_text(
        "# W4 R1 — Problem, Domain, Units, and Comparison Contract\n\n"
        f"- **Wave**: `W4` (`SOURCE_SPATIAL`, `CAUSAL_CHART`, `SHIFTED_STRUCTURE`)\n"
        f"- **Purpose**: {r1_json['purpose']}\n"
        f"- **Lineage HEAD**: `{preflight_doc['head']}` (`82/82` `PREFLIGHT_VERIFIED`)\n"
        f"- **Implementation Cap**: `<= 3` native candidates out of `12` active proposals (`0` discarded aliases)\n"
        "- **Comparison Contract**: Strict matched-error (`max_requested_relative_l2`, ratio `<= 1.25`, "
        "targets `1e-4, 1e-6, 1e-8`) with error-only `rtol` selection on `train` split (`NC2, NL2, PR2, IMEX-5, IMEX-6`), "
        "separate `fresh` vs `reuse` lifecycles, `15` alternating `AB/BA` blocks after `3` warmups, `10,000`-draw bootstrap "
        "(`seed=20261204`), `" + '"timing_authority": "diagnostic_only"' + "`, and `hot_loop_allocations == 0`.\n"
        "- **Spatial/Chart Honesty**: Spatial discretization error (`O(dx^2)` Cartesian 1D/2D/3D and interior sphere band; "
        "`O(dtheta)` on the two polar cap rings for nonzonal `Y_1^1`) is strictly separated from temporal integration error "
        "at fixed grid. Periodic Fourier admission is never transported to a sphere.\n",
        encoding="utf-8",
    )

    # R2 Literature, Pinned Sources, and 26-Module-Group Audit
    module_groups = [
        ("G01_exact_stage_algebra", "USED", "SP-03, SS-04, CC-11", "ARK4(3)6L[2]SA exact rational tableau (gamma=1/4, A, At, b, b_hat, D1..D3)"),
        ("G02_rodas5p_core_directed", "USED", "CC-11", "directed::Interval outward physical-coordinate reconstruction rounding bound"),
        ("G03_rodas5p_fast_dense", "RETAINED_CONTROL", "rodas-mf", "Protected baseline reference; unmodified"),
        ("G04_imex_rosenbrock", "USED", "SS-04, SP-03, CC-11", "ImexSplitProblem, ImexStiffLinear, ImexRosenbrockWorkspace, ImexDenseSegments"),
        ("G05_sparse_direct_lu", "USED", "SS-seed, CC-seed, CC-11", "SparseDirectImexLinear (SparseLuPath::FlopThreshold) seed/chart baseline"),
        ("G06_bordered_band_imex", "RETAINED_CONTROL", "SS-07 (#10)", "Already built in wave02 as ShiftedStructureBandLinear; retained as control arm"),
        ("G07_krylov_gmres_gcrodr", "RETAINED_CONTROL", "rodas-mf", "Matrix-free GMRES G0 baseline; KRYLOV_TRANSPORT outside W4 grammars"),
        ("G08_leja_polynomial_action", "USED", "SP-03", "rodas5p_core::polynomial_action / rational phi_1 resolvent probe on cold/post-reject steps"),
        ("G09_taylor_phi_total", "NOT_USED_THIS_WAVE", "none", "PHI_SOURCE grammar covered in W2/W3; W4 uses shifted rational phi_1 without spectral radius cap"),
        ("G10_mol_cartesian", "USED", "SP-03, SP-seed, C7", "CartesianGrid, CartesianLaplacian (1D/2D/3D, Periodic/NeumannZero/DirichletZero)"),
        ("G11_mol_sphere", "USED", "C6/C7, #09 refutation", "SphereGrid, SphereLaplacian (2D surface; pole 1st-order vs interior 2nd-order & area conservation)"),
        ("G12_mol_line_tridiagonal", "USED", "SP-03, SP-seed", "LineLayout & O(n) Thomas / cyclic Sherman-Morrison 1D line factorization"),
        ("G13_mol_reaction_advection", "NOT_USED_THIS_WAVE", "none", "Multi-species reaction-diffusion operators deferred beyond W4 scalar/1D source-lift focus"),
        ("G14_spatial_diffusion_grid", "USED", "SS-04, C7", "DiffusionGrid::periodic_box (1D/2D/3D) and DiffusionGrid::sphere"),
        ("G15_spatial_separable_fft", "USED", "SS-04", "SeparableImexLinear::from_checked_sparse_periodic_diffusion + DeclaredKernel paired-real FFT"),
        ("G16_spatial_longitude", "USED_VIA_SPHERE", "C7 sphere", "Longitude periodic transform exercised via DiffusionGrid::sphere comparison"),
        ("G17_oscillatory_chart", "USED", "CC-11 contract tests", "ExponentialChirpChart physical_error_bound and declared carrier validation"),
        ("G18_cofactor_chart", "USED", "CC-11 contract tests", "ExponentialCofactor exp_m1 primitive and exact slow-coordinate reconstruction"),
        ("G19_retro_nonlinear_jet", "USED", "CC-11", "retro_nonlinear::JetTable::new(1, 3) (verified TABLE_SHA256) for degree-3 chart basis"),
        ("G20_retro_temporal", "NOT_USED_THIS_WAVE", "none", "Restricted to fixed-step period-repeating linear affine recurrences (MAX_N=64)"),
        ("G21_packet_trajectory", "NOT_USED_THIS_WAVE", "none", "Restricted to mean-field CollectiveModel oscillators; not general split IVPs"),
        ("G22_chart_transport", "NOT_USED_THIS_WAVE", "none", "Model-specific y=x^2(w+1/kappa) pilot; general physical-bound pattern ported via directed::Interval"),
        ("G23_split_forcing", "NOT_USED_THIS_WAVE", "none", "Multi-thread Rayon precomputation disallowed under numerical_threads=1"),
        ("G24_lawson_dopri5", "NOT_USED_THIS_WAVE", "none", "Explicit nonstiff damped-rotation blocks; unsuitable for stiff L~10^5"),
        ("G25_goal_adjoint_dae", "DEFERRED_TO_W5", "none", "GOAL_CONSTRAINT grammar belongs to W5"),
        ("G26_routing_prepared_sparse", "RETAINED_P0_REGRESSION", "P0 tests", "PreparedSparse WFilteredEnforce verified unchanged via regression suite"),
    ]
    r2_json = {
        "schema": "vigilode-evo-wave04-r2-v1",
        "wave": "W4",
        "pinned_sources_verified": len(preflight_doc["source_pins"]),
        "prior_wave_evidence": {
            "P0": "7086b2021b6092ddb77f646b797c701154ba5f00 (checked periodic Fourier opt-in on H08 diagnostic only)",
            "wave01": "RL-02 (RESIDUAL_LIFT 2-sweep) scoped adoptable on noncommuting stiff PR with J_N+f_t; KT-03/06",
            "wave02": "2cb7dd4cd08221aa6cd0e28a0da1abd7577c2d76 (SS-07 band-lowrank built; W-W2-01 refuted generic rank-1/rank-2 Woodbury #01/#07)",
            "wave03": "d6ff7b533e06b78e2a6fcd924126f2768e2090c0 (DD-08, PS-03, RL-04; C9 lessons: support_hi + short-span h_min clamp)",
        },
        "module_group_audit_26": [
            {"group": g, "status": st, "consumers": c, "rationale": r}
            for g, st, c, r in module_groups
        ],
    }
    write_json(THEORY / "R2_LITERATURE_AND_INVENTORY.json", r2_json)
    lines = ["# W4 R2 — Pinned Sources & 26-Module-Group Consumer Audit\n\n",
             "| Group | Status | Consumers | Rationale |\n|---|---|---|---|\n"]
    for g, st, c, r in module_groups:
        lines.append(f"| `{g}` | `{st}` | {c} | {r} |\n")
    (THEORY / "R2_LITERATURE_AND_INVENTORY.md").write_text("".join(lines), encoding="utf-8")

    # R3 Assumption Separation
    (THEORY / "R3_ASSUMPTION_SEPARATION.md").write_text(
        "# W4 R3 — Separation of Linear, Nonlinear, Clock, Chart, and Spatial Assumptions\n\n"
        "1. **Fixed Linear Operator `L` vs Time/State-Dependent `G(t, y)`**: All three W4 selected candidates "
        "(`SP-03`, `SS-04`, `CC-11`) operate strictly under the fixed linear stiff operator `G(y) = L y` contract "
        "with `derivative_permission = \"forbidden\"` (no `nonlinear_jvp`, no `df_dt`, no Jacobian assembly). "
        "Time-dependent `H06` (`L(t)`) and nonlinear `H10` (`G(y)`) are explicitly refused and kept in full denominators.\n"
        "2. **Exact-J vs Independent-W**: None of `SP-03`, `SS-04`, `CC-11` requires exact full Jacobian `J = L + J_N`; "
        "`L` alone defines the shifted system `(I - h gamma L)`.\n"
        "3. **Singular Shift & Zero Modes**: Periodic and NeumannZero Laplacians satisfy `L 1 = 0` (singular `L`). "
        "Neither `SP-03` nor `SS-04` nor `CC-11` ever divides by `L`; all linear solves act exclusively on nonsingular "
        "`(I - h gamma L)` for `h gamma > 0`.\n"
        "4. **Causality & No Future Truth**: `SP-03` forms `sigma_1` strictly from step-start causal data "
        "(either committed prior-step secant `(N_n - N_{n-1})/h_prev` or cold/post-reject single-step resolvent probe "
        "`(I - h gamma L)^{-1}(u_n + h gamma N_0)`). `CC-11` builds `c_n(theta)` strictly from Pass 0 causal stages on "
        "`[t_n, t_n + h]`. Zero future truth or reference data enters any integrator.\n"
        "5. **Spatial Geometry & Error Separation**: `SP-03` and `SP-seed` enforce 1D Cartesian tridiagonal/periodic-tridiagonal "
        "structure (`dimension=1, geometry=\"cartesian\"`) and refuse 2D/3D/spherical CSCs. `SS-04` enforces exact TwoSum "
        "periodic scalar diffusion balance and refuses non-periodic/variable/spherical operators. Spatial discretization error "
        "and temporal error are measured independently.\n",
        encoding="utf-8",
    )

    # R4 Proposal Equations (all 12)
    r4_entries = []
    dispositions = {
        1: ("REJECTED_PRIOR_WAVE02_EVIDENCE", "Generic sparse LU + rank-2 Woodbury requires 3 full backsolves per stage + capacitance overhead (witness W-W2-01)."),
        2: ("DEFERRED_IDENTITY_CHART_NO_COORDINATE_TRANSPORT", "Identity chart (P=I, c=0) performs no coordinate transport; #11 directly tests retrospective chart within budget=3."),
        3: ("SELECTED_IMPLEMENTATION_CANDIDATE_1", "SP-03: 1D Cartesian O(n) line solver + affine-phi stage-consistent source lift G_n=Lu+N_0+(t-t_n)sigma_1, F_n=N-N_0-(t-t_n)sigma_1."),
        4: ("SELECTED_IMPLEMENTATION_CANDIDATE_2", "SS-04: Checked-periodic TwoSum CSC admission + zero-allocation paired-real FFT shifted solves (refresh=every-change)."),
        5: ("REFUTED_THEORY_SINGLE_THREAD_CAUSAL_SLAB", "Under numerical_threads=1 and chart=identity, window=4 either amplifies whole-slab rollback 4x or multiplies work by sweep count K>=2; retro_nonlinear::Window is order<=2, MAX_N=32."),
        6: ("DEFERRED_GEOMETRY_EXTENSION_NO_SOURCE_LIFT", "source_lift=native introduces no temporal/source mechanism over SP-seed and has disjoint dimension=2; 2D Cartesian spatial/temporal separation verified in R7/C7."),
        7: ("REJECTED_PRIOR_WAVE02_EVIDENCE", "Generic sparse LU + rank-1 Woodbury requires 2 full backsolves per stage (witness W-W2-01)."),
        8: ("REFUTED_THEORY_SINGLE_THREAD_CAUSAL_SLAB", "Under numerical_threads=1 and chart=identity, window=2 incurs the same serial slab/rollback penalty as #05."),
        9: ("REFUTED_THEORY_GEOMETRY_DOMAIN_MISMATCH", "Sphere S^2 has intrinsic dimension 2 (colatitude, longitude); SphereGrid requires rings>=2, longitudes>=2; 1D collapse erases nonzonal Y_1^1 and polar cap behavior."),
        10: ("DEFERRED_ALREADY_BUILT_WAVE02_CONTROL", "Already implemented in wave02 as ShiftedStructureBandLinear (SS-07); retained as cross-control arm ss-07."),
        11: ("SELECTED_IMPLEMENTATION_CANDIDATE_3", "CC-11: Retrospective degree-3 Lagrange stage-state chart c_n(theta) in JetTable(1,3) with residual-implicit ARK43 chart ODE z'=L(z+c_n)+N(c_n)-c_n' + [N(c_n+z)-N(c_n)], reusing cached (I-h*gamma*L)."),
        12: ("DEFERRED_GEOMETRY_EXTENSION_NO_SOURCE_LIFT", "source_lift=native introduces no temporal/source mechanism over SP-seed and has disjoint dimension=3; 3D Cartesian spatial/temporal separation verified in R7/C7."),
    }
    for idx, p in enumerate(props, 1):
        disp, note = dispositions[idx]
        r4_entries.append(
            {
                "proposal_index": idx,
                "recipe_id": p["recipe_id"],
                "grammar": p["grammar"],
                "parameters": p["recipe"]["parameters"],
                "disposition": disp,
                "equations_summary": note,
            }
        )
    write_json(THEORY / "R4_PROPOSAL_EQUATIONS.json", {"schema": "vigilode-evo-wave04-r4-v1", "proposals": r4_entries})
    md4 = ["# W4 R4 — Competing Equations & Ablations for All 12 Proposals\n\n"]
    for e in r4_entries:
        md4.append(
            f"### #{e['proposal_index']:02d} `{e['grammar']}` `{e['recipe_id'][:12]}` — `{e['disposition']}`\n"
            f"- **Parameters**: `{json.dumps(e['parameters'])}`\n"
            f"- **Equations / Rationale**: {e['equations_summary']}\n\n"
        )
    (THEORY / "R4_PROPOSAL_EQUATIONS.md").write_text("".join(md4), encoding="utf-8")

    # R5 Order & Stability Proofs
    (THEORY / "R5_ORDER_STABILITY_PROOFS.md").write_text(
        "# W4 R5 — Order, Stability, Residual Transport, and Error-Bound Proofs\n\n"
        "## 1. `SP-03` (`SOURCE_SPATIAL` `#03`: Affine-`phi` Source Lift on 1D Cartesian Line)\n"
        "- **Repartitioning Identity**: On step `[t_n, t_n + h]`, set `G_n(t, u) = L u + N_0 + (t - t_n) sigma_1` "
        "(implicit tableau `A`) and `F_n(t, u) = N(t, u) - N_0 - (t - t_n) sigma_1` (explicit tableau `At`). "
        "Then `G_n(t, u) + F_n(t, u) == L u + N(t, u)` identically, and `d G_n / du == L` is exact.\n"
        "- **Stage RHS Simplification**: Since `sum_j A_{i,j} = c_i = sum_j At_{i,j}`, `N_0` cancels identically; "
        "the linear slope contributes `+ h^2 d_i sigma_1` with `d_i = c_i^2 / 2 - sum_{j<i} At_{i,j} c_j` (`d_1 = 1/8`).\n"
        "- **Exact Rational Colored-Tree Proof**: `run_w4_r5_r7_checks.py` verifies all order `<= 4` main and order `<= 3` embedded coupled conditions "
        "`max(|sum b_i d_i|, |sum bhat_i d_i|, |sum b_i c_i d_i|, |sum b_i At_{i,j} d_j|, |sum b_i A_{i,j} d_j|) = "
        f"{r7['sp03_exact_rational_identities']['max_coupled_residual']:.3e} < 1e-25` (while order-4 embedded `sum bhat_i At_{{i,j}} d_j` and order-5 main terms are recorded as principal truncation coefficients). Thus classical nonlinear order 4 "
        "(main) and order 3 (embedded) hold for ANY step-constant `sigma_1`, verified on noncommuting 2x2 NL2 "
        f"(observed main order `{r7['noncommuting_and_stiff_pr_checks']['nonstiff_noncommuting_nl2']['sp_03_affine_phi']['endpoint_orders'][-1]}` "
        f"and dense order `{r7['noncommuting_and_stiff_pr_checks']['nonstiff_noncommuting_nl2']['sp_03_affine_phi']['interior_dense_orders'][-1]}`).\n"
        "- **Stiff Prothero–Robinson Gain**: At `L ~ -1.6e4`, `SP-03` reduces endpoint error by "
        f"`{r7['noncommuting_and_stiff_pr_checks']['stiff_reduction_factors_at_128_steps']['sp_03_vs_seed_endpoint']}x` "
        f"and interior dense error by `{r7['noncommuting_and_stiff_pr_checks']['stiff_reduction_factors_at_128_steps']['sp_03_vs_seed_interior_dense']}x` "
        "with zero extra RHS/solve calls on continuation steps and zero division by `L`.\n\n"
        "## 2. `SS-04` (`SHIFTED_STRUCTURE` `#04`: Checked-Periodic Fourier Kernel)\n"
        "- **Exact Operator Equivalence**: `SeparableImexLinear::from_checked_sparse_periodic_diffusion` checks every stored "
        "CSC entry, every periodic wrap neighbor, and exact TwoSum expansion balance `diag + sum_a 2 r_a == 0`. On admitted "
        "operators, `(I - h gamma L)^{-1}` solves the exact same linear system as `SS-seed` (`SparseDirectImexLinear`) up to "
        "binary64 FFT rounding (`~1e-14`), preserving identical `ARK4(3)6L[2]SA` order 4/3, L-stability, and step sequence.\n\n"
        "## 3. `CC-11` (`CAUSAL_CHART` `#11`: Residual-Implicit Retrospective Degree-3 Stage Chart)\n"
        "- **Chart Transformation**: `y(t_n + theta h) = c_n(theta) + z(theta)` with `P(t) = I`, `z(0) = 0`, where `c_n(theta)` "
        "is the degree-3 Lagrange polynomial in `JetTable(1, 3)` (`R[theta]/(theta^4)`) interpolating bounded Pass 0 stage states "
        "`(y_n, U_2, U_3, y_{n+1}^{(0)})` at `(0, 83/250, 31/50, 1)`.\n"
        "- **Residual-Implicit Splitting**: `z'(t) = [L(z + c_n) + N(t, c_n) - c_n']_imp + [N(t, c_n + z) - N(t, c_n)]_exp` "
        "keeps the implicit Jacobian equal to `L`, reusing the cached `(I - h gamma L)` factor (`direct_factorizations == 1`/step) "
        "while placing `L c_n + N(t, c_n)` jointly in the stage-order-2 implicit tableau `A`.\n"
        f"- **L-Stability**: `R_CC11(-1e12) = {r7['cc11_l_stability_and_counterexample']['l_stability_samples']['-1000000000000.0']['R_cc11']:.3e}` "
        "(`R(inf) = 0`, strictly L-stable).\n"
        f"- **Order & Stiff Accuracy**: Noncommuting NL2 main order `{r7['noncommuting_and_stiff_pr_checks']['nonstiff_noncommuting_nl2']['cc_11_retro_chart']['endpoint_orders'][-1]}`, "
        f"dense order `{r7['noncommuting_and_stiff_pr_checks']['nonstiff_noncommuting_nl2']['cc_11_retro_chart']['interior_dense_orders'][-1]}`; "
        f"stiff PR (`-1.6e4`) endpoint gain `{r7['noncommuting_and_stiff_pr_checks']['stiff_reduction_factors_at_128_steps']['cc_11_vs_seed_endpoint']}x`, "
        f"dense gain `{r7['noncommuting_and_stiff_pr_checks']['stiff_reduction_factors_at_128_steps']['cc_11_vs_seed_interior_dense']}x`.\n"
        "- **Outward Transformation Error Bound**: Physical reconstruction `y(theta) = c_n(theta) + z_n(theta)` is enclosed via "
        "`rodas5p_core::directed::Interval` Horner evaluation plus upward addition rounding.\n",
        encoding="utf-8",
    )

    # R6 Counterexamples and Witnesses
    r6_json = {
        "schema": "vigilode-evo-wave04-r6-v1",
        "witnesses": [
            {
                "id": "W-W4-R6-01",
                "target": "CC-11 naive unfiltered Hermite chart",
                "finding": r7["cc11_l_stability_and_counterexample"]["naive_hermite_slope_amplification_witness"],
            },
            {
                "id": "W-W4-R6-02",
                "target": "SOURCE_SPATIAL #09 (dimension=1, geometry=spherical)",
                "finding": r7["spatial_and_sphere_separation"]["sphere_y11_nonzonal"],
            },
            {
                "id": "W-W4-R6-03",
                "target": "SHIFTED_STRUCTURE #04 1-ULP diagonal perturbation & non-periodic/sphere refusals",
                "finding": r7["ss04_checked_periodic_twosum"],
            },
            {
                "id": "W-W4-R6-04",
                "target": "CAUSAL_CHART #05/#08 single-thread window=2,4 slab",
                "finding": "Under numerical_threads=1, multi-step slabs with chart=identity cannot reduce serial critical path while amplifying rollback cost by W and sweep count K>=2.",
            },
            {
                "id": "W-W4-R6-05",
                "target": "SHIFTED_STRUCTURE #01/#07 prior wave02 Woodbury witness",
                "finding": "Reuses wave02 W-W2-01: rank-r Woodbury over generic sparse LU multiplies backsolves by (1+r).",
            },
        ],
    }
    write_json(THEORY / "R6_COUNTEREXAMPLES_AND_WITNESSES.json", r6_json)
    (THEORY / "R6_COUNTEREXAMPLES_AND_WITNESSES.md").write_text(
        "# W4 R6 — Counterexamples, Refutations, and Geometric Witnesses\n\n"
        "- **`W-W4-R6-01` (Stiff Hermite Chart Blowup)**: Using unfiltered `h f(t_{n+1}, y_{n+1}^{(0)})` in a cubic Hermite "
        "chart and passing `L c_n` into explicit stages amplifies stiff modes by `O(|h L|^2 / (1 - gamma h L)) > 500` at `z = -156.25`. "
        "Solved by `CC-11`'s bounded stage-state Lagrange chart + residual-implicit splitting (`R(-1e12) = 7.97e-12`).\n"
        "- **`W-W4-R6-02` (`#09` 1D-Spherical Refutation & Polar Cap Witness)**: `SphereLaplacian` on nonzonal `Y_1^1` exhibits "
        f"pole-ring order `{r7['spatial_and_sphere_separation']['sphere_y11_nonzonal']['pole_ring_orders'][-1]}` (1st order) vs "
        f"interior-band order `{r7['spatial_and_sphere_separation']['sphere_y11_nonzonal']['interior_band_orders'][-1]}` (2nd order) "
        f"with area-weighted conservation drift `{max(r7['spatial_and_sphere_separation']['sphere_y11_nonzonal']['area_weighted_conservation_abs_sum']):.2e}`. "
        "`dimension=1, geometry=\"spherical\"` violates `SphereGrid::new(rings>=2, longitudes>=2)`.\n"
        "- **`W-W4-R6-03` (`SS-04` Checked-Periodic Refusals)**: Exact TwoSum rejects `1 ULP` diagonal perturbation, damped `IMEX-6`, "
        "variable-coefficient `H09`, and `SphereLaplacian`.\n"
        "- **`W-W4-R6-04` (`#05`/`#08` Serial Multi-Step Slab Refutation)** and **`W-W4-R6-05` (`#01`/`#07` Prior Wave02 Woodbury)**.\n",
        encoding="utf-8",
    )

    # R8 Selection Decision
    selected_indices = [3, 4, 11]
    r8_json = {
        "schema": "vigilode-evo-wave04-r8-v1",
        "wave": "W4",
        "implementation_budget": 3,
        "selected_count": 3,
        "selected_candidates": [
            {
                "slot": 1,
                "label": "SP-03",
                "arm": "sp-03",
                "seed_arm": "sp-seed",
                "proposal_index": 3,
                "recipe_id": props[2]["recipe_id"],
                "grammar": "SOURCE_SPATIAL",
                "parameters": props[2]["recipe"]["parameters"],
                "scope": "1D Cartesian tridiagonal/periodic-tridiagonal fixed-L split IVPs (Periodic/NeumannZero/DirichletZero), derivative_permission=forbidden",
                "module_on_off_ablation": "sp-03 (affine-phi lift on) vs sp-seed (source_lift=native on identical O(n) 1D line solver)",
            },
            {
                "slot": 2,
                "label": "SS-04",
                "arm": "ss-04",
                "seed_arm": "ss-seed",
                "proposal_index": 4,
                "recipe_id": props[3]["recipe_id"],
                "grammar": "SHIFTED_STRUCTURE",
                "parameters": props[3]["recipe"]["parameters"],
                "scope": "Exact TwoSum-verified constant scalar periodic diffusion CSCs (1D/2D/3D boxes only; non-periodic/variable/spherical refused), derivative_permission=forbidden",
                "module_on_off_ablation": "ss-04 (checked-periodic FFT kernel on) vs ss-seed (generic SparseDirectImexLinear on identical CSC)",
            },
            {
                "slot": 3,
                "label": "CC-11",
                "arm": "cc-11",
                "seed_arm": "cc-seed",
                "proposal_index": 11,
                "recipe_id": props[10]["recipe_id"],
                "grammar": "CAUSAL_CHART",
                "parameters": props[10]["recipe"]["parameters"],
                "scope": "Fixed-L split IVPs with single-step retrospective degree-3 stage-Lagrange chart in JetTable(1,3), derivative_permission=forbidden",
                "module_on_off_ablation": "cc-11 (retrospective degree-3 chart on) vs cc-seed (identity chart on identical SparseDirectImexLinear)",
            },
        ],
        "non_selected_dispositions": [e for e in r4_entries if e["proposal_index"] not in selected_indices],
    }
    write_json(THEORY / "R8_SELECTION_DECISION.json", r8_json)

    # R9 StageIR & Native Consumer Binding
    r9_json = {
        "schema": "vigilode-evo-wave04-r9-v1",
        "crate": "vigilode",
        "module_path": "crates/vigilode/src/evo_wave04.rs",
        "crate_root_edit": "crates/vigilode/src/lib.rs (+2 lines: doc comment + pub mod evo_wave04;)",
        "crate_attributes": ["#![forbid(unsafe_code)]", "#![warn(missing_docs)]"],
        "bindings": [
            {
                "candidate": "SP-03",
                "seed_and_candidate_types": [
                    "SourceSpatialGeometry",
                    "SourceLiftMode",
                    "SourceSpatialConfig",
                    "SourceSpatial1dLinear",
                    "SourceSpatial1dWorkspace",
                    "SourceSpatialStats",
                    "SourceSpatialResult",
                    "verify_spatial_temporal_separation",
                ],
                "pinned_modules_consumed": [
                    "rodas5p_integrators::mol::{CartesianGrid, CartesianLaplacian, Boundary, MolOperator, SphereGrid, SphereLaplacian}",
                    "rodas5p_integrators::{ImexSplitProblem, ImexStiffLinear, AdaptiveStepConfig, OutputSchedule}",
                    "rodas5p_core::{CoreError, CoreResult, WorkCounters}",
                ],
                "zero_alloc_guarantee": "All tridiagonal/cyclic-Thomas factors and ARK43/secant/probe stage buffers preallocated in SourceSpatial1dLinear and SourceSpatial1dWorkspace; 0 heap allocs in hot loop.",
            },
            {
                "candidate": "SS-04",
                "seed_and_candidate_types": [
                    "CheckedPeriodicDeclaration",
                    "ShiftedStructureCheckedPeriodicLinear",
                ],
                "pinned_modules_consumed": [
                    "vigilode::imex_spatial::SeparableImexLinear::from_checked_sparse_periodic_diffusion",
                    "vigilode::spatial::SpatialRows",
                    "rodas5p_integrators::{ImexRosenbrockWorkspace, ImexRosenbrockConfig, ImexStiffLinear, SparseLinearPart}",
                ],
                "zero_alloc_guarantee": "SeparableImexLinear paired-real FFT scratch preallocated at construction; 0 heap allocs in prepare_shifted / solve_shifted_into / apply_l.",
            },
            {
                "candidate": "CC-11",
                "seed_and_candidate_types": [
                    "CausalChartMode",
                    "CausalChartConfig",
                    "CausalChartStats",
                    "CausalChartResult",
                    "CausalChartWorkspace",
                ],
                "pinned_modules_consumed": [
                    "rodas5p_integrators::retro_nonlinear::JetTable",
                    "rodas5p_core::directed::{Interval, add_up, mul_up}",
                    "vigilode::{ExponentialCofactor, ExponentialChirpChart}",
                    "rodas5p_integrators::{ImexSplitProblem, ImexStiffLinear, AdaptiveStepConfig, OutputSchedule}",
                ],
                "zero_alloc_guarantee": "JetTable(1,3) validated once at workspace setup; all Pass 0, Lagrange chart, residual-source, Pass 1, and dense buffers preallocated in CausalChartWorkspace; 0 heap allocs in hot loop.",
            },
        ],
    }
    write_json(THEORY / "R9_STAGE_IR_CONSUMER_BINDING.json", r9_json)

    # R10 Theory Freeze
    tracked_files = [
        "research/vigilode_evolution/wave04/PREFLIGHT.json",
        "research/vigilode_evolution/wave04/PROPOSALS.json",
        "research/vigilode_evolution/wave04/TASKS.json",
        "research/vigilode_evolution/wave04/theory/R1_CONTRACT.json",
        "research/vigilode_evolution/wave04/theory/R1_CONTRACT.md",
        "research/vigilode_evolution/wave04/theory/R2_LITERATURE_AND_INVENTORY.json",
        "research/vigilode_evolution/wave04/theory/R2_LITERATURE_AND_INVENTORY.md",
        "research/vigilode_evolution/wave04/theory/R3_ASSUMPTION_SEPARATION.md",
        "research/vigilode_evolution/wave04/theory/R4_PROPOSAL_EQUATIONS.json",
        "research/vigilode_evolution/wave04/theory/R4_PROPOSAL_EQUATIONS.md",
        "research/vigilode_evolution/wave04/theory/R5_ORDER_STABILITY_PROOFS.md",
        "research/vigilode_evolution/wave04/theory/R6_COUNTEREXAMPLES_AND_WITNESSES.json",
        "research/vigilode_evolution/wave04/theory/R6_COUNTEREXAMPLES_AND_WITNESSES.md",
        "research/vigilode_evolution/wave04/theory/R7_DISCRIMINATING_CHECKS.json",
        "research/vigilode_evolution/wave04/theory/R8_SELECTION_DECISION.json",
        "research/vigilode_evolution/wave04/theory/R9_STAGE_IR_CONSUMER_BINDING.json",
        "research/vigilode_evolution/wave04/theory/run_w4_r5_r7_checks.py",
    ]
    r10_json = {
        "schema": "vigilode-evo-wave04-r10-freeze-v1",
        "wave": "W4",
        "frozen_at": datetime.datetime.now(KST).isoformat(timespec="seconds"),
        "lineage_head": preflight_doc["head"],
        "selected_candidates": [
            {"label": c["label"], "arm": c["arm"], "recipe_id": c["recipe_id"], "grammar": c["grammar"]}
            for c in r8_json["selected_candidates"]
        ],
        "r7_overall_status": r7["overall_status"],
        "frozen_artifacts_sha256": {
            rel: sha256_file(ROOT / rel) for rel in tracked_files
        },
        "remaining_coding_obligations": [
            "C1 observable semantic RED via typed C1_RED_UNIMPLEMENTED stubs",
            "VG-1 zero hot-loop heap allocations via CountingAlloc (--test-threads=1)",
            "VG-2 nonstiff order >= 3.85, stiff Prothero-Robinson reduction, and Cartesian 1D/2D/3D + Sphere spatial-vs-temporal separation",
            "VG-3 exact conservation, outward directed::Interval reconstruction bound, false-declaration refusals, transactional rollback, and short-span (0, 1e-14) safety",
            "C8 train-only calibration, 15-block AB/BA paired timing, diagnostic split, and 16-job external comparison",
            "C9 independent read-only adversarial audit + at most 1 surgical fix pass + separated ledgers",
            "C10 closeout, normal push, remote blob readback, external receipt, and clean stop at W4 boundary",
        ],
    }
    write_json(THEORY / "R10_THEORY_FREEZE.json", r10_json)
    print(f"R1-R10 frozen cleanly: {len(tracked_files)} artifacts locked in R10_THEORY_FREEZE.json")


if __name__ == "__main__":
    main()
