"""D3: Verify SphereFctFv4 exact divergence match, positivity, mass conservation, zero limiting on smooth, and CFL refusal."""
from __future__ import annotations

import csv
import io
import json
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import s25_common as c  # noqa: E402


def main() -> None:
    step_dir = Path(__file__).resolve().parent
    c.build_physics_s25()
    raw_csv = c.run_physics_s25("d3")
    raw_info = c.save_raw("D3", "d3_sphere_fct.csv", raw_csv)
    rows = list(csv.DictReader(io.StringIO(raw_csv)))
    by = {r["case_id"]: r for r in rows}

    for cid, r in by.items():
        assert float(r["div_match_err"]) <= 1e-12, f"{cid}: div_err={r['div_match_err']}"
        assert float(r["min_val"]) >= 0.0, f"{cid}: min={r['min_val']}"
        assert abs(float(r["mass_drift"])) <= 1e-12, f"{cid}: mass_drift={r['mass_drift']}"
        assert r["oversize_refused"] == "true"

    assert float(by["eq_impulse"]["limiter_active_ratio"]) > 0.0
    assert float(by["polar_impulse"]["limiter_active_ratio"]) > 0.0
    assert float(by["smooth_positive"]["limiter_active_ratio"]) == 0.0

    csv_sha = c.write_csv(
        step_dir / "sphere_fct_verification.csv",
        ["case_id", "steps", "dt_pos", "div_match_err", "min_val", "mass_drift", "limiter_active_ratio", "oversize_refused"],
        rows,
    )
    parent_sha = c.git_head()
    prev = c.prev_receipt_info("D2", parent_sha)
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
        "step_id": "D3",
        "title": "쌍별 반대칭 면 플럭스 FCT 구면 확산(SphereFctFv4) — 무클리핑·무재정규화",
        "parent_sha": parent_sha,
        "prev_receipt": prev,
        "question": "SphereLaplacian4Fv를 정확한 면 질량 플럭스로 분해하고 Zalesak 유출 제한량 R_i^-를 적용하면 클리핑·전역 재정규화 없이 비음수성·질량 보존과 매끄러운 장의 무제한 복원을 달성하는가?",
        "competing_hypotheses": [
            "H0: 고차 보정 플럭스 제한만으로는 음수 방지 또는 질량 보존이 깨진다.",
            "H1: dt <= dt_pos에서 쌍별 반대칭 R_d^- 유출 제한과 볼록 SSP-RK2를 쓰면 충격에서 비음수·질량보존, 매끄러운 양의 장에서 제한기 활성률 0이 된다.",
        ],
        "varied_variable": "초기장(적도 충격, 극 충격, 매끄러운 양의 장 1+0.4 sin²θ cos2φ)",
        "fixed_inputs": {"N_t": 16, "N_p": 32, "R": 1.0, "D": 0.5, "t_end": 2e-4, "cfl_safety": 0.5},
        "error_norm_and_unit": "발산 일치 L∞, 최소 밀도, Neumaier 질량 표류, 제한기 활성 비율",
        "decision_criterion": "발산 오차<=1e-12, 전 사례 min>=0, |mass_drift|<=1e-12, 매끄러운 장 활성률=0, dt>dt_pos 거부",
        "failure_branch": "음수 발생·질량 표류·발산 불일치·단일 단계 CFL 초과 허용 시 수정",
        "command": "python3 research/vigilode_physics/s25/steps/D3/check.py",
        "environment": c.collect_env_snapshot(),
        "source_sha256": {
            "crates/rodas5p-integrators/examples/physics_s25/main.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/main.rs"),
            "crates/rodas5p-integrators/examples/physics_s25/d3_sphere_fct.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/d3_sphere_fct.rs"),
            "research/vigilode_physics/s25/steps/D3/check.py": c.sha256_file(step_dir / "check.py"),
            "research/vigilode_physics/s25/steps/D3/sphere_fct_verification.csv": csv_sha,
        },
        "input_sha256": {},
        "raw_artifacts": [raw_info],
        "before": {"fv4_unconstrained_eq_impulse_neg": True},
        "after": {"rows": rows},
        "independent_oracle": {
            "method": "Exact divergence match vs native SphereLaplacian4Fv::apply_into",
            "div_match_err": float(by["eq_impulse"]["div_match_err"]),
        },
        "root_cause_class": "implementation",
        "tests": {"rust": rust_summary, "python": py_summary},
        "verdict": "PASS_SCOPED",
        "verdict_scope": "SphereFctFv4(N_t>=6, N_p>=5, SSP-RK2, Zalesak R_i^-)의 발산 일치·비음수·질량 보존·CFL 초과 거부 검증",
        "next_id": "D4",
    }
    c.write_result_json("D3", payload)
    c.update_status_ko(
        current_id="D3",
        best_summary=(
            f"SphereFctFv4 발산 오차={float(by['eq_impulse']['div_match_err']):.2e}; "
            f"적도/극 충격 min≥0(질량 표류 {float(by['eq_impulse']['mass_drift']):.2e}), "
            f"매끄러운 장 제한기 활성률={float(by['smooth_positive']['limiter_active_ratio']):.3f}, CFL 초과 거부 확인"
        ),
        delta_vs_prev="S24 polar 계약(D2) → 쌍별 반대칭 무클리핑 FCT 구면 확산(D3)",
        valid_scope="SphereGrid N_t>=6, N_p>=5, SSP-RK2 substepped(cfl_safety<1), 무클리핑·무재정규화",
        rejected_hypotheses="음수 클리핑+전역 재정규화 대신 쌍별 반대칭 donor 유출 제한 채택",
        next_id="D4",
        next_command="python3 research/vigilode_physics/s25/steps/D4/check.py",
        history_entry=(
            f"- `D3` | `PASS_SCOPED` | `SphereFctFv4` 발산차 `{float(by['eq_impulse']['div_match_err']):.2e}`, "
            f"충격 `min≥0`·표류 `{float(by['eq_impulse']['mass_drift']):.2e}`, 매끄러운 장 제한기 `0.0`, `dt>dt_pos` 거부."
        ),
    )
    print(json.dumps({"step": "D3", "verdict": "PASS_SCOPED", "div_err": float(by["eq_impulse"]["div_match_err"]), "eq_lim": float(by["eq_impulse"]["limiter_active_ratio"]), "smooth_lim": float(by["smooth_positive"]["limiter_active_ratio"]), "rust": rust_summary, "python": py_summary}, ensure_ascii=False))


if __name__ == "__main__":
    main()
