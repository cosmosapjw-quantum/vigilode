# Lane B: 커버리지 타임아웃 런타임 분해 및 Source-Pin Provenance 보고서

- **단위 / 날짜**: `VIGILODE-REL-BLOCKERS-20261206` / 2026-12-06 (Asia/Seoul)
- **기계 판독 원시 결과**: [COVERAGE_DECOMPOSITION_RESULT.json](COVERAGE_DECOMPOSITION_RESULT.json)
- **Source-Pin Epoch v2 제안서**: [EPOCH_MIGRATION_PROPOSAL_KO.md](../source_pins/EPOCH_MIGRATION_PROPOSAL_KO.md) / [EPOCH_MIGRATION_SPEC.json](../source_pins/EPOCH_MIGRATION_SPEC.json) / [PROVENANCE_VERIFY.json](../source_pins/PROVENANCE_VERIFY.json)
- **불변성 및 범위 원칙**:
  - 기존 테스트 파일(`ppsw1_linear_backend_contracts.rs`, `ppsw1_6b_contracts.rs`, `ptsw2b_contracts.rs`) 및 솔버 수치 의미는 일체 수정하지 않았다.
  - 모든 계측은 별도 진단 예제(`frg_spatial_portfolio_probe`, `frg_c5_crossover_arm_probe`)와 외부 프로세스 상한(`run_coverage_probes.py`)으로 분리 기록했다.
  - 이 유계 진단 결과는 전체 normal/ignored coverage gate의 `PASS` 대체물이 아니며, 전체 coverage는 여전히 `INCOMPLETE`이다.

---

## 1. `spatial_adjoint_contracts` 300초 타임아웃의 실측 원인 국소화

### 1.1 핵심 판정
- **`source_owned_primal_replay_portfolio`는 무한루프나 hang이 아니다.**
  - 단독 실행 결과:
    - `--profile measurement`: **exit `0`, `2.818s`**, stdout `1.95 MiB`
    - `dev` 프로파일(`CARGO_PROFILE_DEV_DEBUG=0`): **exit `0`, `23.849s`**, stdout `1.95 MiB`
- **실제 300초 타임아웃 원인**: `spatial_adjoint_contracts` 바이너리 내부 **58개 테스트 전체의 비최적화 `dev` 누적 계산량**이다.
  - 58개 테스트 각각을 `dev` 프로파일에서 개별 실행(`portfolio` 45초, 기타 15초 상한)한 결과, **누적 실행 시간 하한만 `676.99s`**에 달하며 **10개 대형 `*_portfolio` 테스트가 각각 단독으로 `45s`를 초과**했다(`density_pool_actual_portfolio`, `subset_sparse_actual_portfolio`, `embedded_goal_actual_portfolio`, `fast_residual_native_actual_portfolio`, `flat_arena_actual_portfolio`, `stiff_spatial_adjoint_actual_portfolio`, `defect_budget_actual_portfolio`, `compact_adaptive_partition_portfolio`, `shared_spatial_adjoint_actual_portfolio`, `early_native_adjoint_portfolio`, plus `shifted_stage_actual_native_adjoint > 15s`).
  - `source_owned_primal_replay_portfolio` 자체는 전체 58개 중 **14위(`23.83s`)**에 불과하며, 알파벳 순 실행에서 앞선 45개 테스트가 이미 약 280초와 `175.9 MB`의 JSON stdout을 소진한 직후 300초 상한에 걸린 것이다.

### 1.2 `source_owned_primal_replay_portfolio` 6개 격자별 분해 (`measurement`, 60초 상한)
별도 프로브 `frg_spatial_portfolio_probe`로 원래 `DiffusionGrid`·4개 초기조건·`NativeRoute::Paired`·2개 goal(`mass`/`local`)·2개 budget(`1e-8`/`1e-10`)·6개 후보 및 0-할당 단언(`alloc_requests == 0`)을 그대로 실행한 결과:

