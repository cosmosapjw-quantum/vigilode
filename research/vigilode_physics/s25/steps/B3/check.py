"""B3: Verify Delta-l=2 shear shortcut, S24 bound collapse counterexamples, and A^T W + W A + W_dot."""
from __future__ import annotations

import json
import math
import subprocess
import sys
from pathlib import Path

import numpy as np
from scipy.linalg import expm

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "B2"))
import s25_common as c  # noqa: E402
from check import gl_reference_matrix  # noqa: E402


def bianchi_matrix(top: int, k_phys: float, sigma_par: float, nu: float) -> np.ndarray:
    """Fast exact phased Bianchi I matrix using B2-verified closed form."""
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


def mu_inf(sigma: float) -> float:
    return 1.25 * sigma if sigma >= 0.0 else -2.5 * sigma


def main() -> None:
    step_dir = Path(__file__).resolve().parent
    c.build_physics_s25()
    raw_cli = c.run_physics_s25("b3")
    raw_info = c.save_raw("B3", "b3_rust_probe.csv", raw_cli)

    # Double-check closed-form matches B2 GL64 at L=8
    assert np.max(np.abs(bianchi_matrix(8, 0.7, 0.4, 1.3) - gl_reference_matrix(8, 0.7, 0.4, 1.3))) < 1e-12

    # 1. Counterexamples breaking S24's nearest-neighbor factorial bound
    ce_rows = []
    cases = [
        ("k0_shear_pos_L2", 0.0, 0.8, 0.0, 1.0, 2),
        ("k02_shear_pos_L4", 0.2, 1.0, 0.0, 1.5, 4),
        ("k02_shear_neg_L4", 0.2, -0.6, 0.0, 1.5, 4),
    ]
    for name, kp, sp, nu, t, l in cases:
        y0_lo = np.zeros(2 * l)
        y0_lo[0] = 1.0
        y0_lo[2] = -0.5 / math.sqrt(5.0)
        y_lo = expm(t * bianchi_matrix(l, kp, sp, nu)) @ y0_lo
        ref_l = 48
        y0_hi = np.zeros(2 * ref_l)
        y0_hi[0] = 1.0
        y0_hi[2] = -0.5 / math.sqrt(5.0)
        y_hi = expm(t * bianchi_matrix(ref_l, kp, sp, nu)) @ y0_hi
        p_lo = np.array([y_lo[0], y_lo[1], y_lo[2], y_lo[l + 1]])
        p_hi = np.array([y_hi[0], y_hi[1], y_hi[2], y_hi[ref_l + 1]])
        actual_err = float(np.linalg.norm(p_lo - p_hi))
        norm0 = math.sqrt(1.05)
        s24_bound = float(c.exact_thomson_total(kp * t, nu / kp if kp > 0 else 0.0, norm0, 0.0, l)[0]) if kp > 0 else 0.0
        ratio = actual_err / s24_bound if s24_bound > 0 else -1.0
        assert actual_err > s24_bound, f"{name}: {actual_err} <= {s24_bound}"
        ce_rows.append({
            "case": name, "k_phys": kp, "sigma_par": sp, "nu": nu, "t": t, "L": l,
            "s24_factorial_bound": s24_bound, "actual_trunc_err_vs_L48": actual_err,
            "violation_ratio": ratio if ratio >= 0 else "INF",
        })
    ce_sha = c.write_csv(step_dir / "s24_bound_collapse.csv", list(ce_rows[0].keys()), ce_rows)

    # 2. Spectral logarithmic norm lambda_max((A_L^T + A_L)/2) vs mu_inf(sigma) and K_W = A^T W + W A + W_dot
    spec_rows = []
    max_spec_excess = -math.inf
    for sigma in (0.8, -0.8):
        mi = mu_inf(sigma)
        for l in (4, 8, 16, 32, 64):
            A = bianchi_matrix(l, 0.5, sigma, 0.0)
            sym = 0.5 * (A + A.T)
            lam_max = float(np.linalg.eigvalsh(sym)[-1])
            # Compensating weight W(t) = exp(-2*mu_inf*t) I -> K_W = (2*(sym) - 2*mu_inf*I) * W
            kw_eig_max = float(np.linalg.eigvalsh(2.0 * sym - 2.0 * mi * np.eye(2 * l))[-1])
            max_spec_excess = max(max_spec_excess, lam_max - mi)
            assert lam_max <= mi + 1e-12, f"lam_max={lam_max} > mi={mi}"
            spec_rows.append({
                "sigma_par": sigma, "L": l, "lambda_max_sym": lam_max,
                "mu_infinity": mi, "gap_to_mu_inf": mi - lam_max,
                "kw_max_eig_compensated": kw_eig_max,
                "growth_factor_t1": math.exp(mi * 1.0),
            })
    spec_sha = c.write_csv(step_dir / "energy_spectrum.csv", list(spec_rows[0].keys()), spec_rows)

    parent_sha = c.git_head()
    prev = c.prev_receipt_info("B2", parent_sha)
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
        "step_id": "B3",
        "title": "전단 Δl=±2 차수 연결, S24 최근접 상계 붕괴 반례 및 가중 에너지 A†W+WA+Ẇ",
        "parent_sha": parent_sha,
        "prev_receipt": prev,
        "question": "전단이 있으면 S24 최근접 계승 상계가 깨지는가? 그리고 시간 의존 양의 가중치 W(t)로 비수축성을 제어할 수 있는가?",
        "competing_hypotheses": [
            "H0: S24 계승 상계가 전단 하에서도 성립한다.",
            "H1: Δl=±2 단축 경로와 비수축성 때문에 S24 상계가 붕괴하며, mu_inf 상계 기반 보상 가중치 W(t)=exp(-2∫mu_inf) I로 K_W<=0을 회복한다.",
        ],
        "varied_variable": "전단 sigma_par ∈ {-0.8, 0.0, 0.8, -0.6, 1.0} 및 절단 차수 L ∈ {4,8,16,32,64}",
        "fixed_inputs": {"cases": [x[0] for x in cases], "ref_L_for_ce": 48},
        "error_norm_and_unit": "저차 4좌표 유클리드 2-노름 및 대칭화 행렬 최대 고유값 (단위 1/시간)",
        "decision_criterion": "S24 상계 위반 반례 3/3 재현 및 모든 L<=64에서 lam_max((A+A^T)/2) <= mu_inf",
        "failure_branch": "mu_inf 위반 발견 시 전단 L^2 적분 부호 재확인",
        "command": "python3 research/vigilode_physics/s25/steps/B3/check.py",
        "environment": c.collect_env_snapshot(),
        "source_sha256": {
            "crates/rodas5p-integrators/examples/physics_s25/main.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/main.rs"),
            "crates/rodas5p-integrators/examples/physics_s25/b3_shear_contractivity.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/b3_shear_contractivity.rs"),
            "research/vigilode_physics/s25/steps/B3/check.py": c.sha256_file(step_dir / "check.py"),
            "research/vigilode_physics/s25/steps/B3/s24_bound_collapse.csv": ce_sha,
            "research/vigilode_physics/s25/steps/B3/energy_spectrum.csv": spec_sha,
        },
        "input_sha256": {},
        "raw_artifacts": [raw_info],
        "before": {"s24_bound_assumed_valid": True, "max_violation_cases": 0},
        "after": {
            "collapse_cases": ce_rows,
            "max_spec_minus_mu_inf": max_spec_excess,
            "l64_pos_shear_eig": next(r["lambda_max_sym"] for r in spec_rows if r["sigma_par"] == 0.8 and r["L"] == 64),
            "l64_neg_shear_eig": next(r["lambda_max_sym"] for r in spec_rows if r["sigma_par"] == -0.8 and r["L"] == 64),
            "mu_inf_pos_08": mu_inf(0.8),
            "mu_inf_neg_08": mu_inf(-0.8),
        },
        "independent_oracle": {
            "method": "Dense eigvalsh of (A_L + A_L^T)/2 and expm comparison (L vs L=48)",
            "max_spec_minus_mu_inf": max_spec_excess,
        },
        "root_cause_class": "math",
        "tests": {"rust": rust_summary, "python": py_summary},
        "verdict": "PASS_SCOPED",
        "verdict_scope": "전단 하 S24 최근접 계승 상계 붕괴 반례 3건 재현 및 무한 차원 mu_inf/보상 가중치 K_W<=0 수치 확인 (S24 계승식은 sigma_par==0 전용으로 제한)",
        "next_id": "B4",
    }
    c.write_result_json("B3", payload)
    c.update_status_ko(
        current_id="B3",
        best_summary=f"S24 계승 상계 붕괴 3건 재현(k=0,σ=0.8,L=2: 상계=0 vs 실측={ce_rows[0]['actual_trunc_err_vs_L48']:.4e}); L=64 λ_max(σ=±0.8)≤μ_∞(초과 {max_spec_excess:.3e})",
        delta_vs_prev="수축 가정 → 비수축 전단 μ_∞(σ≥0: 5σ/4, σ<0: 5|σ|/2) 및 보상 가중치 W(t) 도입",
        valid_scope="축대칭 Bianchi I(k_cov||e_3); S24 계승식은 sigma_par==0에서만 허용",
        rejected_hypotheses="전단이 있는 Bianchi I 수송에 S24 최근접 계승 상계를 그대로 재사용할 수 있다는 가설 폐기",
        next_id="B4",
        next_command="python3 research/vigilode_physics/s25/steps/B4/check.py",
        history_entry=(
            f"- `B3` | `PASS_SCOPED` | S24 최근접 상계 붕괴 3건 재현(`k=0,σ=0.8,L=2`: `0`→`{ce_rows[0]['actual_trunc_err_vs_L48']:.3e}`), "
            f"`A†W+WA+Ẇ` `L=4..64` 고유값 `≤ μ_∞`(여유 `{max_spec_excess:.3e}`), `choose_s24_if_shear_free` 거부 가드 추가."
        ),
    )
    print(json.dumps({
        "step": "B3", "verdict": "PASS_SCOPED",
        "ce_k0_err": ce_rows[0]["actual_trunc_err_vs_L48"],
        "ce_k02_err": ce_rows[1]["actual_trunc_err_vs_L48"],
        "ce_k02_s24": ce_rows[1]["s24_factorial_bound"],
        "max_spec_excess": max_spec_excess,
        "rust": rust_summary, "python": py_summary,
    }, ensure_ascii=False))


if __name__ == "__main__":
    main()
