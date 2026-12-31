"""B5: Cross-check real VigilODE RODAS5P Bianchi I solutions against independent directional ray/GL solver."""
from __future__ import annotations

import csv
import io
import json
import math
import subprocess
import sys
from pathlib import Path

import numpy as np
from scipy.integrate import solve_ivp
from scipy.special import roots_legendre

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "20261231_s24"))
import s25_common as c  # noqa: E402
from jones import _grid  # noqa: E402


def directional_bianchi_oracle(
    k3: float, h_iso: float, sigma0: float, omega: float, nu: float, t_end: float, q: float, n_mu: int = 80
) -> np.ndarray:
    """Independent angular-space Bianchi I solver using Jones squared overlaps + spectral mu-derivative.

    Evolves complex populations (f_theta(mu), f_phi(mu)) on Gauss-Legendre nodes directly:
      df_s/dt = -i k_phys(t) mu f_s - sigma_par(t) (4 P2 f_s - 1.5 mu (1-mu^2) df_s/dmu) + nu (S - I) f.
    Uses Legendre-collocation differentiation matrix D_mu (exact for degree < n_mu).
    """
    mu, w, gain, p2 = _grid(n_mu)
    # Build exact differentiation matrix on Gauss-Legendre nodes via Vandermonde of Legendre polys
    deg = np.arange(n_mu)
    V = np.polynomial.legendre.legvander(mu, n_mu - 1)
    # d/dmu P_k(mu) matrix
    Vd = np.zeros_like(V)
    for k in range(1, n_mu):
        coef = np.zeros(k + 1)
        coef[k] = 1.0
        Vd[:, k] = np.polynomial.legendre.legval(mu, np.polynomial.legendre.legder(coef))
    D_mu = Vd @ np.linalg.inv(V)
    L_sig_1d = np.diag(4.0 * p2) - np.diag(1.5 * mu * (1.0 - mu * mu)) @ D_mu
    # Note: polarized f_Q = (1-mu^2) * g, and L_sig acts on f_theta = (I+Q)/2, f_phi = (I-Q)/2 identically
    # because Q = f_theta - f_phi obeys the exact same scalar directional transport (psi_dot = 0)!
    L_sig = np.block([[L_sig_1d, np.zeros((n_mu, n_mu))], [np.zeros((n_mu, n_mu)), L_sig_1d]])
    C = nu * (gain - np.eye(2 * n_mu))
    mu_diag = np.tile(mu, 2)

    def a_par(t: float) -> float:
        s_int = (sigma0 / omega) * math.sin(omega * t) if abs(omega) > 1e-12 else sigma0 * t
        return math.exp(h_iso * t + s_int)

    def sigma_par(t: float) -> float:
        return sigma0 * math.cos(omega * t) if abs(omega) > 1e-12 else sigma0

    def rhs(t: float, yr: np.ndarray) -> np.ndarray:
        m = 2 * n_mu
        re, im = yr[:m], yr[m:]
        kp = k3 / a_par(t)
        sp = sigma_par(t)
        dre = -sp * (L_sig @ re) + C @ re + (kp * mu_diag) * im
        dim = -sp * (L_sig @ im) + C @ im - (kp * mu_diag) * re
        return np.concatenate([dre, dim])

    def jac(t: float, _yr: np.ndarray) -> np.ndarray:
        m = 2 * n_mu
        kp = k3 / a_par(t)
        sp = sigma_par(t)
        r_blk = -sp * L_sig + C
        s_blk = np.diag(kp * mu_diag)
        return np.block([[r_blk, s_blk], [-s_blk, r_blk]])

    y0_c = np.tile(0.5 * (1.0 + q * p2), 2)
    yr0 = np.concatenate([y0_c, np.zeros_like(y0_c)])
    sol = solve_ivp(rhs, (0.0, t_end), yr0, method="Radau", jac=jac, rtol=1e-10, atol=1e-12)
    assert sol.success, sol.message
    m = 2 * n_mu
    pop = sol.y[:m, -1] + 1j * sol.y[m:, -1]
    intensity = pop[:n_mu] + pop[n_mu:]
    q_stokes = pop[:n_mu] - pop[n_mu:]
    vals = np.array([
        w @ intensity,
        (1j * math.sqrt(3.0) * mu * w) @ intensity,
        (math.sqrt(5.0) * p2 * w) @ intensity,
        (math.sqrt(15.0 / 8.0) * (1.0 - mu * mu) * w) @ q_stokes,
    ])
    assert np.max(np.abs(vals.imag)) < 1e-9
    return vals.real


