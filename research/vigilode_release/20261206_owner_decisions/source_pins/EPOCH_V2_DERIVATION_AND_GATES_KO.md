# Dual-Epoch v2 소스-핀 전환 설계, 비동등성 공개 및 정량 승인 게이트 명세 (KO)

- **단위 / 소유자 의사결정 ID**: `VIGILODE-OWNER-DECISIONS-20261206` / `OD-REL-EPOCH-V2-20261206`
- **결정 일자 / 시간대**: 2026-12-06 (`Asia/Seoul`)
- **채택 옵션**: `DUAL_EPOCH_V2_OPTION_A` (비파괴 이중 Epoch 아키텍처, `G-E2-1`~`G-E2-5` 전원 통과 후 2-커밋 분리 컷오버)
- **출발 기준선**: `3673ed96608060fe81d0ee47099fdce1b22c72a5` (tree `e0c51dd68245306657f51ec5d752b83743cc860e`)
- **역사 계보 기준점**:
  - Epoch v1 최종 센티넬 커밋: `9daf78fdb5e76db0b5ecb522c0fef86b3027e01f` (tree `389efc2453948e75a65616b551bfe8a9384f567f`)
  - Full-Gate 입력 기준선: `472004029d72fbf2b9d6fd2f0ff73c1b5ec2ea7a` (tree `1015e5da26fd36482c3652116914604f81968de7`)
- **핵심 불변 선언**:
  - `vr2a_no_repin_preserved = true`, `legacy_g3_h2_modified = false`
  - `semantic_equivalence_claimed = false`, `cost_memory_api_equivalence_claimed = false`
  - `mol_r1_closed_by_epoch_v2 = false`, `coverage_closed_by_epoch_v2 = false`
  - `original_G0_achieved = false`, `g0_requalified = false`, `production_default_changed = false`, `official_tag_or_release_created = false`
  - `release_posture = HOLD`
- **관련 산출물**:
  - 소유자 결정서: [`OWNER_DECISION_G_E2_1.json`](OWNER_DECISION_G_E2_1.json)
  - `lib.rs` AST/심볼 추출·검증기: [`extract_lib_rs_ast_manifest.py`](extract_lib_rs_ast_manifest.py)
  - `G-E2-1`~`G-E2-5` 게이트 검증 및 컷오버 생성기: [`verify_epoch_v2_gates.py`](verify_epoch_v2_gates.py)
  - 생성자 할당/가중치 델타 네이티브 증인 테스트: [`crates/rodas5p-integrators/tests/epoch_v2_constructor_delta_contracts.rs`](../../../../crates/rodas5p-integrators/tests/epoch_v2_constructor_delta_contracts.rs)
  - 사전 분석 명세 참조: [`EPOCH_MIGRATION_SPEC.json`](../../20261206_blockers/source_pins/EPOCH_MIGRATION_SPEC.json), [`EPOCH_MIGRATION_PROPOSAL_KO.md`](../../20261206_blockers/source_pins/EPOCH_MIGRATION_PROPOSAL_KO.md)

---

## 1. Dual-Epoch v2 비파괴 아키텍처와 VR2-A No-Repin 준수

VigilODE의 해시 핀은 특정 **소스 표현(representation)**의 바이트 무결성을 식별할 뿐, 수학적·성능·메모리·API 동등성을 증명하지 않는다. 따라서 기존 Epoch v1 센티넬(`ppsw1_6b_contracts::g3_protected_sources_are_byte_identical`, `ptsw2b_contracts::h2_protected_sources_are_byte_identical`)이 `9daf78fdb` 이후 합법적으로 누적된 6개 파일의 변화에 대해 `FAIL`을 보고하는 것은 정상적인 역사적 기록이다.

본 `DUAL_EPOCH_V2_OPTION_A` 아키텍처는 **불변 역사 계보(Epoch v1)**와 **활성 소스 보호(Epoch v2)**를 물리적·정책적으로 분리한다.

