#!/usr/bin/env python3
"""Generate R1-R10 theory artifacts and R10 SHA-256 freeze for VIGILODE-EVO-v1.0 wave03."""
import datetime
import hashlib
import json
import pathlib

ROOT = pathlib.Path("/home/cosmosapjw/worktrees/vigilode-coevolution-20261204").resolve()
THEORY = ROOT / "research/vigilode_evolution/wave03/theory"
PROPOSALS_PATH = ROOT / "research/vigilode_evolution/wave03/PROPOSALS.json"
R7_PATH = THEORY / "R7_DISCRIMINATING_CHECKS.json"


def sha256(path: pathlib.Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def write_json(path: pathlib.Path, obj):
    path.write_text(json.dumps(obj, indent=2, ensure_ascii=False, allow_nan=False) + "\n", encoding="utf-8")


def main():
    assert R7_PATH.is_file(), "Run run_w3_r5_r7_checks.py first"
    props = json.loads(PROPOSALS_PATH.read_text(encoding="utf-8"))
    r7 = json.loads(R7_PATH.read_text(encoding="utf-8"))
    catalog = json.loads((ROOT / "research/vigilode_evolution/20261204/inventory/SOURCE_CATALOG.json").read_text(encoding="utf-8"))

    # R1 Contract
    r1 = {
        "schema": "vigilode-evo-wave03-r1-contract-v1",
        "stage": "R1",
        "wave": "W3",
        "purpose": props["purpose"],
        "grammars": ["DENSE_DEFECT", "PHI_SOURCE", "RESIDUAL_LIFT"],
        "parent_commit": "2cb7dd4cd08221aa6cd0e28a0da1abd7577c2d76",
        "implementation_budget": 3,
        "proposal_denominator": 12,
        "discarded_inactive_aliases": 2,
        "targets": [1e-4, 1e-6, 1e-8],
        "metric": "max_requested_relative_l2",
        "timing_authority": "diagnostic_only",
        "original_G0_unchanged": True,
        "fresh_holdout_sealed": True,
        "wave_wall_cap_seconds": 7200.0,
        "native_caps": {"seconds": 120, "memory_gib": 8, "attempts": 10000, "threads": 1, "build_jobs": 4},
    }
    write_json(THEORY / "R1_CONTRACT.json", r1)
    (THEORY / "R1_CONTRACT.md").write_text(
        "# Wave03 R1: Calculable Question, Domain, Permissions & Finite Budget\n\n"
        "- **Wave**: `W3` (`DENSE_DEFECT`, `PHI_SOURCE`, `RESIDUAL_LIFT`)\n"
        "- **Parent Commit**: `2cb7dd4cd08221aa6cd0e28a0da1abd7577c2d76` (`wave02` closeout)\n"
        "- **Calculable Questions**:\n"
        "  1. (`DENSE_DEFECT`): On RODAS5P quartic continuous output with requested-only storage (`retained_segments == 0`, `output_can_clip_steps == false`), does replacing the single midpoint W-filtered defect probe (`1/2`) with 2 interior nodes (`1/3, 2/3`) eliminate midpoint-blind quartic error modes (`theta^2(1-theta)^2`) and improve matched-error work/accuracy vs `DD-seed` and `DD-off`?\n"
        "  2. (`PHI_SOURCE`): For exact symmetric nonpositive fixed-`L` sparse operators, does 2-stage strong-stiff-order-2 VoC ETD2RK (`PS-03`, `degree=8, source_order=2`) lift accuracy/step efficiency over order-1 `PS-seed` at zero extra `phi` actions/step (2 vs 2) and cut wall cost vs 4-stage `PS-12` (2 vs 4 `phi` actions/step)?\n"
        "  3. (`RESIDUAL_LIFT`): Across the RODAS5P split-`L` residual-lift sweep frontier `sweeps in {0, 1, 2}` (`omega = 1`), does `RL-04` (`sweeps = 1`) deliver a better loose/moderate-tolerance speed-accuracy trade-off than `RL-seed` (`sweeps = 0`) and `RL-02` (`sweeps = 2`)?\n"
        "- **Budget**: 12 active proposals (+ 2 discarded aliases), max 3 native implementations, 120s/8GiB/10,000 attempts per IVP, 7,200s wave wall cap, `timing_authority = diagnostic_only`, fresh holdout sealed until `W6`.\n",
        encoding="utf-8",
    )

    # R2 Literature & 26-Group Module Inventory
    groups = [
        ("M01", "Stage algebra / coefficients / directed", "CONSUMED", "rodas5p_coefficients(), directed outward intervals (via evo_wave02), exact Fraction R5-R7 proofs"),
        ("M02", "Existing IVP drivers / dense / controller", "CONSUMED", "rodas5p_fast::{integrate_client, StepSink, Workspace}, rodas5p_fast_dense quartic H-rows & W-filter reference"),
        ("M03", "Low-depth ROW / Peer / mixed", "NOT_SELECTED_SCOPE", "No low-depth or Peer mutation in W3 grammars"),
        ("M04", "Krylov / recycling / shared basis", "CONTROL_ONLY", "rodas5p_mf_fast used as protected matrix-free cross-control (rodas-mf)"),
        ("M05", "Sparse / banded / bordered / graph Schur", "CONSUMED", "stage_clients::SparseLuStageClient (DD-seed/DD-08/DD-off), SparseDirectImexLinear (RL-seed/RL-04/RL-02/SS-seed)"),
        ("M06", "Resolvent transport / shared shift / invariant", "NOT_SELECTED_SCOPE", "Outside W3 dense/phi/residual grammars"),
        ("M07", "Polynomial quotient / conditioned resolvent", "NOT_SELECTED_SCOPE", "Outside W3 scope"),
        ("M08", "Exponential / phi action / polynomial bases", "CONSUMED", "leja_action::leja_points(), evo_wave02::stack_opitz_divided_differences_certified & validate_symmetric_nonpositive_sparse"),
        ("M09", "Current-target residual / source ownership", "CONSUMED", "raw_stage_target::{raw_coefficient_digest, raw_stage_allowance} via evo_wave01::ResidualLiftWorkspace"),
        ("M10", "Stage perturbation / dual / inner allocation", "REVIEWED_REFUTED_W3", "frg_stage_dual reviewed for #05 dual-weighted: scalar goal covector has (n-1) nullspace in full-state W3 scope (reserved for W5)"),
        ("M11", "Continuous residual / global budget", "REVIEWED_BOUNDARY", "generic_verified / dense_output_v2 confirm continuous interval-tube requirement; finite probes in DD-08 are explicitly estimator-only"),
        ("M12", "Source-declared charts / modal / Lawson", "NOT_SELECTED_SCOPE", "Reserved for W4 CAUSAL_CHART"),
        ("M13", "Collective / packet / damped_packet", "REVIEWED_REFUTED_W3", "damped_packet.rs inspected for #09: restricted to CollectiveModel rotating frame (carrier==0) + per-subwindow Vec allocs"),
        ("M14", "Coupled nonlinear stage / continuation", "REVIEWED_SCOPE", "RESIDUAL_LIFT targets original 8-stage RODAS5P linear stage system via evo_wave01::ResidualLiftWorkspace"),
        ("M15", "RETRO dictionary / Green / temporal CRT", "NOT_SELECTED_SCOPE", "Reserved for W4/W5"),
        ("M16", "Fourier-Volterra path / nonlinear invariant", "NOT_SELECTED_SCOPE", "Outside W3 scope"),
        ("M17", "Dense event / hybrid reset", "NOT_SELECTED_SCOPE", "No event/reset targets in W3"),
        ("M18", "DAE / mass / constrained evolution", "NOT_SELECTED_SCOPE", "Identity-mass ODE scope in W3; DAE reserved for W5"),
        ("M19", "Method of lines / physical grids", "BENCHMARK_CORPUS", "Train/diagnostic PDE cases (IMEX-5, IMEX-6, H07, H08, H09) exercise 1D/2D MOL operators"),
        ("M20", "Separable spatial linear algebra", "P0_REGRESSION_ONLY", "Checked periodic Fourier verified as untouched P0 regression"),
        ("M21", "Spatial goal / adjoint / replay", "NOT_SELECTED_SCOPE", "Reserved for W5 GOAL_CONSTRAINT"),
        ("M22", "Composite / routing / automata", "NOT_SELECTED_SCOPE", "No routing-only wrapper substitution permitted"),
        ("M23", "Transaction / native client boundary", "CONSUMED", "StageLinearSystem client recovery on error/partial, transactional step commit & rollback"),
        ("M24", "Native hybrid companion", "NOT_SELECTED_SCOPE", "Outside W3 scope"),
        ("M25", "Fair A/B / external adapters", "CONSUMED", "tools/rdi_local_bench/run_selected_campaign.py 16-job C/Fortran/Python/Julia external comparison"),
        ("M26", "Core numeric / norms / work counters", "CONSUMED", "WorkCounters, safe_l2, scaled_error_component, OutputSchedule"),
    ]
    r2 = {
        "schema": "vigilode-evo-wave03-r2-inventory-v1",
        "stage": "R2",
        "source_catalog_file_count": len(catalog.get("files", [])),
        "primary_literature": [
            "G. Steinebach (2023), BIT Numer. Math. 63:27 — RODAS5P quartic continuous extension & dense vs endpoint error.",
            "M. Hochbruck & A. Ostermann (2005), SIAM J. Numer. Anal. 43(3):1069-1090 — Strong stiff order-2 ETD2RK conditions (Eq. 5.3) & order-3 conditions.",
            "S. M. Cox & P. C. Matthews (2002), J. Comput. Phys. 176:430-455 — ETD2RK quadrature structure.",
            "E. Hairer & G. Wanner (1996), Solving ODEs II — Rosenbrock raw-U <-> canonical-K transform and W-filtered defect estimation.",
        ],
        "module_groups_26": [
            {"group": g, "area": area, "status": st, "rationale": rat} for g, area, st, rat in groups
        ],
    }
    write_json(THEORY / "R2_LITERATURE_AND_INVENTORY.json", r2)
    md_r2 = ["# Wave03 R2: Literature & Complete 26-Group Module Asset Review\n"]
    for ref in r2["primary_literature"]:
        md_r2.append(f"- {ref}")
    md_r2.append("\n| Group | Area | W3 Status | Rationale |\n|---|---|---|---|")
    for g, area, st, rat in groups:
        md_r2.append(f"| {g} | {area} | `{st}` | {rat} |")
    (THEORY / "R2_LITERATURE_AND_INVENTORY.md").write_text("\n".join(md_r2) + "\n", encoding="utf-8")

    # R3 Assumption Separation
    (THEORY / "R3_ASSUMPTION_SEPARATION.md").write_text(
        "# Wave03 R3: Explicit Assumption, Permission & Unit Separation\n\n"
        "1. **`DENSE_DEFECT` (`DD-seed`, `DD-08`, `DD-off`)**:\n"
        "   - Permissions: Identity mass `M = I`, full `f(t, y)`, exact `J(t, y) v` JVP + declared `SparsityPattern` (CPR coloured sparse LU via `SparseLuStageClient`), and `df/dt` for nonautonomous problems. Explicitly distinct from JVP-only `G0` (`explicit_jacobian_builds = 0`) and distinct from fixed-`L` IMEX.\n"
        "   - Units: `U = Gamma K` has state units; `p(theta)` has state units; `p'_t(theta)` and `d(theta)` have state/time units; `W = I/(h gamma) - J_0` has 1/time units; `W q = omega h d(theta)` gives `q` in state*time units and `E_theta = q / (h gamma)` in state units.\n"
        "   - Non-claim: Finite point defect probes at `{1/3, 2/3}` are an adaptive interior estimator, NOT a uniform global certificate (`q(1/2) = 7/288` counterexample in R6/R7).\n"
        "2. **`PHI_SOURCE` (`PS-seed`, `PS-03`, `PS-12`)**:\n"
        "   - Permissions: Identity mass `M = I`, declared immutable sparse CSC `L` satisfying exact `L == L^T` symmetry and outward Gershgorin `spec(L) subset [-rho, -lambda]` (with `<= 16*eps*rho` ULP slack honestly retained in `[a, b]` and `exp_interval(b.max(0))`), plus explicit `N(t, y)`. Non-symmetric (`NC2, NL2, PR2, H05, H09`) and non-fixed-`L` (`H06, H10`) fail closed with `status = unsupported`.\n"
        "3. **`RESIDUAL_LIFT` (`RL-seed`, `RL-04`, `RL-02`)**:\n"
        "   - Permissions: Identity mass `M = I`, declared immutable fixed-`L` sparse CSC + explicit `N(t, y)` + analytic nonlinear JVP `J_N(t, y) v` + `df/dt` when nonautonomous. Refuses `H06` (time-varying `L(t)`) and `H10` (nonlinear stiff `G(y)`) cleanly.\n",
        encoding="utf-8",
    )

    # R4 Proposal Equations (all 12 active proposals)
    r4_items = []
    eq_map = {
        1: "8-stage RODAS5P state-unit target A(K*)=b, W0=L predictor + 2 omega=1 split-L sweeps (already implemented in wave01 as RL-02).",
        2: "RODAS5P quartic p(theta), single midpoint probe d(1/2)=p'_t(1/2)-f(t+h/2,p(1/2)), unfiltered E=(h/2)d(1/2) (diverges O(|z|) in stiff limit).",
        3: "2-stage strong-stiff-order-2 VoC ETD2RK on c=(0,1): Y2=phi0(hL)y+h phi1(hL)N1, e2=h phi2(hL)(N2-N1), y_{n+1}=Y2+e2, embedded Y2, VoC dense p(theta)=phi0(th hL)y + th h phi1 N1 + th^2 h phi2 (N2-N1); certified sparse Leja deg=8.",
        4: "8-stage RODAS5P state-unit target A(K*)=b, W0=L predictor + 1 omega=1 split-L residual sweep (16 backsolves + 15 J_N JVPs/attempt, distinct b/btilde/dense_d).",
        5: "RODAS5P quartic p(theta), midpoint dual-weighted projection c^T (I-h gamma J0)^-1 (h/2) d(1/2) (rank-1 (n-1)-dim nullspace in full-state scope; O(n) transpose solves if full-rank).",
        6: "Order-1 ETD1 with certified Leja degree=12 (identical to wave02 #09; order-1 cap, IMEX-6 needs ~19,898 > 10,000 steps).",
        7: "8-stage RODAS5P residual lift with 1 sweep and omega=1/2 under-relaxation (leaves (1-1/2)^1 = 1/2 of predictor defect uncancelled).",
        8: "RODAS5P quartic p(theta) with requested-only storage (0 retained segments, no step clipping), 2 interior probes theta in {1/3, 2/3}, omega={1/2, 1/2}: d(theta)=p'_t(theta)-f(t+h theta,p(theta)), W q=omega h d(theta), E_theta=q/(h gamma), controller sees max(eta_emb, eta_{1/3}, eta_{2/3}).",
        9: "damped-packet window verifier on CollectiveModel rotating frame (carrier==0, scalar kappa, cubic chi*exp(-2 kappa t)); incompatible with general real sparse IVP y'=Ly+N(t,y).",
        10: "8-stage RODAS5P residual lift with 2 sweeps and omega=3/4 under-relaxation (leaves (1-3/4)^2 = 1/16 of predictor defect uncancelled).",
        11: "RODAS5P quartic p(theta) with 3 W-filtered interior probes theta in {1/4, 1/2, 3/4} (+3 RHS and +3 backsolves/attempt).",
        12: "Order-1 ETD1 with certified Leja degree=16 (order-1 cap worsens O(h) error when h grows; IMEX-6 still needs ~12,971 > 10,000 steps).",
    }
    for idx, p in enumerate(props["proposals"], 1):
        r4_items.append({
            "index": idx,
            "recipe_id": p["recipe_id"],
            "parent_recipe_id": p["parent_recipe_id"],
            "grammar": p["grammar"],
            "parameters": p["recipe"]["parameters"],
            "mutation": p["mutation"],
            "equation_summary": eq_map[idx],
        })
    write_json(THEORY / "R4_PROPOSAL_EQUATIONS.json", {"schema": "vigilode-evo-wave03-r4-v1", "proposals": r4_items})
    md_r4 = ["# Wave03 R4: Concrete Equations for All 12 Active Proposals\n"]
    for item in r4_items:
        md_r4.append(f"- **#{item['index']:02d} `{item['grammar']}`** (`{item['recipe_id'][:12]}`): `{item['parameters']}` — {item['equation_summary']}")
    (THEORY / "R4_PROPOSAL_EQUATIONS.md").write_text("\n".join(md_r4) + "\n", encoding="utf-8")

    # R5 Order & Stability Proofs
    ps_stiff_ms = r7["phi_source"]["convergence_stiff_multiscale_1e5"]
    ps_stiff_o1 = r7["phi_source"]["convergence_stiff_O1_forcing_1e5"]
    ps_stiff_pr = r7["phi_source"]["convergence_stiff_PR_1e5"]
    rl_pr2 = r7["residual_lift"]["stiff_pr2_convergence"]
    (THEORY / "R5_ORDER_STABILITY_PROOFS.md").write_text(
        "# Wave03 R5: Exact Order, Defect-Transport, Stability & Complexity Proofs\n\n"
        "All exact `Fraction` and numerical checks are reproducible via `run_w3_r5_r7_checks.py` (`R7_DISCRIMINATING_CHECKS.json`).\n\n"
        "## 1. `DENSE_DEFECT` (`DD-seed`, `#08 DD-08`, `#11`, `#02`, `#05`)\n"
        "1. **Exact Quartic Derivative**: For RODAS5P's quartic `p(theta) = (1-theta) y_n + theta(y_{n+1} + (1-theta)(d_0 + theta(d_1 + theta d_2)))` (`Delta = y_{n+1} - y_n`, `d_r = sum_j H_{r,j} U_j`), expanding in `theta` yields:\n"
        "   `h p'_t(theta) = Delta + (1 - 2 theta) d_0 + (2 theta - 3 theta^2) d_1 + (3 theta^2 - 4 theta^3) d_2`.\n"
        "   - At `theta = 1/2`: `Delta + (1/4)(d_1 + d_2)` (matches `rodas5p_fast_dense.rs:954` identically).\n"
        "   - At `theta = 1/3`: `Delta + (1/3) d_0 + (1/3) d_1 + (5/27) d_2`.\n"
        "   - At `theta = 2/3`: `Delta - (1/3) d_0 + 0*d_1 + (4/27) d_2`.\n"
        "2. **Midpoint Blindness Elimination**: On `p(theta) = theta^2 (1 - theta)^2` (`f = 0`), `p'(1/2) = 0` (`DD-seed = 0`, true error `1/16 = 0.0625`), while `DD-08` at `{1/3, 2/3}` with `omega_k = 1/2` gives `|(1/2) p'(1/3)| = |(1/2) p'(2/3)| = 2/27 = 0.074074 > 1/16`.\n"
        "3. **Stiff Stability of `W`-Filter vs Unfiltered `#02`**: On `y' = lambda y` with constant defect `d`, `R_W(z) = z / [2(1 - gamma z) expm1(z/2)] -> 1/(2 gamma) = 2.359185` as `z -> -inf`, whereas unfiltered `#02` gives `R_unfiltered(z) = z / (2 expm1(z/2)) -> +inf` (`500.0` at `z = -1000`), causing stiff step collapse.\n"
        "4. **Non-Certificate Boundary**: Exact quartic `q(theta) = (2/9) theta - (13/18) theta^2 + theta^3 - (1/2) theta^4` satisfies `q(0) = q(1) = 0` and `q'(1/3) = q'(1/2) = q'(2/3) = 0` while `q(1/2) = 7/288 != 0`, proving finite probes remain an adaptive estimator, never a global certificate.\n\n"
        "## 2. `PHI_SOURCE` (`PS-seed`, `#03 PS-03`, `#06`, `#09`, `#12`)\n"
        "1. **Strong Stiff Order-2 Proof (`PS-03`)**: On `c = (0, 1)`, `a_{21}(z) = phi_1(z)`, `b_1(z) = phi_1(z) - phi_2(z)`, `b_2(z) = phi_2(z)` satisfy ALL Hochbruck-Ostermann (2005) strong stiff order-2 conditions identically for every matrix `z = hL` and noncommuting `J_N`: `psi_{1,2}(z) = a_{21}(z) - c_2 phi_1(c_2 z) == 0`, `b_1(z) + b_2(z) == phi_1(z)`, `b_2(z) c_2 == phi_2(z)`.\n"
        f"   - Multiscale stiff HO05 (`L = diag(-1, -1e5)`): `PS-03` end = `{ps_stiff_ms['ps-03']['slope_end']:.3f}`, dense = `{ps_stiff_ms['ps-03']['slope_dense']:.3f}` (vs `PS-seed` `{ps_stiff_ms['ps-seed']['slope_end']:.3f}`); `L=0` end/dense = `{r7['phi_source']['convergence_L_zero']['ps-03']['slope_end']:.3f}` / `{r7['phi_source']['convergence_L_zero']['ps-03']['slope_dense']:.3f}`.\n"
        f"   - Purely ultra-stiff `L = diag(-1e5, -2.5e5)`: `h^3 [phi_3(hL) - (1/2) phi_2(hL)] = O(h / |lambda|^2)` super-damps endpoint error to `{ps_stiff_o1['ps-03']['errors_end'][-1]:.3e}` (`19,300x` below `PS-seed`'s `{ps_stiff_o1['ps-seed']['errors_end'][-1]:.3e}`), and on stiff Prothero-Robinson `O(|lambda|)` forcing to `{ps_stiff_pr['ps-03']['errors_end'][-1]:.3e}` (`150,000x` below `PS-seed`'s `{ps_stiff_pr['ps-seed']['errors_end'][-1]:.3e}`) with dense interior slope `{ps_stiff_pr['ps-03']['slope_dense']:.3f}`.\n"
        "   - Cost: **2** `phi` actions/step (identical to `PS-seed`, 50% fewer than `PS-12`'s 4 `phi` actions/step).\n"
        "2. **Refutation of `#06` (`deg=12, order=1`) & `#12` (`deg=16, order=1`)**: Both stay capped at global/stiff order 1 while still requiring `~19,898` and `~12,971 > 10,000` steps on `IMEX-6` (`rho = 199,646.8`).\n\n"
        "## 3. `RESIDUAL_LIFT` (`RL-seed`, `#04 RL-04`, `#01 RL-02`, `#07`, `#10`)\n"
        "1. **Error Recursion**: `e^(nu+1) = ((1 - omega) I - omega B^-1 Delta B) e^(nu) + O(||e^(nu)||^2)`.\n"
        "   - Under-relaxed `#07` (`m=1, omega=1/2`) leaves `1/2` of predictor defect; `#10` (`m=2, omega=3/4`) leaves `1/16`.\n"
        "   - Full-relaxation `#04` (`RL-04`, `m=1, omega=1`) cancels `O(1)` term completely at `16` backsolves + `15` `J_N` JVPs/attempt (vs `24` backsolves + `30` JVPs for `RL-02` `m=2`).\n"
        f"   - Stiff `PR2` slopes: `RL-seed = {rl_pr2['RL-seed']['slope_64_128']:.3f}`, `#04 RL-04 = {rl_pr2['#04_RL04']['slope_64_128']:.3f}`, `#01 RL-02 = {rl_pr2['#01_RL02']['slope_64_128']:.3f}`, `#07 (omega=1/2) = {rl_pr2['#07_underrelax_half']['slope_64_128']:.3f}`, `#10 (omega=3/4) = {rl_pr2['#10_underrelax_3_4']['slope_64_128']:.3f}`.\n",
        encoding="utf-8",
    )

    # R6 Counterexamples & Witnesses
    r6 = {
        "schema": "vigilode-evo-wave03-r6-witnesses-v1",
        "stage": "R6",
        "witnesses": [
            {"id": "W-W3-R6-01", "target": "DD-seed vs DD-08", "summary": "theta^2(1-theta)^2 bubble has p'(1/2)=0 (DD-seed blind, err=1/16) while DD-08 at {1/3,2/3} estimates 2/27 > 1/16."},
            {"id": "W-W3-R6-02", "target": "DD-08 non-certificate boundary", "summary": "Exact quartic q(theta)=(2/9)t-(13/18)t^2+t^3-(1/2)t^4 has q(0)=q(1)=0, q'(1/3)=q'(1/2)=q'(2/3)=0, q(1/2)=7/288."},
            {"id": "W-W3-R6-03", "target": "#02 unfiltered dense defect", "summary": "R_unfiltered(-1000)=500.0 diverges linearly as z->-inf vs R_W->1/(2 gamma)=2.359."},
            {"id": "W-W3-R6-04", "target": "#05 dual-weighted in full-state W3", "summary": "Rank-1 covector c=(1,0) misses orthogonal error (0, theta(1-theta)); full-rank transpose costs O(n) solves and needs J^T."},
            {"id": "W-W3-R6-05", "target": "#06/#12 order-1 deg=12/16 & #09 damped-packet", "summary": "Order-1 cap + >10,000 steps on IMEX-6 for deg=12/16; CollectiveModel-only domain + Vec allocs for damped-packet."},
            {"id": "W-W3-R6-06", "target": "#07/#10 under-relaxed RESIDUAL_LIFT", "summary": "Uncancelled (1-omega)^m factors 1/2 and 1/16 destroy stiff PR2 order lift at identical sweep cost."},
        ],
    }
    write_json(THEORY / "R6_COUNTEREXAMPLES_AND_WITNESSES.json", r6)
    (THEORY / "R6_COUNTEREXAMPLES_AND_WITNESSES.md").write_text(
        "# Wave03 R6: Counterexamples & Refutation Witnesses\n\n"
        + "\n".join(f"- **`{w['id']}`** ({w['target']}): {w['summary']}" for w in r6["witnesses"])
        + "\n",
        encoding="utf-8",
    )

    # R8 Selection Decision (exact 12 proposal accounting: 3 selected + 6 refuted + 1 prior wave02 rejected + 2 deferred = 12)
    disp_map = {
        1: ("DEFERRED_ALREADY_BUILT_WAVE01_CONTROL", False, "Already built & verified in wave01 (evo_wave01::RL-02); retained live as sweeps=2 Pareto control without consuming a wave03 slot."),
        2: ("REFUTED_THEORY_GATE", False, "W-W3-R6-03: Unfiltered defect estimator diverges O(|z|) as z->-inf (R_unfiltered(-1000)=500.0), causing stiff step collapse."),
        3: ("SELECTED_NATIVE_C1_C10", True, "Candidate 2/3 (PS-03): 2-stage strong-stiff-order-2 VoC ETD2RK on c=(0,1), degree=8, exact same 2 phi actions/step as PS-seed (50% fewer than PS-12)."),
        4: ("SELECTED_NATIVE_C1_C10", True, "Candidate 3/3 (RL-04): 1-sweep full-relaxation (omega=1) split-L RODAS5P residual lift (16 backsolves/attempt vs 24 for RL-02; completes sweeps in {0,1,2} Pareto frontier)."),
        5: ("REFUTED_THEORY_GATE", False, "W-W3-R6-04: Dual-weighted rank-1 projection has (n-1)-dim nullspace in full-state W3 scope; full-rank transpose needs O(n) solves + unpermitted J^T (reserved for W5 GOAL_CONSTRAINT)."),
        6: ("REJECTED_PRIOR_WAVE02_EVIDENCE", False, "Identical to wave02 #09 (a0d9755e): order-1 cap and ~19,898 > 10,000 steps on IMEX-6."),
        7: ("REFUTED_THEORY_GATE", False, "W-W3-R6-06: Under-relaxation omega=1/2 leaves (1-1/2)^1 = 1/2 predictor defect uncancelled, strictly dominated by #04 (omega=1)."),
        8: ("SELECTED_NATIVE_C1_C10", True, "Candidate 1/3 (DD-08): Requested-only RODAS5P quartic dense readout with 2 W-filtered interior probes at {1/3, 2/3}, eliminating midpoint-blind bubble while keeping 0 retained segments."),
        9: ("REFUTED_THEORY_GATE", False, "W-W3-R6-05: damped_packet.rs is CollectiveModel rotating-frame only (carrier==0) with per-subwindow Vec allocations; incompatible with general sparse real IVPs."),
        10: ("REFUTED_THEORY_GATE", False, "W-W3-R6-06: Under-relaxation omega=3/4 leaves (1-3/4)^2 = 1/16 predictor defect uncancelled, collapsing stiff PR2 order from ~4.42 to ~1.13 at 2-sweep cost."),
        11: ("DEFERRED_BUDGET", False, "Valid 3-probe W-filtered estimator ({1/4, 1/2, 3/4}), deferred under implementation_budget=3 in favor of 2-probe #08 (33% lower auxiliary RHS/backsolve overhead)."),
        12: ("REFUTED_THEORY_GATE", False, "W-W3-R6-05: degree=16 with source_order=1 remains capped at global/stiff order 1 and still requires ~12,971 > 10,000 steps on IMEX-6."),
    }
    full_disp = []
    selected = []
    for idx, p in enumerate(props["proposals"], 1):
        d_code, sel, reason = disp_map[idx]
        entry = {
            "index": idx,
            "recipe_id": p["recipe_id"],
            "grammar": p["grammar"],
            "parameters": p["recipe"]["parameters"],
            "disposition": d_code,
            "selected_for_native_c1_c10": sel,
            "reason": reason,
        }
        full_disp.append(entry)
        if sel:
            selected.append(entry)

    r8 = {
        "schema": "vigilode-evo-wave03-r8-selection-v1",
        "stage": "R8",
        "proposal_denominator": 12,
        "discarded_inactive_aliases": 2,
        "implementation_budget": 3,
        "selected_native_count": len(selected),
        "refuted_theory_gate_count": sum(1 for x in full_disp if x["disposition"] == "REFUTED_THEORY_GATE"),
        "rejected_prior_evidence_count": sum(1 for x in full_disp if x["disposition"] == "REJECTED_PRIOR_WAVE02_EVIDENCE"),
        "deferred_budget_count": sum(1 for x in full_disp if x["disposition"].startswith("DEFERRED_")),
        "selected_candidates": selected,
        "required_seed_baselines": [
            {
                "grammar": "DENSE_DEFECT",
                "label": "DD-seed",
                "recipe_id": "6534940c62f43621c7f540dedda47367ae36b480924739c8d10c829e4d06b6f1",
                "parameters": {"probe_nodes": ["1/2"], "filter": "W", "storage": "requested", "degree": 4},
            },
            {
                "grammar": "PHI_SOURCE",
                "label": "PS-seed",
                "recipe_id": "e82d46af2c584029483f6e6738e2e064238e69866c758c4e1560e97e3d60e100",
                "parameters": {"action": "leja", "degree": 8, "source_order": 1},
            },
            {
                "grammar": "RESIDUAL_LIFT",
                "label": "RL-seed",
                "recipe_id": "273824dd5f9dd56f77da8a475a13b87ce121ccb19bb8c327557a33c087221cbe",
                "parameters": {"sweeps": 0, "relaxation": "1", "basis": "original-stage"},
            },
        ],
        "mandatory_ablation_and_cross_controls": [
            {"label": "DD-off", "grammar": "DENSE_DEFECT", "purpose": "Isolates 0 vs 1 (DD-seed) vs 2 (DD-08) W-filtered probes under identical requested-only quartic storage."},
            {"label": "PS-12", "grammar": "PHI_SOURCE", "purpose": "Wave02 4-stage strong-stiff-order-3 cross-control (4 phi actions/step vs PS-03's 2 phi actions/step)."},
            {"label": "RL-02", "grammar": "RESIDUAL_LIFT", "purpose": "Wave01 #01 sweeps=2 cross-control completing sweeps in {0, 1, 2} Pareto frontier."},
        ],
        "full_12_proposal_dispositions": full_disp,
        "g0_unchanged": True,
    }
    assert r8["selected_native_count"] == 3
    assert (
        r8["selected_native_count"]
        + r8["refuted_theory_gate_count"]
        + r8["rejected_prior_evidence_count"]
        + r8["deferred_budget_count"]
        == 12
    )
    write_json(THEORY / "R8_SELECTION_DECISION.json", r8)

    # R9 Stage IR Consumer Binding
    r9 = {
        "schema": "vigilode-evo-wave03-r9-binding-v1",
        "stage": "R9",
        "rust_module": "crates/rodas5p-integrators/src/evo_wave03.rs",
        "consumers": [
            {
                "label": "DD-08 / DD-seed / DD-off",
                "recipe_id": "b76520105666712283372b07bdf23e10475d8ffa3ae59b212ba286e635e6ed92",
                "symbol": "evo_wave03::DenseDefectRunner + RequestedDenseDefectSink",
                "consumed_assets": ["rodas5p_fast::{integrate_client, StepSink, Workspace}", "stage_clients::SparseLuStageClient", "rodas5p_core::{rodas5p_coefficients, scaled_error_component}"],
                "ablation_pairs": [["dd-08", "dd-seed"], ["dd-08", "dd-off"], ["dd-08", "rodas-mf"]],
                "vg1_target": "0 allocs / 0 reallocs inside after_attempt + accepted + steady SparseLuStageClient",
            },
            {
                "label": "PS-03 / PS-seed",
                "recipe_id": "257cca5a9bacb98a42bf756a5f38f6c3a8379f49b1c3f8cc2204fd03b337387b",
                "symbol": "evo_wave03::PhiSourceW3Workspace",
                "consumed_assets": ["evo_wave02::{validate_symmetric_nonpositive_sparse, stack_opitz_divided_differences_certified}", "rodas5p_core::{leja_action::leja_points, directed}"],
                "ablation_pairs": [["ps-03", "ps-seed"], ["ps-03", "ps-12"], ["ps-03", "ss-seed"]],
                "vg1_target": "0 allocs / 0 reallocs in PhiSourceW3Workspace::step_into + eval_voc_dense_into",
            },
            {
                "label": "RL-04 / RL-seed / RL-02",
                "recipe_id": "e26bcf5ac51fb7c56059105c0c8adf7e85e5cd444b4a260d3d7dd1d0a3dc17e5",
                "symbol": "evo_wave03::ResidualLiftW3Config + evo_wave01::ResidualLiftWorkspace",
                "consumed_assets": ["evo_wave01::{ResidualLiftConfig, ResidualLiftWorkspace}", "imex_rosenbrock::SparseDirectImexLinear", "raw_stage_target"],
                "ablation_pairs": [["rl-04", "rl-seed"], ["rl-04", "rl-02"], ["rl-04", "rodas-mf"]],
                "vg1_target": "0 allocs / 0 reallocs in ResidualLiftWorkspace::step_into (sweeps=1, omega=1)",
            },
        ],
    }
    write_json(THEORY / "R9_STAGE_IR_CONSUMER_BINDING.json", r9)

    # R10 Theory Freeze
    kst = datetime.timezone(datetime.timedelta(hours=9))
    freeze_files = sorted(
        p for p in THEORY.iterdir() if p.is_file() and p.name != "R10_THEORY_FREEZE.json"
    )
    r10 = {
        "schema": "vigilode-evo-wave03-r10-freeze-v1",
        "stage": "R10",
        "status": "THEORY_FROZEN_READY_FOR_C1",
        "frozen_at_kst": datetime.datetime.now(kst).isoformat(),
        "parent_commit": "2cb7dd4cd08221aa6cd0e28a0da1abd7577c2d76",
        "selected_native_recipes": [
            {
                "label": "DD-08",
                "recipe_id": "b76520105666712283372b07bdf23e10475d8ffa3ae59b212ba286e635e6ed92",
                "parameters": {"probe_nodes": ["1/3", "2/3"], "filter": "W", "storage": "requested", "degree": 4},
            },
            {
                "label": "PS-03",
                "recipe_id": "257cca5a9bacb98a42bf756a5f38f6c3a8379f49b1c3f8cc2204fd03b337387b",
                "parameters": {"action": "leja", "degree": 8, "source_order": 2},
            },
            {
                "label": "RL-04",
                "recipe_id": "e26bcf5ac51fb7c56059105c0c8adf7e85e5cd444b4a260d3d7dd1d0a3dc17e5",
                "parameters": {"sweeps": 1, "relaxation": "1", "basis": "original-stage"},
            },
        ],
        "theory_artifact_sha256": {
            str(p.relative_to(ROOT)): sha256(p) for p in freeze_files
        },
    }
    write_json(THEORY / "R10_THEORY_FREEZE.json", r10)
    print(f"R10_THEORY_FREEZE.json written with {len(freeze_files)} locked artifacts.")


if __name__ == "__main__":
    main()
