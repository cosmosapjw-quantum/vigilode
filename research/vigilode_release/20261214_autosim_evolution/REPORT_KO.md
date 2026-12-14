# `VIGILODE-AUTOSIM-EVOLUTION-v1.0` 최종 개발 연구 보고서 (`REPORT_KO.md`)

**작성일**: 2026-12-14 (Asia/Seoul)  
**저장소 / 브랜치**: `cosmosapjw-quantum/vigilode` / `research/vigilode-autosim-evolution-20261214`  
**정본 패킷**: `research/vigilode_release/20261214_autosim_evolution/`  
**외부 보존**: `/home/cosmosapjw/vigilode-preserved/20261214-autosim-evolution/`  
**거버넌스 상태**: `official_release = "0.3.0-exp.2 HOLD"`, `oq6_locked = true`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = "diagnostic_only"`

---

## 1. 기준 정본 검증 및 격리 작업환경
- 기준 커밋 `7f5ba96497eb9dc27a6551a2329e066c8f669d9b` (`research/vigilode-continuation-exec-20261214`), `root_tree = f98a045b29317cfd4371ab3926ee73c2425f24cd`, `crates_tree = cef5ae9fac44b10b5835c0b3e8a5319049d4a29d`, 외부 영수증 SHA-256 `76a95d73fd7b84832380f490fb958f1354e978e9c52a75ef9dbbf2664a130d59`를 대조 검증했습니다.
- `OQ-6` 보호 경로 `171`건을 제외한 독립 sparse worktree(`/home/cosmosapjw/worktrees/vigilode-autosim-evolution-20261214`)를 생성해 `*holdout*`/`*confirmatory*` 파일 수 `0`건을 유지했습니다.
- `AGENTS.md` 로컬 툴체인 기본 규정에 따라 `rust-toolchain.toml`을 `"1.94.1"`에서 `"stable"`(`rustc 1.100.1 (20ddd0171 2026-11-25)`)로 갱신했습니다(120개 Epoch v3 pin에 미포함, `INPUTS.sha256`에 명시 등재).
- 동시 예약 벤치마크 워크트리(`/home/cosmosapjw/worktrees/vigilode-adv-bench-20261215`)와 메인 작업 트리, 공식 `20261213/20261214` 원장(`P21 HALT/MAJOR`)은 전혀 수정하지 않았습니다.

## 2. CTXC 및 SakanaAI/AutoSim `0.1.2` 통합 현황 (정직한 경로 분리)
- **공유 MCP 경로 (`ctxc-web-autosim evaluate`)**: `BLOCKED_SHARED_REC_ONLY_SCOPE` (`REC W17 manufactured benchmark only`, `AutoSim 0.1.2`, `CTXC 0.5.2`, `reviewed_source = 8f0032876af2f2e016c39d44746590cfbeb2adaa`, `lock_sha256 = f1f4650b4d05fc6e4cf370cc9b596938842f7db53cec4734b87206851fab8094`). 공유 설치·MCP·REC DB는 1바이트도 수정하지 않았습니다.
- **프로젝트 로컬 네이티브 실행 경로 (`sakana_autosim_0.1.2_native_kb`, 바이너리 `112efa6f...`)**: `tools/autosim_vigilode/autosim_vigilode/autosim_adapter.py`가 `~/.local/opt/cosmo-autosim/0.1.2`, Node `v22.22.0`, 컴파일된 Rust 바이너리 `/opt/vigilode/autosim_evolution_bench`를 **읽기 전용(`--ro-bind`)**으로 외부 네트워크 차단 `bwrap`에 마운트하고, AutoSim 내부 `bwrap` 평가기(`sandbox.py`, `eval_sha256 = 343cb961...`)가 50자리 Decimal 오라클 데이터셋에 대해 실제 Rust 솔버를 실행·채점했습니다.
  - **`Numerical`** (`kb_sha256 = 405ac1be61ae2436...`): `2/2 admitted`, `bwrap = True`, `ref_alloc`과 `F06` 영할당 모두 **`val_rmse = 2.5914167696450523e-09`** (17자리 비트 동일).
  - **`Closure`** (`kb_sha256 = cf34cdf7fa823972...`): `3/3 admitted`, `bwrap = True`. 내부 선형솔버 `F01` `stage_safety = 1e-4`는 고정·분리하고 외곽 적응 허용오차 노브 `closure_rtol`만 명시 조정했습니다(`1e-3 → 4.160967352456457e-09`, `1e-5 → 3.22386500266957e-09`). 3회차 **`AutoSim-feedback`**이 부모 시뮬레이션의 정확한 `rollout RMSE — val(selection)=3.22386500266957e-09`를 파싱(사후 자동 검증 `feedback_matches_parent_simulation = True`, persistence 기준치 `0.7305` 배제)하여 `closure_rtol = 1e-8`로 조여 **`2.5913811502231255e-09`**를 달성했습니다.
  - **`Discovery` (격리, `mass = None` 2D ODE 롤아웃)** (`kb_sha256 = 43021f30a7e07de0...`): `2/2 admitted`, `bwrap = True`. `Gamma` 재해석 없이 `gamma=0.25`로 교란한(2차 차수 및 L-안정성 동시 파괴) `val_rmse = 4.698336520119656e-03` 대비 정확 이진유리수 L-안정 `Kutta38-RosW43L` (`gamma=1/2`, `stiff_proj=False`)이 **`1.1843358886320085e-05`** (~`397×` 낮은 RMSE)를 달성했습니다.
- **로컬 오프라인 진화 경로 (`offline_typed_evolution`)**: `tools/autosim_vigilode` 다세대 진화(`1,040` 고유 후보)를 네이티브 KB 실행과 명확히 분리 기록했습니다.

## 3. 기존 Baseline 13개 가족 동결 및 재현
- `DOPRI5`, `DOP853`, `Rodas5P_Protected`, `IMEX_ARK436L2SA`, `RDI_Fusion`, `protected_jf_rodas5p`, `G1/G2/G3`, `FrgCurrentW`, `FrgImexPencilTx`, `g3_composite_proj8_poly1`, `frg_default`, `composite_portfolio_v2_deterministic`, `MassFast_H30/RowScaled_B`의 실제 소스 경로와 심볼을 `BASELINE.json`에 전수 검증했습니다.
- 역사적 참고치(`MassFast 1.1316x/1.1195x/1.0807x`, `g3 11.11x`, `frg 14.35x`)는 신규 `rustc 1.100.1` 실측치와 혼합하지 않았습니다.

## 4. `tools/autosim_vigilode` 연구 하네스 및 11개 CLI 구현
- 20개 파일(`canonicalize`, `candidate`, `grammar`, `mutation`, `crossover`, `exact_screen`, `stability`, `residual_oracle`, `registry`, `provenance`, `autosim_adapter`, `native_runner`, `benchmark`, `pareto`, `archive`, `scheduler`, `replay`, `cli`, `pyproject.toml`, `tests/test_autosim_vigilode.py`)을 구현했습니다.
- 11개 CLI 서브커맨드(`inventory`, `validate`, `enumerate`, `propose`, `evaluate`, `evolve`, `ablate`, `replay`, `verify`, `report`, `resume`)와 SQLite WAL 원장(후보/실행 job 분리, 평가기 버전 격리, 영구 기각 로그, 샤드 체크포인트 재개)을 구비하고, 단위 테스트 **`9/9 PASS` (`0.210s`, 경고 0건)**를 통과했습니다.

## 5. 398+ Rust 소스 및 26개 고등수학 모듈(`M01..M26`) 전수 감사
- `MODULE_REGISTRY.json`에 26개 모듈 각각의 20개 필수 필드(정의, 가정, 입출력, 불변량, 차수, 오차모델, 복잡도, 메모리, 소비 경로, 활성화 증거, 과거 실패, 결합 상태)를 기록했습니다.
- 기존 `398`개 소스 계보와 신규 opt-in 소스(`autosim_evolution.rs`)를 분리 추적하며, 단순 import를 `ACTIVE`로 표기하지 않았습니다.

## 6. 탐색 공간 계수 및 비합산(Non-Summation) 검증
- `SEARCH_SPACE.json`에서 생성기 규칙을 직접 재검산했습니다:
  - **Typed**: `7,315 × 2,823 = 20,650,245`
  - **Powerset**: `2^20 × 2,823 = 2,960,130,048`
  - **확인된 중복(Overlap)**: `19,746,885` (단순 합산 금지!)
  - **정확 합집합(Union)**: `2,961,033,408`
  - **Level 1**: 26개 모듈, **Level 2**: 325쌍(`26 choose 2`), **Level 3**: 5개 검증 하이퍼엣지, **샤딩 체크포인트**: `typed` 256샤드 및 `powerset` 4096샤드에서 `smoke=32`/`pilot=256` 스트리밍 체크포인트를 SQLite에 저장했습니다(미탐색 잔여 공간은 정직하게 `PENDING`).
- 동치 축소 규칙 `E_EQ_01`(`poly_degree == 1` 시 `contraction_gate` 불활성) 및 `E_EQ_02`(`projection_dim == 0` 시 `min_projection_cosine` 불활성)을 양측 비트 검증과 정규화 해시에 반영했습니다.

## 7. 24축 Typed Mutation Grammar 및 15개 연산자
- `MUTATION_GRAMMAR.json`에 24축 후보 스키마와 15개 연산자(`M01..M15`, 교차 `M13`, 반례 복구 `M14`, 브리지 합성 `M15` 포함)를 정의했습니다.
- 모든 `Numerical` 후보는 부동소수점 의미 변경 금지(`alter_fp_semantics = False`), 모든 `Discovery` 후보는 강제 격리(`quarantined = True`)를 스키마 및 연산자 차원에서 강제합니다.

## 8. 정확 유리수 대수·안정성 스크리닝(`AS-G0..G3`, 4,096건 100% 고유)
- `EXACT_SCREEN.json`: **`4,096`개 100% 고유 정규 Discovery tableau(`unique_canonical_tableaux = 4096`)**를 `fractions.Fraction`(8개 W-조건 + 4개 비자율 3차 조건 $b^T d, b^T(c+d), b^T A d, b^T \beta d$ + 내장 $\hat{b}^T d$ + 6개 2-색 IMEX 조건 + 비가환 $(E_{H0}, L_{H0})$ 전개)과 정확 유리수 Sturm 열로 전수 검증했습니다:
  - **`1,024`개**: 정확 3차 + 내장 2차 + A/L-안정 증명 통과 (`gamma = 1/2`, 정확 영공간 `w = (1, -1, -1, 1)` 족).
  - **`512`개**: $\Gamma(\gamma) = 2\gamma \Gamma(1/2)$로 모든 대수 3차 조건을 정확히 만족하지만 $\gamma \neq 1/2$여서 **안정성 게이트(`AS-G3`)가 기각 (`rejected_stability = 512`)**.
  - **`2,560`개**: 대수 차수·비가환 IMEX·비자율 조건 결손 기각 (`rejected_exact_algebra = 2560`).
- `BROKEN_SCALAR_SPLIT_EXACT` 및 동적 스크리닝된 `CE_GARK_CROSS_COUPLING_DYNAMIC` 반례를 100% 기각했습니다.

## 9. 핵심 신규 알고리즘 `F01–F07` 구현 및 수학적 발견
모든 구현은 `crates/vigilode/src/autosim_evolution.rs`에 **엄격한 opt-in**으로 격리되었습니다(`solve.rs` `0` diff):
1. **F01 (`G3FrgHybridCurrentW`)**: 조건화된 물리 기저(`cos >= 0.25`, `amp <= 128`, `stage_safety = 1e-4`, `tight_g3_rtol_guard = 1e-7`, 타이트 레인에서 `exact_exit = false` 강제)로 `osc_stiff @ 1e-8`에서 `G3` 정밀도(`1.14e-10`)를 보존하며 `frg_default`의 진동 잔차 바닥(`3.56e-10`)을 제거했습니다. (중간 허용오차 `regular_stiff @ 1e-6`에서는 `frg_default`가 `27.61× / 1.76e-10`으로 `F01`의 `24.28× / 2.13e-09`보다 빠르고 정밀하며, `F01`의 핵심 이점은 `G3` 대비 `+14~17%` 가속과 타이트 진동 강성에서의 `frg_default` 바닥 제거입니다.)
2. **F02/F03 (`Kutta38-RosW43L`)**: 정확 이진유리수 4-단계 W-방법/분할 IMEX(`gamma = 1/2`, `max|Gamma_ij| = 2`, 8개 W-조건 + 비자율 3차 + 비가환 `(E_H0, L_H0)` 3차 + `R(inf) = 0` 및 `E(u) = u^2/24 + 5u^3/144 + u^4/256 >= 0` A+L-안정 증명). `W = 0` 명시적 극한에서 `d_t` 항을 `use_implicit`으로 게이팅하여 비자율 ODE에서도 `df_dt = Some(...)`와 무관하게 **4차(`p > 3.95`)**를 유지합니다.
   - **DAE 사영 차수 정리**: `full_W` 사영은 미분 차수를 2차(`1.996`)로 강등시키는 반면, 사전 할당 버퍼 기반 정확 대수 블록 사영(`J_aa * delta_a = -g_A`, 반명시적 영행 $M$ 대상)은 선형 제약 결손 **`0.000e+00`**과 함께 `y`·`z` 모두 **전역 3차(`2.993`)** 및 스텝당 **`0 req / 0 B`** 힙 할당을 달성했습니다.
3. **F04 (`UnifiedRdiStageEngine`)**: 단일 통합 단계 엔진에서 `DOPRI5`(7단계 FSAL, `vigilode::Dopri5` 대비 `< 1e-9`), `F02` W-방법, `F03` 분할 IMEX+DAE를 모두 복원했습니다.
4. **F05 (`AdaptiveStructuredPortfolio`)**: `probe_f05_matrix_free_structure`가 문제 라벨 없이 `ode`에 **실시간 결정론적 2-JVP 프로브**(`v_const`, `v_alt`의 비대각 Rayleigh 확산차)를 실행하여 비정규 일방향 이류(`nonnormality > 50`)를 자동 검출·`protected_jf_rodas5p`로 안전 라우팅하고, 프로브 비용(`+2` JVP)을 `counters.jvp_calls`와 `receipt.probe_jvp_calls`에 전액 계상하며, `decision.route`가 실제 실행 솔버와 항상 일치하도록 보장합니다.
5. **F06 (`PreallocatedBandDenseWorkspace` & `SupportAwareMassWorkspace`)**: `band_as_dense` 대비 100% 비트 동일하면서 50회 호출 힙 할당 **`100 req / 1,766,400 B → 0 req / 0 B`** 달성, `SupportAwareMassWorkspace` 역시 `H30` 안전 가드를 위임하며 **`0 req / 0 B`** 달성.
6. **F07 (Opt-in `r=2` 공간-시간 공동설계)**: `CartesianLaplacian4Sbp` 및 `SphereLaplacian4Fv`에서 가중 `NSD` 인증 + `LinePenta`/`LineSpd` 전처리기 + `F01` 하이브리드로 `L2` 오차 `2.05e-10`, 질량 드리프트 **`0.00e+00`**을 유지했습니다(동결 `r=1` 6개 파일 무변경).

## 10. 다세대 진화(`G0..G8`), 스위트 계층화 13-목적 Pareto 및 기각 보존
- 총 **`1,040` 고유 후보** 평가(`110`개 서로 다른 네이티브 Rust 커널 직접 실행 + 동일 커널 `772`건은 실행 `job_id`를 명시 연결한 정직한 캐시 재사용).
- 처분 분포: `ADMITTED = 873`, `BUDGET_CAPPED = 158`, `EXACT_ALGEBRA_REJECTED = 3`, `NUMERICAL_FAILURE = 6`, **`false_success = 0`**.
- **비교 가능 스위트별 계층화 Pareto (`PARETO.json` v2, 동일 커널 클론 중복 제거)**:
  - `matrix_free_stiff_18cell`: `557` 승인 / `71` 고유 커널 → **고유 비지배 프런트 `3`개** (`16` 변형)
  - `discovery_rdi_ode_dae`: `118` 승인 / `12` 고유 커널 → **고유 비지배 프런트 `1`개** (`11` 변형, `F03_RosImex43LStableSA`)
  - `discovery_explicit_rk`: `31` 승인 / `2` 고유 커널 → **고유 비지배 프런트 `1`개** (`24` 변형)
  - `numerical_f06_band`: `91` 승인 / `11` 고유 커널 → **고유 비지배 프런트 `1`개** (`29` 변형)
  - `spatial_f07_r2`: `76` 승인 / `8` 고유 커널 → **고유 비지배 프런트 `1`개** (`3` 변형)
  - (미계측 패밀리는 `steady_alloc_measured = false`, `steady_alloc_bytes_measured = null`로 명시 분리.)

## 11. 요인 제거 실험(`I_AB`) 및 상호작용 해석
- `F01`에서 투영(`A: proj=10`) × 대각 전처리기(`B: diag 0.75`) 2×2 완전 요인 제거(`rtol = 1e-6, 1e-8`, 전 4군 정확도 일치):
  - `C0` (off/off): `JVP = 161,372`, `PC = 0` | `CA` (proj/off): `JVP = 129,124` (`-20.0%`)
  - `CB` (off/PC): `JVP = 87,787`, `PC = 71,675` | `CAB` (proj/PC): **`JVP = 80,977` (최저, `-49.8%`)**, **`PC = 60,310` (`-15.9%` vs `CB`)**
- 상호작용 지수: **`I_AB (JVP) = +0.1422`**, **`I_AB (wall) = +0.2780`** (두 기법 모두 강성 모드를 가속하는 부분 중복 특성이 있으며, 고차원 `n=64/128` 및 비용 높은 공간 전처리기 `F07 LinePenta/LineSpd`에서 순 벽시계 이득으로 전환).

## 12. 2×2 평가기 공진화 (`v1_naive_jvp_aggregate` vs `v2_strict_matched_error`)
- 4개 셀(`v1/v2 × Protected/Candidate`)을 동일 조건에서 실행한 결과, `v1`은 `f02_kutta38_no_dae_proj`(비자율 index-1 DAE 제약 결손 `4.00e-6`)를 거짓 양성(`ADMITTED`)으로 통과시켰으나, `v2`는 이를 `NUMERICAL_FAILURE`로 정확히 기각하고 `f03_rosimex_sa_dae`(결손 `0.00e+00`)만 승인했습니다.

## 13. 비계측 Williams 12-블록 쌍대 벤치마크 (`CPU 8` + `CPU 9` 복제) 및 `AS40` 클린 리빌드
*(공유 워크스테이션, 측정 전 `loadavg_before = [3.903, 3.814, 3.471]` → `timing_authority = "diagnostic_only"`, `CPU 8` 및 `CPU 9` 측정 시 유휴)*

| 문제 / 벤치마크 | 기준군 (`1.00×`) | 주요 후보 | CPU 8 12-블록 중앙 가속비 (95% CI) | CPU 9 12-블록 복제 (95% CI) | 최대 오차 / 불변량 |
|---|---|---|---|---|---|
| `regular_stiff_n64` | `protected_jf_rodas5p` | **`F01` / `F05` (`G3` / `FRG`)** | **`24.28×` / `24.32×`** (`21.19×` / `27.61×`) | **`24.25×` / `24.24×`** (`21.08×` / `27.46×`) | `2.13e-09` (`1.65e-10` / `1.76e-10`); `F05 +2 JVP` |
| `regular_stiff_n128` | `protected_jf_rodas5p` | **`F01` / `F05` (`G3` / `FRG`)** | **`22.74×` / `22.74×`** (`20.04×` / `25.56×`) | **`22.88×` / `22.85×`** (`19.91×` / `25.64×`) | `2.30e-09` (`1.90e-10` / `1.64e-10`); `F05 +2 JVP` |
| `osc_stiff_n64 @ 1e-8` | `protected_jf_rodas5p` | **`F01` / `F05` (`G3` / `FRG`)** | **`20.65×` / `21.88×`** (`20.68×` / `26.75×`) | **`20.25×` / `21.49×`** (`20.27×` / `26.35×`) | **`1.14e-10` / `1.12e-10`** (`1.14e-10` / `3.56e-10`) |
| `nonnormal_n64` | `protected_jf_rodas5p` | **`F01` / `F05(probed)` (`G3` / `FRG`)** | **`32.39×` / `1.00×`** (`27.61×` / `39.37×`) | **`32.37×` / `1.00×`** (`27.68×` / `39.00×`) | **`9.33e-11` / `1.00e-10`** (`F05` 2-JVP 자동 안전폴백) |
| `f06_band_as_dense_n64` | `ref_alloc_band_as_dense` | **`F06 Zero-Alloc`** | **`1.38×`** (`ratio=0.7252`) | **`1.38×`** (`ratio=0.7249`) | 전 블록 비트 동일 체크섬, `0 req / 0 B` |
| `f06_band_as_dense_n180` | `ref_alloc_band_as_dense` | **`F06 Zero-Alloc`** | **`2.16×`** (`ratio=0.4626`) | **`2.22×`** (`ratio=0.4510`) | 전 블록 비트 동일 체크섬, `0 req / 0 B` |
| `F07 r=2 SBP4 n64` | `protected_jf_rodas5p` | **`F01+LinePenta / LineSpd`** (`G3`) | **`18.97×` / `19.08×`** (`17.15×`) | **`18.74×` / `18.84×`** (`17.18×`) | `L2=2.05e-10`, 질량 드리프트 **`0.00e+00`**, `NSD=True` |

- **`AS40` 독립 클린 리빌드**: 격리 임시 타깃으로 `autosim_evolution_bench`를 클린 리빌드한 결과 **`binary_hash_identical = True`**(`112efa6f...`), 3모드 롤아웃 궤적 **`rollout_trajectories_bitwise_identical = True`**, 임시 타깃 삭제 완료.

## 14. 별도 `CountingAlloc` 할당 감사 (`alloc_audit.json`)
- 양성 대조(`Vec::with_capacity(1024)`): `1 req / 1,024 B` (`passed = true`).
- 기존 할당 `band_as_dense` (50회): `100 req / 1,766,400 B`.
- **`F06 PreallocatedBandDenseWorkspace` (50회)**: **`0 req / 0 B` (`zero_alloc_passed = true`)**.
- **`F06 SupportAwareMassWorkspace` (20회 재분해+풀이)**: **`0 req / 0 B` (`zero_alloc_passed = true`)**.
- **`F03 UnifiedRdiWorkspace::step_in_place` (40스텝 ODE)**: **`0 req / 0 B` (`zero_alloc_passed = true`)**.
- **`F03 UnifiedRdiWorkspace::step_in_place` (40스텝 Index-1 DAE + $J_{aa}$ 사영)**: **`0 req / 0 B` (`zero_alloc_passed = true`)**.
- `integrate_fixed` 반환 벡터 전용 할당(40스텝): `8 req / 215 B` (스텝 루프 할당 `0`).

## 15. `AS41` 전체 회귀, Clippy, Epoch v3 Pin 및 OQ-6 검증
- Rust 회귀 **`28/28 PASS`**: `autosim_evolution_contracts` (`5/5`, `AS43` 2-JVP 프로브 및 `W=0` 비자율 4차 검증 포함), `default_path_golden` (`11/11`), `epoch_v3_mass_default_witness` (`3/3`), `rc_dag_h20_assembly_and_coupled_dae` (`6/6`), `rc_dag_m43_portfolio_and_bridges` (`3/3`).
- `cargo clippy`: 신규/수정된 모든 `autosim_evolution*` 파일 **경고 0건** (동결 Epoch v3 파일 `switching.rs`/`primal_replay.rs`/`evo_wave05.rs`의 Rust `1.100.1` 기존 경고 4건은 pin 보존을 위해 미수정하고 `SELF_AUDIT.json`에 분리 기록).
- `pins.py`: **`120/120` 검증 통과**, `crates/vigilode/src/solve.rs` `0` diff, `OQ-6` 보호 파일 **`0`건**.

## 16. 검증기 음성 대조(`10/10`) 및 결정론적 Replay
- `NEGATIVE_CONTROLS.json`: 변조 `candidate_id`, `NaN` 주입, 누락 축 스키마, `Numerical` FP 의미 변경, `Discovery` 격리 해제, 비가환 IMEX 반례, 비-L-안정 `gamma=1/4`, 거짓 성공 Pareto 침투, 질량 잔차 가드 우회, SHA-256 변조 등 **`10/10` 전수 검출**.
- `autosim-vigilode replay`, `verify`, `bash check.sh` 전항목 통과.

## 17. 독립 감사(`AS43`) 1·2차 이력 요약
- **1차 감사 (`HOLD_MAJOR_OR_BLOCKER`, 0 `BLOCKER`, 3 `MAJOR`, 7 `MINOR`)**: 거버넌스·수학 증명·pin·`solve.rs`·`bwrap`은 전항목 통과했고, 3건의 내부 하네스/코드 `MAJOR`(Pareto 스위트 혼합·중복, Closure 피드백 정규식/결합, `F05` 하드코딩 라벨/경로 불일치) 및 7건 `MINOR`를 지적.
- **2차 재감사 (`PASS_WITH_MINOR_NOTES`, 0 `BLOCKER`, 0 `MAJOR`)**: 1차 `MAJOR` 3건 및 `MINOR` 7건 전부 수리 검증 완료(잔여 보조문서 숫자 동기화 및 `as41_regressions.log` 갱신까지 `AS44` 직전 추가 반영; `F05` 2-JVP 프로브는 정확한 $\|J - J^T\|$ 노름이 아닌 홀수 거리 비대각 이차형식 기반 결합 휴리스틱임을 명시).

## 18. 후보별 채택/유보 판정 (Production Default 무변경)
| 후보군 | 개발 연구 판정 | 비고 및 한계 |
|---|---|---|
| **F01 (`G3FrgHybridCurrentW`)** | `RESEARCH_ACCEPT_OPT_IN` | `osc_stiff @ 1e-8`에서 `G3` 정밀도(`1.14e-10`) 보존 + `G3` 대비 `+14~17%` 가속; `regular_stiff @ 1e-6`에서는 `frg_default`가 더 빠르고 정밀함 |
| **F02 (`Kutta38-RosW43L`, 무사영)** | `RESEARCH_ACCEPT_WITH_LIMITS` | ODE/IMEX 3차 + `W=0` 비자율 4차 + A/L-안정 증명; 비자율 index-1 DAE는 $O(h^2)$ 제약 결손으로 `F03` 필수 |
| **F03 (`RosImex43LStableSA`, $J_{aa}$ 사영)** | `RESEARCH_ACCEPT_QUARANTINED` | 반명시적 선형 index-1 DAE 제약 `0.00e+00` + `y/z` 3차 + 스텝당 `0 req/0 B`; 비선형·비영행 DAE는 후속 과제 |
| **F04 (`UnifiedRdiStageEngine`)** | `RESEARCH_ACCEPT_OPT_IN` | DOPRI5/W-방법/IMEX 통합 엔진; 5차 고차 분할 tableau는 후속 과제 |
| **F05 (`AdaptiveStructuredPortfolio`)** | `RESEARCH_ACCEPT_OPT_IN` | 실시간 2-JVP 프로브(`+2 JVP` 계상)·`0` 경로 뒤집힘·비정규 자동 안전 폴백 |
| **F06 (`PreallocatedBandDenseWorkspace`)** | `RESEARCH_ACCEPT_OPT_IN` | 비트 동일 + `0 req/0 B` + `2.16×~2.22×` (`n=180`); `solve.rs` 기본 적용은 소유자 승인 필요 |
| **F07 (Opt-in `r=2` SBP4+LinePenta+F01)** | `RESEARCH_ACCEPT_OPT_IN` | `NSD` + 질량 드리프트 `0.00e+00` + `18.7×~19.1×`; 동결 `r=1` MOL 실패를 대체하지 않음 |

## 19. 잔여 리스크, 한계 및 보존/복원 검증
- 공유 호스트(`loadavg_before = [3.903, 3.814, 3.471]`) 측정이므로 `timing_authority = "diagnostic_only"`로 제한합니다(단, `CPU 8`과 `CPU 9` 간 전 10개 벤치마크 일치도는 `< 2%`로 매우 안정적).
- 2.961B 합집합 탐색 공간 중 샤드 0..1(`smoke=32`, `pilot=256`)과 다세대 진화 `1,040` 고유 후보·`4,096` 100% 고유 정확 스크리닝을 수행했으며, 미탐색 영역은 `PENDING`으로 명시했습니다.
- `latest.zip`은 `~/.local/bin/research-storage zip`으로 패키징하고 `.git`-less 클린룸 디렉터리에 복원하여 `check.sh --archive`와 `unittest` 통과를 검증한 뒤, 임시 타깃/바이너리/워크트리를 정리합니다.

## 20. 소유자 판단이 필요한 항목 (`A..G`)
- **A (공식 `P21` `r=1` MOL HALT 해소)**: 동결된 `r=1` MOL 실패를 별도 `r=1` 수리 노드로 복구할지, 또는 지원 범위를 opt-in `r=2`로 명시 축소할지 결정이 필요합니다.
- **B (`F01`/`F06` opt-in 승격 범위)**: `F01 G3FrgHybridCurrentW`와 `F06 PreallocatedBandDenseWorkspace`를 다음 후보 RC의 opt-in API(또는 `solve.rs` 내부 무할당 교체)로 편입할지 승인해 주십시오.
- **C (`F03` Discovery 격리 해제 조건)**: `Kutta38-RosW43L`을 비선형 index-1 DAE 수정 뉴턴 + 5차 고차 W/IMEX로 확장한 뒤 격리 해제 평가를 진행할지 결정해 주십시오.
- **D (공식 Timing Authority 확보)**: 현 측정은 공유 호스트 `diagnostic_only`이므로, 무부하 전용 코어(또는 예약된 03:00 KST 벤치마크 창)에서의 공식 G0 재측정 승인 여부를 결정해 주십시오.
- **E (`OQ-6` 해제 시점)**: 모든 개발 게이트 및 독립 감사가 완료된 후 확인용 corpus/holdout 열람(`OQ-6` 해제)을 허가할 시점을 지정해 주십시오.
- **F (공유 `ctxc-web-autosim` 확장 여부)**: 현재는 프로젝트 로컬 double-`bwrap` 어댑터로 안전 실행했으나, 향후 공유 CTXC AutoSim 스코프에 VigilODE를 공식 문제로 등록할지 결정해 주십시오.
- **G (`0.3.0-exp.2` 릴리스 및 Epoch 상태)**: 현재 **`0.3.0-exp.2 HOLD`**, **`Epoch` 무변경**, **`production_default` 무변경**을 유지합니다. 공식 태그/릴리스는 별도 출시 승인(R00) 이후에만 진행합니다.