1. **VR2-A No-Repin 완전 보존 (`docs/vigilode_vr2a_current_w_projection_20261129/PREREGISTRATION.md`)**:
   - `crates/rodas5p-integrators/tests/ppsw1_6b_contracts.rs` (`d4205e02...`, `79,012` bytes)와 `crates/rodas5p-integrators/tests/ptsw2b_contracts.rs` (`a1d6dc6d...`, `42,085` bytes)의 원문, 내장 SHA-256 다이제스트, 4-블록 `lib.rs` allowlist를 **단 1바이트도 수정·덮어쓰기·`#[ignore]`·`#[cfg]`·삭제·이름변경하지 않는다.**
   - `research/vigilode_release/20261206_frg/source_pins/{legacy_blobs,original_tests}/`와 동결된 2026-12-05 full-gate 재현 영수증(`09_repro_normal_ppsw1_6b.*`, `10_repro_normal_ptsw2b.*`)을 불변 증거로 보존한다.
   - 컷오버 완료 후에도 모든 릴리스·CI 보고서에서 Epoch v1(`g3`/`h2`) 결과를 절대 `PASS`로 위조하지 않고, **`HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206`**으로 명시 분리 표기한다.
2. **활성 Epoch v2 이중 계층 보호 (Commit 2에서 활성화)**:
   - **`SELECTED_EPOCH_V2_BASELINE.json`** (`vigilode.source-baseline.epoch-v2.v1`): Commit 1의 정확한 `selected_code_baseline_commit` 및 `selected_code_baseline_tree`, Epoch v1 계보 16개 파일 전체의 Git blob SHA-1 / SHA-256 / 바이트 수, 그리고 **`472004029d..Commit 1` 사이 변경된 `crates/**` 파일 100%**의 Git blob SHA-1 / SHA-256 / 바이트 수를 빠짐없이 고정한다.
   - **`LIB_RS_SYMBOL_EXPORT_MANIFEST.json`** (`vigilode.lib-rs-symbol-export-manifest.v1`): 취약한 4-블록 문자열 삭제를 대체하여 `crates/rodas5p-integrators/src/lib.rs`의 정규화된 AST 심볼-공개 표면을 고정한다.
   - **`crates/rodas5p-integrators/tests/epoch_v2_source_baseline_contracts.rs`**: `git` 서브프로세스 없이 `CARGO_MANIFEST_DIR` 상대 파일시스템에서 직접 16개 계보 파일 + 전체 `crates/**` 델타 파일 + `g3`/`h2` 원문/스냅샷 불변성 + 독립 순수 Rust `lib.rs` AST 파서를 검증하므로, **git 메타데이터가 없는 복원 소스 아카이브(git-less restored archive)에서도 동일하게 실행·통과**한다.

---

## 2. 변경 6개 파일의 명시적 비동등성 공개 및 생성자 증인

`OWNER_DECISION_G_E2_1.json`은 Epoch v1(`9daf78fdb`) 대비 변경된 6개 파일 각각에 대해 **의미적·비용·메모리·API 동등성을 주장하지 않음**을 명시 서명한다.

