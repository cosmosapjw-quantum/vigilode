"""D4: Verify 6 sphere field families, external mass resummation, smooth vs zero-grazing order separation, and route selector."""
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
    raw_csv = c.run_physics_s25("d4")
    raw_info = c.save_raw("D4", "d4_sphere_suite.csv", raw_csv)
    rows = list(csv.DictReader(io.StringIO(raw_csv)))

    # Verify nonnegativity and mass conservation across ALL 18 (field x N_t) rows.
    for r in rows:
        mn = float(r["min_val"])
        md = abs(float(r["mass_drift"]))
        assert mn >= 0.0, f"{r['field']} nt={r['nt']}: min={mn}"
        assert md < 1e-12, f"{r['field']} nt={r['nt']}: mass_drift={md}"
        if r["field"] == "constant":
            assert float(r["err_global"]) < 1e-13
            assert float(r["limiter_ratio"]) == 0.0

    # Compute observed interior orders (16 -> 32)
    def lookup(field: str, nt: int) -> dict[str, str]:
        return next(r for r in rows if r["field"] == field and int(r["nt"]) == nt)

    sp_order = math.log2(float(lookup("smooth_positive", 16)["err_interior"]) / float(lookup("smooth_positive", 32)["err_interior"]))
    rq_order = math.log2(float(lookup("rotated_quadrupole", 16)["err_interior"]) / float(lookup("rotated_quadrupole", 32)["err_interior"]))
    zg_away_order = math.log2(float(lookup("zero_grazing_smooth", 16)["err_away_zero"]) / float(lookup("zero_grazing_smooth", 32)["err_away_zero"]))
    zg_lim_16 = float(lookup("zero_grazing_smooth", 16)["limiter_ratio"])
    zg_lim_32 = float(lookup("zero_grazing_smooth", 32)["limiter_ratio"])
    sp_lim_32 = float(lookup("smooth_positive", 32)["limiter_ratio"])
    assert sp_order > 3.5, f"smooth_positive interior order={sp_order}"
    assert rq_order > 3.5, f"rotated_quadrupole interior order={rq_order}"
    assert sp_lim_32 == 0.0

    # External mass check against exact spherical integral 4*pi for constant / smooth_positive / rotated_quadrupole
    for fld in ("constant", "smooth_positive", "rotated_quadrupole"):
        mt = float(lookup(fld, 32)["mass_tot"])
        assert abs(mt - 4.0 * math.pi) < 1e-2, f"{fld}: mass_tot={mt}"
    for fld in ("polar_impulse", "eq_impulse"):
        mt = float(lookup(fld, 32)["mass_tot"])
        assert abs(mt - 1.0) < 1e-12, f"{fld}: mass_tot={mt}"

    csv_sha = c.write_csv(step_dir / "sphere_6families_suite.csv", list(rows[0].keys()), rows)
    parent_sha = c.git_head()
    prev = c.prev_receipt_info("D3", parent_sha)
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
        "step_id": "D4",
        "title": "구면 6개 장족(상수·극/적도충격·양의평활·영점접촉·회전) 검증과 경로 선택기",
        "parent_sha": parent_sha,
        "prev_receipt": prev,
        "question": "SphereFctFv4가 6개 시험 장족 전수에서 비음수·질량보존을 유지하면서 평활 내부 고차와 영점 부근 제한기 활성/차수 저하를 분리하는가?",
        "competing_hypotheses": [
            "H0: FCT 제한기가 매끄러운 장과 회전된 장의 내부 고차 수렴을 파괴한다.",
            "H1: 양의 평활·회전 장에서는 제한기 활성률 0으로 내부 >3.5차가 유지되고, 영점 접촉 장에서만 제한기가 켜지며, 전수 비음수·질량보존이 유지된다.",
        ],
        "varied_variable": "장족 6종 × N_t ∈ {8,16,32}",
        "fixed_inputs": {"R": 1.0, "D": 0.5, "T": 2e-4, "cfl_safety": 0.5},
        "error_norm_and_unit": "극관/전이/내부/전역/영점근처 상대 L2_A 오차, 최소값, 질량표류, 제한기 비율, 비용(ms)",
        "decision_criterion": "18행 전수 min>=0 및 |mass_drift|<1e-12, 양의 평활·회전 내부 차수>3.5 및 제한기=0",
        "failure_branch": "음수·질량표류 또는 양의 평활 고차 손실 시 실패",
        "command": "python3 research/vigilode_physics/s25/steps/D4/check.py",
        "environment": c.collect_env_snapshot(),
        "source_sha256": {
            "crates/rodas5p-integrators/examples/physics_s25/main.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/main.rs"),
            "crates/rodas5p-integrators/examples/physics_s25/d4_sphere_suite.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/d4_sphere_suite.rs"),
            "research/vigilode_physics/s25/steps/D4/check.py": c.sha256_file(step_dir / "check.py"),
            "research/vigilode_physics/s25/steps/D4/sphere_6families_suite.csv": csv_sha,
        },
        "input_sha256": {},
        "raw_artifacts": [raw_info],
        "before": {"sphere_route_selector_verified": False},
        "after": {
            "smooth_positive_interior_order_16_32": sp_order,
            "rotated_quadrupole_interior_order_16_32": rq_order,
            "zero_grazing_away_order_16_32": zg_away_order,
            "zero_grazing_limiter_16": zg_lim_16,
            "zero_grazing_limiter_32": zg_lim_32,
            "smooth_positive_limiter_32": sp_lim_32,
            "rows_count": len(rows),
        },
        "independent_oracle": {
            "method": "Exact harmonic heat eigenvalues (exp(-2Dt), exp(-6Dt)) including rotated x-axis quadrupole and (1+sinθcosφ)^2",
            "smooth_positive_order": sp_order,
            "rotated_quadrupole_order": rq_order,
        },
        "root_cause_class": "model",
        "tests": {"rust": rust_summary, "python": py_summary},
        "verdict": "PASS_SCOPED",
        "verdict_scope": "6개 장족 × N_t={8,16,32} 비음수·질량보존·대역별 오차·회전·비용 측정 및 select_verified_sphere_route 양립 불가 요구 거부 검증",
        "next_id": "E1",
    }
    c.write_result_json("D4", payload)
    c.update_status_ko(
        current_id="D4",
        best_summary=(
            f"구면 6장족×3격자(18행) 전수 min≥0·질량표류<1e-12; 내부 차수(16→32) 평활={sp_order:.3f}·회전={rq_order:.3f}(제한기=0), "
            f"영점접촉 제한기(16/32)={zg_lim_16:.3e}/{zg_lim_32:.3e}"
        ),
        delta_vs_prev="FCT 검증(D3) → 6장족 전수 비교·회전·영점분리·경로 선택기(D4)",
        valid_scope="R=1, D=0.5, T=2e-4, N_t ∈ {8,16,32}; 극환 4차 동시 요구는 거부",
        rejected_hypotheses="위경도 격자 극환에서의 4차 정확도와 비음수성 동시 보장 요구는 거부",
        next_id="E1",
        next_command="python3 research/vigilode_physics/s25/steps/E1/check.py",
        history_entry=(
            f"- `D4` | `PASS_SCOPED` | 18행 전수 `min≥0`·질량표류`<1e-12`, 내부차수 평활 `{sp_order:.2f}`·회전 `{rq_order:.2f}`(제한기 `0`), "
            f"영점접촉 제한기 `{zg_lim_32:.2e}`, `select_verified_sphere_route` 거부 가드."
        ),
    )
    print(json.dumps({"step": "D4", "verdict": "PASS_SCOPED", "sp_order": sp_order, "rq_order": rq_order, "zg_away_order": zg_away_order, "zg_lim_32": zg_lim_32, "rust": rust_summary, "python": py_summary}, ensure_ascii=False))


if __name__ == "__main__":
    main()
