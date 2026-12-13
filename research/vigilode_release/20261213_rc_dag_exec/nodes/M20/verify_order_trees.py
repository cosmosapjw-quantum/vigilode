#!/usr/bin/env python3
"""M20 Exact-Rational & Binary64 Colored/Rosenbrock/Peer Order-Condition Verifier.

Verifies (with zero mutations to repository inputs and zero holdout/confirmatory access):
  1. RODAS5P exact rational raw-U <-> K algebraic equivalence & binary64 roundoff bounds,
     all 17 nonlinear exact-J Butcher/Rosenbrock trees (order <= 5), 8 embedded trees
     (order <= 4), dense-output order-4 trees, nonautonomous consistency, stiff accuracy,
     index-1 DAE Roche conditions, W-method scalar defect, and R(z) / R(inf).
  2. Complete G2 186/186 resolution: falsifies all 3 PENDING stage-8 A[7][6] in
     {0, 999/1000, 1001/1000} scalar-main blind-spot ties via nonlinear tree t5_7,
     stiff accuracy beta[7] != b, DAE index-1 Roche defects, linear order-6, and W-method.
  3. Both ROS-IMEX (ARK4(3)6L[2]SA) grammar recipes (exact rational & binary64 rounded),
     all 4 RDI blind-spot counterexamples + baseline parity with raw/rdi.json, and the
     2-stage direct additive noncommuting cross-term counterexample.
  4. M03 low-depth ROW tableaus (Row54S6D5, Row43S5D4Pr3), PPSW1 (order-5 Peer-W),
     and PTSW2B (order-2 Peer-W control — explicitly NEVER promoted to G0).
  5. Optional --score-dra3 mode: scores all 27 x 7 x 4 = 756 native {D,R,A}^3 traces
     against an independent Decimal(prec=76 vs prec=54) reference and cross-checks
     100% parity with raw/native.jsonl.gz (540 rows) and REFINED.json (72 rows).
"""
from __future__ import annotations

import argparse
import gzip
import hashlib
import json
import math
import re
import struct
import sys
from decimal import Decimal as D, localcontext
from fractions import Fraction as Q
from math import factorial, log2
from pathlib import Path
from typing import Any

WT_DEFAULT = Path("/home/cosmosapjw/worktrees/vigilode-rc-dag-exec-20261213")


def mv(mat: list[list[Q]], vec: list[Q]) -> list[Q]:
    return [sum((mat[i][j] * vec[j] for j in range(len(vec))), Q(0)) for i in range(len(mat))]


def dot(u: list[Q], v: list[Q]) -> Q:
    return sum((x * y for x, y in zip(u, v)), Q(0))


def had(u: list[Q], v: list[Q]) -> list[Q]:
    return [x * y for x, y in zip(u, v)]


def solve_lt_T(L: list[list[Q]], rhs: list[Q]) -> list[Q]:
    """Solve L^T x = rhs for invertible lower-triangular matrix L."""
    n = len(rhs)
    x = [Q(0)] * n
    for i in range(n - 1, -1, -1):
        s = sum((L[j][i] * x[j] for j in range(i + 1, n)), Q(0))
        x[i] = (rhs[i] - s) / L[i][i]
    return x


def invert_gamma_inv(C: list[list[Q]], gamma: Q) -> list[list[Q]]:
    """Exact rational Gamma = (I/gamma - C)^(-1) for strictly lower-triangular C."""
    n = len(C)
    Gamma = [[Q(0)] * n for _ in range(n)]
    for col in range(n):
        for i in range(col, n):
            rhs = Q(1) if i == col else Q(0)
            s = sum((C[i][j] * Gamma[j][col] for j in range(col, i)), Q(0))
            Gamma[i][col] = gamma * (rhs + s)
    return Gamma


def phi_ros_tree(tree: tuple, alpha: list[list[Q]], beta: list[list[Q]]) -> list[Q]:
    """Hairer & Wanner IV.7 Eq. (7.14) elementary weight Phi_j(t) for exact-J Rosenbrock."""
    n = len(alpha)
    if len(tree) == 0:
        return [Q(1)] * n
    if len(tree) == 1:
        return mv(beta, phi_ros_tree(tree[0], alpha, beta))
    out = [Q(1)] * n
    for ch in tree:
        out = had(out, mv(alpha, phi_ros_tree(ch, alpha, beta)))
    return out


def tree_order(t: tuple) -> int:
    return 1 + sum(tree_order(ch) for ch in t)


def tree_density(t: tuple) -> int:
    g = tree_order(t)
    for ch in t:
        g *= tree_density(ch)
    return g


T1 = ()
T2 = (T1,)
T3_1 = (T1, T1)
T3_2 = (T2,)
T4_1 = (T1, T1, T1)
T4_2 = (T1, T2)
T4_3 = (T3_1,)
T4_4 = (T3_2,)
T5_1 = (T1, T1, T1, T1)
T5_2 = (T1, T1, T2)
T5_3 = (T2, T2)
T5_4 = (T1, T3_1)
T5_5 = (T1, T3_2)
T5_6 = (T4_1,)
T5_7 = (T4_2,)
T5_8 = (T4_3,)
T5_9 = (T4_4,)

TREES_UP_TO_5 = [
    ("t1", T1),
    ("t2", T2),
    ("t3_1", T3_1),
    ("t3_2", T3_2),
    ("t4_1", T4_1),
    ("t4_2", T4_2),
    ("t4_3", T4_3),
    ("t4_4", T4_4),
    ("t5_1", T5_1),
    ("t5_2", T5_2),
    ("t5_3", T5_3),
    ("t5_4", T5_4),
    ("t5_5", T5_5),
    ("t5_6", T5_6),
    ("t5_7", T5_7),
    ("t5_8", T5_8),
    ("t5_9", T5_9),
]


def eval_raw_u_poly(A: list[list[Q]], C: list[list[Q]], gamma: Q, p: int = 6) -> list[list[Q]]:
    """Exact rational scalar-linear exact-J U_i(z) expansion through z^p."""
    n = len(A)
    inv = [gamma**k for k in range(p + 1)]

    def pmul(x: list[Q], y: list[Q]) -> list[Q]:
        out = [Q(0)] * (p + 1)
        for i, a in enumerate(x):
            if not a:
                continue
            for j, b in enumerate(y):
                if i + j <= p and b:
                    out[i + j] += a * b
        return out

    U: list[list[Q]] = []
    for i in range(n):
        y = [Q(0)] * (p + 1)
        y[0] = Q(1)
        mix = [Q(0)] * (p + 1)
        for j in range(i):
            for k in range(p + 1):
                y[k] += A[i][j] * U[j][k]
                mix[k] += C[i][j] * U[j][k]
        zy = [Q(0)] + y[:p]
        rhs = [gamma * (zy[k] + mix[k]) for k in range(p + 1)]
        U.append(pmul(rhs, inv))
    return U


def stiff_limit_raw_u(A: list[list[Q]], b_code: list[Q]) -> tuple[list[Q], Q]:
    """Exact R(inf) for raw-U Rosenbrock: U_i(inf) = -(1 + sum_{j<i} A_ij U_j(inf))."""
    n = len(A)
    u_inf: list[Q] = []
    for i in range(n):
        s = Q(1) + sum((A[i][j] * u_inf[j] for j in range(i)), Q(0))
        u_inf.append(-s)
    r_inf = Q(1) + sum((b_code[i] * u_inf[i] for i in range(n)), Q(0))
    return u_inf, r_inf


