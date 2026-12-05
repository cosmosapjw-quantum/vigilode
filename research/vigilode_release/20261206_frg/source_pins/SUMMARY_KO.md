# Source pin 검토 요약 — 2026-12-06

기존 g3/h2 두 native test, 내장 hash, lib.rs allowlist를 그대로 보존했다. 변경·ignore·rename·대체 및 Cargo 실행은 없다. VR2-A 사전등록의 no-repin 규칙을 존중하며 기존 FAIL을 계속 release blocker로 남긴다. 현재 판정은 SOURCE_PIN_REVIEW_COMPLETE_POLICY_HOLD다.

실제 Git history에서 기존 SHA256 다섯 개에 대응하는 ancestor blob을 모두 찾았다. sequential.rs는 N02 observer 연결, problem.rs/integrate.rs는 N04 model-epoch presence와 attempt trace 연결, core/norms.rs는 R2-N02 caller-owned scale 저장 경로 때문에 달라졌다. rodas5p_matrix_free_fast.rs는 13개 후속 source commit과 2670줄 diff에 걸쳐 CurrentW projection, right preconditioning, physical Krylov, defect correction, stage0 receipt, FRG tolerance 및 계측 기능이 확장되었다. 기존 코드와 semantic identity를 주장하지 않는다.

lib.rs는 마지막 sentinel 갱신 9daf78fdb의 실제 blob에서 기존 allowlist 제거 후 hash1ad6c849...를 정확히 재현했다. 이후 선택 baseline까지 55개 commit, 30개 public module 선언과95개 public re-export 이름이 추가되었고 research-gates 조건부 공개도 변경되었다. 원래 lib allowlist는 현 소스에서 계속 실패한다. 이름 목록에 삭제가 없다는 관찰은 API 가시성이나 동작 호환성의 증명이 아니다.

선택 source472004029d72fbf2b9d6fd2f0ff73c1b5ec2ea7a는 현재 release-preparation의 입력 identity다. 원래 full gate가 실패한 바로 그 source이며, 이를 manifest로 명명하는 것이 solver 채택·원래 gate 통과·이전 프로그램과의 의미적 동등성을 뜻하지 않는다. 이 identity를 새로운 보호 epoch로 채택할지 여부는 별개의 미결정 정책이다.

SELECTED_SOURCE_BASELINE.json은16개 파일을 고정한다. verify_source_baseline.py의 read-only provenance 실행은0.1435초, exit0으로 실제 commit/blob/SHA256, old blob 복사본, 원본 native test 두 개, old lib normalization을 검증했다. 당시 worktree의16파일도 선택 baseline과 같았으나, 이후 허가된 수정은 새 identity로 따로 기록해야 한다. 이 실행은 native Rust 검사나 수치 정확성 검사로 승격하지 않는다.

OPTIONAL_BASELINE_GUARD.patch에는 별도 release_frg_source_baseline_contracts.rs를 추가하는 후보가 있다. git apply --check만 exit0이고 미적용·미컴파일이다. 기존 tests를 대체하지 않는다. 지금은 manifest 검증 script로 충분하므로 새 native test 추가가 필수라고 권고하지 않는다. 새 guard가 통과하더라도 기존 두 guard의 FAIL이 닫히지 않는다.

첨부 FRG/HoTT의 consumer·representation identity 관점을 적용하면 hash는 어느 표현인지 식별할 뿐 그 프로그램의 수학적 correctness나 다른 프로그램으로의 transport를 증명하지 않는다. 다섯 변경 파일과 확장된 lib.rs를 새 보호 epoch로 전이할지 판단하는 정책은 여전히 열려 있다. 원래 G0와 frozen FAIL은 그대로다.

전체 source/함수/diff 분석은 REVIEW.md, 구체적인 old/new hash·commit·blob은 HISTORY_DISCOVERY.json, lib 전체 추가 목록은 LIB_ALLOWLIST_REVIEW.json, 관련 scope/검토/권한 문서24개와 snapshot identity는 AUTHORITY_EVIDENCE.json에 있다. OLD_PIN_MIGRATION.json은 DEFERRED_NOT_APPLIED를 명시하며 원래 두 native test 원문을 original_tests/에 보존한다.

skill_context_used: physmath-research-loop1.3.0/C1-C3/POLICY_INTEGRATION, 첨부 IMPLEMENTATION_CONTRACTS/DECISIONS, 현재 AGENTS.md/RELEASE_SSOT. 단일 primary pass이며 추가 reviewer/agent는 생성하지 않았다.
