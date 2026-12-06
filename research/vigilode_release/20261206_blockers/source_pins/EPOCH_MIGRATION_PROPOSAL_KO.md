# Source-Pin Epoch v2 비파괴 전환 제안서 (소유자 의사결정용)

- **단위 / 날짜**: `VIGILODE-REL-BLOCKERS-20261206` (Lane B Part 2) / 2026-12-06 (Asia/Seoul)
- **상태**: `PROPOSED_AWAITING_EXPLICIT_OWNER_APPROVAL` (미적용, 정책 보류 유지)
- **핵심 보호 준수**: `vr2a_no_repin_preserved = true`, `legacy_g3_h2_modified = false`, `native_cargo_executed = false`, `release_posture = HOLD`
- **기준 커밋 계보**:
  - **Epoch v1 최종 센티넬 갱신**: `9daf78fdb5e76db0b5ecb522c0fef86b3027e01f` (tree `389efc2453948e75a65616b551bfe8a9384f567f`, 2026-11-24)
  - **Full-Gate 입력 기준선**: `472004029d72fbf2b9d6fd2f0ff73c1b5ec2ea7a` (tree `1015e5da26fd36482c3652116914604f81968de7`, 2026-12-06)
  - **현재 블로커 분석 기준선 (HEAD)**: `341a1239222d17721e319c39c9abda23196a4f6d` (tree `fd3f0ae872195f2dd7a41acabc050e6d78746e8b`, 2026-12-06)
- **기계 판독 산출물**: [PROVENANCE_VERIFY.json](PROVENANCE_VERIFY.json), [EPOCH_MIGRATION_SPEC.json](EPOCH_MIGRATION_SPEC.json)

---

## 1. 원칙 선언: Provenance ≠ 수학적 동등성 ≠ CI/릴리스 통과

본 제안은 다음 세 가지 개념을 엄격히 분리한다.

1. **Provenance 추적 가능성 (이번 Lane에서 검증 완료)**: 기존 `g3`/`h2` 해시 핀에 대응하는 실제 Git 조상(ancestor) blob·커밋·diff 및 현재 worktree 바이트 일치 여부를 읽기 전용으로 확인했다.
2. **수학적·의미적 동등성 (주장하지 않음)**: 해시 일치는 특정 표현(representation)을 식별할 뿐이며, 변경된 6개 파일이 v1 구현과 수학적·비용·메모리·가시성 측면에서 동등함을 증명하지 않는다. 특히 `rodas5p_matrix_free_fast.rs`와 `lib.rs`에는 명시적 비동등성이 존재한다.
3. **CI / 릴리스 / G0 통과 (주장하지 않음)**: 이번 작업에서는 `cargo`/`rustc`를 실행하지 않았으며, 어떠한 Rust 소스·테스트 파일도 수정하지 않았다. 기존 `ppsw1_6b_contracts::g3_protected_sources_are_byte_identical` 및 `ptsw2b_contracts::h2_protected_sources_are_byte_identical`의 `FAIL` 재현 증거(`09_repro_normal_ppsw1_6b.*`, `10_repro_normal_ptsw2b.*`)는 **VR2-A 사전등록의 no-repin 계약**(`docs/vigilode_vr2a_current_w_projection_20261129/PREREGISTRATION.md`)에 따라 그대로 보존된다.

---

## 2. 읽기 전용 Provenance 검증 결과 및 `472004029d` 대 `341a123922` 차이 공개

`verify_source_baseline.py`를 현재 worktree(`HEAD = 341a123922`)에서 읽기 전용으로 실행한 영수증은 [PROVENANCE_VERIFY.json](PROVENANCE_VERIFY.json)에 저장했다.

| 실행 모드 | 종료 코드 | 소요 시간 | `provenance_checks_satisfied` | `worktree_identity_checks_satisfied` | stdout SHA-256 (앞 16자) |
|---|---:|---:|---|---|---|
| `--scope provenance` | `0` | `0.147165s` | `true` | `true` | `d60bcc501138f862` |
| `--scope worktree` | `0` | `0.143557s` | `true` | `true` | `86d6a92b06198c5d` |

