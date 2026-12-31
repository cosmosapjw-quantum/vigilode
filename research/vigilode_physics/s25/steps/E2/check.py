"""E2: Verify rounding jumps, repeated short calls order drop, near-Nyquist degradation, anisotropic 2D, and long accumulation."""
from __future__ import annotations

import csv
import io
import json
import math
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import s25_common as c  # noqa: E402


def main() -> None:
    step_dir = Path(__file__).resolve().parent
    c.build_physics_s25()
    raw_csv = c.run_physics_s25("e2")
    raw_info = c.save_raw("E2", "e2_regimes.csv", raw_csv)
    rows = list(csv.DictReader(io.StringIO(raw_csv)))

    def get(kind: str, label: str) -> dict[str, str]:
        return next(r for r in rows if r["kind"] == kind and r["label"] == label)

    # 1. Rounding jumps at 4.5*STAR and 5.5*STAR
    j4m, j4p = get("rounding_jump", "s_4p5m_star"), get("rounding_jump", "s_4p5p_star")
    j5m, j5p = get("rounding_jump", "s_5p5m_star"), get("rounding_jump", "s_5p5p_star")
    j4e = get("rounding_jump", "s_4p0_star")
    assert int(j4p["steps"]) == int(j4m["steps"]) + 1
    assert int(j5p["steps"]) == int(j5m["steps"]) + 1
    assert float(j4e["m8_resid"]) < 1e-12
    assert float(j4m["m8_resid"]) > 1e-2 and float(j4p["m8_resid"]) > 1e-2

    # 2. Repeated short calls pinned at r=0.25 stay ~6th order vs single fixed-horizon 8th-order
    s16, s32 = get("single_fixed_r8", "n16"), get("single_fixed_r8", "n32")
    r16 = next(r for r in rows if r["kind"] == "repeated_short_r025" and int(r["n"]) == 16)
    r32 = next(r for r in rows if r["kind"] == "repeated_short_r025" and int(r["n"]) == 32)
    r64 = next(r for r in rows if r["kind"] == "repeated_short_r025" and int(r["n"]) == 64)
    ord_single_16_32 = math.log2(float(s16["rel_rms"]) / float(s32["rel_rms"]))
    ord_short_16_32 = math.log2(float(r16["rel_rms"]) / float(r32["rel_rms"]))
    ord_short_32_64 = math.log2(float(r32["rel_rms"]) / float(r64["rel_rms"]))
    assert 5.5 < ord_short_16_32 < 6.5 and 5.5 < ord_short_32_64 < 6.5, (
        f"repeated short order expected ~6: {ord_short_16_32}, {ord_short_32_64}"
    )

    # 3. High frequency near-Nyquist degradation with positivity & mass intact
    hf1, hf15 = get("high_freq", "k1"), get("high_freq", "k15")
    assert float(hf15["rel_rms"]) > float(hf1["rel_rms"]) * 100.0
    for r in rows:
        assert float(r["min_val"]) >= 0.0, f"{r['kind']} {r['label']}: min={r['min_val']}"
        assert float(r["mass_drift"]) < 1e-11, f"{r['kind']} {r['label']}: drift={r['mass_drift']}"

    # 4. Anisotropic 2D check
    an = get("anisotropic_2d", "16x32_dx05_dy02")
    assert float(an["rel_rms"]) < 1e-5

    # 5. Long accumulation (~2000 steps)
    la = get("long_accum", "m2000_impulse")
    assert int(la["steps"]) == 2000
    assert float(la["mass_drift"]) < 1e-11

    csv_sha = c.write_csv(step_dir / "periodic_regimes.csv", list(rows[0].keys()), rows)
    parent_sha = c.git_head()
    prev = c.prev_receipt_info("E1", parent_sha)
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
        "step_id": "E2",
        "title": "주기 6/8차 반올림 경계, 짧은 반복 호출, 고주파, 비등방 격자, 장시간 누적",
        "parent_sha": parent_sha,
        "prev_receipt": prev,
        "question": "S24 주기 열핵의 8차 수렴이 정수 분할 반올림 경계·짧은 반복 호출·고주파·비등방 격자·장시간 누적에서도 유지되는가?",
        "competing_hypotheses": [
            "H0: 고정 끝점 8차 분할을 임의 짧은 호출 반복에도 확대해 8차 정확도를 얻을 수 있다.",
            "H1: m=round(s/r*) 경계에서 m_8 잔차가 뛰고, r≈0.25 짧은 반복 호출은 ~6차로 떨어지며, 고주파(k=15)는 비음수·보존은 유지하나 정확도가 급락한다.",
        ],
        "varied_variable": "s/r*, 호출 방식(단일 vs K회 반복), 파수 k ∈ {1,2,8,15}, 비등방 (16,32), m=2000 누적",
        "fixed_inputs": {"STAR_R8": 0.34897666100984154, "min_n": 7, "min_s": 0.2},
        "error_norm_and_unit": "상대 RMS 오차, m_8 잔차, 최소값, 질량표류",
        "decision_criterion": "4.5/5.5*r* 스텝 점프, 반복호출 ~6차, 전 행 min>=0·drift<1e-11, 비등방 RMS<1e-5, m=2000 drift<1e-11",
        "failure_branch": "음수·질량표류 또는 짧은 호출 거부 실패 시 수정",
        "command": "python3 research/vigilode_physics/s25/steps/E2/check.py",
        "environment": c.collect_env_snapshot(),
        "source_sha256": {
            "crates/rodas5p-integrators/examples/physics_s25/main.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/main.rs"),
            "crates/rodas5p-integrators/examples/physics_s25/e2_periodic_regimes.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/e2_periodic_regimes.rs"),
            "research/vigilode_physics/s25/steps/E2/check.py": c.sha256_file(step_dir / "check.py"),
            "research/vigilode_physics/s25/steps/E2/periodic_regimes.csv": csv_sha,
        },
        "input_sha256": {},
        "raw_artifacts": [raw_info],
        "before": {"anisotropic_periodic_supported": False},
        "after": {
            "ord_single_16_32": ord_single_16_32,
            "ord_short_16_32": ord_short_16_32,
            "ord_short_32_64": ord_short_32_64,
            "hf_k1_rms": float(hf1["rel_rms"]),
            "hf_k15_rms": float(hf15["rel_rms"]),
            "anisotropic_rms": float(an["rel_rms"]),
            "long_m2000_drift": float(la["mass_drift"]),
        },
        "independent_oracle": {
            "method": "Exact Fourier continuum heat decay exp(-(D_x k_x^2 + D_y k_y^2) t)",
            "anisotropic_rms": float(an["rel_rms"]),
        },
        "root_cause_class": "math",
        "tests": {"rust": rust_summary, "python": py_summary},
        "verdict": "PASS_SCOPED",
        "verdict_scope": "AnisotropicPeriodicHeat(활성 축 n>=7, s>=0.2) 검증, 반올림 경계·짧은 반복 호출 6차 저하·고주파·장시간 누적 실측",
        "next_id": "E3",
    }
    c.write_result_json("E2", payload)
    c.update_status_ko(
        current_id="E2",
        best_summary=(
            f"반올림 경계 4.5/5.5·r* 스텝 점프 확인; 짧은 반복호출(r≈0.25) 차수={ord_short_32_64:.2f}(~6차) vs 단일 r*={ord_single_16_32:.2f}; "
            f"비등방 RMS={float(an['rel_rms']):.2e}, m=2000 표류={float(la['mass_drift']):.2e}"
        ),
        delta_vs_prev="주기 모멘트 장애(E1) → 비등방 커널 및 5종 경계 영역 검증(E2)",
        valid_scope="활성 축별 n>=7, s_a>=0.2; 임의 짧은 호출 반복에 8차 주장 금지",
        rejected_hypotheses="고정 끝점 8차 분할이 짧은 반복 호출에서도 8차를 유지한다는 가설 폐기",
        next_id="E3",
        next_command="python3 research/vigilode_physics/s25/steps/E3/check.py",
        history_entry=(
            f"- `E2` | `PASS_SCOPED` | `4.5/5.5·r*` 반올림 점프, 짧은 반복호출 `{ord_short_32_64:.2f}`차 저하, "
            f"고주파 `k=15` RMS `{float(hf15['rel_rms']):.2e}`, 비등방 `{float(an['rel_rms']):.2e}`, `m=2000` 표류 `{float(la['mass_drift']):.2e}`."
        ),
    )
    print(json.dumps({"step": "E2", "verdict": "PASS_SCOPED", "ord_single": ord_single_16_32, "ord_short_32_64": ord_short_32_64, "aniso_rms": float(an["rel_rms"]), "m2000_drift": float(la["mass_drift"]), "rust": rust_summary, "python": py_summary}, ensure_ascii=False))


if __name__ == "__main__":
    main()