| 격자 (`case`) | 차원 `n` | 전체 시간 (`s`) | Setup (`s`) | 최장 셀 (`goal/budget/candidate`) | 셀 시간 (`s`) | solve 힙 할당 |
|---|---:|---:|---:|---|---:|---:|
| `box2_small` | 32 | `0.0044` | `0.0000` | `mass/1e-8/Baseline` | `0.000149` | `0` |
| `box3_small` | 64 | `0.0095` | `0.0001` | `mass/1e-10/CenteredFirst` | `0.000469` | `0` |
| `sphere_odd` | 45 | `0.0133` | `0.0000` | `local/1e-10/CenteredFirst` | `0.000676` | `0` |
| `holdout_sphere153` | 153 | `0.1026` | `0.0002` | `local/1e-8/CenteredFirst` | `0.005449` | `0` |
| `sphere128` | 128 | `0.1704` | `0.0001` | `local/1e-8/CenteredFirst` | `0.008805` | `0` |
| **`sphere512`** | **512** | **`2.4637`** | `0.0005` | `local/1e-8/CenteredFirst` | **`0.126158`** | `0` |

- `sphere512` 1개 격자가 전체 포트폴리오 계산 시간의 **`89.1%`**를 차지하며, 모든 6개 격자×24개 셀에서 `alloc_requests == 0`과 기존 baseline 비트 일치를 재확인했다.

---

## 2. `ppsw1_linear_backend_contracts::c5_measured_crossover_paired_interleaved` 36셀 분해

### 2.1 정적 사실 vs 실측 런타임 위치의 엄격 분리
- **정적 사실 (Static fact)**: `ppsw1_linear_backend_contracts.rs::run()`의 `while sess.state().t < t_end` 루프에는 시도 횟수 상한이나 스텝 언더플로 가드가 없다.
- **실측 결과 (Empirical locus — 36개 `(n, arm)` 1-rep 15초 유계 프로세스, `measurement` 프로파일)**:
  - **부동소수점 정체(`t + hh == t`) 및 무한루프: 36셀 전부 `0`건 (`any_stagnation_t_plus_hh_eq_t_observed = false`).**
  - `n in {25, 50, 100, 200}`의 **24개 셀 전부**는 `15s` 이내에 `t = 1.0`까지 정상 완료(`status = ok`)했다.
  - 타임아웃의 실제 원인은 **정적 가드 부재로 인한 무한 정체가 아니라, `n = 400, 800`에서의 비전처리 Krylov·밀집 LU 계산량 누적 × 9회 반복(`2 warmup + 7 timed`)**이며, **`n = 800`에서는 `t ≈ 0.45~0.48` 구간에서 GMRES 600-Arnoldi 한계 소진(`LinearSolve`)이 실제로 발생**한다.

### 2.2 `n = 25..800` 핵심 실측표 (1-rep, 15초 OS 상한; `par6`은 역사적 `c5` 계약대로 `RAYON_NUM_THREADS=6`)

