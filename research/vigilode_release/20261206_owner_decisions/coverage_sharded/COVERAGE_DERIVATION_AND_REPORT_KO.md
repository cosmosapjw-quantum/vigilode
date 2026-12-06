# Lane 3 (`PROFILED_SHARDED_COVERAGE`): 프로파일링 기반 분할 커버리지 설계 및 실행 보고서

- **단위 / 날짜**: `VIGILODE-OWNER-DECISIONS-20261206` / 2026-12-06 (Asia/Seoul)
- **관련 의사결정**: Owner Decision 3 — `PROFILED_SHARDED_COVERAGE`
- **패키지 버전 / 공식 릴리스 상태**: `0.3.0-exp.2` / **`HOLD`** (`original_G0_achieved = false`, `production_default_changed = false`, `official_tag_or_release_created = false`)
- **현재 문서 상태**: **`MEASURED_STEP4_COMPLETE`** — Step 4 비경합 `--profile measurement` 실측 실행이 완료되었으며, 아래 섹션 5에 원시 JSON 영수증, SHA-256 해시, 호스트 `/proc/loadavg`, 6-상태 분류 및 불공정 비교 거부 결과를 기록하였다. 본 보고서는 `spatial_adjoint_contracts` **58/58 PASS**와 `c5` (`n=25..800`) **전 차원 프로토콜 완료(단 `n=800`에서 비전처리 MF 5개 arm 전부 `GMRES_EXHAUSTED` `0/7`)**를 사실대로 분리 보고한다.
- **불변성 및 증거 보존 원칙**:
  - 기존 테스트 파일(`crates/vigilode/tests/spatial_adjoint_contracts.rs`, `crates/rodas5p-integrators/tests/ppsw1_linear_backend_contracts.rs`) 및 솔버 수치 의미는 일체 수정하지 않는다.
  - 이전 단위의 모든 원시 증거(`research/vigilode_release/20261205_full_gate/`, `research/vigilode_release/20261206_blockers/` 및 대응 보존 경로)는 읽기 전용으로 보존하며, 실행 스크립트는 해당 경로로의 쓰기를 코드 수준에서 차단(fail-closed)한다.

---

## 1. 산출물 목록

| 파일 | 역할 |
|---|---|
| [SPATIAL_58_MANIFEST.json](SPATIAL_58_MANIFEST.json) | `spatial_adjoint_contracts.rs`에서 직접 추출하고 `COVERAGE_DECOMPOSITION_RESULT.json`과 1:1 교차 검증한 58개 정확 셀렉터 매니페스트 (`portfolio` 28개 + `standard` 30개) |
| [run_spatial_58_sharded.py](run_spatial_58_sharded.py) | `--profile measurement` 바이너리에 대해 `--list --format terse` 전단사(bijection) 검증 후 58개 셀렉터를 직렬·프로세스 그룹 상한으로 실행하는 분할 오케스트레이터 |
| [C5_BUDGET_AND_PROTOCOL_SPEC.json](C5_BUDGET_AND_PROTOCOL_SPEC.json) | `c5_measured_crossover_paired_interleaved` 차원별(`n=25..800`) 통합 상한·차원 상한·preflight/rotated 예산 및 6-상태 분류 규약 명세 |
| `crates/vigilode/examples/c5_profiled_sharded_runner.rs` | 원본 `fisher(n)` 워크로드와 6-arm 회전 의미론을 100% 보존하면서 외부 스텝 경계 예산 검사, 6개 종료 상태 분류, 불공정 속도 비교 거부를 수행하는 Rust 러너 |
| [run_c5_sharded.py](run_c5_sharded.py) | `n=25, 50, 100, 200, 400, 800`을 순차 실행하고 OS 프로세스 그룹 워치독(`잔여 차원 예산 + 30s`), `/proc/loadavg` 스냅샷, 원시 SHA-256 영수증을 집계하는 오케스트레이터 |

---

## 2. `spatial_adjoint_contracts` 58-셀렉터 매니페스트 및 `--profile measurement` 분할 실행