| # | 파일 경로 | 변화 분류 / 규모 | 명시적으로 수용·공개된 비동등성 |
|---:|---|---|---|
| 1 | `crates/rodas5p-integrators/src/sequential.rs` | `additive_observer_hook`<br>(`+90/-0`, 1커밋 `f95b3cdf9`) | v1과 바이트 불일치(`g3`/`h2` 최초 실패 지점). `sequential_matrix_free_step_with_inner_forcing_and_frg_observer` 공개 및 내부 단계 루프에 `Option<&mut NativeAttemptObserver>` 분기 추가. observer는 외부 수학 타깃과의 동등성을 인증하지 않음(`NativeTargetUnbound`). |
| 2 | `crates/rodas5p-integrators/src/problem.rs` | `crate_private_presence_accessor`<br>(`+4/-0`, 1커밋 `e229277da`) | `pub(crate) fn frg_has_model_epoch(&self) -> bool` 추가(`self.model_epoch.is_some()`만 검사, 외부 epoch 값 미관측). 기존 `model_epoch` 상단 doc comment가 `frg_has_model_epoch`에 부착됨. |
| 3 | `crates/rodas5p-integrators/src/integrate.rs` | `additive_trace_and_named_predicate`<br>(`+47/-3`, 1커밋 `e229277da`) | `sequential_matrix_free_adaptive_inner` 가시성이 `fn` → `pub(crate) fn`으로 확대. `trace = Some` 시 매 시도 `TraceState` 클론 힙/시간 비용 발생. 수락 판별식을 `frg_guard::actual_accepts`로 추출(단일 분기 일치와 미래 그리드 동등성은 엄격 분리). |
| 4 | `crates/rodas5p-core/src/norms.rs` | `in_place_buffer_api_refactor`<br>(`+26/-3`, 1커밋 `3e5034efc`) | `error_scale` 초기화가 `Vec::with_capacity`+`push`에서 `vec![0.0; n]`+인덱스 대입으로 변경. 추가된 `error_scale_into`는 루프 중 오버플로·비유한 오류 반환 시 출력 슬라이스 **부분 기록(partial write)**을 허용(부분 출력에 권위 부여 금지). |
| 5 | `crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs` | `substantial_multi_feature_evolution`<br>(`+2,424/-44`, 13커밋) | **대규모 실질 진화(opt-in이 모두 `None`/`0`이어도 setup/비용/메모리 동등성 거짓)**: (1) `Rodas5pMfFastWorkspace::new`가 `s == 8`일 때 무조건 `frg_eta_weights: [f64; 8]`을 `allocate_transpose_stage_tolerances`로 계산(`?` 오류 경로 포함); (2) `problem.supports_matrix_free_jvp()`이면 생성자에서 `linearize_matrix_free_into(0.0, &cached_y, &mut jvp_operator)`를 선행 호출(사용자 `jvp` 클로저 호출 0회이나 `Arc<JvpOperator>` + `Vec<f64>` 힙 할당 및 `next_operator_token()` 증가가 무조건 발생); (3) 24개 이상 필드 추가로 `size_of`, `Clone`, `krylov_workspace_bytes()` 변화; (4) `Stage0ProbeReceipt` 제공 시 `eval_rhs_into` 생략 분기 존재. |
| 6 | `crates/rodas5p-integrators/src/lib.rs` | `crate_root_module_and_cfg_surface_expansion`<br>(`+176/-16`, 55커밋) | **기본 피처 가시성 파괴적 변경**: 기존 무조건 모듈 **20개**(`pub mod` 2개: `n01_frozen_source_bundle`, `n01_mass_action_client`; 비공개 `mod` 18개) 및 기존 무조건 `pub use` 심볼 **187개**가 `#[cfg(feature = "research-gates")]` 뒤로 이동(SL-N6, `67b71bd21`). `Cargo.toml`이 `default = []`이고 `research-gates`는 self `[dev-dependencies]` 전용이며 `vigilode`도 기본 피처로 의존하므로, 외부 기본 빌드에서 해당 API는 비노출됨. 추가로 `pub mod` 30개(무조건 24, `retro-dictionary` 1, `polynomial-events` 5), 비공개 `mod w5_frozen` 1개, 무조건 `pub use` 95개가 추가됨. |

### `epoch_v2_constructor_delta_contracts.rs` 네이티브 증인 설계

`rodas5p_matrix_free_fast.rs`의 setup/메모리 비동등성이 절대 은폐되지 않도록, Commit 1에 독립 통합 테스트 [`crates/rodas5p-integrators/tests/epoch_v2_constructor_delta_contracts.rs`](../../../../crates/rodas5p-integrators/tests/epoch_v2_constructor_delta_contracts.rs)를 추가한다(`#[ignore]` 0건, `#[allow]` 0건, 스레드 로컬 `GlobalAlloc` 카운터).

