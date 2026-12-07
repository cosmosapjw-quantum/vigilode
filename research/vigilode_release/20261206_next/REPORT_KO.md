# `VIGILODE-REL-NEXT-20261206` 유한 릴리즈 준비 단위 최종 보고서

- **기준 저장소 / 브랜치**: `cosmosapjw-quantum/vigilode` / `research/vigilode-release-next-20261206`
- **출발 기준선**: `3673ed96608060fe81d0ee47099fdce1b22c72a5` (tree `e0c51dd68245306657f51ec5d752b83743cc860e`)
- **Commit 1 (`CODE_AND_GATES_BASELINE_COMMIT`)**: `14076722cf34d64c6cac9eed73f57d85969fa6b4` (tree `5fced5d52e30324c943f11853e706ec14bc50505`)
- **Commit 2 (`EPOCH_V2_CUTOVER_COMMIT`)**: 외부 closeout 정본 `/home/cosmosapjw/vigilode-preserved/20261206-release-next/PUBLISHED_CLOSEOUT.json` 참조 (자기참조 SHA 배제)
- **패키지 / 공식 릴리즈 판정**: `0.3.0-exp.2` / **`HOLD`** (`original_G0_achieved = false`, `production_default_changed = false`, `official_tag_or_release_created = false`, `no_wave07 = true`)

---

## 1. 세 소유자 결정 실행 요약

### 결정 1 — `OPT_IN_R2_SBP_FV4` (MOL Option A): **PASS (Opt-in Native 검증 완료)**
- **구현**: `crates/rodas5p-integrators/src/mol/v2_r2/` (`CartesianLaplacian4Sbp`, `GrayScott4Sbp`, `Brusselator4Sbp`, `AllenCahn4Sbp`, `SineGordon4Sbp`, `SphereLaplacian4Fv`, 구조 기반 NSD 인증기 3종, 비주기/주기 `(m-2)+2` Schur `LinePentadiagonalPreconditioner`, 보존적 $r=1$ `LineLowOrderSpdPreconditioner`, `StagePreconditioner` 어댑터 2종, 재사용 0-할당 `WeightedCgWorkspace`).
- **기존 보존**: 기존 `r=1` 연산자(`mol/{cartesian,reaction,sphere,advection,line}.rs`), `c1_secondary`, frozen MOL 실패 테스트 및 `crates/rodas5p-integrators/src/lib.rs` 무변경(`52/52` 불변 핀 일치). 부정부호 삼중대각 truncation 배제. Dirichlet $N < 4$는 기본 거부(`RefuseUnsupported`), opt-in fallback 시 `SpatialOrder::Second` 및 `FallbackDirichletUniformWPolyNlt4` 공개.
- **Native 계약 (`mol_v2_r2_contracts`, 9/9 PASS, `18.30s`)**:
  - `c1` 11/11 (`min_order = 2.513`), `c7` 5/5 (`min_order = 2.496`), `c2` 5/5 중위도 band `3.899–4.000` 및 `t=0.2` 질량 오차 `1.41e-16`.
  - 핫루프 힙 할당 `0`건/`0`바이트, `Serial`↔`RayonParallel` 비트 동일성 `true` (`6`스레드 가속 3D `3.74x`, Sphere `1.75x`), 실소비자 `Rodas5pMfFastWorkspace` 3종 검증 완료.
- **동일 PDE 오차 전체 비용 및 솔직한 한계 (`SAME_ERROR_COST_RESULT.json`, `MOL_V2_R2_REPORT_KO.md`)**:
  - 2D Helmholtz (`[P, D]`): `r2 32×32`가 `r1 128×128` 대비 **오차 `3.53x` 감소, DOF `16x` 절감, wall-clock `72.66x` 단축**.
  - 2D 이방성 열방정식: `r2 24×24`가 `r1 64×64` 대비 **오차 `15.0x` 감소, wall-clock `7.13x` 단축**. 다만 동일 `64×64` 격자에서는 전처리기가 반복 수를 `25.5%` 줄여도 호출 비용으로 wall-clock이 `119.2 ms -> 146.0 ms`로 증가하는 혼재 구간 존재.
  - Sphere 시간적분: `r2 32×64`에서 `LineLowOrderSpd`가 무전처리 대비 **`7.62x` 가속**, 중위도 Band $L_\infty$ 기준 `r1 64×128` 대비 **`4.51x` 빠르고 `2.81x` 정밀**. 그러나 전이 링의 $O(1)$ 국소 오차로 전역 가중 $L^2$ 오차는 1차($O(\Delta\theta)$)이며 `r2 32×64`(`9.62e-5`)가 `r1 32×64`(`7.09e-5`)보다 크므로 전이 링 보정은 후속 독립 과제로 유지.

