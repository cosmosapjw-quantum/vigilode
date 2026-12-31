"""C1: Verify identical low-order initial data + distinct high-order tails diverge, and InitialTail::Unknown is refused."""
from __future__ import annotations

import csv
import io
import json
import math
import subprocess
import sys
from pathlib import Path

import numpy as np
from scipy.special import lpmv

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import s25_common as c  # noqa: E402


def verify_realizability_grid() -> dict[str, object]:
    mu = np.linspace(-1.0, 1.0, 2001)
    p2 = 0.5 * (3 * mu * mu - 1)
    p3 = 0.5 * (5 * mu**3 - 3 * mu)
    p4 = (35 * mu**4 - 30 * mu**2 + 3) / 8.0
    # Stokes realizable pair (I = 1 + 0.2 P2 +- 0.1 P3, Q = 0)
    i_sp = 1.0 + 0.2 * p2 + 0.1 * p3
    i_sn = 1.0 + 0.2 * p2 - 0.1 * p3
    # Signed Fourier pair (I = 1 + 0.2 P2 +- 3.0 * P4, since u_{4,0}=1.0 => coeff 1.0 * sqrt(9) = 3.0)
    i_fa = 1.0 + 0.2 * p2 + 3.0 * p4
    i_fb = 1.0 + 0.2 * p2 - 3.0 * p4
    # Polarized realizable check: adding 0.1 * (1-mu^2) P_3'(mu) / norm? Use small P_3^2(mu)
    p32 = lpmv(2, 3, mu)
    q_pol = 0.05 * p32 / np.max(np.abs(p32))
    assert np.all(i_sp >= 0.0) and np.all(i_sn >= 0.0)
    assert np.all(i_sp >= np.abs(q_pol))
    assert float(i_fa.min()) < 0.0 and float(i_fb.min()) < 0.0
    return {
        "stokes_pos_min": float(i_sp.min()),
        "stokes_neg_min": float(i_sn.min()),
        "stokes_with_p32_Q_min_margin": float(np.min(i_sp - np.abs(q_pol))),
        "fourier_a_min": float(i_fa.min()),
        "fourier_b_min": float(i_fb.min()),
    }


