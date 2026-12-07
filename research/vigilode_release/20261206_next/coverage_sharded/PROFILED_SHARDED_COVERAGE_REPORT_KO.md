# Decision 3 (`PROFILED_SHARDED_COVERAGE`) 실행 및 정량 보고서

- **단위**: `VIGILODE-REL-NEXT-20261206` (Owner Decision 3)
- **프로필 / 실행 소유권**: `--profile measurement`, 단독 타이밍 소유자 실행(병렬 Cargo/벤치마크 비간섭), 원본 워크로드·수치 acceptance·기존 raw evidence 무변경(`verify_immutable_pins.py`: `52/52` 일치).

---

## 1. `spatial_adjoint_contracts` 58-Selector Sharded Coverage

- **정본 매니페스트**: `research/vigilode_release/20261206_next/coverage_sharded/SPATIAL_ADJOINT_58_MANIFEST.json`
- **실행 결과**: `research/vigilode_release/20261206_next/coverage_sharded/SPATIAL_58_SHARDED_RESULT.json`
- **바이너리**: `spatial_adjoint_contracts-6916d600e2321dfd` (`--profile measurement`, `sha256 = a0343267a7485ec064912a7e1b180f7bedd305b932295aecfbe6722ee5a54b36`)
- **예산 계약**: 일반 테스트 `60s` (`30`개), portfolio 테스트 `300s` (`28`개), 전체 suite 상한 `5400s` (90분), `--test-threads=1`, `RAYON_NUM_THREADS=1`.

### 1.1 요약 판정
- **실행 / 누락 / 중복**: `58` 실행 / `0` 누락 / `0` 중복 (이전 `SPATIAL_TEST_LIST.stdout.log`와 exact parity 일치).
- **통과 / 실패 / 타임아웃 / 미완**: **`58` PASS / `0` FAIL / `0` TIMEOUT_INCOMPLETE / `0` PROTOCOL_INCOMPLETE**.
- **전체 소요 시간**: **`339.12s`** (`5분 39초`, 90분 상한의 `6.28%`).

### 1.2 상위 10개 런타임 핫스팟
| 순위 | Selector | 분류 | 판정 | Wall (s) |
|---:|---|---|---|---:|
| 1 | `embedded_goal_actual_portfolio` | `portfolio` | `PASS` | `114.064` |
| 2 | `density_pool_actual_portfolio` | `portfolio` | `PASS` | `101.738` |
| 3 | `subset_sparse_actual_portfolio` | `portfolio` | `PASS` | `24.558` |
| 4 | `defect_budget_actual_portfolio` | `portfolio` | `PASS` | `17.444` |
| 5 | `compact_adaptive_partition_portfolio` | `portfolio` | `PASS` | `13.032` |
| 6 | `flat_arena_actual_portfolio` | `portfolio` | `PASS` | `12.086` |
| 7 | `shared_spatial_adjoint_actual_portfolio` | `portfolio` | `PASS` | `11.034` |
| 8 | `early_native_adjoint_portfolio` | `portfolio` | `PASS` | `10.829` |
| 9 | `fast_residual_native_actual_portfolio` | `portfolio` | `PASS` | `6.976` |
| 10 | `cross_call_cache_and_local_actual_portfolio` | `portfolio` | `PASS` | `4.571` |

- 이전 debug 프로필에서 60초 timeout이 발생했던 `source_owned_primal_replay_portfolio`는 `--profile measurement`에서 **`2.869s`** 만에 통과했다. 전체 실행 시간의 `63.6%`는 상위 2개 portfolio(`embedded_goal_actual_portfolio`, `density_pool_actual_portfolio`)에 집중되어 있다.

---

## 2. `c5_measured_crossover_paired_interleaved` Sharded Protocol (`n = 25..800`)

- **실행기**: `crates/vigilode/examples/c5_profiled_sharded_runner.rs` (원본 `fisher(n)`, `t_end = 1.0`, `tol = 1e-6`, `atol = 1e-10`, 6개 `LinearBackend` arm, `while sess.state().t < T_END` 루프 무변경 보존).
- **결과 JSON**: `research/vigilode_release/20261206_next/coverage_sharded/C5_SHARDED_PROTOCOL_RESULT.json` (차원별 raw receipts: `coverage_sharded/raw/n<dim>_dimension_result.json`).
- **예산·회전 규칙**:
  - `n = 25, 50, 100, 200`: 적분당 `60s`, 차원당 `45분` (`2700s`), 회전 9-rep (`2` warmup + `7` retained).
  - `n = 400`: `1`-rep preflight + 회전 9-rep, 적분당 `180s`, 차원당 `90분` (`5400s`).
  - `n = 800`: `1`-rep preflight + 회전 9-rep, 적분당 `600s`, 차원당 `3시간` (`10800s`).
  - 스레드 환경: `mf_independent_par6` / `mf_independent_r10_par6`는 `RAYON_NUM_THREADS=6`, 나머지 4개 arm은 `RAYON_NUM_THREADS=1`, BLAS/OpenMP는 `1` 고정.