| `n` | `arm` | `RAYON` | 상태 / 종료 | 벽시간 (`s`) | 도달 `t` | 시도 (`acc / rej`) | `t+hh==t` | 선형 작업 요약 |
|---:|---|---:|---|---:|---:|---|---:|---|
| 200 | `dense` | 1 | `ok` | `0.314` | `1.0` | `569` (`569 / 0`) | 0 | LU 569 |
| 200 | `mf_independent_seq` | 1 | `ok` | `8.526` | `1.0` | `569` (`569 / 0`) | 0 | GMRES 완료 |
| 200 | `mf_independent_par6` | 6 | `ok` | `1.716` | `1.0` | `569` (`569 / 0`) | 0 | GMRES 완료 |
| 200 | `mf_block` | 1 | `ok` | `4.320` | `1.0` | `569` (`569 / 0`) | 0 | BlockGMRES 완료 |
| 400 | `dense` | 1 | `ok` | `1.717` | `1.0` | `670` (`670 / 0`) | 0 | LU `670` |
| 400 | `mf_independent_seq` | 1 | **`TIMEOUT_15S`** | `15.002` | `0.5051` | `614` (`614 / 0`) | 0 | `338,220` GMRES iters, `354,909` JVPs |
| 400 | `mf_independent_par6` | 6 | `ok` | `3.569` | `1.0` | `670` (`670 / 0`) | 0 | `412,200` GMRES iters, `431,130` JVPs |
| 400 | `mf_independent_r10_seq` | 1 | `ok` | `7.475` | `1.0` | **`9,904`** (`9,647 / 257`) | 0 | `restart=10`으로 스텝 14.8배 폭증 (`898,360` iters) |
| 400 | `mf_independent_r10_par6` | 6 | `ok` | `2.618` | `1.0` | **`9,904`** (`9,647 / 257`) | 0 | 동일 궤적, 6스레드 가속 |
| 400 | `mf_block` | 1 | **`TIMEOUT_15S`** | `15.004` | `0.1502` | `525` (`525 / 0`) | 0 | `61,925` block iters, `130,475` JVPs |
| 800 | `dense` | 1 | **`TIMEOUT_15S`** | `15.004` | `0.0614` | `561` (`561 / 0`) | 0 | `800×800` LU `561`회 (`h0=3.90e-7`) |
| 800 | `mf_independent_seq` | 1 | **`TIMEOUT_15S`** | `15.004` | `0.0398` | `529` (`529 / 0`) | 0 | `214,380` GMRES iters, `227,475` JVPs |
| 800 | `mf_independent_par6` | 6 | **`LinearSolve` 조기종료** | `8.076` | `0.4548` | `709` (`708 / 0`) | 0 | **`GMRES exhausted 600 Arnoldi vectors`** (`583,200` iters) |
| 800 | `mf_independent_r10_seq` | 1 | **`TIMEOUT_15S`** | `15.004` | `0.2294` | `13,906` (`13,470 / 436`) | 0 | `884,920` iters, `1,223,720` JVPs |
| 800 | `mf_independent_r10_par6` | 6 | **`LinearSolve` 조기종료** | `7.825` | `0.4783` | **`17,633`** (`17,131 / 501`) | 0 | **`GMRES exhausted 600 Arnoldi vectors`** (`1,486,270` iters) |
| 800 | `mf_block` | 1 | **`TIMEOUT_15S`** | `15.004` | `0.0299` | `508` (`508 / 0`) | 0 | `40,810` block iters, `87,982` JVPs |

- **9-rep 전체 `c5` 비용 투영**: `n = 400`만 해도 단일 반복이 `> 45s`(9회 반복 `> 400s`), `n = 800`은 `dense`·`mf_independent_seq`·`mf_independent_r10_seq`·`mf_block` 4개 arm 모두 단일 반복에 `>> 15s`(9회 반복 기준 수천 초)가 소요된다. 또한 `n = 800`에서 비전처리 `GMRES(600)`은 `t ≈ 0.45~0.48`에서 기저 소진으로 `Err`를 반환한다(따라서 `c5`의 `run()`은 `Err`에서 `break`하지만, 순차 arm들은 그 지점 도달 전 이미 수십 초/반복을 소모한다).

---

## 3. Source-Pin Provenance 및 Epoch v2 전환 제안 요약

- `source_pins/PROVENANCE_VERIFY.json`: `verify_source_baseline.py --scope provenance` 및 `--scope worktree` 모두 exit `0`. 단 `472004029d -> 341a123922` 간 16개 핀 부분집합은 0건 변경이나, 전체 저장소에는 450개 파일(`crates/**` 28개 포함) 차이가 있음을 정직하게 공개했다.
- `source_pins/EPOCH_MIGRATION_SPEC.json` 및 `EPOCH_MIGRATION_PROPOSAL_KO.md`: **VR2-A no-repin 보호 유지**(`g3`/`h2` 원문 미수정, `FAIL` 보존), 6개 변경 파일의 비동등성(`rodas5p_matrix_free_fast.rs`의 무조건적 `frg_eta_weights`/선행 `jvp_operator` 할당, `lib.rs`의 `research-gates` 피처 가시성 축소) 명시, 그리고 5개 정량 게이트(`G-E2-1`~`G-E2-5`)와 비파괴 이중-Epoch 아키텍처를 소유자 의사결정안으로 제출했다.