### 2.1 매니페스트 도출 및 교차 검증 (`SPATIAL_58_MANIFEST.json`)
- **원천 파일**: `crates/vigilode/tests/spatial_adjoint_contracts.rs` (`280,955` bytes, SHA-256 `b647735bfdd097f788533c151e02ecb91806b45b473e12a861f9eb0d87317a8d`)
- **교차 검증 대상**: `research/vigilode_release/20261206_blockers/coverage_and_provenance/COVERAGE_DECOMPOSITION_RESULT.json` (`dev_58_test_survey_all`)
- **검증 결과**:
  - 총 셀렉터 수: **`58`** (중복 `0`, 누락 `0`, `#[ignore]` `0`, 모듈 중첩 `0`)
  - 분류: **`portfolio` 28개**(`"portfolio" in name`, 개별 상한 `300.0s`) + **`standard` 30개**(개별 상한 `60.0s`)
  - 실행 순서: `order_index = 0..57` (Rust `libtest` 알파벳 정렬 순서와 정확 일치)
  - 스위트 전체 상한: **`5400.0s` (`90m`)**, 프로파일: **`measurement`**

### 2.2 실행 규약 (`run_spatial_58_sharded.py`)
1. **Fail-Closed 전단사 검증**: 실행 전 `<binary> --list --format terse`를 호출해 실제 컴파일된 테스트 바이너리의 테스트 집합과 `SPATIAL_58_MANIFEST.json` 간 **정확한 집합 전단사(`missing=0, extra=0, duplicates=0, unexpected=0`)**를 확인한다. 불일치 시 즉시 `status = "MANIFEST_BIJECTION_FAILED"` JSON을 기록하고 exit `2`로 종료한다.
2. **스레드 및 출력 제어**:
   - `RUST_TEST_THREADS=1`, `RAYON_NUM_THREADS=1`, `OMP_NUM_THREADS=1`, `OPENBLAS_NUM_THREADS=1`, `MKL_NUM_THREADS=1`, `CARGO_NET_OFFLINE=true` 고정.
   - 호출 형식: `[binary, "--exact", name, "--test-threads=1"]` (`--nocapture` 미전달). `libtest`가 테스트 내부의 모든 단언과 연산을 100% 실행하면서 통과 시 대형 stdout(~175 MiB 누적)을 안전하게 캡처하고, 실패 시 전체 캡처 로그를 출력한다.
   - 각 셀렉터의 `stdout`/`stderr`를 `--log-dir` (`/home/cosmosapjw/vigilode-preserved/20261206-owner-decisions/logs/spatial_58`)에 저장하고 바이트 수 및 비압축 SHA-256을 기록한다. `5 MiB` (`5,242,880` bytes) 초과 로그는 무손실 gzip(`.gz`)으로 압축한다.
3. **2중 시간 상한 및 OS 프로세스 그룹 종료**:
   - 셀렉터별 유효 상한은 `min(selector_timeout, remaining_suite_budget)`이며, `start_new_session=True`로 별도 프로세스 그룹을 생성한다.
   - 초과 시 `os.killpg(pid, SIGTERM)` 후 `5s` 유예, 미종료 시 `SIGKILL`로 잔류 자식 프로세스까지 회수한다.
   - `90m` 스위트 예산이 조기 소진되면 미시작 셀렉터 전부를 `PROTOCOL_INCOMPLETE`로 기록하고 전체 상태를 **`INCOMPLETE`**로 고정한다(절대 `PASS` 주장 금지).
4. **통과 검증 및 호스트 계측**:
   - 각 셀렉터는 `exit_code == 0`, `timed_out == false`, stdout 내 `test <name> ... ok` 포함, `1 passed; 0 failed` 포함 4조건을 모두 만족할 때만 `PASS`로 인정한다.
   - 전체 상태 **`PASS_58_OF_58_MEASUREMENT_SHARDED`**는 58/58 전원 `PASS`이고 스위트 예산 소진·실패·타임아웃이 모두 `0`일 때만 부여한다.
   - 실행 전후 `/proc/loadavg` 및 상위 CPU 프로세스(`ps -eo pid,ppid,stat,pcpu,pmem,etime,comm --sort=-pcpu`)를 기록한다.

---

## 3. `c5_measured_crossover_paired_interleaved` (`n=25..800`) 프로파일링·분할 프로토콜