- **확인된 사실**:
  - `9daf78fdb` → `472004029d` → `341a123922`의 선형 조상 관계가 모두 성립한다.
  - `g3`/`h2` 원본 테스트 파일 2개(`ppsw1_6b_contracts.rs`, `ptsw2b_contracts.rs`)와 `legacy_blobs/` 아카이브는 보존 스냅샷과 100% 바이트 일치한다.
  - 기존 `lib.rs` 4블록 allowlist 제거 시 `9daf78fdb`에서는 역사적 기대 해시 `1ad6c849...`가 정확히 재현되고, `472004029d`/`341a123922`에서는 `6757ba12...`가 나와 여전히 불일치(`FAIL`)한다.
- **`472004029d` 대 `341a123922`에 대한 정직한 차이 공개**:
  - `--scope worktree`가 `exit 0`을 반환한 이유는 `SELECTED_SOURCE_BASELINE.json`에 등록된 **16개 파일 부분집합에서만 `472004029d`→`341a123922` 변경이 0건**이기 때문이다.
  - **전체 저장소 관점에서 두 커밋은 동일 트리가 아니다.** `472004029d`와 `341a123922` 사이에는 총 **450개 파일**이 변경되었다(`AGENTS.md` 1, `RELEASE_SSOT.{json,md}` 2, `crates/**` **28개**, `research/**` 419개).
  - 특히 변경된 `crates/**` 28개에는 인접·의존 모듈인 `crates/rodas5p-integrators/src/output.rs`(`#[cfg(feature = "polynomial-events")]` 추가), `crates/rodas5p-core/src/{frg_connection.rs,residual_gain.rs}`, `crates/vigilode/src/evo_wave06.rs`, `crates/vigilode/examples/frg_dense_cache_probe*`, `crates/vigilode-bench/Cargo.{toml,lock}` 등이 포함된다.
  - 따라서 16개 파일의 `--scope worktree` 통과를 **크레이트 전체 동등성이나 릴리스 검증으로 오인해서는 안 되며**, 향후 Epoch v2 매니페스트는 반드시 최종 컷오버 커밋/트리 SHA와 `472004029d` 이후 변경된 모든 `crates/**` 파일을 함께 고정해야 한다.
  - 참고로 Lane A의 `CLIPPY_ALL_TARGET_INVENTORY.json` / `CLIPPY_DIAGNOSTICS.csv` 대상 파일과 이 16개 파일의 겹침은 **0건**이다.

---

## 3. 3-Epoch 파일 계보 매핑 요약 (총 16개 파일)

공통 일반 핀 12개(`h2`+`g3`) + `g3` 전용 일반 핀 1개(`ptsw2b.rs`) + `g3` allowlist 핀 1개(`lib.rs`) + 레거시 가드 테스트 2개(`ptsw2b_contracts.rs`[`g3` 일반 핀 겸용], `ppsw1_6b_contracts.rs`) 전체의 Git blob SHA-1 및 SHA-256을 저장소에서 직접 재계산해 [EPOCH_MIGRATION_SPEC.json](EPOCH_MIGRATION_SPEC.json)에 수록했다.

| 구분 | 파일 수 | `v1 -> 472004029d` | `472004029d -> 341a123922` | 파일 목록 |
|---|---:|---|---|---|
| 일반 핀 변경 (`h2`+`g3`) | 5 | **변경 (FAIL)** | 무변경 (0건) | `sequential.rs`, `rodas5p_matrix_free_fast.rs`, `problem.rs`, `integrate.rs`, `rodas5p-core/src/norms.rs` |
| Allowlist 핀 변경 (`g3`) | 1 | **변경 (FAIL)** | 무변경 (0건) | `crates/rodas5p-integrators/src/lib.rs` |
| 일반 핀 무변경 (`h2`+`g3` 7개 + `g3` 1개) | 8 | 무변경 | 무변경 (0건) | `collective_rodas5p.rs`, `candidates.rs`, `parallel.rs`, `adaptive.rs`, `unified_candidate_contracts.rs`, `coefficients.rs`, `work.rs`, `ptsw2b.rs` |
| 레거시 가드 테스트 파일 (`g3`/`h2` 원문) | 2 | 무변경 | 무변경 (0건) | `tests/ptsw2b_contracts.rs` (`g3` 일반 핀 겸용), `tests/ppsw1_6b_contracts.rs` |

*(참고: 네이티브 `g3`/`h2` 실행은 첫 번째 불일치 항목인 `src/sequential.rs`에서 즉시 패닉하므로, 나머지 4개 일반 핀과 `lib.rs` 불일치는 정적 provenance 확인 결과이다.)*