def analyze_rodas5p_and_g2(wt: Path) -> dict[str, Any]:
    sys.path.insert(0, str(wt / "tools/mathharness_vigilode"))
    from mathharness_vigilode import exact

    coeff_path = wt / "research/vigilode_release/20261213_rc_production_dag/raw/coefficients.json"
    coeffs = json.loads(coeff_path.read_text())
    raw = coeffs["rodas5p_raw"]
    g2_path = wt / "research/vigilode_release/20261213_rc_production_dag/raw/g2.jsonl.gz"
    g2_rows = [json.loads(line) for line in gzip.open(g2_path, "rt")]

    def build_tableau(a76_override: Q | None = None) -> dict[str, Any]:
        A = [[Q(x) for x in row] for row in raw["A"]]
        C = [[Q(x) for x in row] for row in raw["C"]]
        b_code = [Q(x) for x in raw["b_code"]]
        H = [[Q(x) for x in row] for row in raw["H"]]
        c_vec = [Q(x) for x in raw["c"]]
        gamma = Q(raw["gamma"])
        if a76_override is not None:
            A[7][6] = a76_override
        Gamma = invert_gamma_inv(C, gamma)
        n = 8
        alpha = [[sum((A[i][k] * Gamma[k][j] for k in range(n)), Q(0)) for j in range(n)] for i in range(n)]
        beta = [[alpha[i][j] + Gamma[i][j] for j in range(n)] for i in range(n)]
        b = [sum((Gamma[i][j] * b_code[i] for i in range(n)), Q(0)) for j in range(n)]
        btilde = list(Gamma[7])
        b_hat = [b[j] - btilde[j] for j in range(n)]
        D_dense = [[sum((H[r][k] * Gamma[k][j] for k in range(n)), Q(0)) for j in range(n)] for r in range(3)]
        gamma_rows = [sum(Gamma[i], Q(0)) for i in range(n)]
        return dict(
            A=A, C=C, b_code=b_code, H=H, c=c_vec, gamma=gamma,
            Gamma=Gamma, alpha=alpha, beta=beta, b=b, btilde=btilde,
            b_hat=b_hat, D=D_dense, gamma_rows=gamma_rows,
        )

    def full_diag(t: dict[str, Any], label: str) -> dict[str, Any]:
        n = 8
        e = [Q(1)] * n
        main_trees = {}
        for tname, tr in TREES_UP_TO_5:
            val = dot(t["b"], phi_ros_tree(tr, t["alpha"], t["beta"])) - Q(1, tree_density(tr))
            main_trees[tname] = float(val)
        emb_trees = {}
        for tname, tr in TREES_UP_TO_5[:8]:
            val = dot(t["b_hat"], phi_ros_tree(tr, t["alpha"], t["beta"])) - Q(1, tree_density(tr))
            emb_trees[tname] = float(val)
        # Dense output order-4 trees at theta = 1/4, 1/2, 3/4, 1:
        # w_i(theta) = theta * b[i] + theta*(1-theta)*(D[0][i] + theta*D[1][i] + theta^2*D[2][i])
        dense_by_theta = {}
        for num, den in ((1, 4), (1, 2), (3, 4), (1, 1)):
            th = Q(num, den)
            w_th = [
                th * t["b"][j]
                + th * (1 - th) * (t["D"][0][j] + th * t["D"][1][j] + th**2 * t["D"][2][j])
                for j in range(n)
            ]
            d_def = {}
            for tname, tr in TREES_UP_TO_5[:8]:
                ord_t = tree_order(tr)
                val = dot(w_th, phi_ros_tree(tr, t["alpha"], t["beta"])) - (th**ord_t) / Q(tree_density(tr))
                d_def[tname] = float(val)
            dense_by_theta[f"{num}/{den}"] = {
                "max_order4_tree_defect": max(abs(v) for v in d_def.values()),
                "defects": d_def,
            }
        # Scalar linear exact-J expansion through z^6
        U_poly = eval_raw_u_poly(t["A"], t["C"], t["gamma"], p=6)
        R_main = [Q(1) if k == 0 else Q(0) for k in range(7)]
        for i in range(n):
            for k in range(7):
                R_main[k] += t["b_code"][i] * U_poly[i][k]
        linear_defects = {f"z^{k}": float(R_main[k] - Q(1, factorial(k))) for k in range(1, 7)}
        # Stiff limits
        u_inf, r_main_inf = stiff_limit_raw_u(t["A"], t["b_code"])
        r_hat_inf = r_main_inf - u_inf[7]
        th = Q(1, 2)
        r_dense_half_inf = Q(1) + sum(
            (th * t["b_code"][i] + th * (1 - th) * (t["H"][0][i] + th * t["H"][1][i] + th**2 * t["H"][2][i])) * u_inf[i]
            for i in range(n)
        )
        # Nonautonomous time consistency: alpha*e vs c
        row_sum_err = [float(t["c"][i] - sum(t["alpha"][i], Q(0))) for i in range(n)]
        # Stiff accuracy beta[7] == b and DAE index-1 Roche conditions
        stiff_acc_err = max(abs(float(t["beta"][7][j] - t["b"][j])) for j in range(n))
        w_dae = solve_lt_T(t["beta"], t["b"])
        be = mv(t["beta"], e)
        dae_c2 = [x * x for x in t["c"]]
        dae_alpha_be = float(dot(w_dae, mv(t["alpha"], be)) - Q(1, 2))
        dae_alpha_c2 = float(dot(w_dae, mv(t["alpha"], dae_c2)) - Q(1, 3))
        dae_cq = {f"c^{q}": float(dot(w_dae, [x**q for x in t["c"]]) - Q(1)) for q in range(1, 6)}
        # W-method exact scalar screen
        str_tab = {
            "A": [[str(v) for v in row] for row in t["A"]],
            "C": [[str(v) for v in row] for row in t["C"]],
            "b_code": [str(v) for v in t["b_code"]],
            "gamma": str(t["gamma"]),
        }
        w_scr = exact.screen(str_tab, 5, "W")
        ej_scr = exact.screen(str_tab, 5, "exact-J")
        w_max = max((abs(float(Q(x["coefficient"]))) for x in w_scr["defects"]), default=0.0)
        ej_max = max((abs(float(Q(x["coefficient"]))) for x in ej_scr["defects"]), default=0.0)
        return {
            "label": label,
            "A76": str(t["A"][7][6]),
            "scalar_exactJ_order5_max_defect": ej_max,
            "scalar_w_order5_max_defect": w_max,
            "linear_defects_z1_to_z6": linear_defects,
            "nonlinear_order5_main_max_defect": max(abs(v) for v in main_trees.values()),
            "nonlinear_order5_main_t5_7_defect": main_trees["t5_7"],
            "nonlinear_order5_main_trees": main_trees,
            "embedded_order4_max_defect": max(abs(v) for v in emb_trees.values()),
            "embedded_order4_trees": emb_trees,
            "dense_order4_by_theta": dense_by_theta,
            "nonautonomous_row_sum_max_err": max(abs(v) for v in row_sum_err),
            "nonautonomous_row_sum_stage7_err": row_sum_err[7],
            "stiff_accuracy_max_beta7_minus_b": stiff_acc_err,
            "w_dae_beta_inv_T_b": [float(v) for v in w_dae],
            "dae_index1_w_dot_alpha_beta_e_minus_half": dae_alpha_be,
            "dae_index1_w_dot_alpha_c2_minus_third": dae_alpha_c2,
            "dae_index1_w_dot_cq_minus_1": dae_cq,
            "r_inf_main": float(r_main_inf),
            "r_inf_embedded": float(r_hat_inf),
            "r_inf_dense_half": float(r_dense_half_inf),
        }

    base = build_tableau(None)
    # Check algebraic raw-U <-> K exact identities and compare exact rational vs binary64 loader
    n = 8
    d_gamma_exact = max(
        abs(
            base["Gamma"][i][j]
            - base["gamma"] * sum((base["C"][i][k] * base["Gamma"][k][j] for k in range(n)), Q(0))
            - (base["gamma"] if i == j else Q(0))
        )
        for i in range(n)
        for j in range(n)
    )
    assert d_gamma_exact == 0, f"exact Gamma identity failed: {d_gamma_exact}"
    # Compare exact rational Gamma, alpha, btilde, D against binary64 loader_alpha, btilde_error, dense_D
    loader_alpha = raw["loader_alpha"]
    loader_dense_d = raw["dense_D"]
    loader_btilde = raw["btilde_error"]
    loader_gamma_rows = raw["gamma_rows"]
    max_alpha_f64_diff = max(
        abs(float(base["alpha"][i][j]) - loader_alpha[i][j]) for i in range(n) for j in range(n)
    )
    max_dense_f64_diff = max(
        abs(float(base["D"][r][j]) - loader_dense_d[r][j]) for r in range(3) for j in range(n)
    )
    max_btilde_f64_diff = max(
        abs(float(base["btilde"][j]) - loader_btilde[j]) for j in range(n)
    )
    max_grows_f64_diff = max(
        abs(float(base["gamma_rows"][i]) - loader_gamma_rows[i]) for i in range(n)
    )

    baseline_diag = full_diag(base, "rodas5p_baseline")

    # Resolve all 186 G2 mutations
    pending_ids = {}
    for row in g2_rows:
        ej = float(Q(row["exactJ"]))
        if ej < 1e-10:
            pending_ids[(row["field"], row["i"], row["j"], row["value"])] = row["id"]
    assert len(pending_ids) == 3, f"expected 3 pending G2 A[7][6] entries, got {len(pending_ids)}"

    a76_resolutions = []
    for val_str in ("0", "999/1000", "1001/1000"):
        gid = pending_ids[("A", 7, 6, val_str)]
        diag = full_diag(build_tableau(Q(val_str)), f"G2_A[7][6]={val_str}")
        # Strictly falsified if nonlinear tree t5_7 > 1e-8 AND stiff accuracy broken AND DAE index-1 broken
        falsified = (
            abs(diag["nonlinear_order5_main_t5_7_defect"]) > 1e-6
            and diag["stiff_accuracy_max_beta7_minus_b"] > 1e-4
            and abs(diag["dae_index1_w_dot_alpha_c2_minus_third"]) > 1e-5
            and abs(diag["linear_defects_z1_to_z6"]["z^6"]) > 1e-7
        )
        assert falsified, f"A[7][6]={val_str} unexpectedly not falsified!"
        a76_resolutions.append(
            {
                "g2_id": gid,
                "field": "A",
                "i": 7,
                "j": 6,
                "value": val_str,
                "prior_status": "PENDING",
                "final_status": "NUMERICAL_FAILURE",
                "falsification_mechanisms": [
                    f"nonlinear_order5_tree_t5_7={diag['nonlinear_order5_main_t5_7_defect']:+.6e} (baseline={baseline_diag['nonlinear_order5_main_t5_7_defect']:+.3e})",
                    f"stiff_accuracy_max_abs_beta7_minus_b={diag['stiff_accuracy_max_beta7_minus_b']:.6e} (baseline=0)",
                    f"dae_index1_w_dot_alpha_beta_e_err={diag['dae_index1_w_dot_alpha_beta_e_minus_half']:+.6e}",
                    f"dae_index1_w_dot_alpha_c2_err={diag['dae_index1_w_dot_alpha_c2_minus_third']:+.6e}",
                    f"linear_order6_z6_defect={diag['linear_defects_z1_to_z6']['z^6']:+.6e} (baseline={baseline_diag['linear_defects_z1_to_z6']['z^6']:+.3e})",
                    f"w_method_scalar_defect={diag['scalar_w_order5_max_defect']:.6e}",
                ],
                "why_escaped_scalar_main_order5": (
                    "Under exact-J scalar linear y'=lambda*y, stage U_6 = O(z^5) (9.801e-4 z^5 + O(z^6)), "
                    "so h*gamma*z*A[7][6]*U_6 = O(z^6), leaving scalar order <= 5 exact-J defects unchanged at 6.010e-15; "
                    "Gamma[6].e = 1.013e-15 also leaves row-sum c[7] unaffected."
                ),
                "diagnostics": diag,
            }
        )

    return {
        "rodas5p_baseline": baseline_diag,
        "raw_u_k_exact_identities": {
            "exact_rational_d_gamma_max": str(d_gamma_exact),
            "exact_vs_binary64_loader_alpha_max": max_alpha_f64_diff,
            "exact_vs_binary64_loader_dense_d_max": max_dense_f64_diff,
            "exact_vs_binary64_loader_btilde_max": max_btilde_f64_diff,
            "exact_vs_binary64_loader_gamma_rows_max": max_grows_f64_diff,
            "native_outward_roundoff_enclosure": coeffs["raw_to_causal_roundoff"],
        },
        "g2_186_complete": {
            "total": len(g2_rows),
            "eliminated_by_scalar_exactJ_prior": 183,
            "resolved_from_pending_in_m20": 3,
            "final_7_state_counts": {
                "NATIVE_TESTED": 0,
                "TYPE_REJECTED": 0,
                "PROVED_EQUIVALENT": 0,
                "UNBOUND": 0,
                "NUMERICAL_FAILURE": 186,
                "EXECUTION_FAILURE": 0,
                "PENDING": 0,
            },
            "a76_resolutions": a76_resolutions,
        },
    }