### 3.1 원본 워크로드 및 솔버 의미론 100% 보존
`crates/vigilode/examples/c5_profiled_sharded_runner.rs`는 `crates/rodas5p-integrators/tests/ppsw1_linear_backend_contracts.rs`의 `fisher(n)`·`run`·`wrms_diff`·6-arm 회전 순서를 변경 없이 재현한다.
- **IVP**: `u04-fisher` (`n in {25, 50, 100, 200, 400, 800}`), `t_end = 1.0`, `tol = 1e-6`, `atol = 1e-10`, `rtol = 1e-6`, 동일 `jacobian_norm_bound` → `select_h0` → `start_with_policy(..., StarterPolicy::default())` → `Session::new(..., ParallelExecution::rayon(threads))`.
- **정확한 6개 Arm (인덱스 `0..5`)**:
  0. `dense`: `LinearBackend::Dense`, `threads = 1` (순차)
  1. `mf_independent_seq`: `GmresConfig { restart: 60, max_arnoldi: 600, rtol: 1e-9, atol: 1e-300 }`, `threads = 1`
  2. `mf_independent_par6`: `GmresConfig { restart: 60, max_arnoldi: 600, rtol: 1e-9, atol: 1e-300 }`, `threads = 6` (`ParallelExecution::rayon(6)` 로컬 풀)
  3. `mf_independent_r10_seq`: `GmresConfig { restart: 10, max_arnoldi: 600, rtol: 1e-9, atol: 1e-300 }`, `threads = 1`
  4. `mf_independent_r10_par6`: `GmresConfig { restart: 10, max_arnoldi: 600, rtol: 1e-9, atol: 1e-300 }`, `threads = 6` (`ParallelExecution::rayon(6)` 로컬 풀)
  5. `mf_block`: `BlockGmresConfig { max_basis: 600, rtol: 1e-9, atol: 1e-300, rank_tolerance: 1e-12 }`, `threads = 1`
- **회전 순서**: `for rep in 0..(warmups + retained) { for k in 0..6 { let arm_idx = (k + rep) % 6; ... } }`
- **무오버헤드 감시 위치**: 정체 및 시간 상한 검사는 외부 `while sess.state().t < t_end` 루프의 스텝 시도 경계에서 1회만 수행하며, RHS·JVP 클로저 내부에는 일체 계측이나 힙 할당을 추가하지 않는다.

### 3.2 차원별 예산 및 Preflight + Rotated 일정 (`C5_BUDGET_AND_PROTOCOL_SPEC.json`)

| 차원 `n` | 통합 상한 (`integration_cap_sec`) | 차원 총 예산 (`dimension_cap_sec`) | Preflight (1 rep × 6 arms) | Rotated (`warmups + retained`) | OS 워치독 |
|---:|---:|---:|---|---|---|
| `25` | `60.0s` | `2700.0s` (`45m`) | 없음 (`false`) | `2 + 7` (54 slots) | `잔여 예산 + 30s` |
| `50` | `60.0s` | `2700.0s` (`45m`) | 없음 (`false`) | `2 + 7` (54 slots) | `잔여 예산 + 30s` |
| `100` | `60.0s` | `2700.0s` (`45m`) | 없음 (`false`) | `2 + 7` (54 slots) | `잔여 예산 + 30s` |
| `200` | `60.0s` | `2700.0s` (`45m`) | 없음 (`false`) | `2 + 7` (54 slots) | `잔여 예산 + 30s` |
| `400` | `180.0s` | `5400.0s` (`90m`) | **예 (`0w + 1r`, 소요 시간은 `90m`에서 차감)** | 잔여 예산 내 `2 + 7` | `잔여 예산 + 30s` |
| `800` | `600.0s` | `10800.0s` (`3h`) | **예 (`0w + 1r`, 소요 시간은 `3h`에서 차감)** | 잔여 예산 내 `2 + 7` | `잔여 예산 + 30s` |

### 3.3 6개 종료 상태(Terminal State) 엄격 분류

| 종료 상태 | 분류 조건 |
|---|---|
| `COMPLETE_OK` | 오류 없이 `t_reached >= 1.0` (유한)에 도달하여 적분 완료 |
| `GMRES_EXHAUSTED` | `try_step` 또는 초기화 오류가 소문자 기준 `"gmres"`와 `"exhausted"`를 모두 포함 (`"GMRES exhausted 600 Arnoldi vectors"` 및 `"block GMRES exhausted 600 search directions"` 모두 포착) |
| `SOLVER_ERROR_OTHER` | `GMRES_EXHAUSTED` 이외의 솔버 `Err` 또는 비유한 `hh`/`t_reached` |
| `NUMERICAL_STAGNATION` | 외부 스텝 경계에서 `hh <= 0.0 || t + hh == t` 관측 |
| `TIMEOUT_INCOMPLETE` | 외부 스텝 경계에서 `integration_cap_sec` 또는 `dimension_cap_sec` 도달로 `t_end` 이전 중단 |
| `PROTOCOL_INCOMPLETE` | 슬롯 시작 전 이미 `dimension_cap_sec`가 소진되어 해당 슬롯을 미실행 처리 |

