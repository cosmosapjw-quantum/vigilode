# 단일 보완 읽기 전용 독립 리뷰 기록 (`VIGILODE-OWNER-DECISIONS-20261206`)

- **리뷰 모드**: 단일 보완 읽기 전용 독립 서브에이전트 (`research`, conversation `912ba788-7fae-4ed0-92e9-e7a4e2d3382c`)
- **감사 대상**: Commit 1 (`dc938dd74c22eb995dab5eafa1d4df2baf833a08`, tree `52f6602bfc2bf36b6be1248f4a182635fe42528d`) + Commit 2 작업 트리 전체
- **초기 판정**: `CHANGES_REQUIRED` (차단 소견 1건 `BF-01`, Commit 1 `crates/**` 수학/코드 결함 **0건**)
- **단일 수정 패스 후 상태**: **`ALL_BLOCKING_FINDINGS_CLOSED_READY_FOR_COMMIT2_WITH_RELEASE_HOLD`**
- **공식 릴리스 권고**: **`HOLD`** (`0.3.0-exp.2`, `original_G0_achieved = false`, `production_default_changed = false`)

---

## 1. 차단 소견 및 단일 수정 패스 종결 (`BF-01`)

| ID | 대상 파일 | 내용 | 조치 및 종결 확인 |
|---|---|---|---|
| `BF-01` | `mol_v2_r2/MOL_V2_R2_RESULT.json` (L13, L18, L23) | 동결 `r=1` 실패 로그 3건의 파일명에서 `_contracts`가 누락됨 (`preserved_mol_{cartesian,reaction,sphere}.stdout.log` → 실제 디스크 파일은 `preserved_mol_{cartesian,reaction,sphere}_contracts.stdout.log`). | 3개 경로를 실제 파일명 및 `TRACEABILITY.json`과 일치하도록 수정 완료. Commit 1 (`dc938dd74c`) 및 `SELECTED_EPOCH_V2_BASELINE.json` 핀 해시 무변경 유지 확인. (**CLOSED**) |

---

## 2. 비차단 관찰 사항 (`NB-01`–`NB-04`)

1. **`NB-01` (`mol_v2_r2_same_error_bench.rs:656`, Gray-Scott `mf_fast_low_order_spd`)**: `r1` 타이밍 클로저 내부에서 `GrayScott4Sbp::new`가 생성되어(`4.866 ms` vs 5중대각 `4.497 ms`) Gray-Scott 가속비 상한(`10.58x`)이 소폭 과대평가되었음. 나머지 3개 Gray-Scott 경로(`7.89x–9.49x`)와 모든 Helmholtz/Allen-Cahn/Sphere 경로는 대칭임. Commit 1 `crates/**`를 변경하지 않고 `MOL_V2_R2_RESULT.json`과 `REPORT_KO.md`에 대칭 범위(`7.89x–9.49x`)와 주의사항을 투명 공시함.
2. **`NB-02` (`c1_secondary` 단독 로그)**: `c1_secondary_eigenvectors_are_exact_and_periodic_truncation_is_second_order` 통과(exit `0`)는 `task-209` 출력에서 검증되었으며 `verify_immutable_pins.py`가 `r=1` 연산자·테스트 60/60 바이트 일치를 확인함.
3. **`NB-03` (`epoch_v2_source_baseline_contracts.rs`)**: `lib.rs`에 대해 `canonical_items_sha256`와 함께 `raw_sha256`도 동시 검증하므로 Commit 2 시점에서 더 엄격함(의도된 설계로 수용).
4. **`NB-04` (Commit 2 시점 위생)**: Commit 2 `epoch_v2_source_baseline_contracts.rs`의 scoped Clippy 0건은 Step 6A에서 별도 실행 확인되었으며, 커밋 직전 로컬 Python 캐시(`.mypy_cache`/`__pycache__`)를 정리함.

---

## 3. 축별 독립 검증 요약

- **결정 1 (`OPT_IN_R2_SBP_FV4`)**: 완전 opt-in (`mol/mod.rs` `+4`줄), 기존 `r=1`/동결 실패 3건 보존, Dirichlet SBP `25/24, 23/24` 및 `[-55, 20; 20, -31]` 수학적 건전성, Sphere FV4 보존/NSD 증명 및 전이 링 `Y10` 회귀 정직 공시, 절단 3중대각 미사용, 0-alloc 및 `Serial == RayonParallel` 검증 확인 (`BF-01` 수정 후 완결).
- **결정 2 (`DUAL_EPOCH_V2`)**: Commit 1 내 컷오버 파일 0건 / Commit 2 내 기존 `crates/**` 변경 0건(엄격 2-커밋 분리), VR2-A no-repin(`g3`/`h2` 바이트 일치·`FAIL_PRESERVED`), `G-E2-1`–`G-E2-5` 5/5 PASS(`104` `crates/**` 델타, `22/22` 소비자 바이너리 `113` 테스트, `6/6` 빌드, 4/4 AST 대조군), `epoch_v2_source_baseline_contracts.rs` git-less 동작(`3/3 PASS`) 확인.
- **결정 3 (`PROFILED_SHARDED_COVERAGE`)**: `spatial_adjoint_contracts` `58/58` 독립 추출 전단사 일치 및 `PASS_58_OF_58_MEASUREMENT_SHARDED` (`331.996s`), `c5` `n=25..800` 원본 워크로드 보존·`outer_exit_zero` vs `solver_complete_ok` 분리·`n=800` 비전처리 MF 5개 arm `0/7 GMRES_EXHAUSTED` 불공정 비교 거부, 기존 원시 증거 무변경 확인.
- **공통 계약**: `verify_immutable_pins.py --mode commit2` **60/60** 일치, `COMMAND_INDEX.json` 12/12 해시 일치, `make_source_archive.py` 및 `verify_restored_execution.py` 완전성, 전체 문서 `HOLD` 자세 일관성 확인.