### 결정 2 — `DUAL_EPOCH_V2` (`OD-REL-EPOCH-V2-20261206`): **Commit 1 5/5 게이트 통과 후 Commit 2 활성화**
- **비파괴 보존**: `ppsw1_6b_contracts.rs` (`g3`)·`ptsw2b_contracts.rs` (`h2`) 및 historical v1 `exit 101` 영수증 무변경 보존(`HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD-REL-EPOCH-V2-20261206`), VR2-A no-repin 원칙 유지. `rodas5p_matrix_free_fast.rs` 및 `lib.rs` 비동등성 명시 인정(`equivalence_with_v1_claimed: false`).
- **Commit 1 (`14076722cf34...`) 5개 게이트 (`GATES_E2_VERIFICATION_RESULT.json`)**:
  - `G-E2-1..G-E2-5` **`5/5 PASS`** (`failure_count: 0`): `21/21` native 소비자 테스트(`111`개 개별 테스트 통과, 신규 `#[ignore]` `0`) + 생성자 증인, `6/6` feature-matrix 빌드, `lib.rs` AST self-test `6/6` (`135` mods, `1065` `pub use`, `canonical_tuples_sha256 = 08d63a7a...`), core `16`개 drift `0/16`, `crates/**` 인접 변경 `103`개 전수 고정.
- **Commit 2 활성화**: `LIB_RS_SYMBOL_EXPORT_MANIFEST.json`, `SELECTED_EPOCH_V2_BASELINE.json`, `epoch_v2_source_baseline_contracts.rs` (`3/3 PASS`, `0.10s`, `fmt`/Clippy 0경고, git-less 복원 아카이브 호환, `crates/**/src/**` 변경 `0`바이트).

### 결정 3 — `PROFILED_SHARDED_COVERAGE` (`--profile measurement`): **완주 및 상태 분리 완료**
- **`spatial_adjoint_contracts` 58-selector (`SPATIAL_58_SHARDED_RESULT.json`)**: **`58/58 PASS`** (`0` 누락·중복·실패·타임아웃, 총 `339.12s`). 최대 병목: `embedded_goal_actual_portfolio` (`114.06s`), `density_pool_actual_portfolio` (`101.74s`), `subset_sparse_actual_portfolio` (`24.56s`); `source_owned_primal_replay_portfolio`는 `2.87s` 완주.
- **`c5_measured_crossover_paired_interleaved` (`C5_SHARDED_PROTOCOL_RESULT.json`)**: `n = 25, 50, 100, 200, 400, 800` **`6/6` 차원 프로토콜 완주** (`2560.95s`, `0` 타임아웃).
  - `n = 25..400` 전 30셀 + `n = 800 dense` = **`31`개 `COMPLETE_OK`** (전 차원 최속 `dense`).
  - `n = 800` matrix-free 5개 arm 전부는 **`GMRES_EXHAUSTED`**(`t = 0.046~0.478`에서 600 방향 소진)로 분리되어 `comparable_for_timing_ranking: false`, `median_seconds: null`, `speedup_vs_dense: null`로 순위 배제됨(외부 `exit 0` 기반 허위 가속 오판 차단).

---

## 2. 통합 Primary Gate, 독립 감사 및 잔여 HOLD 항목
- **통합 Primary Gate (`native/COMMAND_INDEX.json`)**: **`14/14 PASS`** (`fmt`, CI all-targets Clippy, `v2_r2` Clippy/rustdoc 무경고, CI rustdoc `-D warnings`, `polynomial-events`, `vigilode-bench` `58/58`, `mol_v2_r2_contracts` `9/9`, `dense_cache_regressions`, `evo_wave06`, `release_prep`, 두 negative control 리터럴 재현, `52/52` 불변 핀).
- **단일 Read-Only 독립 감사 (`review/REVIEW_RESULT.json`)**: **`APPROVED_FOR_COMMIT_1_AND_CUTOVER`** (`0 BLOCKING`, `0 MAJOR`, `3 MINOR` 전수 Commit 1 전 반영).
- **공식 릴리즈가 `HOLD`인 이유**:
  1. 기존 `r=1` shipped MOL frozen 계약 3종은 비파괴 보존되어 있으며, `mol::v2_r2` 승격 또는 Sphere 전이 링 전역 $L^2$ 보정은 별도 소유자 결정 대상.
  2. 전체 워크스페이스 LLVM coverage(`production.yml` + `ignored-tests.yml`) 및 원 `G0` 자격은 본 단위 범위 밖.
  3. Phase A outward-interval 최적화는 별도 후속 후보로 보존.
  4. 미전처리 Fisher-1D `n=800` matrix-free GMRES 소진(`600` Arnoldi vectors)은 별도 전처리 연구 과제.