1. **`constructor_delta_quantifies_eager_allocations_zero_jvp_calls_and_frg_weights`**:
   - 8D 행렬-자유 JVP `OdeProblem`에 `rhs`/`jvp` 호출 원자 카운터를 부착하고 `Rodas5pMfFastWorkspace::new` 실행 중 할당 횟수·바이트 및 연산자 토큰 증가량(`token_delta >= 2`)을 실측한다.
   - `rhs_calls == 0`, `jvp_calls == 0`임에도 `constructor_alloc_count > 0`임을 단언하고, `frg_current_w == None` 상태에서 계산된 `ws.frg_eta_weights()`가 `rodas5p_coefficients()` + `allocate_transpose_stage_tolerances(...)`의 독립 재계산과 IEEE-754 비트 일치함을 검증한다.
   - `std::mem::size_of::<Rodas5pMfFastWorkspace>()` 및 `ws.krylov_workspace_bytes()` 세부 항목을 `EPOCH_V2_CONSTRUCTOR_DELTA {...}` JSON(`setup_memory_equivalence_with_v1_claimed: false`)으로 출력한다.
2. **`prewarmed_shipped_hot_loop_zero_alloc_while_setup_nonzero`**:
   - 기본 `MfStageSolvePolicy::Shipped` + `KrylovWorkspaceOptions::ls_workspace()` 구성에서 setup 할당이 명시적으로 `> 0`임을 단언한 뒤, 2스텝 워밍업 후 5스텝 핫루프에서 **힙 할당 0회 / 0바이트**(`hot_loop_alloc_count == 0`, `hot_loop_alloc_bytes == 0`)와 실제 JVP 수행(`jvp_calls > 0`, `jacobian_builds == 0`)을 검증하고 JSON 증인을 출력한다.

---

## 3. `lib.rs` AST/심볼-공개 매니페스트 의미론 (`extract_lib_rs_ast_manifest.py`)

기존 `g3`의 4-블록 문자열 삭제는 `rustfmt` 줄바꿈이나 기존 `pub use` 블록 내 심볼 추가만으로 즉시 파손되었다. Epoch v2는 순수 Python(`extract_lib_rs_ast_manifest.py`) 및 독립 순수 Rust(`epoch_v2_source_baseline_contracts.rs`)의 **동일한 결정론적 어휘/구문 파서**를 사용한다.

1. **전처리 및 정규화 규칙**:
   - 문자열 리터럴(`"..."`)을 보존하면서 `//`, `///`, `//!` 행 주석과 중첩 가능한 `/* ... */` 블록 주석을 제거한다.
   - 크레이트 내부 속성 `#![...]`(예: `#![forbid(unsafe_code)]`)과 비-`cfg` 외부 속성(`#[expect(...)]`, `#[allow(...)]`, `#[cfg_attr(...)]`)은 항목 조건부 컴파일 술어에 포함하지 않는다.
   - 외부 `#[cfg(...)]` 속성은 문자열 밖의 공백을 정규화하여 `#[cfg(feature = "...")]` 형태로 표준화하며(복수 `#[cfg]` 존재 시 정렬·중복제거 후 `" && "` 결합), 지원되지 않는 최상위 구문이나 닫히지 않은 블록은 fail-closed 오류로 즉시 거부한다.
   - 중첩된 `pub use a::{b, c::{d, e}};` 트리를 재귀 평탄화하여 모든 항목을 `(item_kind, visibility, canonical_path, cfg_predicate)` 정규 튜플로 추출하고 결정론적으로 정렬한다.
   - 정규 다이제스트 `canonical_items_sha256`는 정렬된 각 항목의 `item_kind|visibility|canonical_path|cfg_predicate_or_NONE\n` UTF-8 바이트열의 SHA-256으로 정의하여 Python과 Rust 간 100% 비트 일치를 보장한다.