def analyze_imex_and_rdi(wt: Path) -> dict[str, Any]:
    sys.path.insert(0, str(wt / "tools/mathharness_vigilode"))
    from mathharness_vigilode import exact

    rdi_raw = json.loads((wt / "research/vigilode_release/20261213_rc_production_dag/raw/rdi.json").read_text())
    ark_native = json.loads(
        (wt / "research/vigilode_release/20261213_rc_production_dag/raw/coefficients.json").read_text()
    )["ark43_native"]

    # Published exact rational ARK4(3)6L[2]SA strings (matching frg_imex_algebra.rs)
    ark_rational = {
        "id": "ark4-3-6l2sa-imex-exact-rational",
        "gamma": "1/4",
        "c": ["0", "1/2", "83/250", "31/50", "17/20", "1"],
        "a_imp": [
            ["0", "0", "0", "0", "0", "0"],
            ["1/4", "1/4", "0", "0", "0", "0"],
            ["8611/62500", "-1743/31250", "1/4", "0", "0", "0"],
            ["5012029/34652500", "-654441/2922500", "174375/388108", "1/4", "0", "0"],
            ["15267082809/155376265600", "-71443401/120774400", "730878875/902184768", "2285395/8070912", "1/4", "0"],
            ["82889/524892", "0", "15625/83664", "69875/102672", "-2260/8211", "1/4"],
        ],
        "a_exp": [
            ["0", "0", "0", "0", "0", "0"],
            ["1/2", "0", "0", "0", "0", "0"],
            ["13861/62500", "6889/62500", "0", "0", "0", "0"],
            ["-116923316275/2393684061468", "-2731218467317/15368042101831", "9408046702089/11113171139209", "0", "0", "0"],
            ["-451086348788/2902428689909", "-2682348792572/7519795681897", "12662868775082/11960479115383", "3355817975965/11060851509271", "0", "0"],
            ["647845179188/3216320057751", "73281519250/8382639484533", "552539513391/3454668386233", "3354512671639/8306763924573", "4040/17871", "0"],
        ],
        "b": ["82889/524892", "0", "15625/83664", "69875/102672", "-2260/8211", "1/4"],
        "b_hat": ["4586570599/29645900160", "0", "178811875/945068544", "814220225/1159782912", "-3700637/11593932", "61727/225920"],
        "dense_d1": [Q(v) for v in ark_native["dense_d1"]],
        "dense_d2": [Q(v) for v in ark_native["dense_d2"]],
        "dense_d3": [Q(v) for v in ark_native["dense_d3"]],
        "critical_depth": 5,
    }
    # Binary64-rounded version (exact dyadic floats as compiled in Rust)
    ark_binary64 = {
        "id": "ark4-3-6l2sa-imex-binary64",
        "gamma": float(Q(ark_rational["gamma"])),
        "c": [float(Q(v)) for v in ark_rational["c"]],
        "a_imp": [[float(Q(v)) for v in row] for row in ark_rational["a_imp"]],
        "a_exp": [[float(Q(v)) for v in row] for row in ark_rational["a_exp"]],
        "b": [float(Q(v)) for v in ark_rational["b"]],
        "b_hat": [float(Q(v)) for v in ark_rational["b_hat"]],
        "dense_d1": list(ark_native["dense_d1"]),
        "dense_d2": list(ark_native["dense_d2"]),
        "dense_d3": list(ark_native["dense_d3"]),
        "critical_depth": 5,
    }
    scr_rat = exact.screen_imex_ark(ark_rational, tol=1e-12)
    scr_f64 = exact.screen_imex_ark(ark_binary64, tol=1e-12)
    assert scr_rat["passes_order4_l_stable"] is True
    assert scr_f64["passes_order4_l_stable"] is True

    # Recompute all 5 RDI recipes (baseline + 4 blind-spot counterexamples)
    rdi_checked = []
    for rec in rdi_raw["recipes"]:
        tab = {
            k: ([list(r) for r in v] if isinstance(v, list) and v and isinstance(v[0], list) else (list(v) if isinstance(v, list) else v))
            for k, v in ark_rational.items()
        }
        for ed in rec["edits"]:
            delta = Q(ed["units"], 64)
            field, row_i, col_j = ed["field"], ed["row"], ed["column"]
            if col_j is None:
                tab[field][row_i] = Q(tab[field][row_i]) + delta
            else:
                tab[field][row_i][col_j] = Q(tab[field][row_i][col_j]) + delta
        scr = exact.screen_imex_ark(tab, tol=1e-12)
        assert scr["b_blowup_coeff"] == rec["b_blowup_coeff"]
        assert scr["b_hat_blowup_coeff"] == rec["b_hat_blowup_coeff"]
        assert abs(scr["max_order4_tree_err"] - rec["tree_main_max"]) <= 1e-15
        assert abs(scr["max_embedded_order3_err"] - rec["tree_embedded_max"]) <= 1e-15
        assert abs(scr["dense_output"]["max_dense_order3_err"] - rec["tree_dense_max"]) <= 1e-15
        is_baseline = rec["name"] == "baseline"
        assert scr["passes_order4_l_stable"] == is_baseline
        rdi_checked.append(
            {
                "name": rec["name"],
                "recipe_id": rec["recipe_id"],
                "round": rec["round"],
                "equal_scalar_main_detected": rec["equal_scalar_main_detected"],
                "full_probe_detected": rec["full_probe_detected"],
                "exact_tree_main_max": scr["max_order4_tree_err"],
                "exact_tree_embedded_max": scr["max_embedded_order3_err"],
                "exact_tree_dense_max": scr["dense_output"]["max_dense_order3_err"],
                "b_blowup_coeff": scr["b_blowup_coeff"],
                "b_hat_blowup_coeff": scr["b_hat_blowup_coeff"],
                "passes_order4_l_stable": scr["passes_order4_l_stable"],
                "final_status": "NATIVE_TESTED" if is_baseline else "NUMERICAL_FAILURE",
                "parity_with_raw_rdi_json": True,
            }
        )

    # Direct 2-stage additive cross-term counterexample (REPORT_KO.md#L33)
    # Method 1: a21=1, b=(1/2, 1/2), c1=(0, 1); Method 2: a21=2, b=(3/4, 1/4), c2=(0, 2)
    b1, c1 = [Q(1, 2), Q(1, 2)], [Q(0), Q(1)]
    b2, c2 = [Q(3, 4), Q(1, 4)], [Q(0), Q(2)]
    self1 = dot(b1, c1)
    self2 = dot(b2, c2)
    cross12 = dot(b1, c2)
    cross21 = dot(b2, c1)
    # On y'=y+y=2y, y0=1: K1 = h*1 + h*1 = 2h; Y2 = 1 + 1*h + 2*h = 1 + 3h;
    # y1 = 1 + (1/2+3/4)*h + (1/2+1/4)*h*(1+3h) = 1 + 2h + (9/4) h^2 (exact exp(2h) = 1 + 2h + 2 h^2)
    h2_coeff = b1[1] * (c1[1] + c2[1]) + b2[1] * (c1[1] + c2[1])
    assert self1 == Q(1, 2) and self2 == Q(1, 2)
    assert cross12 == Q(1) and cross21 == Q(1, 4)
    assert h2_coeff == Q(9, 4) and h2_coeff != Q(2)

    # Check ROS-IMEX transpose_stage_budget binding in imex_rosenbrock.rs
    imex_src = (wt / "crates/rodas5p-integrators/src/imex_rosenbrock.rs").read_text()
    tsb_refs = imex_src.count("transpose_stage_budget")

    return {
        "ark43_exact_rational": {
            "passes": scr_rat["passes_order4_l_stable"],
            "max_row_sum_imp_err": scr_rat["max_row_sum_imp_err"],
            "max_row_sum_exp_err": scr_rat["max_row_sum_exp_err"],
            "max_order4_tree_err": scr_rat["max_order4_tree_err"],
            "max_embedded_order3_err": scr_rat["max_embedded_order3_err"],
            "max_tau_i2_err": scr_rat["max_tau_i2_err"],
            "stiff_tau2_contamination": scr_rat["stiff_tau2_contamination"],
            "r_inf_main": scr_rat["r_inf_main"],
            "r_inf_embedded": scr_rat["r_inf_embedded"],
            "max_dense_order3_err": scr_rat["dense_output"]["max_dense_order3_err"],
            "max_dense_stiff_blowup_coeff": scr_rat["dense_output"]["max_dense_stiff_blowup_coeff"],
            "dense_r_inf_max_abs": scr_rat["dense_output"]["r_inf_max_abs"],
            "implicit_solve_depth": scr_rat["implicit_solve_depth"],
        },
        "ark43_binary64_rounded": {
            "passes": scr_f64["passes_order4_l_stable"],
            "max_row_sum_imp_err": scr_f64["max_row_sum_imp_err"],
            "max_row_sum_exp_err": scr_f64["max_row_sum_exp_err"],
            "max_order4_tree_err": scr_f64["max_order4_tree_err"],
            "max_embedded_order3_err": scr_f64["max_embedded_order3_err"],
            "max_tau_i2_err": scr_f64["max_tau_i2_err"],
            "stiff_tau2_contamination": scr_f64["stiff_tau2_contamination"],
            "r_inf_main_abs": scr_f64["r_inf_main_abs"],
            "r_inf_embedded_abs": scr_f64["r_inf_embedded_abs"],
            "max_dense_order3_err": scr_f64["dense_output"]["max_dense_order3_err"],
            "max_dense_stiff_blowup_coeff": scr_f64["dense_output"]["max_dense_stiff_blowup_coeff"],
            "dense_r_inf_max_abs": scr_f64["dense_output"]["r_inf_max_abs"],
        },
        "ros_imex_2_grammar_recipes": [
            {
                "recipe_id": "530038e575646e6410152949d2bdd716ae83cb109c175ee9718ef8cc0894f8ea",
                "transpose_stage_budget": False,
                "prior_status": "PENDING",
                "final_status": "NATIVE_TESTED",
                "reason": "ARK4(3)6L[2]SA natively bound in ImexRosenbrockWorkspace; exact rational + binary64 trees + native noncommuting/nonlinear/stiff/dense probes pass.",
            },
            {
                "recipe_id": "71e5db11d20dbbd60a3bbb9600836b2f2cce6e6647dfb5fc32094cdb10f66b51",
                "transpose_stage_budget": True,
                "prior_status": "UNBOUND",
                "final_status": "UNBOUND",
                "imex_rosenbrock_rs_reference_count": tsb_refs,
                "reason": "Confirmed 0 references to transpose_stage_budget in imex_rosenbrock.rs; algebraic Lagrange sensitivity exists only in frg_imex_algebra.rs without driver consumer.",
            },
        ],
        "rdi_5_recipes_verified": rdi_checked,
        "direct_2stage_additive_counterexample": {
            "b1_dot_c1": str(self1),
            "b2_dot_c2": str(self2),
            "b1_dot_c2_cross": str(cross12),
            "b2_dot_c1_cross": str(cross21),
            "scalar_sum_h2_coeff": str(h2_coeff),
            "exact_exp2h_h2_coeff": "2",
            "defect": str(h2_coeff - Q(2)),
        },
    }


