# VIGILODE-EVO-v1.0 — Wave 03 (`W3`) 완료 보고서 (`R1–R10`, `C1–C10`)

- **실행 워크트리 / 브랜치**: `/home/cosmosapjw/worktrees/vigilode-coevolution-20261204` / `research/vigilode-coevolution-20261204-wave03`
- **부모 커밋 (`wave02` terminal)**: `2cb7dd4cd08221aa6cd0e28a0da1abd7577c2d76`
- **측정 실행 커밋 (`EXEC_SHA`)**: `97d832c6e49e1ac3de45419b5bbf353412f5a626`
- **범위**: `W3` (`DENSE_DEFECT`, `PHI_SOURCE`, `RESIDUAL_LIFT`) 완결 후 **`wave03` 경계에서 정상 정지** (`wave04`–`wave06` 미실행)
- **거버넌스 불변량**: `timing_authority="diagnostic_only"`, `original_G0_achieved=false`, `production_default_changed=false`, `fresh_holdout_executed=false`, `unavailable_wins_counted=0`, `82/82 PREFLIGHT_VERIFIED`, `Cargo.toml`/`Cargo.lock`/P0/`wave01`/`wave02` 무수정

---

## 1. R1–R10 이론 도출, 반증 및 12개 활성 제안 처분

`evolution.py prepare EVOLUTION_SSOT.json --wave 3`로 12개 활성 제안 + 2개 비활성 파라미터 별칭(`sweeps=0, omega in {1/2, 3/4}` 폐기)을 생성하고, `R1–R10` 이론 동결([R10_THEORY_FREEZE.json](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave03/theory/R10_THEORY_FREEZE.json), `15/15` SHA-256 일치)을 완료했습니다.

| 처분 | 건수 | 제안 ID 및 근거 |
| :--- | :---: | :--- |
| **`SELECTED_NATIVE`** | **3** | `#08 DD-08` (`{1/3,2/3}` 2-노드 W-필터 요청시각 전용 dense defect), `#03 PS-03` (2-스테이지 강성 2차 VoC ETD2RK, `2 phi`/step), `#04 RL-04` (1-sweep `omega=1` 잔차 리프트) |
| **`REFUTED_THEORY_GATE`** | **6** | `#02` (비필터 결함 $R_{\text{unfiltered}}(-1000)=500.0$ 발산), `#05` (쌍대 가중 스칼라 함수의 $(n-1)$차원 영공간 및 $O(n)$ $J^T$ 비용), `#07`/`#10` (미완화 $\omega\in\{1/2,3/4\}$가 $(1-\omega)^m$ 예측기 결함 잔존, 강성 PR2 기울기 `1.104`/`1.095`), `#09` (`damped-packet` CollectiveModel 전용 + `Vec` 할당), `#12` (`leja, deg=16, order=1` 1차 상한 및 IMEX-6 `~12,971 > 10,000` 스텝 초과) |
| **`REJECTED_PRIOR_WAVE02_EVIDENCE`** | **1** | `#06` (`wave02` `#09`와 동일: `deg=12, order=1`) |
| **`DEFERRED_BUDGET`** | **2** | `#01` (`wave01` `RL-02`로 기구현, 라이브 대조군 유지), `#11` (3-노드 `{1/4,1/2,3/4}`, `#08` 대비 프로브 비용 열위) |

