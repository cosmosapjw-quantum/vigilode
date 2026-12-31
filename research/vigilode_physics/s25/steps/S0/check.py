"""S0: Verify S24 baseline integrity, 8-table counts, and stored metrics."""
from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import s25_common as c  # noqa: E402


def main() -> None:
    step_dir = Path(__file__).resolve().parent
    info = c.verify_s24_results()
    m = info["metrics"]
    rows = [
        {"track": "polar", "metric": "polar_max_rel_rms", "value": m["polar_max"], "reference_note": "S24 9 maps < 6.94e-15", "table": "polar.csv", "rows": info["table_counts"]["polar.csv"]},
        {"track": "positive", "metric": "impulse_count", "value": m["density"]["count"], "reference_note": "9 impulses", "table": "pulse_check.csv", "rows": info["table_counts"]["pulse_check.csv"]},
        {"track": "positive", "metric": "min_density", "value": m["density"]["min"], "reference_note": "0 negatives", "table": "positive.csv", "rows": info["table_counts"]["positive.csv"]},
        {"track": "positive", "metric": "max_oracle_gap", "value": m["density"]["gap"], "reference_note": "S24 < 3.40e-14", "table": "pulse_check.csv", "rows": info["table_counts"]["pulse_check.csv"]},
        {"track": "positive", "metric": "max_rel_mass_drift", "value": m["density"]["drift"], "reference_note": "S24 < 4.45e-16", "table": "positive.csv", "rows": info["table_counts"]["positive.csv"]},
        {"track": "periodic", "metric": "periodic6_n32_k1_max", "value": m["periodic"]["periodic"], "reference_note": "S24 ~ 7.14e-10", "table": "periodic.csv", "rows": info["table_counts"]["periodic.csv"]},
        {"track": "periodic", "metric": "periodic8_n32_k1_max", "value": m["periodic"]["periodic8"], "reference_note": "S24 ~ 3.71e-11", "table": "periodic8.csv", "rows": info["table_counts"]["periodic8.csv"]},
        {"track": "periodic", "metric": "periodic_check_rows", "value": info["table_counts"]["periodic_check.csv"], "reference_note": "independent moment check", "table": "periodic_check.csv", "rows": info["table_counts"]["periodic_check.csv"]},
        {"track": "thomson", "metric": "fixed_L2_max_l2_err", "value": m["transport"]["0.0"]["total"], "reference_note": "S24 ~ 1.11372", "table": "low_block.csv", "rows": info["table_counts"]["low_block.csv"]},
        {"track": "thomson", "metric": "budget_1e-4_max_l2_err", "value": m["transport"]["0.0001"]["total"], "reference_note": "S24 ~ 5.61e-6", "table": "thomson.csv", "rows": info["table_counts"]["thomson.csv"]},
        {"track": "thomson", "metric": "budget_1e-7_max_l2_err", "value": m["transport"]["1e-07"]["total"], "reference_note": "S24 ~ 2.20412e-9", "table": "low_block.csv", "rows": info["table_counts"]["low_block.csv"]},
        {"track": "thomson", "metric": "temporal_max_err", "value": m["transport"]["temporal"], "reference_note": "S24 < 2.71e-12", "table": "low_block.csv", "rows": info["table_counts"]["low_block.csv"]},
        {"track": "thomson", "metric": "ref_gap_80_120", "value": m["transport"]["ref_gap"], "reference_note": "S24 < 1.52e-13", "table": "low_block.csv", "rows": info["table_counts"]["low_block.csv"]},
        {"track": "thomson", "metric": "scalar_only_E_error", "value": m["transport"]["scalar_only_E_error"], "reference_note": "S24 ~ 0.00966", "table": "low_block.csv", "rows": info["table_counts"]["low_block.csv"]},
    ]
    csv_sha = c.write_csv(
        step_dir / "s24_baseline.csv",
        ["track", "metric", "value", "reference_note", "table", "rows"],
        rows,
    )
    repro_log = c.BACKUP_ROOT / "s0_s24_reproduce.log"
    raw_info = []
    if repro_log.is_file():
        raw_info.append(
            {
                "path": str(repro_log),
                "bytes": repro_log.stat().st_size,
                "sha256": c.sha256_file(repro_log),
            }
        )
    # Run Python unit test count
    py_proc = subprocess.run(
        [sys.executable, "-m", "unittest", "discover", "-s", str(c.s25_root()), "-p", "test_*.py"],
        capture_output=True,
        text=True,
        check=True,
    )
    py_lines = [ln.strip() for ln in py_proc.stderr.splitlines() if ln.strip()]
    py_test_summary = " | ".join(py_lines[-2:]) if len(py_lines) >= 2 else (py_lines[-1] if py_lines else "ok")

    s24_dir = c.s24_root()
    source_hashes = {
        "research/vigilode_physics/s25/s25_common.py": c.sha256_file(c.s25_root() / "s25_common.py"),
        "research/vigilode_physics/s25/test_s25_common.py": c.sha256_file(c.s25_root() / "test_s25_common.py"),
        "research/vigilode_physics/s25/steps/S0/check.py": c.sha256_file(step_dir / "check.py"),
        "research/vigilode_physics/s25/steps/S0/s24_baseline.csv": csv_sha,
    }
    input_hashes = {
        "research/vigilode_physics/20261231_s24/results/SHA256SUMS": c.sha256_file(s24_dir / "results/SHA256SUMS"),
        "research/vigilode_physics/20261231_s24/results/metrics.json": c.sha256_file(s24_dir / "results/metrics.json"),
        "crates/rodas5p-integrators/examples/physics_s24/thomson.rs": c.sha256_file(
            c.repo_root() / "crates/rodas5p-integrators/examples/physics_s24/thomson.rs"
        ),
    }

    payload = {
        "step_id": "S0",
        "title": "기준점 확인, 격리 작업트리 생성, S24 저장 자료 재생 및 최소 검산기 구축",
        "parent_sha": c.git_head(),
        "prev_receipt": None,
        "question": "기준 커밋 75f81d6의 S24 저장 자료(12파일·8표)가 무결하고 재현되며, 격리된 S25 작업트리와 최소 검산기·원장이 일관되게 동작하는가?",
        "competing_hypotheses": [
            "H0: S24 체크섬·8표·기준 지표가 일치한다.",
            "H1: sparse checkout 누락·권한·파일 손상·수치 불일치가 존재한다.",
        ],
        "varied_variable": "S24 저장 근거 재생 및 S25 최소 검산기 추가 (코드 계산 변경 없음)",
        "fixed_inputs": {
            "base_sha": c.BASE_SHA,
            "s24_impl_sha": c.S24_IMPL_SHA,
            "concurrent_isolation": c.CONCURRENT_BRANCH_NOTE,
            "replay_mode": "stored_evidence_no_native",
        },
        "error_norm_and_unit": "S24 기존 표별 오차 노름·무차원 단위 그대로 (polar rel RMS, density max abs / rel mass, periodic rel RMS, thomson low-block L2)",
        "decision_criterion": "SHA256SUMS 12/12 OK, reproduce.sh 8개 표 일치, metrics.json 기준값 일치, Python 단위테스트 전수 통과",
        "failure_branch": "불일치 시 S24 재현 불가로 FAIL_REPRODUCED 기록 후 원인 분류",
        "command": "bash research/vigilode_physics/20261231_s24/reproduce.sh && python3 research/vigilode_physics/s25/steps/S0/check.py",
        "environment": c.collect_env_snapshot(),
        "source_sha256": source_hashes,
        "input_sha256": input_hashes,
        "raw_artifacts": raw_info,
        "before": {"s25_checker_present": False, "s24_tables_verified": 0},
        "after": {
            "s25_checker_present": True,
            "s24_sha256_verified": info["sha256_files_verified"],
            "s24_tables_verified": len(info["table_counts"]),
            "table_counts": info["table_counts"],
            "polar_max": m["polar_max"],
            "density_min": m["density"]["min"],
            "density_gap": m["density"]["gap"],
            "periodic8_n32_k1": m["periodic"]["periodic8"],
            "thomson_L2_max_l2": m["transport"]["0.0"]["total"],
            "thomson_1e7_max_l2": m["transport"]["1e-07"]["total"],
        },
        "independent_oracle": {
            "method": "S24 jones.py (80/120 Gauss-Legendre) + verify.py stored replay + Fraction B_L check",
            "ref_gap_80_120": m["transport"]["ref_gap"],
        },
        "root_cause_class": "none",
        "tests": {"rust": "not_run_in_S0_no_rust_change", "python": py_test_summary},
        "verdict": "PASS_SCOPED",
        "verdict_scope": "저장된 S24 근거 12파일·8표 재생 및 S25 최소 검산기/원장 검증 완료 (native 198행 재적분은 S24 영수증 유효하므로 미실행)",
        "next_id": "A1",
    }
    c.write_result_json("S0", payload)
    c.update_status_ko(
        current_id="S0",
        best_summary=(
            f"S24 8개 표 재생 완료: polar={m['polar_max']:.3e}, positive_gap={m['density']['gap']:.3e} (음수 0), "
            f"periodic8_N32={m['periodic']['periodic8']:.3e}, thomson(L=2→1e-7)={m['transport']['0.0']['total']:.5f}→{m['transport']['1e-07']['total']:.3e}"
        ),
        delta_vs_prev="기준점 설정 (변화 없음)",
        valid_scope="저장된 S24 근거 12파일 SHA256SUMS 및 8표 재현, 격리 브랜치/HDD 타깃 준비 완료",
        rejected_hypotheses="없음",
        next_id="A1",
        next_command="python3 research/vigilode_physics/s25/steps/A1/check.py",
        history_entry=(
            "- `S0` | `PASS_SCOPED` | S24 12/12 SHA-256·8표 재생 일치, 격리 작업트리(`research/vigilode-physics-s25-agy-af567c63`) "
            "및 HDD 캐시·백업 구축, `s25_common.py` 단위테스트 통과."
        ),
    )
    print(json.dumps({"step": "S0", "verdict": "PASS_SCOPED", "python_tests": py_test_summary}, ensure_ascii=False))


if __name__ == "__main__":
    main()
