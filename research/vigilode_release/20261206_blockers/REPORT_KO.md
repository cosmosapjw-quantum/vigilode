# VigilODE 0.3.0-exp.2 릴리스 블로커 수리·진단 보고서 (`VIGILODE-REL-BLOCKERS-20261206`)

- **날짜 / 시간대**: 2026-12-06 (Asia/Seoul)
- **출발 기준선**: `research/vigilode-frg-release-20261206` @ `341a1239222d17721e319c39c9abda23196a4f6d` (tree `fd3f0ae872195f2dd7a41acabc050e6d78746e8b`)
- **패키지 버전 / 공식 릴리스 판정**: `0.3.0-exp.2` / **`HOLD`** (`original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, 공식 태그/릴리스 미생성)
- **불변 보호 파일 검증**: `BASELINE_IDENTITY.json`의 **38/38** 보호 파일(`crates/vigilode-bench/**`, 3개 frozen MOL 테스트/연산자, `g3`/`h2`/`ppsw1_linear_backend_contracts.rs`, `20261206_frg/cache/raw/**`, 역사적 `research/` JSON 4개) SHA-256 100% 일치.
- **최종 커밋·아카이브·복원 실행·원격 readback 권위 영수증**: `/home/cosmosapjw/vigilode-preserved/20261206-release-blockers/PUBLISHED_CLOSEOUT.json`

---

## 1. Lane A — Release Engineering (전 타깃 Clippy 완전 해소)

- **배경**: 기준선 `341a123922`에서 69개 파일에 걸쳐 고유 `(file, line, lint)` 진단 **323건**(출력 389건)이 잔존해 `all-targets` Clippy 게이트가 `FAIL`이었다.
- **수리 결과**: 6개 배치(A1–A6b)로 순차 수리하고 신규 진단 예제 3종까지 포함해 **전체 진단 0건**을 달성했다.
  - **정확한 게이트**: `cargo clippy -p vigilode -p rodas5p-core --all-targets --locked --no-deps -- -D warnings` → **exit `0` (`18.89s`, 경고·오류 0건)**.
  - **보존 불변량**: 신규 `#[allow(...)]` **0건**, `imex_adversarial_bench/peers.rs` 십진 리터럴 **458/458 토큰 일치**(절단 0건, 3개 상수에만 항목 단위 `#[expect(clippy::excessive_precision, reason = ...)]`), `0..n` 부동소수점 합산 순서·공개 API·할당 정책 보존, `crates/vigilode-bench/**` **0바이트 변경**(`vr5a_support/bench_surface_bind.rs` 비실행 바인딩으로 해결).
- **통합 1차 게이트 ([COMMAND_INDEX.json](native/COMMAND_INDEX.json))**: **14/14 통과** (`fmt` 4패키지, `clippy --all-targets`, `rustdoc -D warnings`, `polynomial-events`, `vigilode-bench` 58/58, `dense_cache_regressions` 5/5, `evo_wave06_contracts`/`alloc`, `release_prep`/`prepared_sparse`, `imex_adversarial_peer`, `imex_frg_router` 5/5, `merged_hook` 부정 대조 exit `101` + 기대 리터럴 일치, `rodas5p-core` `frg_*`, `spatial_adjoint_contracts` 단위 검사).

---

## 2. Lane B — Coverage 런타임 분해 & Source-Pin Epoch v2 제안

### 2.1 커버리지 타임아웃 국소화 ([COVERAGE_REPORT_KO.md](coverage_and_provenance/COVERAGE_REPORT_KO.md))
- **`spatial_adjoint_contracts`**:
  - `source_owned_primal_replay_portfolio` 단독 실행은 `--profile measurement` **`2.818s`**, `dev` **`23.849s`**에 정상 종료(hang 없음). 6개 격자 중 `sphere512`가 `2.464s`(`89.1%`)를 차지하며 모든 셀에서 solve 힙 할당 `0`건 확인.
  - 기존 `300s` 타임아웃은 `spatial_adjoint_contracts` 58개 전체 테스트의 비최적화 `dev` 누적 시간(개별 상한 측정 합계 **`> 676.99s`**, 대형 `*_portfolio` 10개 각 `> 45s`) 및 `175.9 MB` JSON stdout 출력 때문임이 실측 확정되었다.
- **`ppsw1_linear_backend_contracts::c5_measured_crossover_paired_interleaved`**:
  - 정적 사실(`while sess.state().t < t_end` 가드 부재)과 실측 런타임 위치를 분리 검증했다.
  - 36개 `(n, arm)` 15초 유계 프로세스 전부에서 **`t + hh == t` 정체 0건**(`0/36`). `n <= 200` 24셀 전원 `ok`.
  - 실제 병목은 `n = 400, 800`의 비전처리 Krylov / `800×800` 밀집 LU 비용 × 9회 반복이며, `n = 800` `par6` 두 arm은 약 `8s` 만에 `t ≈ 0.45~0.48`에서 **`LinearSolve("GMRES exhausted 600 Arnoldi vectors")`**로 조기 종료함을 확인했다.
- 전체 normal/ignored coverage는 여전히 **`INCOMPLETE`**로 정직하게 기록한다.

### 2.2 Source-Pin Epoch v2 비파괴 전환 제안 ([EPOCH_MIGRATION_PROPOSAL_KO.md](source_pins/EPOCH_MIGRATION_PROPOSAL_KO.md))
- **VR2-A no-repin 보호 유지**: `g3`/`h2` 원문과 `FAIL` 증거는 일체 수정·무시·덮어쓰기하지 않았다.
- `verify_source_baseline.py` (`--scope provenance`, `--scope worktree`) 모두 exit `0`이나, `472004029d -> 341a123922` 간 16개 핀 외부 450개 파일(`crates/**` 28개) 변경을 정직하게 공개했다.
- 변경 6개 파일의 비동등성(`rodas5p_matrix_free_fast.rs` 생성자 무조건 가중치·선행 `jvp_operator` 할당, `lib.rs` `research-gates` 기본 가시성 변경 187심볼)을 명시하고, 기존 `g3`/`h2` 불변 보존 + `SELECTED_EPOCH_V2_BASELINE.json` + AST 심볼 매니페스트 + 5개 정량 게이트(`G-E2-1`~`G-E2-5`) 기반의 **비파괴 이중-Epoch 아키텍처(Option A)**를 소유자 의사결정안으로 제출했다.

---

## 3. Lane C — 공간 연산자 후보 연구 & Dense-Row Cache 위상 분해

### 3.1 공간 연산자 후보 연구 ([SPATIAL_OPERATOR_STUDY_KO.md](numerical_and_cost/spatial_candidates/SPATIAL_OPERATOR_STUDY_KO.md))
- 원래 거친 격자, 정규화 오차, 표본 밴드 `[pi/6, 5*pi/6]` 최대값(연속 밴드 대체 금지), `>= 1.9` 규칙을 엄격히 유지한 결정론적 평가(`2.51s`, 2회 실행 payload SHA-256 일치). 배포 중인 3개 MOL 게이트는 모두 정직하게 **`FAIL`** 유지.
- **3대 수학적 장애 증명·수치 검증**:
  1. Cartesian `r=1` 스펙트럼 유일성(`c1_secondary`가 기존 3점 스텐실을 유일 고정, 재구성 오차 `7.52e-15`; 전체 `c1` 11케이스·`c7` 5케이스 독립 재현).
  2. Cartesian `r=2` 균일-$W$ Dirichlet Green 항등식 장애(모든 유한 경계폭 $K \ge 2$에서 불변 결함 **$+1 \neq 0$** → 균일 가중치 `UniformW-Poly`도 `3D-anisotropic-box [P,N,D]` `1.841 < 1.9` FAIL).
  3. Sphere `r=1` 면 컨덕턴스 유일성($Y_{10}$ 정확성 → $C_{\text{base}}/\operatorname{sinc}(d)$ 유일 결정, 그러나 이동 표본 링으로 인해 $Y_{20}$ `1.529 < 1.9` 여전히 FAIL).
- **`r=2` 성공 후보 및 6가지 2차 계약 비호환성**:
  - `Cand-Cart-R2-Central4-SBP`(`w_0=25/24 h, w_1=23/24 h`, 정수 대칭 블록): `c1` **11/11 PASS**(`min 2.513`), `c7` **5/5 PASS**(`min 2.496`).
  - `Cand-Sphere-R2-FV4`(Richardson 쌍-컨덕턴스): 표본 밴드 **5/5 PASS**(`min 3.495`) + `Y11` 극점 `[0.9805, 0.9952, 0.9988]` PASS.
  - 그러나 ① `c1_secondary` 실패(`~2.25e-2`), ② `stencil_radius == 1`, ③ `certify_weighted_self_adjoint` Gershgorin 장벽(`-1/12` 비대각), ④ 유클리드 `helmholtz_cg` 4.36x–5.19x 반복 폭증 및 균일 체적 단언, ⑤ `LineTridiagonalPreconditioner` 부정부호화(`lambda_min = -681.67`), ⑥ 구면 전이 링 전역 $L^2$ 차수 저하 때문에 **단순 드롭인 교체는 불가능**하며 명시적 소유자 선택(Option A/B/C)이 필요하다.

### 3.2 Dense-Row Cache 위상 분해 비용 프로브 ([CACHE_PHASE_FINDINGS_KO.md](numerical_and_cost/cache_phase_probe/CACHE_PHASE_FINDINGS_KO.md))
- 사전 동결된 [PROBE_PLAN.json](numerical_and_cost/cache_phase_probe/PROBE_PLAN.json)(12셀, `K=64`, 7 AB/BA 블록×3 reps + 2 alloc + 4 부정 대조 전원 통과)을 기존 `20261206_frg/cache/raw/**` 무변경 상태에서 단독 실행(`ADMITTED`, 의미 비트 100% 일치, integration 힙 할당 `0`, `fresh` setup `+1 alloc_zeroed`/`+24n` bytes 확인).
- `S` 범위 `1.0142 ~ 1.0483` (`CACHE_WIN = 9`, `CACHE_REGRESSION = 0`, `NOISE_OR_NEUTRAL = 3`). 기존 두 회귀 셀(`C3_n32_m1_lift1_reuse`: `1.0194`, `C2_n32_m16_lift0_fresh`: `1.0301`)은 `K=64` 고SNR 동일-바이너리 프로브에서 회귀하지 않았다.
- **정직한 두 핵심 발견**:
  1. `m=0` 영대조군(`C2_n32_m0_lift0_fresh`, `refresh=0, reads=0`)에서도 코드 배치 효과로 `S = 1.0257`이 관측되므로 소형 `n=32`의 1~2%대 총시간 차이를 과대해석하지 않는다.
  2. 알고리즘 고유의 캐시 이득은 **`output_commit_ns`(Phase B) `3.30x–5.84x` 가속**으로 뚜렷하지만, 종단간 가속을 `< 5%`로 제약하는 진짜 지배 병목은 **Phase A 외측 구간폭 검증(`consumer_eval_load_ns`, 전체 시간의 `62%~96%`)**임이 밝혀졌다.

---

## 4. 단일 독립 감사 및 잔존 릴리스 차단 요소

- 단일 읽기 전용 감사([REVIEW_RESULT.json](review/REVIEW_RESULT.json), [REVIEW_KO.md](review/REVIEW_KO.md))는 Rust 코드·수치·불변성 결함 `0`건을 확인했고, 2건의 위생/메타데이터 결함(`BF-01` `.mypy_cache` 49.73 MiB 삭제, `BF-02` `CLIPPY_REPAIR_SUMMARY.json` `files_with_diagnostics=69` 교정)과 복원 스크립트 엄격성(`NBO-01` `is_relative_to` + 신규 파일 생성 검사)을 단일 패스에서 모두 해소했다.
- 공식 릴리스는 아래 4건 해소 전까지 **`HOLD`**를 유지한다: (1) 동결된 MOL 3건(오너 옵션 A/B/C 결정 필요), (2) Source-Pin Epoch v2 승인(오너 옵션 A/B 결정 필요), (3) 전체 워크스페이스 normal/ignored coverage 재구성·완결, (4) 원래 `G0` 충족 및 프로덕션 기본값 승인.