---

## 4. 하네스 종료코드 분리 및 불공정 속도 비교 금지 규약

1. **하네스 exit `0` vs 솔버 성공(`COMPLETE_OK`) 분리**:
   - 러너의 `runner_process_exit_code = 0` 및 오케스트레이터의 `outer_exit_zero = true`는 **유계 프로토콜이 크래시나 OS 워치독 킬 없이 구조화 JSON을 출력하며 정상 종료했음**만을 의미한다.
   - 차원별 과학/프로토콜 상태는 `dimension_protocol_status`로 3가지로 분리한다:
     - `PROTOCOL_COMPLETE_ALL_ARMS_OK`: 모든 6개 arm이 retained 전회(`7/7`) `COMPLETE_OK` 달성. (`solver_complete_ok = true`)
     - `PROTOCOL_COMPLETE_WITH_SOLVER_FAILURES`: 시간 상한·예산 소진(`TIMEOUT_INCOMPLETE`, `PROTOCOL_INCOMPLETE`) 없이 모든 슬롯이 결정론적 솔버 종료에 도달했으나 1개 이상 arm이 `GMRES_EXHAUSTED`·`SOLVER_ERROR_OTHER`·`NUMERICAL_STAGNATION`으로 실패. (`solver_complete_ok = false`)
     - `INCOMPLETE`: 서브프로세스 비정상 종료, OS 워치독 킬, 예산 소진, `TIMEOUT_INCOMPLETE`, 또는 `PROTOCOL_INCOMPLETE`가 1건이라도 발생. (`solver_complete_ok = false`)
2. **불공정 타이밍/승자 비교 금지(Anti-Cherry-Pick Rule)**:
   - 이전 단위(`20261206_blockers`) 분해에서 확인되었듯 `n = 800`에서 비전처리 GMRES arm들은 `t ≈ 0.45~0.48`에서 600-Arnoldi 소진으로 ~8초 만에 조기 종료할 수 있다. 이를 `t = 1.0`까지 완주한 `dense`와 벽시간으로 나누면 허위 가속비("실패한 조기 종료가 완주한 dense보다 빠름")가 발생한다.
   - 이를 원천 차단하기 위해 모든 arm 요약에 다음 규칙을 강제한다:
     - `median_seconds_complete_only`: **`COMPLETE_OK`인 retained 실행만** 사용하여 계산하되, `retained_complete_ok_count < retained`이면 **`null`** 반환.
     - `raw_median_seconds_all_finished_diagnostic`: 실행이 시작된 retained 기록(`terminal_state != PROTOCOL_INCOMPLETE`)의 진단용 중앙값으로만 기록하며, `raw_median_diagnostic_warning = "DIAGNOSTIC_ONLY_NEVER_USE_FOR_WINNER_COMPARISON"`을 병기하고 승자 선정에 절대 사용하지 않는다.
     - `comparable_to_dense_for_winner`: **`dense`가 `retained/retained` `COMPLETE_OK`이고 동시에 해당 arm도 `retained/retained` `COMPLETE_OK`일 때만 `true`**.
     - `valid_speedup_vs_dense`: `comparable_to_dense_for_winner == true`일 때만 `dense_median / arm_median`을 계산하고, 그 외 모든 경우 **`null`**과 명시적 **`winner_comparison_refusal_reason`**을 기록한다.
     - `endpoint_wrms_diff_vs_dense_in_tol_units`: **`dense`와 해당 arm 모두 `COMPLETE_OK`로 종점 `y(1.0)`에 도달했을 때만** 계산하며, 그 외에는 **`null`**.

---

## 5. Step 4 실측 실행 영수증 (`--profile measurement`, 비경합 실행)