2. **현재 `3673ed966` 기준 `crates/rodas5p-integrators/src/lib.rs` 실측 검증 결과**:
   - `raw_sha256`: `cf722a1d8b3b8c70e50e84063c4d8590d2e194c15d7580476fc54e8a68e2c34f` (`39,899` bytes)
   - `canonical_items_sha256`: `ea191d53aba338ef38445e5d1e7eaa6c79dc2a82467fd160d23be64e1e041710`
   - `total_items`: `1,200` (`total_mods = 135` [`pub mod = 64`, 비공개 `mod = 71`], `total_pub_uses = 1,065`, `non_pub_uses = 0`)
   - `research-gates` 게이팅 표면: `research_gates_mods = 20` (`pub mod = 2`, 비공개 `mod = 18`), `research_gates_pub_uses = 187` (총 207항목) — `EPOCH_MIGRATION_SPEC.json`과 100% 일치.
3. **4종 자동 인메모리 대조군 (`--self-test` 및 Rust 단위 테스트 이중 탑재)**:
   - **양성 대조군 (`positive_whitespace_and_formatting_rewrap`)**: 주석 삽입, 공백/줄바꿈 재정렬, `#[cfg(  feature =  "research-gates"  )]` 공백 변형 후 `raw_sha256`은 변하지만 AST diff 0건·`canonical_items_sha256` 일치(`PASS`).
   - **음성 대조군 1 (`negative_delete_public_pub_use_symbol`)**: `integrate::integrate_adaptive` 삭제 → `FAIL` 감지.
   - **음성 대조군 2 (`negative_downgrade_pub_mod_to_private_mod`)**: `pub mod mol;` → `mod mol;` 강등 → `FAIL` 감지.
   - **음성 대조군 3 (`negative_add_undocumented_research_gates_cfg`)**: 무조건 `pub mod mol;` 상단에 무단 `#[cfg(feature = "research-gates")]` 추가 → `FAIL` 감지.

---

## 4. 2-커밋 분리 컷오버 프로토콜 및 `G-E2-1`~`G-E2-5` 검증 설계

`verify_epoch_v2_gates.py`는 다음 두 단계를 fail-closed로 강제한다.

### 4.1 2-커밋 분리 규칙

1. **Commit 1 (`CODE_AND_GATES_BASELINE_COMMIT`)**:
   - Lane 1/2/3 코드·테스트(`epoch_v2_constructor_delta_contracts.rs` 포함), `OWNER_DECISION_G_E2_1.json`, `extract_lib_rs_ast_manifest.py`, `verify_epoch_v2_gates.py`를 포함한다.
   - **금지 항목**: Commit 1 트리에는 아직 `SELECTED_EPOCH_V2_BASELINE.json`, `LIB_RS_SYMBOL_EXPORT_MANIFEST.json`, `crates/rodas5p-integrators/tests/epoch_v2_source_baseline_contracts.rs`가 존재해서는 안 된다(발견 시 `G-E2-1` 즉시 `FAIL`).
   - 루트 코디네이터가 고정 환경(`rustc/cargo 1.94.1`, `--locked`, `CARGO_NET_OFFLINE=true`, `RUST_TEST_THREADS=1`, `RAYON_NUM_THREADS=1`)에서 모든 네이티브 게이트를 Commit 1에 대해 실행하고 `--verify-precutover`를 통과한다.
2. **Commit 2 (`EPOCH_V2_CUTOVER_COMMIT`)**:
   - `git rev-parse HEAD == Commit 1 SHA`, clean worktree(`git status --porcelain == ""`), 그리고 실시간 `--verify-precutover` 5/5 `PASS`가 모두 성립할 때만 `--materialize-cutover`가 실행된다.
   - 컷오버 생성물이 `selected_code_baseline_commit = Commit 1 SHA`와 `selected_code_baseline_tree = Commit 1 tree`를 고정하므로, Commit 2의 자기 해시 순환 없이 git-less 복원 아카이브에서도 100% 재현 검증이 성립한다.