def main() -> None:
    step_dir = Path(__file__).resolve().parent
    c.build_physics_s25()
    raw_csv = c.run_physics_s25("c1")
    raw_info = c.save_raw("C1", "c1_tails.csv", raw_csv)
    rows = list(csv.DictReader(io.StringIO(raw_csv)))
    real = verify_realizability_grid()

    out_rows = []
    for r in rows:
        diff = float(r["low_obs_diff_l2"])
        assert diff > 1e-4, f"expected divergence > 1e-4 for {r['pair']}, got {diff}"
        out_rows.append({
            "pair": r["pair"], "realizability": r["realizability"],
            "tail_norm_each": float(r["tail_norm_each"]), "t": float(r["t"]),
            "low_obs_diff_l2": diff,
            "exceeds_1e4": r["exceeds_1e4"] == "true",
            "exceeds_1e7": r["exceeds_1e7"] == "true",
        })
    csv_sha = c.write_csv(step_dir / "unknown_tail_counterexamples.csv", list(out_rows[0].keys()), out_rows)

    parent_sha = c.git_head()
    prev = c.prev_receipt_info("B5", parent_sha)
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
        "step_id": "C1",
        "title": "동일 저차 초기값·상이한 고차 꼬리 반례, Stokes 실현 가능성, InitialTail 타입 분리",
        "parent_sha": parent_sha,
        "prev_receipt": prev,
        "question": "동일한 저차 초기값(l<=2)에 다른 고차 꼬리(l>=3)를 더하면 뒤의 저차 관측량이 달라지는가? Unknown을 0으로 간주하지 않는 타입 가드가 작동하는가?",
        "competing_hypotheses": [
            "H0: 초기 저차 자료만으로 이후 저차 관측량이 결정된다.",
            "H1: 비음수 Stokes 분포와 부호 있는 Fourier 섭동 모두에서 l>=3 꼬리가 t>0 저차 관측량을 1e-4·1e-7 이상 변화시킨다.",
        ],
        "varied_variable": "초기 고차 성분 (u_{3,0}=±0.1/√7 비음수 Stokes, u_{4,0}=±1.0 부호 있는 Fourier)",
        "fixed_inputs": {"L": 24, "k_phys": 1.0, "nu": 0.5, "t": 4.0, "low_state": "(1, 0, -0.2/√5, 0)"},
        "error_norm_and_unit": "저차 4좌표 유클리드 2-노름 차이 (무차원)",
        "decision_criterion": "두 분포군 모두 diff > 1e-4, Stokes I>=|Q| 확인, InitialTail::Unknown 명시적 거부",
        "failure_branch": "차이 미달 또는 Unknown 묵시적 0 처리 시 타입 계약 수정",
        "command": "python3 research/vigilode_physics/s25/steps/C1/check.py",
        "environment": c.collect_env_snapshot(),
        "source_sha256": {
            "crates/rodas5p-integrators/examples/physics_s25/main.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/main.rs"),
            "crates/rodas5p-integrators/examples/physics_s25/c1_unknown_tail.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/c1_unknown_tail.rs"),
            "research/vigilode_physics/s25/steps/C1/check.py": c.sha256_file(step_dir / "check.py"),
            "research/vigilode_physics/s25/steps/C1/unknown_tail_counterexamples.csv": csv_sha,
        },
        "input_sha256": {},
        "raw_artifacts": [raw_info],
        "before": {"initial_tail_typed": False},
        "after": {"counterexamples": out_rows, "realizability": real, "unknown_refused": True},
        "independent_oracle": {
            "method": "2001-node mu grid Stokes realizability verification (I >= |Q| >= 0 vs signed Fourier)",
            "stokes_min": min(real["stokes_pos_min"], real["stokes_neg_min"]),
            "fourier_min": min(real["fourier_a_min"], real["fourier_b_min"]),
        },
        "root_cause_class": "model",
        "tests": {"rust": rust_summary, "python": py_summary},
        "verdict": "PASS_SCOPED",
        "verdict_scope": "비음수 Stokes 분포 및 부호 있는 Fourier 섭동의 고차 꼬리 발산 반례 재현 및 InitialTail::{KnownZero, Bounded, Unknown} 거부 계약 검증",
        "next_id": "C2",
    }
    c.write_result_json("C1", payload)
    c.update_status_ko(
        current_id="C1",
        best_summary=f"동일 저차 초기값에서 고차 꼬리 차이: Stokes P3 ±={out_rows[0]['low_obs_diff_l2']:.4e}, Fourier P4 ±={out_rows[2]['low_obs_diff_l2']:.4e}; InitialTail::Unknown 거부 확정",
        delta_vs_prev="단일 f64 η 입력 → InitialTail::{KnownZero, Bounded(eta), Unknown} 타입 분리",
        valid_scope="Stokes 실현 가능 분포(I>=|Q|>=0)와 부호 있는 Fourier 섭동 모두 적용",
        rejected_hypotheses="초기 고차 모멘트를 모를 때 0으로 두고 인증할 수 있다는 가설 폐기",
        next_id="C2",
        next_command="python3 research/vigilode_physics/s25/steps/C2/check.py",
        history_entry=(
            f"- `C1` | `PASS_SCOPED` | 동일 저차 초기값 반례: Stokes `P3±` 차 `{out_rows[0]['low_obs_diff_l2']:.3e}`, "
            f"Fourier `P4±` 차 `{out_rows[2]['low_obs_diff_l2']:.3e}`; `InitialTail::Unknown` 명시적 거부."
        ),
    )
    print(json.dumps({"step": "C1", "verdict": "PASS_SCOPED", "rows": out_rows, "rust": rust_summary, "python": py_summary}, ensure_ascii=False))


if __name__ == "__main__":
    main()
