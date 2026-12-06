# VigilODE 0.3.0-exp.2 소유자 의사결정 유한 릴리스 준비 단위 종합 보고서 (`VIGILODE-OWNER-DECISIONS-20261206`)

- **작성일 / 시간대**: 2026-12-06 (`Asia/Seoul`)
- **출발 기준선**: `3673ed96608060fe81d0ee47099fdce1b22c72a5` (tree `e0c51dd68245306657f51ec5d752b83743cc860e`, branch `research/vigilode-release-blockers-20261206`)
- **실행 브랜치**: `research/vigilode-owner-decisions-20261206`
- **2-커밋 분리 구조**:
  - **Commit 1 (`CODE_AND_GATES_BASELINE_COMMIT`)**: `dc938dd74c22eb995dab5eafa1d4df2baf833a08` (tree `52f6602bfc2bf36b6be1248f4a182635fe42528d`)
  - **Commit 2 (`EPOCH_V2_CUTOVER_COMMIT`)**: 최종 커밋/트리 SHA, 완전 소스 아카이브 SHA-256, git-less 복원 실행 영수증 및 원격 readback은 외부 권위 영수증 `/home/cosmosapjw/vigilode-preserved/20261206-owner-decisions/PUBLISHED_CLOSEOUT.json` 에 기록됨 (`HEAD^ == dc938dd74c22eb995dab5eafa1d4df2baf833a08`).
- **패키지 / 공식 릴리스 상태**: `0.3.0-exp.2` / **`HOLD`** (`original_G0_achieved = false`, `production_default_changed = false`, `official_tag_or_release_created = false`, `no_wave07 = true`, `performance_authority = "diagnostic_only"`).

---

## 1. 결정 1 (`OPT_IN_R2_SBP_FV4`): Opt-In 반경-2 (`r=2`) 공간 연산자 및 선형해법 인프라

- **구현 위치**: `crates/rodas5p-integrators/src/mol/v2_r2/` (`cartesian_sbp4.rs`, `reaction_sbp4.rs`, `sphere_fv4.rs`, `certifier_nsd.rs`, `line_penta.rs`, `weighted_cg.rs`), `crates/rodas5p-integrators/src/mol/mod.rs` (`+4`줄 opt-in 노출 전용), `tests/mol_v2_r2_contracts.rs`, `crates/vigilode/examples/mol_v2_r2_same_error_bench.rs`.
- **보존 확인**: 기존 `r=1` 연산자·`c1_secondary_eigenvectors_are_exact_and_periodic_truncation_is_second_order` (`1/1 PASS`)·동결 `r=1` MOL 테스트 3종(`mol_cartesian`, `mol_reaction`, `mol_sphere` exit `101` `FAIL_PRESERVED`) 100% 원형 보존.
- **네이티브 계약 테스트 (`mol_v2_r2_contracts`)**: **13/13 PASS** (`16.93s`)
  - Cartesian 4차 SBP 헬름홀츠 `11/11` (`min_order = 2.5127 >= 2.5`, 3D 비등방 `[P,N,D]` `3.132, 2.561`).
  - Reaction-Diffusion 4차 SBP `5/5` (`min_order = 2.4964 >= 2.49`, Gray-Scott 3D `2.496, 3.564`).
  - Sphere FV4 대역 `[\pi/6, 5\pi/6]` `5/5` (`min_band_order = 3.4949`), `Y11` 극점 `[0.9805, 0.9952, 0.9988]`.
  - 질량 보존 최대 결함 `3.01e-18 <= 1e-12`, JVP/CSC/FD/패턴/대역폭/가중치 일치.
  - 구조 기반 가중 NSD 인증기 (`certify_weighted_self_adjoint_nsd`) 양·음성 대조군 통과.
  - `DirichletZero` `N < 4`: 기본 `RefuseUnsupported` 거부 + 명시적 `FallbackUniformWPoly` (`SpatialOrder::Second` 공시).
  - 5중대각(비주기 + 주기 Bordered-2 Schur) 1-step 정확 역연산(`m in {2..8, 64}`), 저차 $W$-SPD 전처리기 엄밀 양정치성 vs 절단 3중대각 부정치성 입증(절단 3중대각 미사용).
  - $W$-가중 CG `2D [D,D]` 반복비 `1.165` (이론 `1.155`) vs 유클리드 CG 붕괴 입증.
  - 실제 ODE 소비자(`Rodas5pMfFastWorkspace` + `MolLineStagePreconditioner`): 구면 선형반복 `965 -> 293/303`, 데카르트 2D `682 -> 330/334`.
  - `Serial == RayonParallel` IEEE-754 비트 일치 및 핫 루프 **힙 할당 0회** 검증.