### 4.2 5개 정량 승인 게이트 (`G-E2-1`~`G-E2-5`)

| 게이트 | 검증 항목 | Fail-Closed 합격 기준 |
|---|---|---|
| **`G-E2-1`** | 소유자 의사결정 및 비동등성 서명 | Commit 1에 `OWNER_DECISION_G_E2_1.json` 존재, `OD-REL-EPOCH-V2-20261206` / `DUAL_EPOCH_V2_OPTION_A`, 6개 변경 파일 비동등성 모두 `acknowledged: true`, Commit 1 내 컷오버 산출물 0건 |
| **`G-E2-2`** | Provenance 및 전체 `crates/**` 델타 목록화 | `verify_source_baseline.py --scope provenance` exit `0`(`provenance_checks_satisfied=true`, `legacy_gate_status=FAIL_PRESERVED`), `9daf78fdb -> 472004029d -> Commit 1` 선형 조상 확인, 16개 Epoch v1 계보 파일 및 `g3`/`h2` 원문·스냅샷 100% 바이트 일치, `git diff --name-status --no-renames 472004029d..Commit 1 -- crates/` 100% 목록화(16개 파일과 겹침 0건) |
| **`G-E2-3`** | 22개 네이티브 소비자·패리티 테스트 완결 | `rodas5p-core` 2종(`core_contracts`, `allocation_contracts`) + `rodas5p-integrators` 20종(기존 19종 + `epoch_v2_constructor_delta_contracts`, `-- --nocapture`) **22/22 exit `0`**, `failed == 0`, `filtered_out == 0`, **신규 `#[ignore]` 0건**(`sp01_dupfix_adoption`의 사전 존재 1건만 허용), `EPOCH_V2_CONSTRUCTOR_DELTA` 2개 페이로드 검증 |
| **`G-E2-4`** | `lib.rs` 피처 매트릭스 빌드 및 AST 대조군 | `rodas5p-integrators` 5개 조합(`--no-default-features`, `--features research-gates`, `--features retro-dictionary`, `--features polynomial-events`, `--all-features`) + `vigilode --all-targets` **6/6 exit `0`** (`--locked`), `extract_lib_rs_ast_manifest.py --self-test` 4/4 대조군 `PASS` 및 Commit 1 `lib.rs` 실시간 파싱 일치(`135` mods, `1,065` pub use, `20`/`187` `research-gates`) |
| **`G-E2-5`** | 엄격 비혼동(Non-Conflation) 조항 | `semantic_equivalence_claimed=false`, `cost_memory_api_equivalence_claimed=false`, `mol_r1_closed_by_epoch_v2=false`, `coverage_closed_by_epoch_v2=false`, `original_G0_achieved=false`, `g0_requalified=false`, `production_default_changed=false`, `vr2a_no_repin_preserved=true`, `legacy_g3_h2_modified=false` 전원 검증 |

---

## 5. 실행 영수증 및 컷오버 확정 기록

> 아래 표는 루트 코디네이터가 Commit 1(`CODE_AND_GATES_BASELINE_COMMIT`)에 대해 5개 게이트(`G-E2-1`~`G-E2-5`)를 모두 통과한 뒤 Commit 2(`EPOCH_V2_CUTOVER_COMMIT`) 컷오버 산출물을 생성·검증한 확정 결과이다. Commit 2 자체의 최종 커밋/트리 SHA와 git-less 복원 아카이브 실행 영수증은 자기-해시 순환을 피하기 위해 외부 권위 파일(`/home/cosmosapjw/vigilode-preserved/20261206-owner-decisions/PUBLISHED_CLOSEOUT.json`)에 기록된다.

