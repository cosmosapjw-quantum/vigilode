"""D2: Verify S24 polar failure modes, invisible aliases flagged unobservable, and GuardedPolarGrid contracts."""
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
    raw_csv = c.run_physics_s25("d2")
    raw_info = c.save_raw("D2", "d2_polar_failures.csv", raw_csv)
    rows = list(csv.DictReader(io.StringIO(raw_csv)))
    by = {r["failure_mode"]: r for r in rows}

    # Check all 5 failure classes reproduced honestly.
    assert float(by["polar_ring_pulse"]["min_val"]) < -1e-2
    assert float(by["longitude_seam_mismatch"]["max_residual"]) > 0.05
    assert float(by["out_of_band_l14"]["max_residual"]) > 0.1
    assert by["alias_gauss_P16"]["observable_status"] == "AliasUnobservableOnGrid"
    assert float(by["alias_gauss_P16"]["max_residual"]) < 1e-12
    assert by["alias_midpoint_cos16theta"]["observable_status"] == "AliasUnobservableOnGrid"
    assert float(by["alias_midpoint_cos16theta"]["max_residual"]) < 1e-12
    assert by["alias_azimuth_cos33phi"]["observable_status"] == "AliasUnobservableOnGrid"
    assert float(by["alias_azimuth_cos33phi"]["max_residual"]) < 1e-12
    assert float(by["mixed_smooth_plus_sharp"]["min_val"]) < -1e-1

    e16 = float(by["cell_avg_mismatch_n16"]["min_val"])
    e32 = float(by["cell_avg_mismatch_n32"]["min_val"])
    e64 = float(by["cell_avg_mismatch_n64"]["min_val"])
    avg_order = math.log2(e32 / e64)
    assert 1.9 < avg_order < 2.1, f"expected O(h^2) cell-avg L2 loss, got {avg_order} ({e16}, {e32}, {e64})"
    linf_order_32_64 = math.log2(float(by["cell_avg_mismatch_n32"]["max_residual"]) / float(by["cell_avg_mismatch_n64"]["max_residual"]))

    csv_sha = c.write_csv(
        step_dir / "polar_failure_modes.csv",
        ["failure_mode", "observable_status", "min_val", "max_residual", "detail"],
        rows,
    )
    parent_sha = c.git_head()
    prev = c.prev_receipt_info("D1", parent_sha)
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
        "step_id": "D2",
        "title": "S24 polar 5종 실패 조건 재현, 비가시 alias 정직 표기, GuardedPolarGrid 계약 거부",
        "parent_sha": parent_sha,
        "prev_receipt": prev,
        "question": "S24 polar 경로의 극환 펄스·경도 이음부·대역 밖/alias·혼합장·셀 평균 실패를 재현하고, 비가시 alias를 검출 가능하다고 약속하지 않는 입력 계약을 구현할 수 있는가?",
        "competing_hypotheses": [
            "H0: S24 polar 경로가 표본 잔차만으로 모든 대역 밖 alias를 검출하고 비음수/평균 입력을 안전하게 처리한다.",
            "H1: 극환·혼합장은 음수가 되고, 경도 이음부·셀 평균은 조용한 오차를 만들며, P_N/cos(Nθ)/cos((M+m)φ)는 잔차 <1e-12인 비가시 alias다.",
        ],
        "varied_variable": "입력 실패 모드 5종 (극환 펄스, 경도 이음부, 가시/비가시 alias, 혼합장, 셀 평균)",
        "fixed_inputs": {"n_mu": 16, "n_phi": 32, "lmax": 12},
        "error_norm_and_unit": "최소값 및 L∞ 재구성/참값 잔차 (무차원)",
        "decision_criterion": "극환·혼합 음수, 가시 대역밖 잔차>0.1, 비가시 alias 3종 잔차<1e-12 및 정직 표기, 셀 평균 차수~2.0, GuardedPolarGrid 거부 통과",
        "failure_branch": "비가시 alias가 검출된다고 잘못 표기되거나 GuardedPolarGrid 거부 실패 시 수정",
        "command": "python3 research/vigilode_physics/s25/steps/D2/check.py",
        "environment": c.collect_env_snapshot(),
        "source_sha256": {
            "crates/rodas5p-integrators/examples/physics_s25/main.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/main.rs"),
            "crates/rodas5p-integrators/examples/physics_s25/d2_polar_contract.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/d2_polar_contract.rs"),
            "research/vigilode_physics/s25/steps/D2/check.py": c.sha256_file(step_dir / "check.py"),
            "research/vigilode_physics/s25/steps/D2/polar_failure_modes.csv": csv_sha,
        },
        "input_sha256": {},
        "raw_artifacts": [raw_info],
        "before": {"polar_input_contract_guarded": False},
        "after": {
            "polar_pulse_min": float(by["polar_ring_pulse"]["min_val"]),
            "seam_mismatch_err": float(by["longitude_seam_mismatch"]["max_residual"]),
            "oob_l14_residual": float(by["out_of_band_l14"]["max_residual"]),
            "alias_gl_p16_res": float(by["alias_gauss_P16"]["max_residual"]),
            "alias_mid_cos16_res": float(by["alias_midpoint_cos16theta"]["max_residual"]),
            "alias_az_cos33_res": float(by["alias_azimuth_cos33phi"]["max_residual"]),
            "mixed_min": float(by["mixed_smooth_plus_sharp"]["min_val"]),
            "cell_avg_l2_order_32_64": avg_order,
            "cell_avg_linf_order_32_64": linf_order_32_64,
        },
        "independent_oracle": {
            "method": "Exact Legendre/cosine node-vanishing identities and exact cell-average antiderivative",
            "alias_unobservable_honestly_flagged": True,
        },
        "root_cause_class": "model",
        "tests": {"rust": rust_summary, "python": py_summary},
        "verdict": "PASS_SCOPED",
        "verdict_scope": "S24 polar(비수정 미러) 5종 실패 재현, 비가시 alias 3종 정직 표기, GuardedPolarGrid 오용 거부 계약 검증",
        "next_id": "D3",
    }
    c.write_result_json("D2", payload)
    c.update_status_ko(
        current_id="D2",
        best_summary=(
            f"S24 polar 실패 재현: 극환 min={float(by['polar_ring_pulse']['min_val']):.3e}, 혼합 min={float(by['mixed_smooth_plus_sharp']['min_val']):.3e}, "
            f"경도 이음부 차={float(by['longitude_seam_mismatch']['max_residual']):.3e}, 셀 평균 차수={avg_order:.3f}; "
            f"비가시 alias 3종 잔차 <1e-12 → AliasUnobservableOnGrid"
        ),
        delta_vs_prev="구면 FV4 장벽(D1) → S24 polar 5종 실패 재현 및 GuardedPolarGrid 계약 거부(D2)",
        valid_scope="n_mu=16, n_phi=32, lmax=12(셀 평균 n=8,16,32); 비가시 alias 검출 불가 명시",
        rejected_hypotheses="격자 표본 잔차만으로 모든 대역 밖 alias를 검출할 수 있다는 가설 폐기",
        next_id="D3",
        next_command="python3 research/vigilode_physics/s25/steps/D3/check.py",
        history_entry=(
            f"- `D2` | `PASS_SCOPED` | S24 polar 5종 실패 재현(극환 `{float(by['polar_ring_pulse']['min_val']):.2e}`, "
            f"혼합 `{float(by['mixed_smooth_plus_sharp']['min_val']):.2e}`, 평균차수 `{avg_order:.2f}`), 비가시 alias 3종 정직 표기, `GuardedPolarGrid` 거부."
        ),
    )
    print(json.dumps({"step": "D2", "verdict": "PASS_SCOPED", "pulse_min": float(by["polar_ring_pulse"]["min_val"]), "avg_order": avg_order, "rust": rust_summary, "python": py_summary}, ensure_ascii=False))


if __name__ == "__main__":
    main()