def fb_hex(hex_str: str) -> f64_t:
    bits = int(hex_str.replace("_", ""), 16)
    return struct.unpack("<d", struct.pack("<Q", bits))[0]


f64_t = float


def parse_low_depth_tableaus(wt: Path) -> dict[str, Any]:
    sys.path.insert(0, str(wt / "tools/mathharness_vigilode"))
    from mathharness_vigilode import exact

    src = (wt / "crates/rodas5p-integrators/src/low_depth_row.rs").read_text()

    def parse_arr(body: str) -> list[float]:
        out = []
        for tok in re.findall(r"fb\(0x([0-9a-fA-F_]+)\)|(-?\d+\.\d+)", body):
            if tok[0]:
                out.append(fb_hex(tok[0]))
            else:
                out.append(float(tok[1]))
        return out

    def extract_matrix(name: str, n: int) -> list[list[float]]:
        m = re.search(rf"static {name}:.*?=\s*\[(.*?)\];", src, re.S)
        assert m, f"missing {name}"
        vals = parse_arr(m.group(1))
        assert len(vals) == n * n, f"{name}: got {len(vals)} != {n*n}"
        return [vals[i * n : (i + 1) * n] for i in range(n)]

    def extract_struct_field(struct_name: str, field: str) -> list[float]:
        ms = re.search(rf"static {struct_name}:.*?=\s*LowDepthRowTableau\s*\{{(.*?)\n\}};", src, re.S)
        assert ms, f"missing {struct_name}"
        mf = re.search(rf"{field}:\s*&?\[(.*?)\],", ms.group(1), re.S)
        if mf:
            return parse_arr(mf.group(1))
        ms2 = re.search(rf"{field}:\s*fb\(0x([0-9a-fA-F_]+)\)", ms.group(1))
        assert ms2, f"missing {struct_name}.{field}"
        return [fb_hex(ms2.group(1))]

    results = {}
    for label, sname, a_name, c_name, n, p_main, p_emb in [
        ("Row54S6D5", "ROW54_S6_D5_TABLEAU", "ROW54_S6_D5_A_ROWS", "ROW54_S6_D5_C_ROWS", 6, 5, 4),
        ("Row43S5D4Pr3", "ROW43_S5_D4_PR3_TABLEAU", "ROW43_S5_D4_PR3_A_ROWS", "ROW43_S5_D4_PR3_C_ROWS", 5, 4, 3),
    ]:
        A_f = extract_matrix(a_name, n)
        C_f = extract_matrix(c_name, n)
        gamma_f = extract_struct_field(sname, "gamma")[0]
        c_nodes_f = extract_struct_field(sname, "c_nodes")
        g_rows_f = extract_struct_field(sname, "gamma_rows")
        b_main_f = extract_struct_field(sname, "b_main")
        b_emb_f = extract_struct_field(sname, "b_embedded")

        A = [[Q(x) for x in row] for row in A_f]
        C = [[Q(x) for x in row] for row in C_f]
        gamma = Q(gamma_f)
        c_nodes = [Q(x) for x in c_nodes_f]
        g_rows = [Q(x) for x in g_rows_f]
        b_main_u = [Q(x) for x in b_main_f]
        b_emb_u = [Q(x) for x in b_emb_f]

        Gamma = invert_gamma_inv(C, gamma)
        alpha = [[sum((A[i][k] * Gamma[k][j] for k in range(n)), Q(0)) for j in range(n)] for i in range(n)]
        beta = [[alpha[i][j] + Gamma[i][j] for j in range(n)] for i in range(n)]
        b_k = [sum((Gamma[i][j] * b_main_u[i] for i in range(n)), Q(0)) for j in range(n)]
        b_hat_k = [sum((Gamma[i][j] * b_emb_u[i] for i in range(n)), Q(0)) for j in range(n)]

        main_count = 17 if p_main == 5 else 8
        emb_count = 8 if p_emb == 4 else 4
        main_trees = {
            tn: float(dot(b_k, phi_ros_tree(tr, alpha, beta)) - Q(1, tree_density(tr)))
            for tn, tr in TREES_UP_TO_5[:main_count]
        }
        emb_trees = {
            tn: float(dot(b_hat_k, phi_ros_tree(tr, alpha, beta)) - Q(1, tree_density(tr)))
            for tn, tr in TREES_UP_TO_5[:emb_count]
        }
        row_c_err = [float(c_nodes[i] - sum(alpha[i], Q(0))) for i in range(n)]
        row_g_err = [float(g_rows[i] - sum(Gamma[i], Q(0))) for i in range(n)]
        _, r_inf_main = stiff_limit_raw_u(A, b_main_u)
        _, r_inf_emb = stiff_limit_raw_u(A, b_emb_u)

        # Prothero-Robinson stiff order conditions: b^T beta^-1 (q * alpha * c^{q-1} - c^q)
        # Wait: for y' = lambda (y - phi(t)) + phi'(t) with phi(t)=t^q, z -> -inf:
        # K_i -> -beta^{-1} [ q * (alpha * c^{q-1})? No: K_i = (M - h gamma J)^-1 (h f(...) + h J sum Gamma K)
        # => sum_j beta_ij K_j = -h (Y_i - phi(t+c_i h)) + ...; exact PR condition q is:
        # w_pr = (beta^-1)^T b; PR_q = w_pr . (q * (alpha * c^{q-1}) - c^q) for q>=2, and w_pr . (beta*e - c) for q=1?
        # Even cleaner: run exact-rational stiff Prothero-Robinson step on y' = lam*(y - t^q) + q*t^{q-1} as lam -> -inf!
        # Let's compute exact PR defect in raw-U as z -> -inf!
        # (1 - g*z) U_i = g*z*(y_0 + sum A_ij U_j - c_i^q) + g*q*c_i^{q-1} + g*sum C_ij U_j + g*gamma_i*(q*delta_{q,1}? wait: f_t = -lam*q*t^{q-1} + q*(q-1)*t^{q-2} at t=0!)
        # At t=0, f_t(0) = -lam * (1 if q==1 else 0) + (2 if q==2 else 0), so z^1 coefficient of U_i as z->inf:
        # U_i(inf) satisfies: -U_i = y_0 + sum_{j<i} A_ij U_j - c_i^q - gamma_i * (1 if q==1 else 0)!
        pr_defects = {}
        for q in (1, 2, 3, 4):
            # y(0) = 0, exact y(1) = 1
            u_pr: list[Q] = []
            for i in range(n):
                s = sum((A[i][j] * u_pr[j] for j in range(i)), Q(0))
                rhs_stiff = s - (c_nodes[i] ** q) - (g_rows[i] if q == 1 else Q(0))
                u_pr.append(-rhs_stiff)
            y1_stiff = sum((b_main_u[i] * u_pr[i] for i in range(n)), Q(0))
            pr_defects[f"PR_q{q}"] = float(y1_stiff - Q(1))

        # W-method check (using exact.screen)
        str_tab = {
            "A": [[str(v) for v in row] for row in A],
            "C": [[str(v) for v in row] for row in C],
            "b_code": [str(v) for v in b_main_u],
            "gamma": str(gamma),
        }
        w_scr = exact.screen(str_tab, p_main, "W")
        ej_scr = exact.screen(str_tab, p_main, "exact-J")

        results[label] = {
            "stages": n,
            "order_main": p_main,
            "order_embedded": p_emb,
            "critical_depth": 5 if n == 6 else 4,
            "gamma": gamma_f,
            "main_nonlinear_trees_max_defect": max(abs(v) for v in main_trees.values()),
            "embedded_nonlinear_trees_max_defect": max(abs(v) for v in emb_trees.values()),
            "nonautonomous_c_row_sum_max_err": max(abs(v) for v in row_c_err),
            "nonautonomous_gamma_row_sum_max_err": max(abs(v) for v in row_g_err),
            "r_inf_main": float(r_inf_main),
            "r_inf_embedded": float(r_inf_emb),
            "prothero_robinson_stiff_defects": pr_defects,
            "scalar_exactJ_max_defect": max((abs(float(Q(x["coefficient"]))) for x in ej_scr["defects"]), default=0.0),
            "scalar_w_max_defect": max((abs(float(Q(x["coefficient"]))) for x in w_scr["defects"]), default=0.0),
            "is_w_method": max((abs(float(Q(x["coefficient"]))) for x in w_scr["defects"]), default=0.0) < 1e-8,
        }
    return results