---

## 4. 변경 6개 파일 의미 검증·소비자 증거 매트릭스 및 비동등성 공개

| 파일 (Diff 규모 / 커밋) | 핵심 기능 변화 | 보호 불변량 | 컷오버 전 필수 네이티브 소비자 테스트 | 명시적 비동등성 공개 |
|---|---|---|---|---|
| `src/sequential.rs`<br>(164줄, `+90/-0`, 1커밋 `f95b3cdf9`) | V03-N02: `Option<&mut NativeAttemptObserver>` 전달 및 `sequential_matrix_free_step_with_inner_forcing_and_frg_observer` 추가 (기존 경로는 `None`) | `frg=None` 경로의 단계 수치 연산·리사이클 복원·`WorkCounters` 일치; `Some` 경로의 실패 작업량 보존 | `frg_attempt_contract`, `sp01_dupfix_adoption`, `sequential_estimate_failure_contracts`, `inner_forcing_resolution_contracts` | 바이트 불일치(`g3`/`h2` 최초 실패 지점); 단계 루프에 `Option` 분기 추가; observer는 콜백-외부 타깃 수학적 동등성을 인증하지 않음(`NativeTargetUnbound`). |
| `src/problem.rs`<br>(15줄, `+4/-0`, 1커밋 `e229277da`) | V03-N04: `pub(crate) fn frg_has_model_epoch(&self) -> bool` 추가(`self.model_epoch.is_some()`만 검사) | `model_epoch()` 콜백 호출 횟수 불변(추가 호출 0회) 및 기존 문제 정의·선형화 의미 불변 | `rnext07_model_epoch`, `frg_guard_contract`, `generic_problem_contracts` | 바이트 불일치; 외부 epoch 값 자체는 미관측; 기존 `model_epoch` 위 doc comment가 `frg_has_model_epoch`에 붙음. |
| `src/integrate.rs`<br>(157줄, `+47/-3`, 1커밋 `e229277da`) | V03-N04: `sequential_matrix_free_adaptive_inner`를 `pub(crate)`로 공개, 선택적 `Option<&mut AttemptTrace>` 및 스냅샷 매크로 추가, 수락 판별식을 `frg_guard::actual_accepts`로 추출 | `trace=None`에서 수락 조건·외부 거절 조정·PI 스텝 제어·리사이클·`WorkCounters` 불변 | `frg_guard_contract`, `a1_homotopy_counter_reconciliation`, `adaptive_rodas_contracts`, `clipped_controller_contracts` | `pub(crate)` 가시성 확대; `trace=Some` 시 매 시도 스냅샷 클론 힙/시간 비용 발생; V03-N04는 단일 분기 일치와 미래 그리드 동등성을 엄격히 구분함. |
| `rodas5p-core/src/norms.rs`<br>(54줄, `+26/-3`, 1커밋 `3e5034efc`) | R2-N02: `validate_scale_inputs`/`fill_scale` 분리 및 비할당 `error_scale_into` 추가; `error_scale`는 `vec![0.; n]` + `fill_scale` 사용 | 모든 유효 입력에서 `error_scale`과 `error_scale_into`의 IEEE-754 비트 일치 및 비유한/형상 오류 엄격 거부 | `r2_workspace_contracts` (`scale_into_matches_legacy_bits_and_rejects_bad_inputs`), `core_contracts`, `allocation_contracts` | `error_scale` 초기화 방식 변경(`with_capacity`+`push` → `vec![0.; n]`+인덱스 대입); `error_scale_into`는 산술 오버플로 오류 시 출력 슬라이스의 **부분 기록(partial write)**을 허용(권위 없음). |
| `src/rodas5p_matrix_free_fast.rs`<br>(2,670줄, `+2424/-44`, 13커밋) | VR2-A/UC-P2/S04/Dual G1·G3/WS0·2·3·5: CurrentW 투영·FRG v2 가드·전치 가중 허용오차·우전처리 슬롯·유계 결함 보정·물리좌표 GMRES·Stage0 프로브 영수증 추가 | 기본 Shipped(모든 opt-in `None`/`0`) 설정에서 pre-V24 기록 비트(`mf_adaptive_shipped_bits`) 재현, 실측 `W` 잔차 검증·작업량 계상, prewarmed 핫루프 0-alloc | `mf_adaptive_shipped_bits`, `mf_adaptive_contracts`, `current_w_projection_contracts`, `current_w_v2_contracts`, `uc_mf_preconditioner_slot_contracts`, `g1_physical_krylov_contracts`, `s04_defect_contracts`, `g3_consumer_and_fastlane_contracts` + 생성자 비용/할당 변화 증인 | **실질적 대규모 진화 (동등성 부정)**: (1) `Rodas5pMfFastWorkspace::new`가 `s==8`일 때 무조건 `frg_eta_weights: [f64; 8]`을 `allocate_transpose_stage_tolerances`로 계산(`?` 오류 경로 추가); (2) `problem.supports_matrix_free_jvp()`이면 생성자에서 `linearize_matrix_free_into(0.0, &cached_y, &mut jvp_operator)`를 선행 호출(사용자 JVP 클로저는 미호출이나 `Arc<JvpOperator>`+`Vec<f64>` 힙 할당과 `next_operator_token()` 증가가 무조건 발생); (3) 24개 이상 필드 추가로 구조체 크기·`Clone`·`retained_bytes()` 변화; (4) `Stage0ProbeReceipt` 제공 시 `eval_rhs_into` 생략 분기 존재. **opt-in이 `None`이어도 setup/비용/메모리 동등성은 거짓임.** |
| `src/lib.rs`<br>(441줄, `+176/-16`, 55커밋) | `pub mod` 30개(무조건 24, `retro-dictionary` 1, `polynomial-events` 5) + 비공개 `mod w5_frozen` 1개 + `pub use` 심볼 95개 추가; 기존 20개 모듈·187개 `pub use` 심볼을 `#[cfg(feature = "research-gates")]`로 이동(SL-N6) | 프로덕션 기본 빌드(`default = []`)에서 `vigilode` 파사드 API 무결성, `research-gates`/opt-in 피처 빌드 무결성 | `--no-default-features`, `--features research-gates`, `--all-features`, `vigilode --all-targets` 컴파일 검사 + 제안된 AST/심볼 매니페스트 검사 | **기본 피처 가시성 변경(하위 호환 가시성 아님)**: 플랫 이름 목록에서 삭제 0건이나, `Cargo.toml`이 `default = []`(`research-gates`는 self dev-dependency 전용)이고 `vigilode`도 기본 피처로 의존하므로, 외부 기본 빌드에서 기존 `pub mod` 2개(`n01_frozen_source_bundle`, `n01_mass_action_client`)와 기존 `pub use` **187개 심볼**이 비공개/조건부화됨. 기존 `g3` 4블록 문자열 삭제 방식은 포맷팅이나 기존 `pub use` 블록 내 심볼 추가만으로 즉시 파손됨. |