- **동일 오차 전체 비용 (`SAME_ERROR_BENCH.json`, `--profile measurement`, `17.85s`)**:
  - 3D 비등방 `[P,N,D]` 헬름홀츠: 동일 오차 목표에서 미지수 **`18.96x` 감소**, 벽시간 **`42.95x–50.47x` 가속**.
  - 2D Allen-Cahn / Gray-Scott IVP: 4개 실행 경로에서 Allen-Cahn **`7.54x–11.50x`**, Gray-Scott 대칭 3경로 **`7.89x–9.49x`** (`mf_fast_low_order_spd` `10.58x`는 독립 리뷰 `NB-01`에서 지적된 r1 타이밍 클로저 내 `GrayScott4Sbp::new` 포함 효과로 소폭 상향됨을 투명 공시).
  - Sphere 다중조화 확산 IVP (`16x32` vs `32x64`): 대역 오차 `3.5x` 감소 및 **`4.90x–43.23x` 가속**이나, 전이 링 1–2로 인해 zonal 전역 $L^2_W$ 오차는 `1.13e-3` vs `3.23e-4`로 트레이드오프 존재(`SPHERE_TRANSITION_RING_IMPACT.json`에서 정량 분석: 비zonal `Y11/Y21`은 PDE 전역 $L^2_W$ `3.65–4.00`차로 `r=1` 대비 `>100x` 우수, zonal `Y10/Y20`은 PDE 역연산자 평활화로 `~2.06`차까지 회복되나 `Y10` `nt=128`에서 `1.96e-5` vs `1.25e-5`로 잔여 한계 명시 공시).
- 상세 문서: [`mol_v2_r2/DERIVATION_AND_SPEC_KO.md`](mol_v2_r2/DERIVATION_AND_SPEC_KO.md), [`mol_v2_r2/MOL_V2_R2_RESULT.json`](mol_v2_r2/MOL_V2_R2_RESULT.json).

---

## 2. 결정 2 (`DUAL_EPOCH_V2`): 비파괴 이중 Epoch Option A 및 2-커밋 컷오버

- **VR2-A 및 역사적 핀 보존**: `ppsw1_6b_contracts.rs` (`g3`) 및 `ptsw2b_contracts.rs` (`h2`) 바이트 변경 `0`, `#[ignore]`·삭제·이름변경 `0`, Commit 1 기준 `g3`/`h2` 모두 exit `101` (`FAIL_PRESERVED`) 확인, 컷오버 후 보고 상태는 `HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206`로 명시 분리.
- **Commit 1 (`dc938dd74c`) 5/5 사전 게이트 통과 (`G_E2_PRECUTOVER_SUMMARY.json`, `overall_status = PASS`)**:
  - **`G-E2-1` PASS**: `OWNER_DECISION_G_E2_1.json` (`OD-REL-EPOCH-V2-20261206`), 변경 6개 파일 비동등성 승인(`semantic_equivalence_claimed=false`, `cost_memory_api_equivalence_claimed=false`), Commit 1 내 컷오버 파일 0건.
  - **`G-E2-2` PASS**: `verify_source_baseline.py --scope provenance` exit `0`, 16/16 Epoch v1 계보 파일 바이트 일치, `472004029d..Commit 1` `crates/**` 델타 **`104`건** 전수 목록화(16개 파일과 겹침 `0`).
  - **`G-E2-3` PASS**: 지정 네이티브 소비자 테스트 **22/22 바이너리 통과** (`113`개 테스트 통과, `0` 실패, `0` 신규 `#[ignore]`) 및 `epoch_v2_constructor_delta_contracts` 증인 확인(`Rodas5pMfFastWorkspace` inline `5,848` B, `new()` `292` allocs / `22,698` B / `0` `rhs`/`jvp` calls, prewarmed 5-step hot loop `0` allocs).
  - **`G-E2-4` PASS**: `rodas5p-integrators` 5개 피처 조합 + `vigilode --all-targets` **6/6 빌드 통과**, `lib.rs` AST 매니페스트 self-test **4/4 대조군 통과** (`135` mods [`64` pub, `71` private], `1,065` `pub use`, `20`/`187` `research-gates`).
  - **`G-E2-5` PASS**: 엄격 비혼동 조항(Epoch v2 성공 ≠ MOL/coverage/G0/동등성) 전원 검증.
- **Commit 2 컷오버 활성화**: clean `HEAD == Commit 1`에서 `--materialize-cutover` 실행으로 `SELECTED_EPOCH_V2_BASELINE.json`, `LIB_RS_SYMBOL_EXPORT_MANIFEST.json`, `crates/rodas5p-integrators/tests/epoch_v2_source_baseline_contracts.rs` 생성. `epoch_v2_source_baseline_contracts` **`3/3 PASS`** (`0.12s`, git-less 파일시스템 직접 검증, scoped Clippy 0건).
- 상세 문서: [`source_pins/EPOCH_V2_DERIVATION_AND_GATES_KO.md`](source_pins/EPOCH_V2_DERIVATION_AND_GATES_KO.md).