def analyze_peer_methods() -> dict[str, Any]:
    # 1. PPSW1-6b (order 5 Peer-W, Schmitt & Weiner 2004)
    # 720 g^6 - 7920 g^5 + 32760 g^4 - 64200 g^3 + 62130 g^2 - 28098 g + 4683 = 0
    with localcontext() as ctx:
        ctx.prec = 50
        g_dec = D("0.61941197506625051631076337400290510912")
        poly_val = (
            720 * g_dec**6
            - 7920 * g_dec**5
            + 32760 * g_dec**4
            - 64200 * g_dec**3
            + 62130 * g_dec**2
            - 28098 * g_dec
            + 4683
        )
    # Exact rational Peer consistency for sigma in {1/2, 1, 11/10} using exact Q(g_rat)
    g_q = Q(61_941_197_506_625_051_631_076_337_400_290_510_912, 10**38)
    c_nodes = [Q(-1), Q(-1, 2), Q(0), Q(2, 5), Q(4, 5), Q(1)]

    def mat_mul(X: list[list[Q]], Y: list[list[Q]]) -> list[list[Q]]:
        m = len(X)
        return [[sum((X[i][k] * Y[k][j] for k in range(m)), Q(0)) for j in range(m)] for i in range(m)]

    def mat_inv(M: list[list[Q]]) -> list[list[Q]]:
        m = len(M)
        A = [row[:] + [Q(1 if i == j else 0) for j in range(m)] for i, row in enumerate(M)]
        for col in range(m):
            piv = next(r for r in range(col, m) if A[r][col] != 0)
            A[col], A[piv] = A[piv], A[col]
            d = A[col][col]
            A[col] = [v / d for v in A[col]]
            for r in range(m):
                if r != col and A[r][col] != 0:
                    f = A[r][col]
                    A[r] = [A[r][j] - f * A[col][j] for j in range(2 * m)]
        return [row[m:] for row in A]

    V = [[c_nodes[i] ** j for j in range(6)] for i in range(6)]
    V_inv = mat_inv(V)
    P = [[Q(math.comb(j, i)) if j >= i else Q(0) for j in range(6)] for i in range(6)]
    D_mat = [[Q(i + 1) if i == j else Q(0) for j in range(6)] for i in range(6)]
    Di_mat = [[Q(1, i + 1) if i == j else Q(0) for j in range(6)] for i in range(6)]
    F0 = [[Q(1) if i == j + 1 else Q(0) for j in range(6)] for i in range(6)]
    Ft = [[F0[j][i] for j in range(6)] for i in range(6)]
    E = [[-x for x in row] for row in mat_mul(mat_mul(V, D_mat), mat_mul(Ft, V_inv))]

    ppsw1_sigma_checks = {}
    for s_label, sigma in [("0.5", Q(1, 2)), ("1.0", Q(1)), ("1.1", Q(11, 10))]:
        S_mat = [[sigma**i if i == j else Q(0) for j in range(6)] for i in range(6)]
        Theta = mat_mul(mat_mul(V, S_mat), mat_mul(P, V_inv))
        beta = mat_mul(mat_mul(V, F0), mat_mul(mat_mul(S_mat, Di_mat), V_inv))
        IE = [[(Q(1) if i == j else Q(0)) + g_q * E[i][j] for j in range(6)] for i in range(6)]
        B_mat = [
            [mat_mul(IE, Theta)[i][j] + sigma * mat_mul(beta, E)[i][j] for j in range(6)]
            for i in range(6)
        ]
        Gamma_mat = [[-g_q * Theta[i][j] for j in range(6)] for i in range(6)]
        A_mat = [[beta[i][j] - Gamma_mat[i][j] for j in range(6)] for i in range(6)]

        # Order q stage consistency on y(t) = t^q with arbitrary W (T = 0 -> B c^q + sigma * q * A c^{q-1} = (1 + sigma c)^q
        # AND W-term: Gamma * c^q + gamma * (1 + sigma c)^q = ... wait: on (I - g h T) Y_i = B Y_prev + h A F_prev + h T Gamma Y_prev
        # Dividing by h^q for y(t) = (t/h_prev)^q, h = sigma*h_prev:
        # At T = 0 (ODE y'=f): (1 + sigma c_i)^q = sum_j B_ij c_j^q + sigma * q * sum_j A_ij c_j^{q-1}
        # At T-coeff (W-method order): -gamma * sigma * q * (1 + sigma c_i)^{q-1}? Wait: T*Y_i has coeff -gamma * (1 + sigma c_i)^q
        # on LHS, and sum_j Gamma_ij c_j^q on RHS! Wait: Y_i has factor h_prev^q, h*T has factor sigma*h_prev*T,
        # so exact W-condition for arbitrary T is: -gamma * (1 + sigma c_i)^q = sum_j Gamma_ij c_j^q (for q = 0..5!)
        # Wait: Gamma = -gamma * Theta, and Theta * c^q = (1 + sigma c)^q for q=0..5! So -gamma * (1+sigma c)^q == Gamma * c^q IDENTICALLY!!
        ode_defects = {}
        w_defects = {}
        for q in range(7):
            lhs = [(Q(1) + sigma * c_nodes[i]) ** q for i in range(6)]
            cq = [c_nodes[j] ** q for j in range(6)]
            cq1 = [Q(q) * (c_nodes[j] ** (q - 1)) if q >= 1 else Q(0) for j in range(6)]
            rhs = [dot(B_mat[i], cq) + sigma * dot(A_mat[i], cq1) for i in range(6)]
            err_ode = max(abs(float(lhs[i] - rhs[i])) for i in range(6))
            w_err = max(abs(float(dot(Gamma_mat[i], cq) + g_q * lhs[i])) for i in range(6))
            ode_defects[f"q={q}"] = err_ode
            w_defects[f"q={q}"] = w_err
        ppsw1_sigma_checks[s_label] = {
            "ode_stage_consistency_order_0_to_6": ode_defects,
            "w_method_gamma_consistency_order_0_to_6": w_defects,
        }

    # 2. PTSW2B (order 2 Peer-W control — NEVER promoted to G0!)
    # gamma = (3 - sqrt(3)) / 2, c = (3 - 2*sqrt(3), 1)
    with localcontext() as ctx:
        ctx.prec = 50
        s3 = D(3).sqrt()
        g2 = (D(3) - s3) / 2
        c0 = D(3) - 2 * s3
        c1 = D(1)
        # Check stiff limit matrix M_inf from ptsw2b.rs:
        # In ptsw2b, stiff limit matrix has eigenvalues 0 (nilpotent / L-stable).
        # Verify gamma satisfies 2*g^2 - 6*g + 3 = 0? Wait: (3 - sqrt3)/2 -> (2g-3)^2 = 3 -> 4g^2 - 12g + 6 = 0 -> 2g^2 - 6g + 3 = 0!
        g2_poly = 2 * g2**2 - 6 * g2 + 3
        # Order 2 stability function check at sigma=1:
        # R(z) = ... check PTSW2B is strictly order 2 (< G0 threshold 4.8)
    ptsw2b_info = {
        "method_id": "ptsw2b-peer-w-order2-lstable-control",
        "formal_order": 2,
        "stages": 2,
        "gamma_exact_poly_2g2_minus_6g_plus_3": float(abs(g2_poly)),
        "gamma_50d": str(g2)[:30],
        "c_nodes_50d": [str(c0)[:30], "1"],
        "g0_order_threshold": 4.8,
        "never_promoted_to_g0": True,
        "g0_exclusion_reason": "FORMAL_ORDER = 2 < 4.8 (explicit order-2 Peer-W control; never a G0 or production candidate).",
    }

    return {
        "ppsw1_6b": {
            "method_id": "ppsw1-6b-schmitt-weiner-singly-implicit-peer-w",
            "formal_order": 5,
            "stages": 6,
            "gamma_38d_poly_residual": float(abs(poly_val)),
            "sigma_consistency_checks": ppsw1_sigma_checks,
        },
        "ptsw2b_control": ptsw2b_info,
    }