---

## 5. 비파괴 이중 Epoch (Dual-Epoch) 전환 아키텍처

소유자의 명시적 승인이 있을 경우에만 아래 3단계 비파괴 아키텍처로 Epoch v2를 활성화할 것을 제안한다.

### (a) Epoch v1 불변 보존 원칙 (VR2-A 준수)
- `ppsw1_6b_contracts::g3_protected_sources_are_byte_identical`와 `ptsw2b_contracts::h2_protected_sources_are_byte_identical`의 원문·해시·allowlist를 **절대 덮어쓰기·`#[ignore]`·삭제·이름변경하지 않는다.**
- `legacy_blobs/`, `original_tests/`, `20261205_full_gate/reproductions/{09_repro_normal_ppsw1_6b,10_repro_normal_ptsw2b}.*`를 불변 역사 증거로 유지한다.
- Epoch v2 활성화 후에도 CI/릴리스 보고서에서 v1 결과를 `PASS`로 위조하지 않고 `HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_<OWNER_DECISION_ID>`로 분리 표기한다.

### (b) Epoch v2 명시적 매니페스트 및 AST/심볼-공개 가드
1. **`SELECTED_EPOCH_V2_BASELINE.json`** (승인 후 최종 컷오버 커밋에 인스턴스화):
   - 소유자 의사결정 ID(`OD-REL-EPOCH-V2-*`), 최종 커밋/트리 SHA, v1 계보 16개 파일의 SHA-1 blob/SHA-256, 그리고 **`472004029d` 이후 변경된 인접 `crates/**` 파일 전체(현재 `341a123922` 기준 28개 + 후속 승인 수정분)**를 함께 기록한다.
