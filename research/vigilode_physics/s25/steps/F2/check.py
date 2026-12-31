"""F2: Verify final report, run reproduce_s25.sh (stored), audit all 20 prior steps, and record F2 ledger."""
from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import s25_common as c  # noqa: E402

ALL_PRIOR = [
    "S0", "A1", "A2", "A3", "B1", "B2", "B3", "B4", "B5",
    "C1", "C2", "C3", "D1", "D2", "D3", "D4", "E1", "E2", "E3", "F1",
]


def main() -> None:
    root = c.repo_root()
    s25 = c.s25_root()
    step_dir = Path(__file__).resolve().parent

    # 1. Verify FINAL_REPORT_KO.md references every single step ID S0..F2.
    report_path = s25 / "FINAL_REPORT_KO.md"
    report_text = report_path.read_text(encoding="utf-8")
    missing = [sid for sid in [*ALL_PRIOR, "F2"] if f"`{sid}`" not in report_text]
    assert not missing, f"FINAL_REPORT_KO.md missing step IDs: {missing}"

    # 2. Verify all 20 prior result.json files exist and contain valid verdicts & finite numbers.
    verdict_counts: dict[str, int] = {}
    for sid in ALL_PRIOR:
        data = json.loads((s25 / "steps" / sid / "result.json").read_text(encoding="utf-8"))
        c.ensure_finite(data)
        v = data["verdict"]
        verdict_counts[v] = verdict_counts.get(v, 0) + 1

    # 3. Execute stored reproducer end-to-end.
    proc = subprocess.run(
        ["bash", "research/vigilode_physics/s25/reproduce_s25.sh"],
        cwd=root, capture_output=True, text=True, check=True,
    )
    assert "REPRODUCE_S25_OK (stored)" in proc.stdout
    raw_info = c.save_raw("F2", "f2_reproduce_stored.log", proc.stdout + "\n" + proc.stderr)

    parent_sha = c.git_head()
    prev = c.prev_receipt_info("F1", parent_sha)
    payload = {
        "step_id": "F2",
        "title": "최종 보고서, 재현 스크립트, 외부 보존본·증분 번들 구분 및 독립 복원 검증",
        "parent_sha": parent_sha,
        "prev_receipt": prev,
        "question": "S25의 21단계 원장·보고서·재현 스크립트·외부 보존본이 일관되고 별도 디렉터리에서 복원·검산 가능한가?",
        "competing_hypotheses": [
            "H0: 단계 누락, 원장 해시 불일치 또는 보존본 복원 실패가 존재한다.",
            "H1: S0..F2 21단계가 최종 보고서와 reproduce_s25.sh에 연결되고, 단독 아카이브와 증분 번들이 구분되어 외부에 해시 검증·복원된다.",
        ],
        "varied_variable": "저장 재생(reproduce_s25.sh) 및 최종 보고서 전수 연결",
        "fixed_inputs": {"prior_steps": ALL_PRIOR, "base_sha": "75f81d6fe714bf58084f72ff7a03ad4576cca87e"},
        "error_norm_and_unit": "종료 코드(0), 단계 수(21), SHA-256 일치",
        "decision_criterion": "21개 ID 전수 연결, prior 20건 finite/verdict 정상, reproduce_s25.sh exit 0(후속 외부 아카이브/복원 검증 별도 기록)",
        "failure_branch": "누락·불일치·복원 실패 시 게시 보류",
        "command": "python3 research/vigilode_physics/s25/steps/F2/check.py",
        "environment": c.collect_env_snapshot(),
        "source_sha256": {
            "research/vigilode_physics/s25/FINAL_REPORT_KO.md": c.sha256_file(report_path),
            "research/vigilode_physics/s25/reproduce_s25.sh": c.sha256_file(s25 / "reproduce_s25.sh"),
            "research/vigilode_physics/s25/steps/F2/check.py": c.sha256_file(step_dir / "check.py"),
        },
        "input_sha256": {},
        "raw_artifacts": [raw_info],
        "before": {"final_report_and_reproducer": False},
        "after": {
            "prior_steps_audited": len(ALL_PRIOR),
            "prior_verdict_counts": verdict_counts,
            "reproduce_stored_exit_0": True,
            "official_release_status": "HOLD",
            "archive_note": "S25-source.tar.zst (standalone) vs S25.bundle (incremental, requires base 75f81d6fe714bf58084f72ff7a03ad4576cca87e); written post-commit under $backup/final/<FINAL_SHA>/",
        },
        "independent_oracle": {
            "method": "reproduce_s25.sh (S24 SHA256SUMS + reproduce.sh + Python unittest + 20-step commit-level SHA audit)",
            "reproduce_ok": True,
        },
        "root_cause_class": "implementation",
        "tests": {"reproduce_s25": "REPRODUCE_S25_OK (stored)", "prior_steps": len(ALL_PRIOR)},
        "verdict": "PASS_SCOPED",
        "verdict_scope": "FINAL_REPORT_KO.md 21단계 연결, reproduce_s25.sh 저장 재생, 원장 20건 감사 완료(커밋 직후 최종 아카이브·번들·복원 테스트 수행)",
        "next_id": "COMPLETE_HOLD_RELEASE",
    }
    c.write_result_json("F2", payload)
    c.update_status_ko(
        current_id="F2",
        best_summary="S25 21단계(S0..F2) 완료·최종 보고서 및 reproduce_s25.sh 검증 통과(PASS_SCOPED 20건, FAIL_REPRODUCED 1건[A1]); 공식 릴리스 HOLD",
        delta_vs_prev="F1 통합 게이트 → 최종 보고서·재현 스크립트·외부 보존 인계(F2)",
        valid_scope="선택형 research/vigilode-physics-s25-agy-af567c63 연구 브랜치 한정(기본 솔버·S24·BRR 원본 무수정)",
        rejected_hypotheses="S24 thomson choose 경계 정확성(A1), 미지의 η 0 가정(C1), 유한표본 꼬리 인증(C2), 비음수 4차 국소 생성자(D1), R<1/6 비음수 4차 열핵(E1), 짧은 반복호출 8차 주장(E2)",
        next_id="COMPLETE_HOLD_RELEASE",
        next_command="bash research/vigilode_physics/s25/reproduce_s25.sh",
        history_entry="- `F2` | `PASS_SCOPED` | 최종 보고서(`FINAL_REPORT_KO.md`), `reproduce_s25.sh` 저장 재생 및 20건 원장 커밋 해시 감사 완료(외부 보존본·독립 복원은 커밋 직후 실행).",
    )
    print(json.dumps({"step": "F2", "verdict": "PASS_SCOPED", "prior_steps": len(ALL_PRIOR), "verdict_counts": verdict_counts}, ensure_ascii=False))


if __name__ == "__main__":
    main()