### 2.1 전체 완료 현황
- **포함 차원**: `6/6` (`[25, 50, 100, 200, 400, 800]`), `all_included_dims_protocol_complete: true`, `0` timeout, `0` `PROTOCOL_INCOMPLETE`.
- **총 소요 시간**: **`2560.95s`** (`42분 41초`).
- **36개 `(n, arm)` 셀 상태 분포**:
  - `COMPLETE_OK` (비교 가능): **`31`개** (`n=25..400` 전수 `30`개 + `n=800 dense` `1`개).
  - `GMRES_EXHAUSTED` (타이밍 순위 제외): **`5`개** (`n=800` matrix-free 5개 arm 전부).
  - `SOLVER_ERROR_OTHER` / `NUMERICAL_STAGNATION` / `TIMEOUT_INCOMPLETE` / `PROTOCOL_INCOMPLETE`: 각 **`0`개**.

### 2.2 차원별 중앙값·속도비·정확도 및 상태 분리표

| `n` | Arm | 상태 | 비교 가능 | 중앙 적분시간 (s) | `dense` 대비 속도비 | Endpoint WRMS / tol | 도달 시각 `t` (attempts) |
|---:|---|---|---|---:|---:|---:|---|
| `25` | `dense` | `COMPLETE_OK` | `true` | `0.00835` | `1.000x` | `0.0` | `1.0` |
| `25` | `mf_block` | `COMPLETE_OK` | `true` | `0.02931` | `0.285x` | `1.68e-4` | `1.0` |
| `25` | `mf_independent_r10_par6` | `COMPLETE_OK` | `true` | `0.03224` | `0.259x` | `7.43e-5` | `1.0` |
| `25` | `mf_independent_r10_seq` | `COMPLETE_OK` | `true` | `0.05787` | `0.144x` | `7.43e-5` | `1.0` |
| `25` | `mf_independent_par6` | `COMPLETE_OK` | `true` | `0.08720` | `0.096x` | `3.94e-6` | `1.0` |
| `25` | `mf_independent_seq` | `COMPLETE_OK` | `true` | `0.30366` | `0.027x` | `3.94e-6` | `1.0` |
| `50` | `dense` | `COMPLETE_OK` | `true` | `0.02075` | `1.000x` | `0.0` | `1.0` |
| `50` | `mf_independent_r10_par6` | `COMPLETE_OK` | `true` | `0.05463` | `0.380x` | `5.37e-4` | `1.0` |
| `50` | `mf_independent_r10_seq` | `COMPLETE_OK` | `true` | `0.11569` | `0.179x` | `5.37e-4` | `1.0` |
| `50` | `mf_block` | `COMPLETE_OK` | `true` | `0.12655` | `0.164x` | `4.86e-4` | `1.0` |
| `50` | `mf_independent_par6` | `COMPLETE_OK` | `true` | `0.48343` | `0.043x` | `3.24e-6` | `1.0` |
| `50` | `mf_independent_seq` | `COMPLETE_OK` | `true` | `2.17227` | `0.010x` | `3.24e-6` | `1.0` |
| `100` | `dense` | `COMPLETE_OK` | `true` | `0.06684` | `1.000x` | `0.0` | `1.0` (`468`) |
| `100` | `mf_independent_r10_par6` | `COMPLETE_OK` | `true` | `0.11237` | `0.595x` | `3.67e-3` | `1.0` (`468`) |
| `100` | `mf_independent_r10_seq` | `COMPLETE_OK` | `true` | `0.29828` | `0.224x` | `3.67e-3` | `1.0` (`468`) |
| `100` | `mf_block` | `COMPLETE_OK` | `true` | `0.65094` | `0.103x` | `1.68e-4` | `1.0` (`468`) |
| `100` | `mf_independent_par6` | `COMPLETE_OK` | `true` | `1.03085` | `0.065x` | `1.57e-6` | `1.0` (`468`) |
| `100` | `mf_independent_seq` | `COMPLETE_OK` | `true` | `4.73115` | `0.014x` | `1.57e-6` | `1.0` (`468`) |
| `200` | `dense` | `COMPLETE_OK` | `true` | `0.31863` | `1.000x` | `0.0` | `1.0` |
| `200` | `mf_independent_r10_par6` | `COMPLETE_OK` | `true` | `0.36562` | `0.871x` | `7.48e-3` | `1.0` |
| `200` | `mf_independent_r10_seq` | `COMPLETE_OK` | `true` | `1.12342` | `0.284x` | `7.48e-3` | `1.0` |
| `200` | `mf_independent_par6` | `COMPLETE_OK` | `true` | `1.89145` | `0.168x` | `3.80e-6` | `1.0` |
| `200` | `mf_block` | `COMPLETE_OK` | `true` | `4.45351` | `0.072x` | `1.21e-4` | `1.0` |
| `200` | `mf_independent_seq` | `COMPLETE_OK` | `true` | `8.71586` | `0.037x` | `3.80e-6` | `1.0` |
| `400` | `dense` | `COMPLETE_OK` | `true` | `1.89695` | `1.000x` | `0.0` | `1.0` (`670`) |
| `400` | `mf_independent_r10_par6` | `COMPLETE_OK` | `true` | `3.40562` | `0.557x` | `8.79e-2` | `1.0` (`9904`) |
| `400` | `mf_independent_par6` | `COMPLETE_OK` | `true` | `4.30879` | `0.440x` | `1.41e-4` | `1.0` (`670`) |
| `400` | `mf_independent_r10_seq` | `COMPLETE_OK` | `true` | `8.14413` | `0.233x` | `8.79e-2` | `1.0` (`9904`) |
| `400` | `mf_independent_seq` | `COMPLETE_OK` | `true` | `19.25021` | `0.099x` | `1.41e-4` | `1.0` (`670`) |
| `400` | `mf_block` | `COMPLETE_OK` | `true` | `44.38794` | `0.043x` | `1.81e-4` | `1.0` (`670`) |
| `800` | `dense` | `COMPLETE_OK` | `true` | `20.60080` | `1.000x` | `0.0` | `1.0` (`772`) |
| `800` | `mf_independent_seq` | `GMRES_EXHAUSTED` | `false` | `null` | `null` | `null` | `0.45478` (`709`, 600 Arnoldi vectors) |
| `800` | `mf_independent_par6` | `GMRES_EXHAUSTED` | `false` | `null` | `null` | `null` | `0.45478` (`709`, 600 Arnoldi vectors) |
| `800` | `mf_independent_r10_seq` | `GMRES_EXHAUSTED` | `false` | `null` | `null` | `null` | `0.47832` (`17633`, 600 Arnoldi vectors) |
| `800` | `mf_independent_r10_par6` | `GMRES_EXHAUSTED` | `false` | `null` | `null` | `null` | `0.47832` (`17633`, 600 Arnoldi vectors) |
| `800` | `mf_block` | `GMRES_EXHAUSTED` | `false` | `null` | `null` | `null` | `0.04615` (`541`, 600 search directions) |