핵심 이론 검증(`R7`):
- **`DD-08`**: 중점 맹점 버블 $\theta^2(1-\theta)^2$에서 `DD-seed`(`1/2`)는 `0`을 반환해 맹점이지만, `DD-08`(`{1/3,2/3}`, $\omega=1/2$)은 `2/27 = 0.074074 > 1/16 = 0.0625`로 탐지합니다. 동시에 4차 비인증 반례 $q(\theta)=\frac{2}{9}\theta-\frac{13}{18}\theta^2+\theta^3-\frac{1}{2}\theta^4$ ($q(0)=q(1)=0$, $q'(1/3)=q'(1/2)=q'(2/3)=0$, $q(1/2)=7/288$)을 통해 유한 프로브가 엄밀 인증서가 아님을 명시했습니다.
- **`PS-03`**: `c=(0,1)` 2-스테이지 강성 2차 VoC ETD2RK는 비가환 $(L, J_N)$에서도 Hochbruck–Ostermann(2005) 강성 2차 조건을 항등 만족하며(`L=0` 기울기 `2.000/2.002`, 다중스케일 강성 `[-1,-1e5]` 다양체 기울기 `2.000/2.066`, 초강성 `[-1e5,-2.5e5]` 오차 `6.033e-13` vs `PS-seed 1.166e-8`), `PS-seed`와 동일한 `2 phi`/step(`PS-12`의 50%)만 소비합니다.
- **`RL-04`**: 1-sweep $\omega=1$은 `RL-seed`(0-sweep) 대비 강성 PR2 기울기를 `1.106 → 1.915`로 끌어올리며, 2-sweep `RL-02` 대비 backsolve 33%·$J_N$ JVP 50%를 절감해 `sweeps in {0, 1, 2}` 파레토 프론티어를 완성합니다.

---

## 2. C8 네이티브 15-블록 페어드 캠페인 (`1,760.0s`) 및 진단 결과

- **실행 규모 및 무결성**: 총 `5,907`회 실행(`0` timeout, `0` error), 캘리브레이션 매칭 `76/150` (공식 시드 `26`), 페어드 타임드 셀 **`128/128`** (`116` train + `12` H08 진단, 비시드 교차대조군 12셀 `SKIPPED_WALL_CAP_CALIBRATION_DOMINATED` 명시 기록) 전부 **`parity_ok=True`**, **`exclusive_accounting_valid=True`**, **`error_ratio_upper <= 1.25`**, **`retained_segments == 0`** 검증 완료.

### 후보별 핵심 정량 결과 (`timing_authority: "diagnostic_only"`)
1. **`DD-08` (`DENSE_DEFECT` 2-노드 `{1/3, 2/3}` W-필터)** — 판정: **`ADOPT_SCOPED_OPT_IN_SPARSE_DENSE_DEFECT`**
   - **공식 시드(`DD-08 vs DD-seed`, 30셀)**: `0.888x–1.028x` (중앙 `~0.91x–0.95x`, 1개 추가 RHS + 1개 추가 W-backsolve의 정직한 5–11% 비용); `DD-08 vs DD-off`: `0.655x–0.956x`.
   - **강성 dense 정확도 개선 (`rtol=1e-6` 진단 스윕)**: `H05` (`3.20e-7` vs `dd-seed 3.77e-7` / `dd-off 4.62e-7`), `H06` (`4.63e-7` vs `5.41e-7` / `7.81e-7`), `H07` (`7.86e-8` vs `8.91e-8`), `H10` (`5.57e-7` vs `7.07e-7`)에서 모두 오차를 줄였으며, 고정 `L` 분할 솔버들이 `unsupported`로 거부하는 비자율 `L(t)`(`H06`)·비선형 `G(y)`(`H10`)까지 전 계보 지원합니다.
   - **속도 귀속 분리**: `DD-08 vs rodas-mf`의 `118.4x–156.1x`(`IMEX-5`) 및 `597.4x–608.8x`(`IMEX-6`)는 선언된 희소성 패턴 기반 `SparseLuStageClient` 대 무행렬 `GMRES`의 차이이며, dense-defect 프로브에 의한 가속이 아닙니다.

2. **`PS-03` (`PHI_SOURCE` 2-스테이지 강성 2차 VoC ETD2RK)** — 판정: **`HOLD_STEP_CAPPED_ORDER2_PARETO`**
   - **동일 `2 phi`/step 비용에서 `PS-seed` 압도 (`rtol=1e-6` 진단 스윕)**: `H07`에서 **758배 높은 정확도**(`1.53e-8` vs `1.16e-5`, 시간 `839.7ms` vs `835.4ms` 동일)와 **Leja 스텝 상한이 지배하는 `H07`에서 `PS-12` 대비 `1.97x` 고속화**(`839.7ms` vs `1655.5ms`, 동급 `~1.5e-8` 오차); `H03` **1,220배**(`2.54e-6` vs `3.10e-3`), `H08` **744배**(`1.33e-7` vs `9.89e-5`) 정확도 향상.
   - **ODE 오차 지배 영역과 `deg=8` 한계**: `H08@1e-6` 페어드 비교에서는 강성 3차 `PS-12`가 스텝 수를 크게 줄여 `PS-03 vs PS-12`는 `0.327x` fresh / `0.263x` reuse(`205` vs `17` 스텝), `PS-03 vs SS-seed`는 `0.010x`/`0.009x`입니다. 초강성 `IMEX-6`($\rho=200,001.5$)에서는 `deg=8` 상한으로 여전히 정체(`0/11` 성공)됩니다.

3. **`RL-04` (`RESIDUAL_LIFT` 1-sweep $\omega=1$)** — 판정: **`HOLD_MODERATE_TOL_PARETO_CONTROL`**
   - **공식 시드(`RL-04 vs RL-seed`, 22셀 + `H08@1e-6`)**: `PR2@1e-8`에서 **`5.135x` fresh / `8.259x` reuse**(`68` vs `1,296` 스텝), `IMEX-6@1e-6`에서 **`1.225x` / `1.298x`**(`43` vs `115` 스텝), `H08@1e-6`에서 **`1.153x` / `1.160x`**, `NC2@1e-6`에서 `1.104x–1.170x` 향상.
   - **2-sweep `RL-02`와의 파레토 경계**: 완만·중간 오차(`IMEX-5@1e-4` `1.028x`/`1.026x`, `IMEX-6@1e-6` `0.954x`/`0.968x`, `PR2` 스텝 동일 구간 `1.13x–1.61x`)에서는 대등하거나 소폭 우세하나, 정밀 오차(`IMEX-5@1e-8` `0.279x`/`0.260x`, `IMEX-6@1e-8` `0.429x`/`0.423x`, `H08@1e-6` `0.295x`/`0.288x`)에서는 2-sweep `RL-02`가 지배합니다.

---

## 3. 16-Job 외부 솔버 비교 (`153.8s`, `0` unavailable wins)

동일 코어(Core 0)·단일 스레드·`12-point RDI clock`(`H07`/`H08`)에서 `C/Fortran/Python/Julia` 16개 작업을 실행해 **`14` success / `1` unsupported (`fortran_irkc` on H08) / `1` timeout (`diffrax_kencarp4_jit` on H07)**, 아카이브 라운드트립 `16/16` 검증 완료(`unavailable_wins_counted=0`).
- **`H07@1e-6`**: `dd-08` (`1.08ms`, `err=7.86e-8`)은 `c_ark436_klu` (`0.91ms`, `3.86e-6`) 대비 49배 낮은 오차, `scipy_radau_sparse` (`9.93ms`, `9.43e-8`) 대비 `9.2x`, `julia_kencarp4_gmres` (`7.83ms`, `5.90e-6`) 대비 `7.3x` 빠릅니다.
- **`H08@1e-6` (`n=1008`)**: **`julia_rodas5p_sparse` (`6.10ms`, `1.48e-9`)가 `dd-08` (`11.47ms`, `4.46e-8`)보다 속도와 정확도 모두 우수**하며, `c_cvode_bdf_spgmr` (`3.27ms`, `3.07e-6`), `c_ark436_klu` (`14.01ms`, `2.03e-6`), `scipy_bdf_sparse` (`20.75ms`, `1.03e-6`)와 함께 정직하게 병기합니다.

---

## 4. C9 독립 적대적 감사, 단일 수정 패스 및 분리 원장

읽기 전용 `research` 서브에이전트(`be88345e-6eba-4ba1-80a5-109c0c4edbd6`)가 `0` BLOCKER, `2` MAJOR, `5` MINOR를 지적했고, 단일 외과적 수정 패스로 모두 해결했습니다([C9_REVIEW.json](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave03/review/C9_REVIEW.json)):
- **`C9-W3-MAJOR-01`**: `PhiSourceW3Workspace::ensure_leja_slot`의 `derivative_exp`에 `support_hi = add_up(center, mul_up(2.0, scale)?)?` 포함 복구.
- **`C9-W3-MAJOR-02`**: `integrate_sampled_observed`에서 `if t >= tf { break; }`를 차기 스텝 `clamp(h_min, h_max)` 이전으로 이동해 `0 < tf - t0 < min_step` 단구간 패닉 원천 제거.
- **`C9-W3-MINOR-01`–`05`**: 종점 `landed` 스냅 통일, `NonFinite` 재시도·다중 샘플 dense 원자성·유한성 가드·`EXACT_FMA_FLOOR=1e-289` 정합, 회귀·무할당 테스트 확장(`evo_wave03_contracts` `5/5`, `evo_wave03_alloc_contracts` `3/3 (0,0)`, `clippy` `0` 경고), `dd-*` 권한 메타데이터 `"full_jvp_plus_declared_sparsity_pattern"` 명확화.
- **수정 후 비트 동치성 검증**: 재빌드한 `--profile measurement` 바이너리가 `EXEC_SHA`의 `C8` 결과와 **`5/5` 비트 단위(`vector_sha256`, `WorkCounters`) 완전 일치** 확인 (`IMEX-6 dd-08`, `IMEX-5 ps-03`, `H08 ps-03`, `H07 ps-03`, `PR2 rl-04`).
- **분리 원장**: `performance.jsonl` (`52`건 `read_ledger` 통과), `witnesses.jsonl` (`6`건, 비홀드아웃 전용), `harness_changes.jsonl` (`0` bytes).
- **누적 벽시계 시간**: `1,760.0s` (네이티브) + `153.8s` (외부) = **`1,913.8s`** (`< 7,200s` 예산의 26.6%).
