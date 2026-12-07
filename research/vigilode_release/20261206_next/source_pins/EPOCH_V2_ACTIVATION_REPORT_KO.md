# Decision 2 (`DUAL_EPOCH_V2`) 활성화 보고서 (`OD-REL-EPOCH-V2-20261206`)

- **소유자 결정 ID**: `OD-REL-EPOCH-V2-20261206` (`OPTION_A_DUAL_EPOCH_NON_DESTRUCTIVE`)
- **Commit 1 (`CODE_AND_GATES_BASELINE_COMMIT`)**: `14076722cf34d64c6cac9eed73f57d85969fa6b4` (tree `5fced5d52e30324c943f11853e706ec14bc50505`)
- **Commit 2 (`EPOCH_V2_CUTOVER_COMMIT`)**: Commit 1에서 5개 게이트(`G-E2-1..G-E2-5`) 전수 통과 확인 뒤 별도 커밋으로 활성화 (`crates/**/src/**` 변경 `0`바이트).

---

## 1. 5개 사전 게이트 검증 결과 (`GATES_E2_VERIFICATION_RESULT.json`)

| Gate | 상태 | 핵심 검증 내용 |
|---|---|---|
| `G-E2-1` | **PASS** | `OWNER_DECISION_DUAL_EPOCH_V2.json`이 Commit 1에 커밋 및 디스크 일치; `rodas5p_matrix_free_fast.rs` 및 `lib.rs` 비동등성(`equivalence_with_v1_claimed: false`) 명시 인정 |
| `G-E2-2` | **PASS** | `verify_source_baseline.py --scope provenance` 통과(`exit 0`), `472004029d` 대비 core 16개 lineage 파일 drift `0/16`, `crates/**` 인접 변경 `103`개 전수 열거(SHA-1/SHA-256), `g3`/`h2` 원본 및 historical v1 `exit 101` 영수증 보존, Commit 1 시점 `epoch_v2_source_baseline_contracts.rs` 부재(2-커밋 분리) 확인 |
| `G-E2-3` | **PASS** | 지정 native 소비자·패리티 테스트 **`21/21` PASS** (`111`개 개별 테스트 통과, `0` 실패, `0` filtered out, 신규 `#[ignore]` `0` — `472004029d` 기존 `sp01_dupfix_adoption::export_runs` 1건만 유지) + `G_E2_3_CONSTRUCTOR_WITNESS.receipt.json` 통과 |
| `G-E2-4` | **PASS** | `rodas5p-integrators` feature matrix **`5/5`** (`--no-default-features`, `research-gates`, `retro-dictionary`, `polynomial-events`, `--all-features`) + `vigilode --all-targets` **`6/6` PASS**; `extract_and_verify_lib_rs_ast.py --self-test` **`6/6` PASS** (`135` mods: `64` `pub mod` / `71` private `mod`, `1065` `pub use`, `canonical_tuples_sha256 = 08d63a7aeb0db1f81786e5c7024de642ec708072a881dff363b9e1d964c94ee0`) |
| `G-E2-5` | **PASS** | VR2-A no-repin 보호 유지(`vr2a_no_repin_preserved: true`) 및 엄격 비혼동 조항 확인 |

---

## 2. Commit 2 생성 산출물 및 네이티브 계약 검증

- `research/vigilode_release/20261206_next/source_pins/LIB_RS_SYMBOL_EXPORT_MANIFEST.json` (`142,812 B`, `sha256 = 311e9c2c...`)
- `research/vigilode_release/20261206_next/source_pins/SELECTED_EPOCH_V2_BASELINE.json` (`44,086 B`, `sha256 = c7fd8f9b...`, core `16` + 인접 crate 파일 `103` 고정)
- `crates/rodas5p-integrators/tests/epoch_v2_source_baseline_contracts.rs` (`#![forbid(unsafe_code)]`, `#[allow]` `0`건, git-less 복원 아카이브 호환)
- 실행 결과 (`source_pins/logs/epoch_v2_source_baseline_contracts.receipt.json`): **`3 passed; 0 failed; 0 ignored`** (`0.10s`, `fmt` 및 Clippy 0경고).

---

## 3. 비파괴·비동등성·비혼동 경계

1. **구 Epoch v1 보호 계약 무변경 보존**: `crates/rodas5p-integrators/tests/ppsw1_6b_contracts.rs` (`d4205e02...`) 및 `ptsw2b_contracts.rs` (`a1d6dc6d...`)는 덮어쓰기·무시(`#[ignore]`)·개명·삭제 없이 바이트 그대로 보존되며, 보고 상태는 `HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD-REL-EPOCH-V2-20261206`이다.
2. **비동등성 인정**: Epoch v1과 Epoch v2 사이의 비용·메모리·생성자 할당(`rodas5p_matrix_free_fast.rs`) 및 기본 공개 API 가시성(`lib.rs` `research-gates` 187심볼) 동등성을 주장하지 않는다.
3. **비혼동**: Epoch v2 활성화는 frozen MOL v1 계약 통과, 전체 워크스페이스 coverage 완료, 원 `G0` 달성, 또는 공식 릴리즈 승인을 의미하지 않는다.