2. **`LIB_RS_SYMBOL_EXPORT_MANIFEST.json`** (취약한 4블록 문자열 삭제 대체):
   - `lib.rs`의 원본 SHA-256과 별도로, 정규화된 `(item_kind, visibility, canonical_path, cfg_predicate)` AST/심볼 목록을 고정한다.
   - `rustfmt` 줄바꿈이나 블록 정렬 변경에는 견고하면서도, 프로덕션 기본 공개 심볼의 의도치 않은 삭제·가시성 축소·무단 `#[cfg]` 게이팅은 즉시 차단한다.
   - 현재 `341a123922` 기준 실측 표면(`mod` 135개, `pub use` 1,065개, `research-gates` 게이팅 기존 모듈 20개/심볼 187개, 추가 `pub mod` 30개/심볼 95개)이 [EPOCH_MIGRATION_SPEC.json](EPOCH_MIGRATION_SPEC.json)에 사전 검증되어 있다.
3. **분리된 Epoch v2 검증기**: 기존 `g3`/`h2`를 대체하지 않고, 독립 읽기 전용 검증 스크립트(및 필요 시 `OPTIONAL_BASELINE_GUARD.patch`와 같은 별도 독립 테스트 타깃)로 활성 Epoch v2 무결성을 검사한다.

### (c) Epoch v2 활성화 전 5개 정량 승인 게이트
- **`G-E2-1` (명시적 소유자 의사결정)**: 의사결정 ID, 대상 커밋/트리 SHA, 비동등성 공개 수용이 기록된 승인서 확정.
- **`G-E2-2` (Provenance 및 전체 트리 델타 검증)**: `verify_source_baseline.py --scope provenance` 종료 코드 `0`, v1 아카이브 불변, `472004029d`→컷오버 커밋 간 `crates/**` 변경 파일 100% 목록화.
- **`G-E2-3` (6개 파일 네이티브 소비자·패리티 테스트 완결)**: 루트 코디네이터가 고정 환경(Rust `1.94.1`, `--locked`, `CARGO_NET_OFFLINE=true`, 단일 스레드)에서 4절 매트릭스의 21개 네이티브 테스트 바이너리 전원 통과(0 실패, 0 신규 무시) + `rodas5p_matrix_free_fast.rs` 생성자 할당/가중치 변화 수용 기록.
- **`G-E2-4` (`lib.rs` 피처 매트릭스 빌드 및 AST 심볼 매니페스트 검증)**: `--no-default-features`, `--features research-gates`, `--features retro-dictionary`, `--features polynomial-events`, `--all-features` 및 `vigilode --all-targets` 전원 컴파일 성공 + AST 매니페스트 0 불일치.
- **`G-E2-5` (릴리스/수치/G0 게이트 비혼동 조항)**: Epoch v2 활성화는 오직 `B4`의 소스-핀 정책 하위 항목만 해소하며, 동결된 MOL 수렴 실패 3건·커버리지 완결성(`B4`/`B5`)·Clippy 전 타깃 게이트·원래 `G0` 프로덕션 자격을 대체하거나 통과시키지 않음을 명시.

---

## 6. 소유자 의사결정 요청

| 선택지 | 내용 | VR2-A no-repin 준수 |
|---|---|---|
| **Option A (권고)** | **비파괴 이중 Epoch (Dual-Epoch) 아키텍처 승인**: `g3`/`h2`와 v1 FAIL을 불변 보존하고, 게이트 `G-E2-1`~`G-E2-5` 충족 후 별도 컷오버 커밋에서 `SELECTED_EPOCH_V2_BASELINE.json` + `LIB_RS_SYMBOL_EXPORT_MANIFEST.json`을 활성 소스 보호 기준으로 채택 | **준수** |
| **Option B** | **현행 `POLICY_HOLD` 유지**: Epoch v2 전환을 보류하고 `g3`/`h2` FAIL을 릴리스 차단 사유로 계속 유지 | **준수** |
| **Option C (금지)** | `g3`/`h2`의 내장 해시·allowlist를 무단 덮어쓰기하거나 `#[ignore]`·이름변경·삭제로 가짜 초록 CI 생성 | **위반 (거부)** |
