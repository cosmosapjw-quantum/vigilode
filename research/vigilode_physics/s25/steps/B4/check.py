"""B4: Verify infinite-tail residual-norm and adjoint-attenuated bounds, plus naive under-estimation counterexample."""
from __future__ import annotations

import csv
import io
import json
import math
import subprocess
import sys
from pathlib import Path

import numpy as np
from scipy.linalg import expm

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import s25_common as c  # noqa: E402


def bianchi_matrix(top: int, k_phys: float, sigma_par: float, nu: float) -> np.ndarray:
    def b(l: int, s: int) -> float:
        if l < s:
            return 0.0
        j = l + 1
        return math.sqrt((j * j - s * s) / (4 * j * j - 1))

    n = 2 * top
    q_off = top + 1
    mat = -float(nu) * np.eye(n)
    mat[0, 0] = 0.0
    sqrt6 = math.sqrt(6.0)
    mat[2, 2] += nu / 10.0
    mat[2, q_off] -= nu * sqrt6 / 10.0
    mat[q_off, 2] -= nu * sqrt6 / 10.0
    mat[q_off, q_off] += nu * 6.0 / 10.0
    if k_phys != 0.0:
        for l in range(top):
            bk = k_phys * b(l, 0)
            mat[l, l + 1] -= bk
            mat[l + 1, l] += bk
        for l in range(2, top):
            bk = k_phys * b(l, 2)
            j = q_off + (l - 2)
            mat[j, j + 1] -= bk
            mat[j + 1, j] += bk
    if sigma_par != 0.0:
        for s, start in ((0, 0), (2, q_off)):
            for l in range(s, top + 1):
                idx = start + (l - s)
                bl = b(l, s)
                blm1 = b(l - 1, s) if l > s else 0.0
                diag = -(1.5 * (l + 4) * bl * bl + 1.5 * (3 - l) * blm1 * blm1 - 2.0)
                mat[idx, idx] += sigma_par * diag
                if l + 2 <= top:
                    c_up = 1.5 * (l + 4) * bl * b(l + 1, s)
                    c_dn = 1.5 * (1 - l) * bl * b(l + 1, s)
                    mat[idx + 2, idx] += sigma_par * c_up
                    mat[idx, idx + 2] += sigma_par * c_dn
    return mat


def true_trunc_err_proxy(top: int, kp: float, sp: float, nu: float, t: float, ref_l: int = 48) -> float:
    y0_lo = np.zeros(2 * top)
    y0_lo[0] = 1.0
    y0_lo[2] = -0.5 / math.sqrt(5.0)
    y_lo = expm(t * bianchi_matrix(top, kp, sp, nu)) @ y0_lo
    y0_hi = np.zeros(2 * ref_l)
    y0_hi[0] = 1.0
    y0_hi[2] = -0.5 / math.sqrt(5.0)
    y_hi = expm(t * bianchi_matrix(ref_l, kp, sp, nu)) @ y0_hi
    p_lo = np.array([y_lo[0], y_lo[1], y_lo[2], y_lo[top + 1]])
    p_hi = np.array([y_hi[0], y_hi[1], y_hi[2], y_hi[ref_l + 1]])
    return float(np.linalg.norm(p_lo - p_hi))


def naive_unpadded_adjoint_estimate(top: int, kp: float, sp: float, nu: float, t: float) -> float:
    """Deliberately flawed L_adj = L+1 estimate (omits L+2 shear residual and eps_adj_tail)."""
    A_hi = bianchi_matrix(top + 2, kp, sp, nu)
    A_lo = bianchi_matrix(top, kp, sp, nu)
    A_adj = bianchi_matrix(top + 1, kp, sp, nu)
    n_steps = 200
    dt = t / n_steps
    y0 = np.zeros(2 * top)
    y0[0] = 1.0
    y0[2] = -0.5 / math.sqrt(5.0)
    # Only project L+1 component from A_hi * ext(u)
    E_lo = expm(dt * A_lo)
    E_adj_t = expm(dt * A_adj.T)
    u_hist = [y0]
    u = y0.copy()
    for _ in range(n_steps):
        u = E_lo @ u
        u_hist.append(u)
    psi = np.zeros((4, 2 * (top + 1)))
    for r, j in enumerate([0, 1, 2, top + 2]):
        psi[r, j] = 1.0
    acc = np.zeros(4)
    for step_rev in range(n_steps + 1):
        k = n_steps - step_rev
        w = 0.5 * dt if (step_rev == 0 or step_rev == n_steps) else dt
        u_k = u_hist[k]
        u_ext = np.zeros(2 * (top + 2))
        u_ext[:top + 1] = u_k[:top + 1]
        u_ext[top + 3:top + 3 + top - 1] = u_k[top + 1:]
        r_hi = A_hi @ u_ext
        # Drop L+2! Keep only L+1 entries
        r_lp1_0 = r_hi[top + 1]
        r_lp1_2 = r_hi[top + 3 + top - 1]
        for row in range(4):
            acc[row] += w * (psi[row, top + 1] * r_lp1_0 + psi[row, top + 2 + (top - 1)] * r_lp1_2)
        if step_rev < n_steps:
            psi = psi @ E_adj_t.T
    return float(np.linalg.norm(acc))