### 5.1 `spatial_adjoint_contracts` 58-셀렉터 분할 실측 (`--profile measurement`)
- **영수증 경로**: `research/vigilode_release/20261206_owner_decisions/coverage_sharded/SPATIAL_58_SHARDED_RESULT.json`
- **바이너리**: `spatial_adjoint_contracts-6916d600e2321dfd` (`10,446,024` bytes, SHA-256 `05519616438d2c33401f4d65d3f1c964fa47affb912966903f3f79a8d4ec2e93`)
- **매니페스트**: `SPATIAL_58_MANIFEST.json` (`11,074` bytes, SHA-256 `71605d24ac94e73c8e982d8ad9f5d75fb678c0e4254f1aab3be6de7e88316b60`)
- **로그 보존 경로**: `/home/cosmosapjw/vigilode-preserved/20261206-owner-decisions/logs/spatial_58`
- **전단사 검증 (`--list --format terse`)**: **`bijection_ok = true`** (`manifest=58`, `binary=58`, `missing=0`, `extra=0`, `duplicates=0`, `unexpected=0`, `wall=0.0036s`)
- **전체 상태 / 통과 수 / 총 벽시간**: **`PASS_58_OF_58_MEASUREMENT_SHARDED`** — `58/58` 통과, `failed=0`, `timed_out=0`, `protocol_incomplete=0`, `suite_budget_exhausted=false`, 총 벽시간 **`331.996s`** (`5m 32s`, 90분 예산의 `6.15%`, portfolio 합 `327.938s` + standard 합 `4.052s`)
- **최장 소요 셀렉터 Top 5** (모두 300s portfolio 상한 이내 통과):
  1. `embedded_goal_actual_portfolio`: `110.856s` (`PASS`)
  2. `density_pool_actual_portfolio`: `99.942s` (`PASS`)
  3. `subset_sparse_actual_portfolio`: `24.245s` (`PASS`)
  4. `defect_budget_actual_portfolio`: `17.386s` (`PASS`)
  5. `compact_adaptive_partition_portfolio`: `12.931s` (`PASS`)
- **호스트 `/proc/loadavg` (전 / 후)**: `1.76 1.78 1.37` → `1.17 1.34 1.28` (비경합)

### 5.2 `c5_measured_crossover_paired_interleaved` 분할 실측 (`--profile measurement`)
- **영수증 경로**: `research/vigilode_release/20261206_owner_decisions/coverage_sharded/C5_SHARDED_RESULT.json`
- **바이너리**: `c5_profiled_sharded_runner` (`4,063,184` bytes, SHA-256 `e40e2c036ddd389f2eb299a06b07d77441944d831a84d139b5b6842e31a99a47`)
- **원시 JSON 보존 경로**: `/home/cosmosapjw/vigilode-preserved/20261206-owner-decisions/raw/c5`
- **전체 프로토콜 상태**: **`PROTOCOL_COMPLETE_WITH_SOLVER_FAILURES`**
  - `all_dimensions_outer_exit_zero = true` (6개 차원 전원 크래시·워치독·예산소진·타임아웃 `0`건, 총 벽시간 **`2214.956s`** = `36m 55s`)
  - `all_dimensions_solver_complete_ok = false` (`n = 25..400` 5개 차원은 `PROTOCOL_COMPLETE_ALL_ARMS_OK`, **`n = 800`에서 비전처리 matrix-free 5개 arm 전부 `0/7` `GMRES_EXHAUSTED`**)
- **호스트 `/proc/loadavg` (캠페인 전 / 후)**: `0.93 1.27 1.26` → `2.37 2.11 1.86`