def main() -> None:
    step_dir = Path(__file__).resolve().parent
    c.build_physics_s25()
    raw_csv = c.run_physics_s25("b5")
    raw_info = c.save_raw("B5", "b5_rodas5p.csv", raw_csv)
    rust_rows = list(csv.DictReader(io.StringIO(raw_csv)))

    specs = {
        "shear_reversal": (0.8, 0.15, 0.5, 2.0, 0.5, 1.8, 0.5),
        "zero_shear_flrw": (1.0, 0.3, 0.0, 0.0, 1.0, 1.8, 0.5),
        "weak_scattering": (0.7, 0.1, 0.35, 0.0, 0.2, 1.8, 0.5),
        "strong_scattering": (0.7, 0.1, 0.35, 0.0, 25.0, 1.8, 0.5),
    }

    # Compute independent directional oracles at n_mu = 60, 80, 100
    oracles = {}
    oracle_gaps = {}
    for name, pars in specs.items():
        y60 = directional_bianchi_oracle(*pars, n_mu=60)
        y80 = directional_bianchi_oracle(*pars, n_mu=80)
        y100 = directional_bianchi_oracle(*pars, n_mu=100)
        oracles[name] = y100
        oracle_gaps[name] = {
            "gap_60_80": float(np.linalg.norm(y60 - y80)),
            "gap_80_100": float(np.linalg.norm(y80 - y100)),
        }

    out_rows = []
    for r in rust_rows:
        name = r["regime"]
        y = np.array([float(r[k]) for k in ("E", "I1", "I2", "Q2")])
        err = float(np.linalg.norm(y - oracles[name]))
        out_rows.append({
            "regime": name, "sweep": r["sweep"], "L": int(r["L"]), "p": int(r["p"]),
            "err_vs_dir_n100": err,
            "dir_gap_80_100": oracle_gaps[name]["gap_80_100"],
            "rhs": int(r["rhs"]), "iters": int(r["iters"]),
            "E": y[0], "I1": y[1], "I2": y[2], "Q2": y[3],
        })

    # Verify best (L=20, p=12) matches independent directional oracle closely on all 4 regimes
    best_errs = {}
    for name in specs:
        be = next(x["err_vs_dir_n100"] for x in out_rows if x["regime"] == name and x["sweep"] == "order" and x["L"] == 20)
        best_errs[name] = be
        assert be < 5e-8, f"{name}: best err {be} too large"

    csv_sha = c.write_csv(step_dir / "refinement.csv", list(out_rows[0].keys()), out_rows)
    parent_sha = c.git_head()
    prev = c.prev_receipt_info("B4", parent_sha)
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
        "step_id": "B5",
        "title": "실제 VigilODE RODAS5P 경로 연결 및 독립 각도 적분 정련 대조",
        "parent_sha": parent_sha,
        "prev_receipt": prev,
        "question": "축대칭 Bianchi I 수송계와 해석적 jvp/partial_t를 실제 VigilODE RODAS5P에 연결했을 때, 4개 물리 영역에서 독립 방향공간(Jones+Legendre 콜로케이션) 오라클과 수렴 일치하는가?",
        "competing_hypotheses": [
            "H0: 4개 물리 영역 모두 L=20, p=12에서 독립 각도 적분과 < 5e-8로 일치하며 시간·차수 정련이 분리된다.",
            "H1: 비자율 partial_t 또는 강한 산란 강성에서 불일치·정련 정체가 발생한다.",
        ],
        "varied_variable": "4개 영역 × 별도 시간 정련(p=6,8,10,12, L=14) 및 차수 정련(L=6,10,14,20, p=12)",
        "fixed_inputs": {"t_end": 1.8, "q": 0.5, "oracle_n_mu": [60, 80, 100]},
        "error_norm_and_unit": "저차 4좌표 유클리드 2-노름 (무차원)",
        "decision_criterion": "전 4개 영역 L=20, p=12에서 오차 < 5e-8, 미지원 입력 명시적 거부",
        "failure_branch": "오차 초과 영역에서 partial_t/강성/각도 해상도 분리 진단",
        "command": "python3 research/vigilode_physics/s25/steps/B5/check.py",
        "environment": c.collect_env_snapshot(),
        "source_sha256": {
            "crates/rodas5p-integrators/examples/physics_s25/main.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/main.rs"),
            "crates/rodas5p-integrators/examples/physics_s25/b5_bianchi_rodas5p.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/b5_bianchi_rodas5p.rs"),
            "research/vigilode_physics/s25/steps/B5/check.py": c.sha256_file(step_dir / "check.py"),
            "research/vigilode_physics/s25/steps/B5/refinement.csv": csv_sha,
        },
        "input_sha256": {
            "research/vigilode_physics/20261231_s24/jones.py": c.sha256_file(c.s24_root() / "jones.py"),
        },
        "raw_artifacts": [raw_info],
        "before": {"bianchi_rodas5p_wired": False},
        "after": {"best_errs_L20_p12": best_errs, "oracle_gaps": oracle_gaps, "rows": len(out_rows)},
        "independent_oracle": {
            "method": "Independent two-polarization angular-space solver (Jones squared overlaps + Legendre collocation D_mu + Radau, n_mu=60,80,100)",
            "max_gap_80_100": max(v["gap_80_100"] for v in oracle_gaps.values()),
        },
        "root_cause_class": "none",
        "tests": {"rust": rust_summary, "python": py_summary},
        "verdict": "PASS_SCOPED",
        "verdict_scope": "축대칭 Bianchi I 4영역(전단 반전, 영전단 FLRW, 약산란, 강산란)에서 실제 RODAS5P 경로와 독립 방향공간 적분 수렴 일치 및 미지원 입력 거부 확인",
        "next_id": "C1",
    }
    c.write_result_json("B5", payload)
    c.update_status_ko(
        current_id="B5",
        best_summary=f"4영역 L=20,p=12 RODAS5P vs 독립 각도 적분(N_μ=100) 최대 오차={max(best_errs.values()):.3e}, 각도 간극(80↔100)={max(v['gap_80_100'] for v in oracle_gaps.values()):.3e}",
        delta_vs_prev="수반 상계 단독 → 실제 VigilODE RODAS5P 비자율 partial_t 연결 및 4영역 시간·차수 분리 정련 완료",
        valid_scope="비기울어진 축대칭 Bianchi I (nu>=0, a_par>0, 알려진 초기 꼬리); 기울어진/미지 꼬리 명시 거부",
        rejected_hypotheses="없음",
        next_id="C1",
        next_command="python3 research/vigilode_physics/s25/steps/C1/check.py",
        history_entry=(
            f"- `B5` | `PASS_SCOPED` | 4영역(전단반전·영전단FLRW·약/강산란) RODAS5P `L=20,p=12` vs 독립 각도적분(`N_μ=100`) "
            f"최대차 `{max(best_errs.values()):.3e}`, 미지원 입력 거부 테스트 통과."
        ),
    )
    print(json.dumps({
        "step": "B5", "verdict": "PASS_SCOPED", "best_errs": best_errs,
        "rust": rust_summary, "python": py_summary,
    }, ensure_ascii=False))


if __name__ == "__main__":
    main()