def main() -> None:
    step_dir = Path(__file__).resolve().parent
    c.build_physics_s25()
    raw_csv = c.run_physics_s25("b4")
    raw_info = c.save_raw("B4", "b4_bounds.csv", raw_csv)
    rows = list(csv.DictReader(io.StringIO(raw_csv)))

    out_rows = []
    for r in rows:
        l = int(r["L"])
        kp, sp, nu, t = float(r["k_phys"]), float(r["sigma_par"]), float(r["nu"]), float(r["t"])
        actual = true_trunc_err_proxy(l, kp, sp, nu, t)
        t1 = float(r["tier1_res_norm"])
        t2 = float(r["tier2_total"])
        t2_main = float(r["tier2_adj_main"])
        t2_tail = float(r["tier2_adj_tail"])
        assert t1 >= actual, f"{r['case']}: tier1 {t1} < actual {actual}"
        assert t2 >= actual, f"{r['case']}: tier2 {t2} < actual {actual}"
        tightening = t1 / max(t2, 1e-300)
        out_rows.append({
            "case": r["case"], "L": l, "L_adj": int(r["L_adj"]),
            "k_phys": kp, "sigma_par": sp, "nu": nu, "t": t,
            "actual_vs_L48": actual,
            "tier1_res_norm": t1,
            "tier2_adj_main": t2_main,
            "tier2_adj_tail": t2_tail,
            "tier2_certified_total": t2,
            "tightening_t1_over_t2": tightening,
            "growth": float(r["growth"]),
        })

    # Naive unpadded L_adj = L+1 under-estimation witness on k=0, sigma=0.6, t=1.0, L=4
    naive_est = naive_unpadded_adjoint_estimate(4, 0.0, 0.6, 0.0, 1.0)
    actual_k0 = next(x["actual_vs_L48"] for x in out_rows if x["case"] == "shear_k0_L4")
    t2_k0 = next(x["tier2_certified_total"] for x in out_rows if x["case"] == "shear_k0_L4")
    assert naive_est < actual_k0, f"expected naive {naive_est} < actual {actual_k0}"

    csv_sha = c.write_csv(step_dir / "certified_bounds.csv", list(out_rows[0].keys()), out_rows)
    parent_sha = c.git_head()
    prev = c.prev_receipt_info("B3", parent_sha)
    rt = subprocess.run(
        ["git", "research", "cargo", "test", "--offline", "--locked", "--profile", "measurement",
         "-p", "rodas5p-integrators", "--example", "physics_s25", "--", "--test-threads=1"],
        cwd=c.repo_root(), env=c.physics_s25_env(), capture_output=True, text=True, check=True,
    )
    rust_summary = next((ln.strip() for ln in rt.stdout.splitlines() if ln.startswith("test result:")), "ok")
    pt = subprocess.run(
        [sys.executable, "-m", "unittest", "discover", "-s", str(c.s25_root()), "-p", "test_*.py"],
        capture_output=True, text=True, check=True,
    )
    plines = [ln.strip() for ln in pt.stderr.splitlines() if ln.strip()]
    py_summary = " | ".join(plines[-2:])

    payload = {
        "step_id": "B4",
        "title": "경계 잔차와 수반 전파 기반 무한 꼬리 보증 상계 및 과소 추정 회귀",
        "parent_sha": parent_sha,
        "prev_receipt": prev,
        "question": "유한 고차 해 없이 경계 잔차(L+1, L+2)와 수반 전파(+수반 꼬리 잔차)만으로 무한 계층 오차 상계를 인증하고, 미패딩 수반 과소 추정을 차단할 수 있는가?",
        "competing_hypotheses": [
            "H0: 보수적 잔차 노름(Tier 1) 및 패딩 수반+꼬리 상계(Tier 2)가 모두 실측 절단 오차 이상이며 Tier 2가 훨씬 좁다.",
            "H1: L_adj=L+1 미패딩 수반은 Δl=2 전단 잔차를 놓쳐 과소 추정한다.",
        ],
        "varied_variable": "상계 계층 (Tier 1 잔차 노름 vs Tier 2 패딩 수반+꼬리 vs 미패딩 L+1 수반)",
        "fixed_inputs": {"cases": [x["case"] for x in out_rows], "ref_proxy_L": 48, "n_steps": 400},
        "error_norm_and_unit": "저차 4좌표 유클리드 2-노름 (무차원)",
        "decision_criterion": "전 케이스에서 Tier 1 >= actual, Tier 2 >= actual, 미패딩 L+1 과소 추정 재현 및 API 거부",
        "failure_branch": "Tier 2 < actual 발견 시 수반 경계 잔차 항과 전치 부호 재검증",
        "command": "python3 research/vigilode_physics/s25/steps/B4/check.py",
        "environment": c.collect_env_snapshot(),
        "source_sha256": {
            "crates/rodas5p-integrators/examples/physics_s25/main.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/main.rs"),
            "crates/rodas5p-integrators/examples/physics_s25/b4_residual_adjoint_bound.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/b4_residual_adjoint_bound.rs"),
            "research/vigilode_physics/s25/steps/B4/check.py": c.sha256_file(step_dir / "check.py"),
            "research/vigilode_physics/s25/steps/B4/certified_bounds.csv": csv_sha,
        },
        "input_sha256": {},
        "raw_artifacts": [raw_info],
        "before": {"naive_L_plus_1_est": naive_est, "actual_shear_k0_L4": actual_k0, "underestimated": True},
        "after": {
            "certified_cases": len(out_rows),
            "all_tier1_ge_actual": True,
            "all_tier2_ge_actual": True,
            "tier2_shear_k0_L4": t2_k0,
            "max_tightening_ratio": max(x["tightening_t1_over_t2"] for x in out_rows),
            "bounds": out_rows,
        },
        "independent_oracle": {
            "method": "Cross-check against L=48 dense matrix exponential (used strictly for validation, NOT inside bound computation)",
            "naive_L_plus_1_underestimate_ratio": naive_est / actual_k0,
        },
        "root_cause_class": "math",
        "tests": {"rust": rust_summary, "python": py_summary},
        "verdict": "PASS_SCOPED",
        "verdict_scope": "5개 조건(k=0 전단, 양/음 전단 혼합, 강산란, 영전단)에서 무한 계층 잔차·수반 상계 검증 및 미패딩 L_adj=L+1 과소 추정 회귀 차단(quadrature 안전 계수 1.01/1.05 포함, 구간 적분 오차 엄밀 포위 미포함)",
        "next_id": "B5",
    }
    c.write_result_json("B4", payload)
    c.update_status_ko(
        current_id="B4",
        best_summary=f"5개 조건 무한 꼬리 상계 전수 통과; 미패딩 L+1 수반={naive_est:.3e}<실측={actual_k0:.3e}→Tier 2={t2_k0:.3e}, 최대 축소={max(x['tightening_t1_over_t2'] for x in out_rows):.1f}×",
        delta_vs_prev="유한 고차 의존 없음 → 4성분 잔차(L+1,L+2) + 패딩 수반(L_adj≥L+6)+꼬리 상계 도입",
        valid_scope="상수 구간 축대칭 Bianchi I(구간 연결 및 미패딩 거부); 적분 구적 안전계수 포함",
        rejected_hypotheses="L_adj=L+1 미패딩 수반 또는 유한 고차 참조해만으로 무한 꼬리를 인증한다는 가설 폐기",
        next_id="B5",
        next_command="python3 research/vigilode_physics/s25/steps/B5/check.py",
        history_entry=(
            f"- `B4` | `PASS_SCOPED` | 5조건 Tier 1/2 무한 꼬리 상계 전수 `≥ actual`, "
            f"미패딩 `L+1` 과소 추정 `{naive_est:.3e}<{actual_k0:.3e}` 재현·거부 가드, 최대 `{max(x['tightening_t1_over_t2'] for x in out_rows):.1f}×` 협소화."
        ),
    )
    print(json.dumps({
        "step": "B4", "verdict": "PASS_SCOPED",
        "naive_est": naive_est, "actual_k0": actual_k0, "tier2_k0": t2_k0,
        "max_tightening": max(x["tightening_t1_over_t2"] for x in out_rows),
        "rust": rust_summary, "python": py_summary,
    }, ensure_ascii=False))


if __name__ == "__main__":
    main()