---

## 3. 결정 3 (`PROFILED_SHARDED_COVERAGE`): Measurement 프로파일 분할 커버리지 실측

- **원래 워크로드·수치 기준·기존 원시 증거 100% 보존**.
- **`spatial_adjoint_contracts` 58/58 분할 (`SPATIAL_58_SHARDED_RESULT.json`)**:
  - `--list --format terse` 전단사 검증 통과 (`58 == 58`, 누락 `0`, 중복 `0`).
  - **`PASS_58_OF_58_MEASUREMENT_SHARDED`**: **58/58 PASS**, `0` 실패, `0` 타임아웃, `0` 미완료, 총 벽시간 **`331.996s`** (`5m 32s`, 90분 예산의 `6.15%`, 최장 `embedded_goal_actual_portfolio` `110.856s` 및 `density_pool_actual_portfolio` `99.942s` — 300s 상한 내 통과).
- **`c5_measured_crossover_paired_interleaved` `n=25..800` 분할 (`C5_SHARDED_RESULT.json`)**:
  - 전 6차원 프로토콜 완료 (`total_wall = 2214.956s` = `36m 55s`, 크래시/워치독/타임아웃/예산소진 **`0`건**, `all_dimensions_outer_exit_zero = true`).
  - **`n = 25, 50, 100, 200, 400`**: 6/6 arm 전원 `7/7 COMPLETE_OK` (`PROTOCOL_COMPLETE_ALL_ARMS_OK`), 모든 차원에서 `dense`가 완주 승자 (`mf_independent_r10_par6` 최대 근접 `0.922x` at `n=200`, `0.612x` at `n=400`).
  - **`n = 800`**: **`PROTOCOL_COMPLETE_WITH_SOLVER_FAILURES`** (`all_dimensions_solver_complete_ok = false`) — `dense`는 `7/7 COMPLETE_OK` (`19.5865s`)인 반면, 비전처리 matrix-free 5개 arm 전원이 **`0/7` (`9/9 GMRES_EXHAUSTED`)** (`mf_ind_*` `t=0.4548`, `mf_ind_r10_*` `t=0.4783`, `mf_block` `t=0.0461` `"block GMRES exhausted 600 search directions"`).
  - 불완전 궤적(`~8.0s` 실패)과 `dense` 완주(`19.59s`) 간 허위 가속비(`2.45x`) 비교를 전면 거부(`valid_speedup_vs_dense = null`).
- 상세 문서: [`coverage_sharded/COVERAGE_DERIVATION_AND_REPORT_KO.md`](coverage_sharded/COVERAGE_DERIVATION_AND_REPORT_KO.md).

---

## 4. 통합 1차 게이트 재검증, 보완 리뷰 및 릴리스 판정

- **영향 1차 게이트 재검증 (`native/COMMAND_INDEX.json`)**: **12/12 PASS** (`rustfmt` 4패키지, `clippy -p vigilode -p rodas5p-core --all-targets -D warnings`, 신규 `rodas5p-integrators` 소스/테스트 scoped Clippy 0건, `RUSTDOCFLAGS="-D warnings" cargo doc` 및 `--doc` 테스트 `vigilode + vigilode-coupled`, 신규 `mol/v2_r2/*` scoped rustdoc 0건, `polynomial-events`, `vigilode-bench` 58/58, `check_ignored_tests_in_ci.py` 176/176, `merged_hook` negative control exit `101`, `verify_immutable_pins.py` **60/60** 일치).
- **단일 보완 읽기 전용 독립 리뷰**: 초기 판정 `CHANGES_REQUIRED` (차단 소견 1건 `BF-01`: `MOL_V2_R2_RESULT.json`의 동결 실패 로그 파일명 오타 3건, Commit 1 `crates/**` 결함 0건) → 단일 수정 패스로 `BF-01` 종결 및 `NB-01`–`NB-04` 투명 공시 완료 (`ALL_BLOCKING_FINDINGS_CLOSED_READY_FOR_COMMIT2_WITH_RELEASE_HOLD`, 공식 릴리스 권고 `HOLD`; [`review/REVIEW_RESULT.json`](review/REVIEW_RESULT.json) / [`review/REVIEW_KO.md`](review/REVIEW_KO.md)).
- **최종 판정**: 공식 릴리스 **`HOLD`** 유지 (`0.3.0-exp.2`), 기본 솔버 승격 금지, `wave07` 미개설, Phase A 외측 구간폭 검증 최적화는 단위 종료 후 별도 연구 후보로 보존.