| `n` | Preflight 벽시간 (`s`) | Rotated 벽시간 (`s`) | `outer_exit_zero` | `solver_complete_ok` | `dimension_protocol_status` | `comparable` 완주 승자 | 비고 (GMRES 소진 / 타임아웃 / 거부 사유) |
|---:|---:|---:|---|---|---|---|---|
| `25` | `N/A` | `4.570` | `true` | `true` | `PROTOCOL_COMPLETE_ALL_ARMS_OK` | `dense` (`0.0077s`) | 6/6 arm `7/7 COMPLETE_OK`, 최대 `wrms_tol = 1.68e-4` |
| `50` | `N/A` | `25.898` | `true` | `true` | `PROTOCOL_COMPLETE_ALL_ARMS_OK` | `dense` (`0.0189s`) | 6/6 arm `7/7 COMPLETE_OK`, `r10_par6 = 0.385x` |
| `100` | `N/A` | `59.691` | `true` | `true` | `PROTOCOL_COMPLETE_ALL_ARMS_OK` | `dense` (`0.0598s`) | 6/6 arm `7/7 COMPLETE_OK`, `r10_par6 = 0.644x` |
| `200` | `N/A` | `145.853` | `true` | `true` | `PROTOCOL_COMPLETE_ALL_ARMS_OK` | `dense` (`0.2881s`) | 6/6 arm `7/7 COMPLETE_OK`, `r10_par6 = 0.922x` (최대 근접) |
| `400` | `71.459` (`ALL_OK`) | `638.202` | `true` | `true` | `PROTOCOL_COMPLETE_ALL_ARMS_OK` | `dense` (`1.6082s`) | 6/6 arm `7/7 COMPLETE_OK`, `r10_par6 = 0.612x`, `wrms_tol <= 8.79e-2` |
| `800` | `126.882` (`SOLVER_FAILURES`) | `1142.071` | `true` | **`false`** | `PROTOCOL_COMPLETE_WITH_SOLVER_FAILURES` | **`dense` 단독 완주 (`19.5865s`)** | 비전처리 MF 5개 arm 전원 `0/7` (`9/9 GMRES_EXHAUSTED`): `mf_ind_*` `t=0.4548`, `mf_ind_r10_*` `t=0.4783`, `mf_block` `t=0.0461`; 불완전 궤적 속도 비교 전원 거부(`valid_speedup_vs_dense = null`) |

### 5.3 `n = 800` 과학적 발견 및 불공정 비교 거부 실증

| Arm (`n = 800`) | Retained `COMPLETE_OK` | 종료 상태 (9/9 슬롯) | 도달 시각 `t_reached` | `median_seconds_complete_only` | `raw_median_diagnostic` (비교 금지!) | `valid_speedup_vs_dense` | 판정 |
|---|---:|---|---:|---:|---:|---:|---|
| `dense` | **`7/7`** | `COMPLETE_OK` (9/9) | `1.0000` | **`19.5865s`** | `19.5865s` | `1.000` | 정상 완주 기준선 |
| `mf_independent_seq` | `0/7` | `GMRES_EXHAUSTED` (9/9) | `0.4548` | `null` | `38.0893s` | `null` | 비교 거부 (`GMRES exhausted 600 Arnoldi vectors`) |
| `mf_independent_par6` | `0/7` | `GMRES_EXHAUSTED` (9/9) | `0.4548` | `null` | `8.0059s` | `null` | 비교 거부 — **원시 `8.01s`를 `19.59s`와 비교하면 허위 `2.45x` 승자 오류 발생!** |
| `mf_independent_r10_seq` | `0/7` | `GMRES_EXHAUSTED` (9/9) | `0.4783` | `null` | `23.0685s` | `null` | 비교 거부 (`GMRES exhausted 600 Arnoldi vectors`) |
| `mf_independent_r10_par6` | `0/7` | `GMRES_EXHAUSTED` (9/9) | `0.4783` | `null` | `7.9888s` | `null` | 비교 거부 — **원시 `7.99s`를 `19.59s`와 비교하면 허위 `2.45x` 승자 오류 발생!** |
| `mf_block` | `0/7` | `GMRES_EXHAUSTED` (9/9) | `0.0461` | `null` | `30.2238s` | `null` | 비교 거부 (`block GMRES exhausted 600 search directions`) |

이 실측 결과는 (1) 원래 `c5_measured_crossover_paired_interleaved`가 `n = 25..400`에서는 6개 arm 모두 정상 완주하되 `dense`가 모든 차원에서 우세하며, (2) `n = 800`에서는 비전처리 600-Arnoldi GMRES / 600-direction BlockGMRES가 강성 Fisher 1D 문제의 $O(N^2)$ 조건수에서 결정론적으로 소진되어 `t_end = 1.0`에 도달하지 못함을 증명한다. 따라서 **하네스 `exit 0` (`all_dimensions_outer_exit_zero = true`)과 솔버 완주 성공(`all_dimensions_solver_complete_ok = false`)의 엄격한 분리** 및 **불완전 궤적 승자 비교 거부**가 필수적임을 실증하였다.

