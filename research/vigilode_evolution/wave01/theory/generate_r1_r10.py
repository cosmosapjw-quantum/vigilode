#!/usr/bin/env python3
"""Generate substantive R1-R10 wave01 theory artifacts from verified R7 checks and repository inventory."""
from __future__ import annotations
import datetime
import hashlib
import json
import pathlib
import re

ROOT = pathlib.Path(__file__).resolve().parents[4]
THEORY_DIR = pathlib.Path(__file__).resolve().parent


def sha256_file(path: pathlib.Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def write_json(name: str, obj: dict) -> pathlib.Path:
    p = THEORY_DIR / name
    p.write_text(json.dumps(obj, indent=2, ensure_ascii=False, allow_nan=False) + "\n")
    return p


def write_md(name: str, text: str) -> pathlib.Path:
    p = THEORY_DIR / name
    p.write_text(text.rstrip() + "\n")
    return p


def build_module_audit(catalog: dict, map_text: str) -> list[dict]:
    # Extract M01..M26 rows from MODULE_CONSUMER_ABLATION_MAP.md
    rows = []
    for line in map_text.splitlines():
        m = re.match(r"^\|\s*(M\d{2})\s+([^|]+)\|\s*([^|]+)\|\s*([^|]+)\|\s*([^|]+)\|$", line.strip())
        if not m:
            continue
        gid, title, modules, consumer, ablation = [x.strip() for x in m.groups()]
        if gid == "M01":
            rel = "CONSUMED_DIRECT"
            cand = ["TRI_GARK5 (refuted R5-R7)", "RESIDUAL_LIFT #02", "KRYLOV_TRANSPORT #06/#03"]
            call = "rodas5p_core::{rodas5p_coefficients, directed::Interval, frg_imex_algebra::ARK4_3_6L2SA_TABLEAU}; evo_wave01::ResidualLiftWorkspace"
            eq = "U = Gamma K; exact vs rounded raw_stage_allowance; ARK4(3)6L[2]SA tableau"
            out = "Main/embedded/dense coefficients, exact Fraction R5-R7 proofs, outward interval allowance"
            abl = "Compare sweeps=2 (#02) vs sweeps=0 seed and exact-J RODAS5P; ARK43 tableau fixed across KRYLOV_TRANSPORT arms"
            unused_reason = None
        elif gid == "M02":
            rel = "CONSUMED_DIRECT"
            cand = ["RESIDUAL_LIFT #02", "KRYLOV_TRANSPORT #06/#03", "controls"]
            call = "ImexRosenbrockWorkspace::integrate_sampled_dense_observed; Rodas5pMfFastWorkspace; integrate_dopri5_observed"
            eq = "y' = L y + N(t, y) adaptive integration with native embedded controller and cubic/quartic dense output"
            out = "Requested-time state matrix (11 or 12 clocks), accepted/rejected steps, WorkCounters"
            abl = "Matched-error paired comparison of wave01 consumers vs native ARK43/RODAS5P/DOPRI5 controls"
            unused_reason = None
        elif gid == "M04":
            rel = "CONSUMED_DIRECT"
            cand = ["KRYLOV_TRANSPORT seed/#06/#03"]
            call = "rodas5p_krylov::{solve_gmres, GmresConfig, GcrodrConfig::validate}; evo_wave01::KrylovTransportImexLinear"
            eq = "(I - sigma L) u = b; recycle_dim=0 explicit solve_gmres bypass; recycle_dim=2 physical image transport W_sigma U = U - sigma L U"
            out = "Shifted linear solution u, live residual norm, matvecs, orthogonalization dot/axpy counts, carried_bytes"
            abl = "recycle_dimension=2 (#03) vs recycle_dimension=0 bypass (seed) at fixed inner_fraction=1/10; inner_fraction=1/5 (#06) vs 1/10 (seed)"
            unused_reason = None
        elif gid == "M05":
            rel = "CONTROL_BASELINE_ONLY"
            cand = ["RESIDUAL_LIFT #02 linear backend", "KRYLOV_TRANSPORT direct control"]
            call = "SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold)"
            eq = "Sparse CSC LU factorization of (I - sigma L)"
            out = "Direct-solve shifted linear solution for RESIDUAL_LIFT #02 and matched-accuracy baseline control"
            abl = "Same-L direct baseline vs matrix-free KRYLOV_TRANSPORT; bordered/graph-Schur deferred to W2 SHIFTED_STRUCTURE"
            unused_reason = "Bordered/low-rank/graph-Schur kernels belong to wave02 SHIFTED_STRUCTURE grammar (out of wave01 grammar scope)."
        elif gid == "M06":
            rel = "THEORY_AND_DESIGN_INFORMED"
            cand = ["KRYLOV_TRANSPORT #03"]
            call = "Checked against resolvent_transport::CayleyTransport contract in R2/R5"
            eq = "Exact affine shift transport W_sigma U = U - sigma L U vs Cayley stale-factor expansion"
            out = "Physical image transport identity without dissipativity assumption on linear operator"
            abl = "Direct algebraic image transport vs live operator residual check"
            unused_reason = "CayleyTransport requires dissipative stored factor P^{-1}; wave01 KRYLOV_TRANSPORT is matrix-free JVP-only without stored LU factors."
        elif gid == "M09":
            rel = "CONSUMED_CONTRACT"
            cand = ["RESIDUAL_LIFT #02", "KRYLOV_TRANSPORT #03/#06"]
            call = "Epoch/operator invalidation checks in KrylovTransportImexLinear::invalidate_operator_epoch and live residual verification"
            eq = "r_live = b - (I - sigma L) x; epoch invariance check"
            out = "Typed CoreError refusal on stale epoch/operator/time-varying L(t)"
            abl = "Stale-operator negative control vs valid immutable-L execution"
            unused_reason = None
        elif gid == "M10":
            rel = "CONSUMED_DIRECT"
            cand = ["KRYLOV_TRANSPORT #06/#03/seed"]
            call = "Stage-to-output sensitivity law tol_i = clamp(eta * (gamma / ||b||_1) * rtol) * max(||b_i||_2, atol)"
            eq = "delta y_{n+1} = (1/gamma) sum_i b_i W_sigma^{-1} r_i => c_sens = gamma / ||b||_1"
            out = "Active inner_fraction-controlled linear solve tolerance per stage"
            abl = "inner_fraction = 1/5 (#06) vs inner_fraction = 1/10 (seed) vs native 0.005 baseline"
            unused_reason = None
        elif gid == "M14":
            rel = "CONSUMED_CONTRACT"
            cand = ["RESIDUAL_LIFT #02"]
            call = "rodas5p_integrators::raw_stage_target::raw_stage_allowance; evo_wave01::ResidualLiftWorkspace"
            eq = "Original complete 8-stage RODAS5P residual R(K) = b - A(K), B deltaK = R(K), K <- K + omega deltaK"
            out = "Stage increments K_0..K_7, true full-space stage residual L2 norms, distinct main/embedded/quartic-dense outputs"
            abl = "sweeps=2 (#02, omega=1) vs sweeps=0 seed (W=L) and omega in {3/4, 1/2} negative order controls"
            unused_reason = None
        elif gid == "M23":
            rel = "CONSUMED_DIRECT"
            cand = ["RESIDUAL_LIFT #02", "KRYLOV_TRANSPORT #06/#03"]
            call = "rodas5p_integrators::{OutputSchedule, raw_stage_target::raw_stage_allowance}; transactional rollback on rejected/failed attempts"
            eq = "Accepted state immutable on rejected/failed attempt; WorkCounters preserved monotonically"
            out = "Requested-sample output trajectory without step-landing clipping; exact failure work accounting"
            abl = "Injected callback failure rollback test verifying state bit-identity and retained work counts"
            unused_reason = None
        elif gid == "M25":
            rel = "CONSUMED_DIRECT"
            cand = ["C8 paired train/diagnostic/external benchmark harness"]
            call = "research/vigilode_rdi/profile_policy_20261204/profile_campaign.py; external_adversarial_20261204 repaired v2 harness; tools/vigilode_evolution/evolution.py"
            eq = "Requested-time rel-L2 (1e-30 floor), strict error-band matching (<=1.25), 10000-draw bootstrap (seed 20261204)"
            out = "Matched-error speedups, CIs, separate callback/allocation audits, verified external comparisons"
            abl = "Plain timing separated from CountingAlloc and callback-timer invocations with vector_sha256 parity check"
            unused_reason = None
        elif gid == "M26":
            rel = "CONSUMED_DIRECT"
            cand = ["All wave01 candidates"]
            call = "rodas5p_core::{CoreError, CoreResult, LinearOperator, IdentityPreconditioner, WorkCounters, safe_l2, scaled_error_component}"
            eq = "Overflow-safe Euclidean norm, zero-scale WRMS norm, structured error & work accounting"
            out = "Finite-checked norms, typed errors, deterministic WorkCounters"
            abl = "NaN/Inf/singular-shift/zero-scale negative controls"
            unused_reason = None
        else:
            rel = "NOT_CONSUMED_OUT_OF_WAVE01_SCOPE"
            cand = []
            call = None
            eq = None
            out = None
            abl = None
            reasons = {
                "M03": "Peer/low-depth ROW/H2 Richardson graphs are distinct method families (H2 Richardson already refuted for stiff LHP in RDI H2; Peer deferred to wave03+).",
                "M07": "Polynomial quotient / cubic pencil resolvents require declared algebraic operator polynomials not present in wave01 grammars.",
                "M08": "Exponential/phi polynomial actions (Leja/Laguerre/Taylor) belong to wave04 PHI_POLY grammar, not wave01.",
                "M11": "Whole-tube continuous residual certification belongs to wave02 DENSE_DEFECT / certified-tube waves; wave01 retains local/empirical reference validation.",
                "M12": "Coordinate charts / modal / Lawson transforms belong to wave05 CHART_MODAL grammar.",
                "M13": "Collective/packet low-rank models are source-owned specialized physics models outside general wave01 grammars.",
                "M15": "RETRO dictionary / temporal CRT / Green jets belong to wave06 RETRO_TEMPORAL grammar.",
                "M16": "Fourier-Volterra path certificates target specialized noncyclic nonlinear convolution trajectories outside wave01.",
                "M17": "Dense events / hybrid resets are outside smooth continuous IVP wave01 scope.",
                "M18": "DAE / singular mass evolution is explicitly excluded by wave01 identity-mass contract.",
                "M19": "MOL spatial discretizations are used solely through frozen corpus fixtures (H07/H08/H09); no spatial discretization changes in wave01.",
                "M20": "Separable FFT periodic diffusion backend was completed in P0 cost lane (regression-tested only in wave01; wave02 SHIFTED_STRUCTURE extends it).",
                "M21": "Spatial adjoint / goal-oriented replay targets scalar terminal functionals rather than full-state requested-time L2 norm.",
                "M22": "Composite routing / hybrid automata are selector layers; wave01 contract forbids label/routing-selector-only changes.",
                "M24": "vigilode-hybrid companion crate is a separate driver wrapper, not a stage-level wave01 grammar target.",
            }
            unused_reason = reasons.get(gid, "Outside wave01 W1 grammar scope (TRI_GARK5, RESIDUAL_LIFT, KRYLOV_TRANSPORT).")

        rows.append({
            "group_id": gid,
            "title": title,
            "modules_summary": modules,
            "existing_consumer_surface": consumer,
            "wave01_status": rel,
            "wave01_candidates": cand,
            "consumer_call": call,
            "equation": eq,
            "native_output": out,
            "module_on_off_ablation": abl,
            "unused_reason": unused_reason,
        })
    return rows


def main():
    ssot = json.loads((ROOT / "EVOLUTION_SSOT.json").read_text())
    proposals = json.loads((ROOT / "research/vigilode_evolution/wave01/PROPOSALS.json").read_text())
    r7 = json.loads((THEORY_DIR / "R7_DISCRIMINATING_CHECKS.json").read_text())
    catalog = json.loads((ROOT / "research/vigilode_evolution/20261204/inventory/SOURCE_CATALOG.json").read_text())
    map_text = (ROOT / "research/vigilode_evolution/20261204/design/MODULE_CONSUMER_ABLATION_MAP.md").read_text()

    now_kst = datetime.datetime.now(datetime.timezone(datetime.timedelta(hours=9))).isoformat()

    # ---- R1 ----
    r1 = {
        "schema": "vigilode-evo-wave01-r1-contract-v1",
        "stage": "R1",
        "generated_kst": now_kst,
        "base_commit": "7086b2021b6092ddb77f646b797c701154ba5f00",
        "lineage_anchor": ssot["baseline_commit"],
        "wave": 1,
        "grammars": ["TRI_GARK5", "RESIDUAL_LIFT", "KRYLOV_TRANSPORT"],
        "proposal_denominator": len(proposals["proposals"]),
        "discarded_inactive_aliases": len(proposals["discarded_inactive_aliases"]),
        "calculable_question": (
            "Across the 12 wave01 PROPOSED_UNBUILT recipes in TRI_GARK5, RESIDUAL_LIFT, and KRYLOV_TRANSPORT, "
            "which candidates pass exact rational/noncommuting/nonautonomous order, stability, permission, and "
            "consumer gates (R1-R8), and for at most 3 admitted native implementations (C1-C10), what is their "
            "matched-error full-cost performance, work profile, and zero-allocation behavior relative to their "
            "grammar seeds, native VigilODE controls, original G0 RODAS5P baseline, and repaired external solvers?"
        ),
        "domain": {
            "ode_form": "y'(t) = f(t, y) = L y + N(t, y) (or 3-way split f_E + f_R + L y for TRI_GARK5)",
            "mass": "identity (M = I); singular/DAE mass explicitly refused",
            "coordinates": "physical Euclidean R^n, real f64, finite inputs/outputs",
            "dimension_cap_fixed_L": 8192,
            "original_G0_unchanged": ssot["original_G0"],
        },
        "physical_units": {
            "y": "[Y] (dimensionless in RDI corpus)",
            "t_and_h": "[T]",
            "f_and_Ly_and_N": "[Y]/[T]",
            "f_t": "[Y]/[T]^2",
            "J_and_L_and_W": "1/[T]",
            "sigma_eq_h_gamma": "[T]",
            "K_i_and_U_i": "[Y] (state-unit increments; U = S K with dimensionless S = gamma I + Gamma_strict)",
            "h2_gamma_i_f_t": "[Y]",
            "R_i_of_K": "[Y]",
        },
        "h1_invariants_preserved": [
            "Raw-U to state-unit K conversion U = S K with exact vs IEEE-754 rounded allowance (raw_stage_target::raw_stage_allowance)",
            "Distinct main (b), embedded (btilde), and continuous dense (dense_d / dense_h / ARK cubic) readout maps",
            "Explicit evaluation clocks t_i = t_n + c_i h and nonautonomous h^2 gamma_i f_t(t_n, y_n) scaling",
            "No order-5 or nonlinear ROW claim from scalar/order-4 RK screens alone",
            "No assumption that finite correction sweeps equal exact stage solves",
        ],
        "comparison_contract": {
            "targets": [1e-4, 1e-6, 1e-8],
            "norm": "requested-time max relative-L2 with 1e-30 denominator floor; endpoint reported separately",
            "reference_gate": "d <= target/100, E + d <= target, min(E - d) > 0, max(E + d)/min(E - d) <= 1.25",
            "timing_protocol": "Error-only calibration on train split -> freeze -> 3 warmups + 15 alternating paired blocks -> 10000-draw bootstrap (seed 20261204)",
            "lifecycles": ["fresh (includes setup + integration + requested output)", "reuse (primed backend/workspace)"],
            "audits_separated": "Callback timing and CountingAlloc allocation audits run in separate invocations with vector_sha256 & WorkCounters parity",
            "timing_authority": "diagnostic_only (single-host shared machine; WorkCounters and hot_loop_allocations == 0 are deterministic gates)",
        },
        "finite_caps": ssot["caps"],
    }
    write_json("R1_CONTRACT.json", r1)
    write_md(
        "R1_CONTRACT.md",
        f"""# Wave01 R1: Research Contract, Domain, Units & Comparison Protocol

- **Base Commit**: `{r1['base_commit']}` (`lineage_anchor`: `{r1['lineage_anchor']}`)
- **Grammars**: `TRI_GARK5` (4 proposals), `RESIDUAL_LIFT` (4 proposals), `KRYLOV_TRANSPORT` (4 proposals) — **12 total proposals** (+5 already-discarded inactive aliases).
- **Hard Caps**: `<= 3` native implementations, wave wall `<= 7200 s`, per-native `120 s / 8 GiB / 10000 attempts`, build jobs total `<= 4`, `numerical_threads = 1`, unchanged failure retry `<= 1`.
- **Units & H1 Conventions**: `[K_i] = [U_i] = [Y]`, `[f] = [Y]/[T]`, `[L] = [J] = 1/[T]`, `[sigma] = [h gamma] = [T]`, `[h^2 gamma_i f_t] = [Y]`, `[R_i(K)] = [Y]`. Raw-`U` ↔ `K` mapping `U = S K` keeps exact vs rounded `f64` discrepancy enclosed via `raw_stage_allowance`.
- **Original G0 Unchanged**: `order >= 4.8`, same-error speedup `>= 1.15` vs protected sequential matrix-free RODAS5P, accepted ratio `<= 1.2`, critical depth `<= 8`, fallback `<= 0.1`, explicit Jacobian `= 0`, Newton `= 0`. Narrower improvements may be adopted under explicit scoped contracts; production defaults remain `owner_decision`.
""",
    )

    # ---- R2 ----
    module_audit = build_module_audit(catalog, map_text)
    r2 = {
        "schema": "vigilode-evo-wave01-r2-inventory-v1",
        "stage": "R2",
        "primary_literature": [
            {"id": "SanduGunther2015", "citation": "Sandu & Gunther (2015), SIAM J. Numer. Anal. 53(1):17-42 — Generalized-Structure Additive Runge-Kutta (GARK) methods; coupled order-2 condition (b^q)^T c^{q,r} = 1/2 and colored-tree conditions."},
            {"id": "RobertsSanduGunther2020", "citation": "Roberts, Sarshar, Sandu (2020) — Coupled Rosenbrock-GARK / IMEX-ROS stage algebra and noncommuting partition coupling."},
            {"id": "KennedyCarpenter2003", "citation": "Kennedy & Carpenter (2003), Appl. Numer. Math. 44(1-2):139-181 — ARK4(3)6L[2]SA 6-stage L-stable IMEX pair (gamma=1/4, order 4 main, order 3 embedded & cubic dense)."},
            {"id": "Steinebach2023", "citation": "Steinebach (2023), BIT Numer. Math. 63:27 — RODAS5P 8-stage order-5 stiffly accurate Rosenbrock method (exact-J order 5, quartic dense output, raw-U/K snapshot 211255f6)."},
            {"id": "DormandPrince1980", "citation": "Dormand & Prince (1980), J. Comput. Appl. Math. 6(1):19-26 — DOPRI5(4) 7-stage FSAL explicit RK pair."},
            {"id": "ParksEtAl2006", "citation": "Parks, de Sturler, Mackey, Johnson, Maiti (2006), SIAM J. Sci. Comput. 28(5):1651-1674 — Recycling Krylov Subspaces for Sequences of Linear Systems (GCRO-DR, requires recycle_dim >= 1)."},
            {"id": "VigilODE_H1", "citation": "research/vigilode_rdi/H1/UNIFIED_STAGE_ALGEBRA.md (sha256 27c5c6d7...) — Unified raw-U <-> K stage algebra, exact vs rounded authority, clock lifting."},
        ],
        "source_catalog_summary": {
            "catalog_path": "research/vigilode_evolution/20261204/inventory/SOURCE_CATALOG.json",
            "total_tracked_src_files": catalog["source_count"],
            "crates_count": 9,
            "catalog_groups": catalog["groups"],
        },
        "module_groups_26_audit": module_audit,
        "counts": {
            "consumed_direct_or_contract": sum(1 for x in module_audit if x["wave01_status"].startswith("CONSUMED")),
            "control_or_theory_informed": sum(1 for x in module_audit if x["wave01_status"] in ("CONTROL_BASELINE_ONLY", "THEORY_AND_DESIGN_INFORMED")),
            "not_consumed_with_reason": sum(1 for x in module_audit if x["wave01_status"] == "NOT_CONSUMED_OUT_OF_WAVE01_SCOPE"),
            "total_groups": len(module_audit),
        },
    }
    write_json("R2_LITERATURE_AND_INVENTORY.json", r2)
    md_lines = [
        "# Wave01 R2: Primary Literature & Full 26-Group / 376-File Module Inventory Audit",
        "",
        f"- Audited all **{catalog['source_count']}** Rust `src` files across **9 crates** (`SOURCE_CATALOG.json`) and all **26** mathematical module groups (`M01–M26`).",
        f"- Direct/contract consumed groups in `wave01`: **{r2['counts']['consumed_direct_or_contract']}**; baseline/theory-informed: **{r2['counts']['control_or_theory_informed']}**; explicitly unused with documented scope rationale: **{r2['counts']['not_consumed_with_reason']}**.",
        "",
        "| Group | Status | Wave01 Consumer Call / Unused Reason |",
        "|---|---|---|",
    ]
    for row in module_audit:
        detail = row["consumer_call"] if row["consumer_call"] else f"Unused: {row['unused_reason']}"
        md_lines.append(f"| `{row['group_id']}` {row['title']} | `{row['wave01_status']}` | {detail} |")
    write_md("R2_LITERATURE_AND_INVENTORY.md", "\n".join(md_lines))

    # ---- R3 ----
    write_md(
        "R3_ASSUMPTION_SEPARATION.md",
        """# Wave01 R3: Separation of Assumptions (Exact-J vs W, Fixed-L vs Nonlinear, Clock, Mass)

| Axis | Assumption A (Stronger / Restricted) | Assumption B (General / Refused if Violated) | Enforcement in `wave01` |
|---|---|---|---|
| **Linearization (`exact-J` vs `W`)** | `RODAS5P` exact Jacobian `W = J_0 = L + J_N(t_n, y_n)` gives classical order 5 (`exact-J` scalar defect `~1e-16` from decimal snapshot). | Arbitrary / split `W = L != J_0` (`RESIDUAL_LIFT` `sweeps=0` seed) breaks `W`-order-3 conditions (`deg3 != 0`, classical order 2, stiff PR2 slope `1.11`). | `RESIDUAL_LIFT` keeps `sweeps=0` (`W=L`) and `sweeps=2, omega=1` (`#02`, using forward `J_0` JVP in `R(K)`) strictly separated; never assumes finite sweeps equal exact RODAS5P. |
| **Stiff Operator (`fixed-L` vs `L(t)` / `G(y)`)** | Declared immutable homogeneous linear `L`, fixed physical Euclidean coordinates, `n <= 8192`, `identity` preconditioner. | Time-varying `L(t)` (`H06`) or nonlinear stiff `G(y)` (`H10`) violates `W_sigma U = U - sigma L U` invariance. | `KrylovTransportImexLinear` explicitly refuses `!time_independent || n > 8192`, tracks `operator_epoch`, and `H06`/`H10` remain `unsupported` in denominator. |
| **Time Dependence (`autonomous` vs `nonautonomous`)** | Autonomous `f_t = 0`: stage clock `t_i = t_n + c_i h` drops out. | Nonautonomous `f_t != 0`: requires exact `t_i = t_n + c_i h`, explicit `h^2 gamma_i f_t(t_n, y_n)` in RODAS5P, and `sum_q tau_q = 1` in GARK. | `ResidualLiftWorkspace` supports explicit `df_dt` callback with `h^2 gamma_rows[i] f_t`; verified on `NL2`, `PR2`, and `H05`. |
| **Mass Matrix** | Identity mass `M = I`. | Singular or state-dependent mass `M(y)` (DAE). | Out of scope for `wave01`; explicitly refused. |
| **Recycle Dimension (`0` vs `k > 0`)** | `recycle_dimension = 0` (`seed`, `#06`): permanently zero carried basis/image and zero refresh/probe actions (`solve_gmres` bypass). | `GcrodrConfig { recycle_dim: 0 }` is illegal and returns `Err`. | `KrylovTransportImexLinear` dispatches `recycle_dimension == 0` directly to `rodas5p_krylov::solve_gmres` with `carried_bytes() == 0`; `GcrodrConfig(0)` tested as negative control. |
""",
    )

    # ---- R4 ----
    r4_items = []
    for idx, p in enumerate(proposals["proposals"], start=1):
        g = p["grammar"]
        params = p["recipe"]["parameters"]
        if g == "TRI_GARK5":
            eq = (
                "Y_i^q = y_n + sum_{j<i} a_ij^{qq} K_j^q + sum_{r!=q} theta_{qr} sum_{j<min(i,s_r)} (1/min(i,s_r)) K_j^r; "
                "E=DOPRI5(7), R=RODAS5P(8, state-unit K), I=ARK43(6), clock_coupling=shared"
            )
            ablation = "Compare against uncoupled seed (cross_ER=cross_RI=cross_IE=0) and exact coupled reference."
        elif g == "RESIDUAL_LIFT":
            eq = (
                "Target A_i(K*) = (I - h*gamma*J0) K_i* - h*J0*sum_{j<i} Gamma_{ij} K_j* - h*f(t_n+c_i*h, y_n+sum_{j<i} alpha_{ij} K_j*) - h^2*gamma_i*f_t = 0; "
                "Predictor K^(0) solves with W0=L; for nu=0..sweeps-1: R(K)=b-A(K), solve (I-h*gamma*L) dK_i - h*L*sum_{j<i}(alpha_{ij}+Gamma_{ij}) dK_j = R_i(K), "
                f"K <- K + ({params['relaxation']})*dK; distinct RODAS5P main (b), embedded (btilde), quartic dense (dense_d) readouts."
            )
            ablation = f"sweeps={params['sweeps']}, relaxation={params['relaxation']} vs sweeps=0 seed (W0=L) and protected exact-J RODAS5P."
        else:
            if params["recycle_dimension"] == 0:
                eq = (
                    f"ARK4(3)6L[2]SA stage solve (I - sigma L) u_i = b_i via explicit non-recycling solve_gmres(op, IdentityPC, rhs, None, cfg, counters); "
                    f"inner tolerance tol_i = clamp(({params['inner_fraction']}) * (gamma/||b||_1) * rtol, 1e-13, 1e-5) * max(||b_i||_2, atol); "
                    "carried_basis=none, refresh=inactive."
                )
                ablation = f"recycle_dimension=0, inner_fraction={params['inner_fraction']} vs seed (recycle_dimension=0, inner_fraction=1/10) and native linear_rtol_factor=0.005."
            else:
                eq = (
                    f"ARK4(3)6L[2]SA stage solve (I - sigma L) u_i = b_i with physical orthonormal basis U in R^(n x r), r <= {params['recycle_dimension']}, V = L U; "
                    f"on every shift prepare (refresh=every-shift): form C_sigma = U - sigma V, MGS-QR C_sigma = Q R, x0 = U R^-1 Q^T b, "
                    f"true residual r0 = b - (x0 - sigma V (R^-1 Q^T b)) verified against live operator on epoch/first-use, solve residual with solve_gmres at inner_fraction={params['inner_fraction']}."
                )
                ablation = f"recycle_dimension={params['recycle_dimension']} vs recycle_dimension=0 solve_gmres bypass seed at fixed inner_fraction=1/10."
        r4_items.append({
            "index": idx,
            "recipe_id": p["recipe_id"],
            "semantic_recipe_id": p["semantic_recipe_id"],
            "grammar": g,
            "parameters": params,
            "typed_stage_equation": eq,
            "ablation_pair": ablation,
        })
    write_json("R4_PROPOSAL_EQUATIONS.json", {"schema": "vigilode-evo-wave01-r4-equations-v1", "proposals": r4_items})
    write_md(
        "R4_PROPOSAL_EQUATIONS.md",
        "# Wave01 R4: Typed Stage, Linear-Solve, Residual-Correction & Dense-Output Equations\n\n"
        + "\n".join(
            f"- **#{x['index']:02d} `{x['grammar']}`** (`{x['recipe_id'][:12]}`, `{x['parameters']}`):\n  - Equation: {x['typed_stage_equation']}\n  - Ablation: {x['ablation_pair']}"
            for x in r4_items
        ),
    )

    # ---- R5 ----
    tri = r7["TRI_GARK5"]
    rl = r7["RESIDUAL_LIFT"]
    kt = r7["KRYLOV_TRANSPORT"]
    write_md(
        "R5_ORDER_STABILITY_PROOFS.md",
        f"""# Wave01 R5: Exact Order, Residual-Transport, Stability & Complexity Proofs

All exact rational computations are reproducible via `PYTHONDONTWRITEBYTECODE=1 python3 -B research/vigilode_evolution/wave01/theory/run_r5_r7_checks.py` (`R7_DISCRIMINATING_CHECKS.json`).

## 1. `TRI_GARK5` (`#01, #04, #07, #10`) — Exact Order Obstructions
1. **Coupled Order-2 Obstruction (Sandu & Günther 2015, Eq. 2.9)**:
   For a partitioned GARK method to attain coupled order 2 on noncommuting `[f^q, f^r] != 0`, every ordered pair `(q, r)` must satisfy `(b^q)^T c^{{q,r}} = 1/2`.
   - Each wave01 `TRI_GARK5` proposal leaves 5 of the 6 off-diagonal coupling blocks identically zero (`c^{{q,r}} = 0 => (b^q)^T c^{{q,r}} = 0`, exact defect `-1/2`).
   - On the single nonzero edge `A^{{q,r}} = theta_{{qr}} P^{{q,r}}`, row sums equal `c_0^{{q,r}} = 0` and `c_i^{{q,r}} = theta_{{qr}}` for `i >= 1`, yielding `(b^q)^T c^{{q,r}} = theta_{{qr}} (1 - b_0^q) != 1/2` and violating shared-clock consistency `c_i^{{q,r}} = c_i^q`.
   - Confirmed empirically on the 2×2 noncommuting, nonautonomous ODE: all 4 recipes exhibit global slope **1.010–1.011** (order 1).
2. **Pure-`I` Zero-Partition Order-4 Ceiling**:
   When `f^E = f^R = 0`, partition `I` reduces to `ARK4(3)6L[2]SA`. Exact `Fraction` quadrature yields:
   - Orders 1–4: exact zero defect (`sum b_i c_i^k = 1/(k+1)` for `k=0..3`).
   - Order 5 (`k=4`): `sum b_i c_i^4 - 1/5 = {tri['ark43_quadrature_exact']['order_5']['defect']}` (`{tri['ark43_quadrature_exact']['order_5']['defect_float']:.6e} != 0`).
   Hence no coupling of `ARK43` without replacing/lifting the `I` base can reach order 5.

## 2. `RESIDUAL_LIFT` (`#02, #05, #08, #11` + seed `sweeps=0`) — Exact Bivariate Order & Stiff PR Lift
1. **Target**: Original 8-stage RODAS5P state-unit stage system `A(K*) = b` (exact-J scalar order 5, snapshot decimal max defect `{tri['rodas5p_exact_j_scalar_order5_max_defect']:.2e}`; independent-W has `{tri['rodas5p_indep_w_scalar_defects_count']}` nonzero defects starting at degree `{tri['rodas5p_indep_w_lowest_defect'][0]}`).
2. **Error Propagation of Finite Sweeps**:
   Let `e^(nu) = K^(nu) - K*` and `B = partial_K A|_L` (lower-triangular split-`L` operator with `B_{{ii}} = I - h gamma L`, `B_{{ij}} = -h L (alpha_{{ij}} + Gamma_{{ij}})`), while `Delta B = partial_K A - B = O(h J_N)`. Then:
   `e^(nu+1) = ((1 - omega) I - omega B^-1 Delta B) e^(nu) + O(||e^(nu)||^2)`.
   - **Under-relaxation Refutation (`omega != 1`)**: `(1 - omega) I` is `O(1)`, leaving `(1 - omega)^m e^(0)` uncancelled!
     - `#08` (`m=1, omega=3/4`): `(1-omega)^1 = 1/4`; bivariate order stays **2**, `NL2 = 1.990`, stiff `PR2 = 1.101`.
     - `#11` (`m=2, omega=1/2`): `(1-omega)^2 = 1/4`; bivariate order stays **2**, `NL2 = 1.991`, stiff `PR2 = 1.103`.
   - **Full Relaxation (`omega = 1`)**: `(1 - omega) = 0` identically, so each sweep multiplies stage error by `-B^-1 Delta B = O(h (I - h gamma L)^-1 J_N)`:
     - Seed (`m=0`): bivariate order **2**, `NL2 = 1.996`, stiff `PR2 = 1.106`.
     - `#05` (`m=1, omega=1`): bivariate order **2** (`deg3` reduced from `0.036` to `0.014`), `NL2 = 1.977`, stiff `PR2 = 1.915`.
     - `#02` (`m=2, omega=1`): **`deg2 == 0`, `deg3 == 0`** -> bivariate order **3**, `NL2 = 3.030`, stiff **`PR2 = 4.423`** (+3.3 orders over seed!), and pure-`L` (`N=0`) preserves exact RODAS5P order 5 (`defect = {rl['proposals'][0]['bivariate_exact_check']['pure_L_zero_N_order5_max_defect']:.2e}`).
3. **Stability & Regime Boundary**:
   Contraction requires `rho(B^-1 Delta B) < 1`, i.e., `h gamma ||(I - h gamma L)^-1 J_N|| < 1`. In stiff nonlinear coupling (`H10`, where `||h J_N|| >> 1`), finite sweeps can diverge and MUST be explicitly guarded/rejected without corrupting accepted state.
   Main (`b`), embedded (`btilde`), and quartic dense (`dense_d`) readouts remain distinct; finite sweeps `m=2` define an order-3 (nonstiff-`N`) / order-5 (pure-`L`) method, NOT general order-5 RODAS5P.

## 3. `KRYLOV_TRANSPORT` (`#03, #06, #09, #12` + seed `recycle_dimension=0`)
1. **Stage-to-Output Sensitivity (`inner_fraction`)**:
   In `ARK4(3)6L[2]SA` (`gamma = 1/4`), exact stage residual `r_i = b_i - W_sigma u_i` perturbs stage state by `delta u_i = W_sigma^-1 r_i` and stage increment `h k_{{I,i}}` by `delta u_i / gamma`, hence endpoint perturbation satisfies:
   `||delta y_{{n+1}}||_2 <= (||b||_1 / gamma) max_i ||W_sigma^-1||_2 ||r_i||_2`.
   Exact `Fraction` values: `||b||_1 = {kt['ark43_b_l1_exact']}`, so `c_sens = gamma / ||b||_1 = {kt['ark43_c_sens_exact']} (~{kt['ark43_c_sens_float']:.6f})`.
   - Seed / `#03` / `#12` / `#09` (`eta = 1/10`): `eta * c_sens = {kt['eta_times_csens']['1/10']['float']:.6f}`.
   - `#06` (`eta = 1/5`): `eta * c_sens = {kt['eta_times_csens']['1/5']['float']:.6f}`.
   - Under dissipative `Re<Lv, v> <= 0` and `sigma >= 0`, `||(I - sigma L)^-1||_2 <= 1`, bounding inner residual contribution to `<= eta * rtol`; for nonnormal `L`, live residual check + adaptive outer error controller enforce actual requested-time accuracy.
2. **Physical Image Transport & Zero-Dimension Bypass**:
   - `recycle_dimension = 0` (`seed`, `#06`): `GcrodrConfig.recycle_dim = 0` is illegal; explicit `solve_gmres` bypass carries `0` vectors, `0` refreshes, and charges full setup/workspace cost.
   - `recycle_dimension = k > 0` (`#03` `k=2`, `#12` `k=4`, `#09` `k=8`): exact identity `W_sigma U = U - sigma (L U)` verified to exact `0` defect on 4-site periodic stencil; mutated `L'` without invalidation yields exact nonzero defect `{kt['exact_image_transport_4site']['stale_mutated_L_defect']}` and is refused via epoch/live-residual guards.
   - **Complexity Trade-Off (`R7` 20-shift sequence)**: `every-shift` QR costs `O(n k^2)` orthogonalization per shift. While `k=8` (`#09`) minimizes matvecs (`1141+761`), its net vector-op cost (`79,170 n` flops) is **worse** than `seed` (`72,325 n`). Among positive-`k`, **`#03` (`k=2`)** achieves the lowest total flop cost (`73,121 n` vs `73,958 n` for `#12` `k=4`), and **`#06` (`k=0, eta=1/5`)** achieves the lowest overall cost (`67,128 n`).
""",
    )

    # ---- R6 ----
    r6 = {
        "schema": "vigilode-evo-wave01-r6-witnesses-v1",
        "stage": "R6",
        "witnesses": [
            {
                "id": "W-R6-01",
                "grammar": "TRI_GARK5",
                "kind": "equation",
                "case": "noncommuting_nonautonomous_2x2_and_exact_coupling",
                "assertion": "Literal wave01 TRI_GARK5 cross-blocks theta_qr P^{qr} with 5 zero off-diagonal blocks violate GARK order-2 coupling (b^q)^T c^{q,r}=1/2 and cap pure-I order at 4 (ARK43).",
                "observed": "Exact max order-2 coupling defect = 1/2; all 4 proposals (#01,#04,#07,#10) show empirical 2x2 noncommuting/nonautonomous slope 1.010-1.011; pure-I ARK43 order-5 defect = " + tri["ark43_quadrature_exact"]["order_5"]["defect"],
                "implication": "Refute all 4 wave01 TRI_GARK5 recipes before coding; require order-5 implicit base and full bidirectional coupled GARK-ROS equations in future waves.",
            },
            {
                "id": "W-R6-02",
                "grammar": "RESIDUAL_LIFT",
                "kind": "equation",
                "case": "under_relaxation_order_loss_nl2_pr2",
                "assertion": "Under-relaxed finite sweeps (omega in {3/4, 1/2}) preserve (1-omega)^m = 1/4 of the W=L predictor defect and fail to lift classical or stiff PR2 order.",
                "observed": "#08 (m=1, omega=3/4): bivariate order 2, NL2=1.990, PR2=1.101; #11 (m=2, omega=1/2): bivariate order 2, NL2=1.991, PR2=1.103 vs #02 (m=2, omega=1): bivariate order 3, NL2=3.030, PR2=4.423.",
                "implication": "Refute #08 and #11 at R8; admit only omega=1 sweeps (#02) with explicit scoped order-3/stiff-PR contract.",
            },
            {
                "id": "W-R6-03",
                "grammar": "KRYLOV_TRANSPORT",
                "kind": "implementation",
                "case": "gcrodr_zero_dim_and_stale_L_transport",
                "assertion": "GcrodrConfig.recycle_dim=0 is illegal and mutated L without invalidation produces nonzero residual defect in W_sigma U = U - sigma L U.",
                "observed": "4-site periodic exact rational check: unchanged L defect = [0,0,0,0]; mutated L' defect = " + str(kt["exact_image_transport_4site"]["stale_mutated_L_defect"]),
                "implication": "Mandate explicit solve_gmres bypass for recycle_dimension=0 (seed, #06) and epoch/live-residual invalidation for positive recycle_dimension (#03).",
            },
            {
                "id": "W-R6-04",
                "grammar": "KRYLOV_TRANSPORT",
                "kind": "numerical",
                "case": "every_shift_qr_overhead_k8_vs_k2",
                "assertion": "Iteration/matvec reduction alone does not guarantee net flop reduction under every-shift QR refresh.",
                "observed": "On nonnormal32+diffusion64 20-shift sequence, #09 (k=8) reduces matvecs (1902 vs 2197 seed) yet increases net vector-op cost (79170n vs 72325n seed); #03 (k=2) minimizes net cost among positive-k (73121n).",
                "implication": "Select #03 (k=2) over #12 (k=4) and #09 (k=8) as the single positive-recycle-dimension native candidate under implementation budget=3.",
            },
        ],
    }
    write_json("R6_COUNTEREXAMPLES_AND_WITNESSES.json", r6)
    write_md(
        "R6_COUNTEREXAMPLES_AND_WITNESSES.md",
        "# Wave01 R6: Independent Counterexamples & Witnesses\n\n"
        + "\n".join(
            f"- **{w['id']} (`{w['grammar']}` / `{w['kind']}`)**: {w['assertion']}\n  - Observed: {w['observed']}\n  - Implication: {w['implication']}"
            for w in r6["witnesses"]
        ),
    )

    # ---- R8 ----
    selected_pos = r7["positive_recycle_dim_ranking"]["selected_positive_candidate"]
    selected_pos_rid = r7["positive_recycle_dim_ranking"]["selected_recipe_id"]
    dispositions = []
    for idx, p in enumerate(proposals["proposals"], start=1):
        rid = p["recipe_id"]
        g = p["grammar"]
        params = p["recipe"]["parameters"]
        if g == "TRI_GARK5":
            disp, impl, reason = "REFUTED_THEORY_GATE", False, "W-R6-01: Fails GARK order-2 coupling (defect 1/2), shared-clock abscissa consistency, and pure-I ARK43 order-4 cap."
        elif g == "RESIDUAL_LIFT":
            if params["relaxation"] != "1":
                disp, impl, reason = "REFUTED_THEORY_GATE", False, "W-R6-02: Under-relaxation leaves (1-omega)^m=1/4 predictor defect; zero order gain on NL2/PR2."
            elif params["sweeps"] == 2:
                disp, impl, reason = "SELECTED_NATIVE_C1_C10", True, "Candidate 1/3: omega=1 sweeps=2 lifts classical bivariate order 2->3 (NL2 3.03) and stiff PR2 1.11->4.42 while keeping exact pure-L order 5."
            else:
                disp, impl, reason = "DEFERRED_BUDGET_DOMINATED", False, "Valid omega=1 lift (PR2 1.91), strictly dominated in order/accuracy by sweeps=2 (#02); retained in denominator."
        else:
            if rid == "321a6a52ba90caf79ceb63fa3f17eaf8bd59c9a2629b50167dd884d61e978a23":
                disp, impl, reason = "SELECTED_NATIVE_C1_C10", True, "Candidate 2/3: Mandatory recycle_dimension=0 explicit solve_gmres bypass with active inner_fraction=1/5 (lowest net R7 flop cost 67128n) paired vs 1/10 bypass seed."
            elif rid == selected_pos_rid:
                disp, impl, reason = "SELECTED_NATIVE_C1_C10", True, f"Candidate 3/3: Lowest net R7 flop cost among positive recycle_dimension ({selected_pos}, k={params['recycle_dimension']}); exact single-axis ablation vs recycle_dimension=0 seed at inner_fraction=1/10."
            else:
                disp, impl, reason = "DEFERRED_R7_OVERHEAD_BUDGET_CAP", False, f"W-R6-04: Positive recycle_dimension={params['recycle_dimension']} incurs higher every-shift QR flop overhead than {selected_pos}; deferred under implementation_budget=3."
        dispositions.append({
            "index": idx,
            "recipe_id": rid,
            "grammar": g,
            "parameters": params,
            "disposition": disp,
            "selected_for_native_c1_c10": impl,
            "reason": reason,
        })

    r8 = {
        "schema": "vigilode-evo-wave01-r8-selection-v1",
        "stage": "R8",
        "proposal_denominator": 12,
        "discarded_inactive_aliases": 5,
        "implementation_budget": 3,
        "selected_native_count": sum(1 for d in dispositions if d["selected_for_native_c1_c10"]),
        "refuted_theory_gate_count": sum(1 for d in dispositions if d["disposition"] == "REFUTED_THEORY_GATE"),
        "deferred_budget_count": sum(1 for d in dispositions if d["disposition"].startswith("DEFERRED")),
        "selected_candidates": [d for d in dispositions if d["selected_for_native_c1_c10"]],
        "required_seed_baselines": [
            {"grammar": "RESIDUAL_LIFT", "recipe_id": "273824dd5f9dd56f77da8a475a13b87ce121ccb19bb8c327557a33c087221cbe", "parameters": {"sweeps": 0, "relaxation": "1", "basis": "original-stage"}},
            {"grammar": "KRYLOV_TRANSPORT", "recipe_id": "5f4315baf824af474aca4aba1fe0a527187a03eb585e3ebba4271618abcee1eb", "parameters": {"recycle_dimension": 0, "refresh": "every-shift", "inner_fraction": "1/10"}},
        ],
        "full_12_proposal_dispositions": dispositions,
        "g0_unchanged": True,
        "scope_claim": "Narrower scoped wave01 evaluation only; no general order-5 mixed solver or G0 PASS claimed.",
    }
    assert r8["selected_native_count"] == 3
    write_json("R8_SELECTION_DECISION.json", r8)

    # ---- R9 ----
    r9 = {
        "schema": "vigilode-evo-wave01-r9-binding-v1",
        "stage": "R9",
        "additive_rust_module": "crates/rodas5p-integrators/src/evo_wave01.rs",
        "export_wire_file": "crates/rodas5p-integrators/src/lib.rs",
        "baseline_82_source_pins_modified": False,
        "bindings": [
            {
                "candidate_label": "RL-02 (and RL-seed ablation)",
                "recipe_id": "af52aafa7e4e8926fba4f723c91f9a37b54ffd1c73ec226d526ac6bc17bde06b",
                "seed_recipe_id": "273824dd5f9dd56f77da8a475a13b87ce121ccb19bb8c327557a33c087221cbe",
                "stage_ir_ops": ["rodas5p_w_l_predictor", "original_rodas5p_stage_residual", "lower_tri_split_l_solve", "relaxed_k_update", "rodas5p_main_embedded_quartic_dense"],
                "rust_type": "rodas5p_integrators::evo_wave01::{ResidualLiftConfig, ResidualLiftWorkspace, ResidualLiftResult}",
                "consumer_call": "ResidualLiftWorkspace::integrate_sampled_observed(&problem, &mut linear, df_dt, span, y0, &adaptive, &cfg, &schedule)",
                "native_outputs": ["requested-time states (quartic RODAS5P dense, zero retained segments)", "accepted/rejected/attempts", "WorkCounters", "max_stage_residual_l2", "raw_stage_allowance_digest"],
                "zero_alloc_hot_loop_target": True,
                "module_on_off_ablation": "sweeps=2, relaxation=1.0 (#02) vs sweeps=0 (seed) on identical ImexStiffLinear backend & tolerances",
            },
            {
                "candidate_label": "KT-06 (and KT-seed bypass)",
                "recipe_id": "321a6a52ba90caf79ceb63fa3f17eaf8bd59c9a2629b50167dd884d61e978a23",
                "seed_recipe_id": "5f4315baf824af474aca4aba1fe0a527187a03eb585e3ebba4271618abcee1eb",
                "stage_ir_ops": ["explicit_solve_gmres_bypass", "ark43_sensitivity_inner_budget", "ark43_sampled_dense_step"],
                "rust_type": "rodas5p_integrators::evo_wave01::{KrylovTransportConfig, KrylovTransportImexLinear, KrylovTransportStats}",
                "consumer_call": "ImexRosenbrockWorkspace::integrate_sampled_dense_observed(&imex_problem, &mut kt_linear, span, y0, &adaptive, &kt_imex_cfg, &schedule)",
                "native_outputs": ["requested-time states (ARK43 cubic dense, zero retained segments)", "WorkCounters", "KrylovTransportStats (carried_bytes==0, refreshes==0, gmres_bypass_calls>0)"],
                "zero_alloc_hot_loop_target": "Explicit solve_gmres allocates per-call Krylov workspace by recipe definition (full setup/workspace cost charged and measured in allocation audit)",
                "module_on_off_ablation": "inner_fraction=1/5 (#06) vs inner_fraction=1/10 (seed) at recycle_dimension=0",
            },
            {
                "candidate_label": f"KT-{selected_pos.lstrip('#')} (positive recycle_dimension={r7['positive_recycle_dim_ranking']['selected_recycle_dimension']})",
                "recipe_id": selected_pos_rid,
                "seed_recipe_id": "5f4315baf824af474aca4aba1fe0a527187a03eb585e3ebba4271618abcee1eb",
                "stage_ir_ops": ["physical_image_transport_w_sigma_u", "every_shift_mgs_qr", "projected_warmstart_true_residual", "gmres_residual_solve", "epoch_invalidation_guard"],
                "rust_type": "rodas5p_integrators::evo_wave01::{KrylovTransportConfig, KrylovTransportImexLinear, KrylovTransportStats}",
                "consumer_call": "ImexRosenbrockWorkspace::integrate_sampled_dense_observed(&imex_problem, &mut kt_linear, span, y0, &adaptive, &kt_imex_cfg, &schedule)",
                "native_outputs": ["requested-time states (ARK43 cubic dense, zero retained segments)", "WorkCounters (incl. orth dots/updates)", "KrylovTransportStats (carried_rank, carried_bytes, refreshes, projection_hits, live_residual_checks)"],
                "zero_alloc_hot_loop_target": "Preallocated U, V=LU, C, Q, R, and residual scratch buffers; GMRES residual solve uses StagedGmresWorkspace/solve_gmres with exact allocation audit reported",
                "module_on_off_ablation": f"recycle_dimension={r7['positive_recycle_dim_ranking']['selected_recycle_dimension']} ({selected_pos}) vs recycle_dimension=0 (seed) at fixed inner_fraction=1/10",
            },
        ],
    }
    write_json("R9_STAGE_IR_CONSUMER_BINDING.json", r9)

    # ---- R10 ----
    theory_files = [
        "R1_CONTRACT.json", "R1_CONTRACT.md",
        "R2_LITERATURE_AND_INVENTORY.json", "R2_LITERATURE_AND_INVENTORY.md",
        "R3_ASSUMPTION_SEPARATION.md",
        "R4_PROPOSAL_EQUATIONS.json", "R4_PROPOSAL_EQUATIONS.md",
        "R5_ORDER_STABILITY_PROOFS.md",
        "R6_COUNTEREXAMPLES_AND_WITNESSES.json", "R6_COUNTEREXAMPLES_AND_WITNESSES.md",
        "R7_DISCRIMINATING_CHECKS.json", "run_r5_r7_checks.py",
        "R8_SELECTION_DECISION.json", "R9_STAGE_IR_CONSUMER_BINDING.json",
    ]
    r10 = {
        "schema": "vigilode-evo-wave01-r10-freeze-v1",
        "stage": "R10",
        "status": "THEORY_FROZEN_READY_FOR_C1",
        "frozen_at_kst": now_kst,
        "base_commit": "7086b2021b6092ddb77f646b797c701154ba5f00",
        "selected_native_recipes": [
            {"label": "RL-02", "recipe_id": "af52aafa7e4e8926fba4f723c91f9a37b54ffd1c73ec226d526ac6bc17bde06b", "parameters": {"sweeps": 2, "relaxation": "1", "basis": "original-stage"}},
            {"label": "KT-06", "recipe_id": "321a6a52ba90caf79ceb63fa3f17eaf8bd59c9a2629b50167dd884d61e978a23", "parameters": {"recycle_dimension": 0, "refresh": "every-shift", "inner_fraction": "1/5"}},
            {"label": f"KT-{selected_pos.lstrip('#')}", "recipe_id": selected_pos_rid, "parameters": {"recycle_dimension": r7["positive_recycle_dim_ranking"]["selected_recycle_dimension"], "refresh": "every-shift", "inner_fraction": "1/10"}},
        ],
        "coefficient_provenance": {
            "rodas5p_snapshot_sha256": r7["provenance"]["rodas5p_snapshot_sha256"],
            "rodas5p_literal_semantics": "official ordinary decimal literals (not exact rationals); exact vs rounded allowance enclosed via raw_stage_allowance",
            "ark43_fixture_sha256": r7["provenance"]["ark43_fixture_sha256"],
            "ark43_c_sens_exact": kt["ark43_c_sens_exact"],
        },
        "theory_artifact_sha256": {
            f"research/vigilode_evolution/wave01/theory/{name}": sha256_file(THEORY_DIR / name)
            for name in theory_files
        },
        "remaining_c_stage_obligations": [
            "C1: Freeze source map & run meaningful observable RED tests before C5 implementation.",
            "C5: Implement additive crates/rodas5p-integrators/src/evo_wave01.rs without modifying any of the 82 EVOLUTION_SSOT.json seed pins.",
            "C6-C7: Verify VG-1 zero-alloc / explicit allocation accounting, VG-2 order ladders, VG-3 conservation/limits/negative controls, and P0 regressions.",
            "C8: Train-only error calibration -> freeze -> 3 warmup + 15 alternating paired blocks (fresh & reuse) + 10000-draw bootstrap (seed 20261204) + separate callback/alloc audits + diagnostic + repaired external solver subset.",
            "C9: Single independent adversarial review + targeted fix pass + separate performance/witnesses/harness_changes ledgers.",
            "C10: Closeout RESULT/TRACEABILITY/REPORT_KO/NEXT_WAVE_PACKET, normal push + remote readback, and stop at wave01 boundary.",
        ],
    }
    write_json("R10_THEORY_FREEZE.json", r10)
    print(json.dumps({
        "status": "R1_TO_R10_COMPLETE",
        "artifacts_written": len(theory_files) + 1,
        "selected_native_count": r8["selected_native_count"],
        "selected_labels": [x["label"] for x in r10["selected_native_recipes"]],
        "r10_sha256": sha256_file(THEORY_DIR / "R10_THEORY_FREEZE.json"),
    }, indent=2))


if __name__ == "__main__":
    main()