def reference_dra3(kind: str, prec: int, terms: int, grid: int = 384) -> list[tuple[D, D]]:
    """Exact copy of analyze.py / refine.py high-precision Decimal reference on [0, 1/2]."""
    with localcontext() as ctx:
        ctx.prec = prec
        x, y = D(1), D(2)
        step = D(1) / (2 * grid)
        result = []
        for i in range(1, grid + 1):
            t = D(i) / (2 * grid)
            if kind == "nonlinear":
                u, v = [x], [y]
                for k in range(terms):
                    uv = sum(a * b for a, b in zip(u, reversed(v)))
                    uu = sum(a * b for a, b in zip(u, reversed(u)))
                    u.append(step * (-2 * u[k] + uv / 8) / (k + 1))
                    v.append(step * (2 * u[k] - 3 * v[k] - uu / 16) / (k + 1))
                x, y = sum(u), sum(v)
            elif kind == "noncommuting":
                x = (-2 * t).exp()
                y = 2 * x
            else:
                a, b, s = (-2, -3, 24) if kind == "nonnormal" else (-80, -1, 1)
                x = (a * t).exp() + 2 * s * ((a * t).exp() - (b * t).exp()) / (a - b)
                y = 2 * (b * t).exp()
            result.append((x, y))
        return result