### 2.3 핵심 과학적 발견 및 오판 방지
1. **외부 `exit 0`과 해법 성공(`COMPLETE_OK`)의 엄격 분리**:
   - `n = 800`에서 matrix-free 5개 arm은 모두 `600` Arnoldi/search 방향 소진(`GMRES_EXHAUSTED`)으로 `t = 0.046~0.478` 구간에서 중단된다. 원본 `c5` 하네스는 이를 오류 텍스트로 기록한 뒤 외부 프로세스는 `exit 0`으로 종료하므로(`original_c5_outer_exit_would_be_zero: true`), `mf_independent_par6`의 조기 중단 소요시간(`~9.8–12.0s`, raw 중앙값 `11.49s`)을 `dense` 완주 시간(`20.60s`)과 혼동하면 **허위 가속 오판**이 발생한다.
   - Decision 3 프로토콜은 이 5개 셀을 `comparable_for_timing_ranking: false`, `median_seconds: null`, `speedup_vs_dense: null`로 명시 배제하여 비완주 궤적의 승자 비교를 구조적으로 차단했다.
2. **전 차원 `dense` 우위 (미전처리 Fisher-1D)**:
   - `n = 25..400` 전 구간에서 `dense`가 최속이며, `mf_independent_r10_par6`가 `n = 200`에서 `0.871x`까지 근접했으나 `n = 400`에서는 restart=10의 수렴 열화로 step 시도 수가 `670 -> 9904`로 폭증하며 `0.557x`로 후퇴했고, `n = 800`에서는 무전처리 matrix-free 5개 arm 전부가 `GMRES_EXHAUSTED`에 도달했다.
3. **Phase A outward-interval 최적화 보존**:
   - 본 단위의 원본 해법 무변경 원칙을 유지하며, Phase A outward-interval 최적화는 별도 후속 후보로 보존한다.