| 항목 | 상태 / 확정 값 |
|---|---|
| Commit 1 (`CODE_AND_GATES_BASELINE_COMMIT`) SHA / Tree | `dc938dd74c22eb995dab5eafa1d4df2baf833a08` / `52f6602bfc2bf36b6be1248f4a182635fe42528d` |
| `G-E2-1` (Owner Decision & 2-Commit Separation) | **`PASS`** (`OD-REL-EPOCH-V2-20261206`, 6/6 변경 파일 비동등성 승인, Commit 1 내 컷오버 파일 0건) |
| `G-E2-2` (`PROVENANCE_VERIFY.json` & `crates/**` Delta Count) | **`PASS`** (`PROVENANCE_VERIFY.json` exit `0`, 16/16 Epoch v1 계보 파일 바이트 일치, `g3`/`h2` 원문·스냅샷 일치 및 exit `101` `FAIL_PRESERVED`, `472004029d..Commit 1` `crates/**` 델타 **`104`건** 전수 목록화, 겹침 `0`건) |
| `G-E2-3` (22/22 Consumer Binaries + `EPOCH_V2_CONSTRUCTOR_DELTA`) | **`PASS`** (`22/22` 네이티브 소비자 테스트 바이너리 exit `0`, 총 `113` 통과 / `0` 실패 / `0` 신규 `#[ignore]`, `EPOCH_V2_CONSTRUCTOR_DELTA` 2페이로드 검증) |
| `G-E2-4` (6/6 Feature-Matrix/Downstream Builds + AST Self-Test) | **`PASS`** (`6/6` 빌드 exit `0`, `extract_lib_rs_ast_manifest.py --self-test` 4/4 대조군 통과, `lib.rs` `135` mods / `1,065` `pub use` / `20`+`187` `research-gates` 일치) |
| `G-E2-5` (Strict Non-Conflation Clause) | **`PASS`** (`semantic_equivalence_claimed=false`, `cost_memory_api_equivalence_claimed=false`, `mol_r1_closed_by_epoch_v2=false`, `coverage_closed_by_epoch_v2=false`, `original_G0_achieved=false`, `production_default_changed=false`, `vr2a_no_repin_preserved=true`, `legacy_g3_h2_modified=false`) |
| `G_E2_PRECUTOVER_SUMMARY.json` SHA-256 | `62c8d88b2f0eab5b66376e51335abdc5dc0a16b64a9e57430e254d0c7c2346f2` (`57,786` bytes, `overall_status = PASS`) |
| `SELECTED_EPOCH_V2_BASELINE.json` SHA-256 | `810168f3eda61902f3250d37918838e24892f5835f090551b1a415efdc0d73b6` (`50,302` bytes) |
| `LIB_RS_SYMBOL_EXPORT_MANIFEST.json` SHA-256 | `2771df43f1524481963c34e293fa2cc905042da21d5a35a3fcc3a54b1a0f9444` (`211,572` bytes) |
| Commit 2 (`EPOCH_V2_CUTOVER_COMMIT`) SHA / Tree | 외부 권위 영수증 `PUBLISHED_CLOSEOUT.json`에 기록 (부모 커밋 `HEAD^ == dc938dd74c22eb995dab5eafa1d4df2baf833a08`) |
| `epoch_v2_source_baseline_contracts` Native Test | **`3/3 PASS`** (`0.12s` in worktree, `epoch_v2_source_baseline_contracts.stdout.log`, scoped Clippy 0건; git-less 아카이브 복원 실행은 `PUBLISHED_CLOSEOUT.json`에서 검증) |
| Legacy `g3`/`h2` Post-Cutover Reporting Status | `HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206` |
| Measured `Rodas5pMfFastWorkspace` Inline Size / Setup Allocs / Hot-Loop Allocs | inline `5,848` bytes; `new()` `292` allocs / `22,698` bytes (`0` `rhs`/`jvp` calls, token delta `2`, `frg_eta_weights = [1.0, 2.5, ..., 2.5]`); prewarmed 5-step shipped hot loop **`0` allocs / `0` bytes** (`setup_alloc_count = 37`, `warmup_alloc_count = 32`, `setup_memory_equivalence_with_v1_claimed = false`) |