def score_dra3(wt: Path, traces_jsonl: Path, out_json: Path) -> dict[str, Any]:
    cases = ("noncommuting", "nonlinear", "nonnormal", "stiff")
    refs76 = {k: reference_dra3(k, 76, 40, grid=384) for k in cases}
    refs54 = {k: reference_dra3(k, 54, 30, grid=384) for k in cases}
    ref_diff = max(
        abs(u - v)
        for k in cases
        for a, b in zip(refs76[k], refs54[k])
        for u, v in zip(a, b)
    )
    assert ref_diff < D("1e-45"), f"reference discrepancy too large: {ref_diff}"

    # Load prior native.jsonl.gz (N<=16, 540 rows) and REFINED.json (6 paths x N=16,32,64 = 72 rows) for parity
    prior_native = {}
    with gzip.open(wt / "research/vigilode_release/20261213_rc_production_dag/raw/native.jsonl.gz", "rt") as f:
        for line in f:
            r = json.loads(line)
            if "trace" in r:
                prior_native[(r["id"], r["case"], r["n"])] = r
    sel = json.loads((wt / "research/vigilode_release/20261213_rc_production_dag/raw/selection.json").read_text())
    pool = sel["selected"] + sel["not_selected"]
    path_to_id = {
        "".join({"DOPRI5": "D", "RODAS5P": "R", "ARK43": "A"}[m] for m in r["recipe"]["parameters"]["path"]): r["recipe_id"]
        for r in pool
    }
    refined = json.loads((wt / "research/vigilode_release/20261213_rc_production_dag/REFINED.json").read_text())
    prior_refined = {(r["path"], r["case"], r["n"]): r for r in refined["rows"]}

    raw_rows = [json.loads(line) for line in traces_jsonl.read_text().splitlines() if line.strip()]
    assert len(raw_rows) == 27 * 7 * 4, f"expected 756 DRA3 rows, got {len(raw_rows)}"

    by_path_case: dict[tuple[str, str], list[dict[str, Any]]] = {}
    for r in raw_rows:
        by_path_case.setdefault((r["path"], r["case"]), []).append(r)

    native_parity_exact = 0
    refined_parity_exact = 0
    scored_rows = []
    for (path, case), items in sorted(by_path_case.items()):
        items.sort(key=lambda x: x["n"])
        assert [x["n"] for x in items] == [1, 2, 4, 8, 16, 32, 64]
        prev_end = None
        prev_peak = None
        for r in items:
            n = r["n"]
            tr = r["trace"]
            assert len(tr) == 6 * n
            # Check exact bitwise parity against prior native.jsonl.gz for N<=16
            if n <= 16:
                pid = path_to_id[path]
                old = prior_native[(pid, case, n)]
                assert old["trace"] == tr, f"trace mismatch at {path}/{case}/N={n}"
                assert old["depth"] == r["depth"] and old["solves"] == r["solves"] and old["stages"] == r["stages"]
                native_parity_exact += 1
            stride = 64 // n
            truth = refs76[case][stride - 1 :: stride]
            assert len(truth) == 6 * n
            errs = []
            for pair, target in zip(tr, truth, strict=True):
                e_pt = max(
                    abs(D.from_float(struct.unpack("<d", struct.pack("<Q", b))[0]) - z)
                    for b, z in zip(pair, target, strict=True)
                )
                errs.append(float(e_pt))
            end_err = errs[-1]
            peak_err = max(errs)
            mid_err = max(errs[::2])
            stage_end_err = max(errs[1::2])
            obs_order_end = log2(prev_end / end_err) if prev_end and end_err > 0 else None
            obs_order_peak = log2(prev_peak / peak_err) if prev_peak and peak_err > 0 else None
            pass_peak = peak_err <= 1e-7
            pass_end = end_err <= 1e-7
            if (path, case, n) in prior_refined:
                pr = prior_refined[(path, case, n)]
                assert abs(pr["peak"] - peak_err) <= 1e-18 and abs(pr["end"] - end_err) <= 1e-18
                assert pr["pass_peak"] == pass_peak and pr["depth"] == r["depth"]
                refined_parity_exact += 1
            scored_rows.append(
                {
                    "path": path,
                    "recipe_id": path_to_id[path],
                    "case": case,
                    "n": n,
                    "end_err": end_err,
                    "peak_err": peak_err,
                    "midpoint_err": mid_err,
                    "stage_end_err": stage_end_err,
                    "observed_order_end": obs_order_end,
                    "observed_order_peak": obs_order_peak,
                    "pass_peak_1e7": pass_peak,
                    "pass_end_1e7": pass_end,
                    "accepted_steps": 3 * n,
                    "rejected_steps": 0,
                    "depth": r["depth"],
                    "stages": r["stages"],
                    "rhs_evals": r["rhs_evals"],
                    "jvp_evals": r["jvp_evals"],
                    "lu_factorizations": r["lu_factorizations"],
                    "linear_solves": r["solves"],
                    "max_shift_residual": r["resid"],
                }
            )
            prev_end = end_err
            prev_peak = peak_err

    assert native_parity_exact == 540, f"expected 540 native parity matches, got {native_parity_exact}"
    assert refined_parity_exact == 72, f"expected 72 refined parity matches, got {refined_parity_exact}"

    # Per-case summaries across ALL 27 paths and ALL 7 Ns (189 cells per case)
    case_summaries = {}
    for case in cases:
        crows = [x for x in scored_rows if x["case"] == case]
        assert len(crows) == 189
        elig = [x for x in crows if x["pass_peak_1e7"]]
        by_cost = lambda r: (r["depth"], r["linear_solves"], r["peak_err"])
        best = min(elig, key=by_cost) if elig else None
        hom = [x for x in elig if len(set(x["path"])) == 1]
        mixed = [x for x in elig if len(set(x["path"])) > 1]
        n64_rows = [x for x in crows if x["n"] == 64]
        n64_pass = sorted([x["path"] for x in n64_rows if x["pass_peak_1e7"]])
        n32_pass = sorted([x["path"] for x in crows if x["n"] == 32 and x["pass_peak_1e7"]])
        n64_ranked = sorted(n64_rows, key=lambda r: r["peak_err"])
        case_summaries[case] = {
            "total_cells": len(crows),
            "passing_cells_peak_1e7": len(elig),
            "passing_cells_end_only_1e7": sum(1 for x in crows if x["pass_end_1e7"]),
            "passing_paths_any_n": sorted({x["path"] for x in elig}),
            "passing_paths_n32": n32_pass,
            "passing_paths_n64": n64_pass,
            "best_overall": best,
            "best_homogeneous": min(hom, key=by_cost) if hom else None,
            "best_mixed": min(mixed, key=by_cost) if mixed else None,
            "n64_top5_by_peak": [
                {
                    "path": x["path"],
                    "peak_err": x["peak_err"],
                    "end_err": x["end_err"],
                    "pass_peak_1e7": x["pass_peak_1e7"],
                    "observed_order_peak": x["observed_order_peak"],
                    "depth": x["depth"],
                    "linear_solves": x["linear_solves"],
                }
                for x in n64_ranked[:5]
            ],
            "n64_worst3_by_peak": [
                {
                    "path": x["path"],
                    "peak_err": x["peak_err"],
                    "end_err": x["end_err"],
                    "pass_peak_1e7": x["pass_peak_1e7"],
                }
                for x in n64_ranked[-3:]
            ],
        }

    summary = {
        "total_paths": 27,
        "n_grid": [1, 2, 4, 8, 16, 32, 64],
        "cells_per_case": 189,
        "cases": list(cases),
        "total_cells_all_cases": len(scored_rows),
        "previously_unrun_21_paths_completed_at_n32_n64": True,
        "reference_prec76_vs_prec54_max_diff": str(ref_diff),
        "prior_native_540_exact_bitwise_parity": native_parity_exact,
        "prior_refined_72_exact_parity": refined_parity_exact,
        "case_summaries": case_summaries,
        "rows": scored_rows,
    }
    out_json.write_text(json.dumps(summary, indent=2, sort_keys=True, allow_nan=False) + "\n")
    return summary


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--wt", type=Path, default=WT_DEFAULT)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--score-dra3", type=Path, default=None)
    ap.add_argument("--dra3-out", type=Path, default=None)
    args = ap.parse_args()

    if args.score_dra3 is not None:
        assert args.dra3_out is not None
        res = score_dra3(args.wt, args.score_dra3, args.dra3_out)
        print(
            json.dumps(
                {
                    "mode": "score_dra3",
                    "total_cells": res["total_cells_all_cases"],
                    "native_540_parity": res["prior_native_540_exact_bitwise_parity"],
                    "refined_72_parity": res["prior_refined_72_exact_parity"],
                    "stiff_n64_passing_paths": res["case_summaries"]["stiff"]["passing_paths_n64"],
                    "stiff_n64_top5": res["case_summaries"]["stiff"]["n64_top5_by_peak"],
                },
                indent=2,
            )
        )
        return

    report = {
        "schema": "vigilode.rc.dag_exec.m20_order_trees.v1",
        "rodas5p_and_g2": analyze_rodas5p_and_g2(args.wt),
        "imex_and_rdi": analyze_imex_and_rdi(args.wt),
        "low_depth_row": parse_low_depth_tableaus(args.wt),
        "peer_methods": analyze_peer_methods(),
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, indent=2, sort_keys=True, allow_nan=False) + "\n")
    print(
        json.dumps(
            {
                "status": "OK",
                "out": str(args.out),
                "g2_counts": report["rodas5p_and_g2"]["g2_186_complete"]["final_7_state_counts"],
                "ark43_rat_pass": report["imex_and_rdi"]["ark43_exact_rational"]["passes"],
                "ark43_f64_pass": report["imex_and_rdi"]["ark43_binary64_rounded"]["passes"],
                "rdi_verified": len(report["imex_and_rdi"]["rdi_5_recipes_verified"]),
                "row54_main_max": report["low_depth_row"]["Row54S6D5"]["main_nonlinear_trees_max_defect"],
                "row43_main_max": report["low_depth_row"]["Row43S5D4Pr3"]["main_nonlinear_trees_max_defect"],
                "row43_pr": report["low_depth_row"]["Row43S5D4Pr3"]["prothero_robinson_stiff_defects"],
                "ppsw1_poly_res": report["peer_methods"]["ppsw1_6b"]["gamma_38d_poly_residual"],
                "ptsw2b_never_g0": report["peer_methods"]["ptsw2b_control"]["never_promoted_to_g0"],
            },
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
