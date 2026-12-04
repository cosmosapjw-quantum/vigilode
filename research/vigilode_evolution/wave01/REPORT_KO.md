# VIGILODE-EVO-v1.0 `wave01` 최종 마감 보고서 (`R1–R10` 및 `C1–C10`)

- **실행 단위**: `VIGILODE-EVO-v1.0` / `wave01` (`W1`: `TRI_GARK5`, `RESIDUAL_LIFT`, `KRYLOV_TRANSPORT`)
- **전용 브랜치**: `research/vigilode-coevolution-20261204-wave01` (인계 `P0` 마감 커밋 `7086b2021b6092ddb77f646b797c701154ba5f00`에서 분기; 출발 계보 `a890b8c9f7f68765897f9856f6bcdceb74cb943e`)
- **측정 실행 커밋 (`EXEC_SHA`)**: `c4226f9ab0fa6d4dc59a88ade7e773b2e28a9bf6`
- **P0 / 동결 RDI / 82개 Seed Pin 무결성**: `evolution.py preflight EVOLUTION_SSOT.json` `82/82` `PREFLIGHT_VERIFIED` (`Cargo.toml`, `Cargo.lock`, `EVOLUTION_SSOT.*`, `20261204/**`, `vigilode_rdi/**`, `wave01/{PREFLIGHT,PROPOSALS,TASKS}.json` 무수정)
- **원 `G0` 판정 및 생산 기본값**: **`original_G0_achieved = false`**, **`production_default_changed = false`**, **`timing_authority = "diagnostic_only"`**, **`actual_budgeted_choice = false`** (`wave02` 자동 실행 금지 준수)

---

## 1. 상태 분리 요약 (이론 · 수치 · 구현 · 환경 · 권한)

| 영역 | 상태 | 핵심 근거 |
| :--- | :--- | :--- |
| **이론 (`R1–R10`)** | `VERIFIED_AND_FROZEN` | 활성 12개 제안(+비활성 alias 5개) 및 26개 모듈 그룹(`M01–M26`, 376개 Rust 파일) 전수 검토. 정확 유리수(`Fraction`) 검산으로 `TRI_GARK5` 4건(`#01,#04,#07,#10`)과 저완화 `RESIDUAL_LIFT` 2건(`#08,#11`)을 코딩 전 반증(`REFUTED_THEORY_GATE`), 3건(`#05,#09,#12`) 예산 보류, 3건(`RL-02`, `KT-06`, `KT-03`) + seed 2건 선택(`R10_THEORY_FREEZE.json`). |
| **수치 (`C6–C9`)** | `VERIFIED_WITH_SCOPED_CAVEATS` | `RL-02`는 비선형 고전 3차(`NL2`), 강성 `PR2` ~4.4차, 순수 `L`(`N=0`) 정확 5차+질량보존을 입증하고 tight 구간(`NL2`, `PR2 @ 1e-6/1e-8`, `IMEX-5`, `IMEX-6`, `H08`, `H03/H05 @ 1e-8`)에서 `RL-seed` 대비 우위, loose `PR2 @ 1e-4` 및 `ark43-direct` 대비 `IMEX-5`/`NL2`에서는 열세. `KT-06`은 중립(`0.995x–1.039x`). `KT-03`은 `IMEX-5 @ 1e-4/1e-6`·`IMEX-6 @ 1e-4`에서 PDE matvec 3.0%–11.4% 절감하나, `IMEX-6 @ 1e-6`·`IMEX-5 @ 1e-8`·`H07/H08` 가속은 `solve_gmres_into` vs `solve_gmres` 구현 교란임. |
| **구현 (`C5–C9`)** | `VERIFIED_POST_C9_ZERO_ALLOC_AND_TRUE_RESIDUAL` | 추가형 opt-in `crates/rodas5p-integrators/src/evo_wave01.rs`(`evo_wave01.rs` `clippy` 경고 0건, `rustfmt` 통과). `C9` 단일 수정 후 `KT-03` `IMEX-6 @ 1e-6` 힙 할당이 `110,183회(492.7 MB)` → `184회(fresh)` / `125회(42.5 KB, reuse; 99.991% 절감)`로 감소, `VG-1` 0-할당 테스트(`RL-02` + `KT-03` `2/2`), 계약 테스트(`6/6`), `P0` 회귀(`9/9`, `13/13`), `test_evolution.py`(`15/15`) 전원 통과. |
| **환경 (`C8/Post-C9`)** | `SHARED_LOCAL_HOST_DIAGNOSTIC_ONLY` | 공유 로컬 Linux 호스트 `Core 0`, 단일 수치 스레드(`1`), `timeout 120s`, `prlimit 8GiB`, 오프라인 `E4` 벤더 동결. 누적 `wave01` wall time = **`6,159.8 s < 7,200 s`** (`C8` 원시 `4,371.56 s` + 외부 16건 `~150 s` + 취소된 post-C9 초기 실행 `975 s` + Option B 완료 `663.2 s`). |
| **권한 (`Permission`)** | `STRICTLY_SEPARATED_NO_DEFAULT_OR_G0_CHANGE` | `RL-02/RL-seed`는 선언된 `split L + 해석적 J_N JVP`, `KT-*`는 선언된 고정 `L(n ≤ 8192)` 권한이며 `H06`(`L(t)`)·`H10`(비선형 강성 `G(y)`)에서 명시적 `unsupported` 반환(14/14). JVP-only `G0`와 혼합 금지. |

---

## 2. `R1–R10` 이론 반증 및 12개 제안 전체 분모

| 구분 | 제안 번호 / ID | 판정 | 핵심 사유 |
| :--- | :--- | :--- | :--- |
| **`TRI_GARK5`** | `#01, #04, #07, #10` | **`REFUTED_THEORY_GATE`** | 정확 `Fraction` GARK 2차 결합 결함 `1/2`, shared-clock 비일치, 2×2 비가환/비자율 기울기 `1.010–1.011`, 순수 `I` 분할 시 `ARK43` 4차 상한. 코딩 예산 0 소모. |
| **`RESIDUAL_LIFT`** | `#08 (m=1, ω=3/4)`, `#11 (m=2, ω=1/2)` | **`REFUTED_THEORY_GATE`** | 저완화로 `(1-ω)^m = 1/4` 예측기 결함 잔존; `NL2=1.99`, `PR2=1.10`으로 차수 향상 0. |
| **`RESIDUAL_LIFT`** | `#05 (m=1, ω=1)` | **`DEFERRED_BUDGET`** | 유효한 차수 상승(`PR2=1.91`)이나 `#02`에 엄격 열세; `implementation_budget=3` 한도 하 보류. |
| **`KRYLOV_TRANSPORT`** | `#12 (k=4)`, `#09 (k=8)` | **`DEFERRED_BUDGET`** | `every-shift` QR 부동소수점 연산량이 `#03 (k=2)`보다 큼(`73,958n`/`79,170n` vs `73,121n`); 예산 보류. |
| **구현 선택 1/3** | **`RL-02` (`#02`: `m=2, ω=1`)** | **`ADOPTABLE_SCOPED`** | 원 8-스테이지 `RODAS5P` 상태단위 `K`·`raw_stage_allowance`·사차 dense output·`J_N` JVP 2회 보정; `RL-seed (m=0)`와 동일 권한 비교. |
| **구현 선택 2/3** | **`KT-06` (`#06`: `k=0, η=1/5`)** | **`REJECTED_NEUTRAL`** | `recycle_dimension=0` 명시적 `solve_gmres` bypass + 활성 `inner_fraction=1/5`; `KT-seed (η=1/10)` 대비 중립. |
| **구현 선택 3/3** | **`KT-03` (`#03`: `k=2, η=1/10`)** | **`HOLD_CONFOUNDED_NEEDS_POOLED_SEED`** | `W_σ U = U - σ L U` 물리 이미지 전송 + `every-shift` QR + 실잔차 인증; `KT-seed` 대비 구현 교란 분리 필요. |
| **비활성 alias** | 5건 (`PROPOSALS.json`) | 사전 제거 (`discarded_inactive_aliases=5`) | `sweeps=0` 시 `relaxation` 비활성 등 선언된 불변량에 따라 제외(전체 분모 유지). |

> **정오표(동결 `R7` 무수정 유지)**: 동결된 `theory/R7_DISCRIMINATING_CHECKS.json:742` 서술 문장에 `"order from 1 (seed) to 3"`으로 적힌 부분은 오기이며, 동일 파일 `L422`·`R5`·`R8`의 정확 수치는 `NL2` 고전 차수 `2 (seed) → 3 (RL-02)`, 강성 `PR2` `~1.11 → ~4.42`이다.

---

## 3. `C9` 독립 적대적 감사 및 단일 수정 패스 실증

단일 독립 읽기 전용 감사자(`da2b9236-cfdb-4a9d-bfdd-19e6da8f3821`)는 최초 판정 **`CHANGES_REQUESTED`**(`MAJOR 3건`, `MINOR 3건`, `NOTE 1건`)를 제출했다. 단일 수정 패스 후 `EXEC_SHA = c4226f9a` 실바이너리로 검증한 전후 비교는 다음과 같다:

| 지적 ID | 결함 (Pre-C9 `C8`) | Post-C9 실바이너리 검증 (`EXEC_SHA = c4226f9a`) |
| :--- | :--- | :--- |
| **`C9-F01` (MAJOR)** | `KT-03`이 `GmresWorkspace::default()`를 사용해 `IMEX-6 @ 1e-6`에서 **`110,183`회 (`492.7 MB`)** 힙 할당(`VG-1` 위반); `KT-03` vs `KT-seed` 가속이 `solve_gmres_into` vs `solve_gmres`(`5,540,126`회 / `9.23 GB`) 교란. | `GmresWorkspace::with_ls_workspace()` + 사전 `LeastSquaresWorkspace` 사이징으로 **`184`회 (`fresh`) / `125`회 (`42.5 KB`, `reuse`, 99.991% 절감)** 달성; `VG-1` 0-할당 테스트 추가 통과(`2/2`). 교란을 명시하고 `KT-03`을 **`HOLD_CONFOUNDED_NEEDS_POOLED_SEED`**로 보류. |
| **`C9-F02` (MAJOR)** | `KT-03`이 `wx0_live`를 버리고 `wx0`로 잔차 계산, `1e-9` 고정 문턱값, 최종 실잔차 미검증. | 1스테이지 불일치 문턱값을 `min(1e-9*scale, 0.25*tol)`로 강화하고 `Some(&carry.x0)`를 `solve_gmres_into`에 전달해 전 스테이지 `||b - W_σ u||_2 ≤ tol` 실잔차 인증(`tol=1e-11` 테스트 통과, `live_residual_mismatches=0`). |
| **`C9-F03` (MAJOR)** | `callbacks` 감사에서 `kt-*` 선형 백엔드, `rl-02` JVP, `rodas-mf` 콜백이 `0`회 미계측. | 고정 pin `instrumentation.rs` 무수정 상태로 `TimedKrylovTransport`·`case.full`·`rl-*` 결합 보고 구현: `IMEX-6 kt-03` `solve_shifted=(10000, 4.0319s)`, `rl-02` `full_jvp=870`, `rodas-mf` `full_jvp=(9409, 0.0195s)` 정상 계측. |
| **`C9-F04` (MINOR)** | `FatalCallback` 시 prefix/카운터 유실, 거절 sweep 누락, 비자율 `df_dt=None` 묵인, `rl-seed` `estimator_order=3`. | `FatalCallback` 부분 `Ok` 반환(prefix+카운터 보존), 거절 sweep 누적, 비자율 `df_dt` fail-closed 거부, `sweeps=0` `estimator_order=2` 적용 및 4개 테스트 통과. |
| **`C9-F05/F06/F07`** | `reuse` `stats` 이중 집계, `WorkCounters.recycle_*` 0, `C2`/`C3` 오기, `fort.17`/`.mypy_cache`, 중복 `(cand_rtol, base_rtol)` 집계. | `reset_stats()` 추가(`IMEX-6 reuse` `prepares=2000, solves=10000`), `recycle_*` 집계, `C2`/`C3` 정정, 잔여 파일 제거, Post-C9 `39 → 35` 쌍 중복 제거. |

---

## 4. 핵심 실험 결과 (동일 계약 Post-C9 Train · 교차 대조군 · 진단 `H03–H10` · 외부 16건)

### 4.1 동일 계약 Post-C9 Train 쌍측정 (`3 warmup + 15 alternating blocks`, `10,000` bootstrap `seed=20261204`, `diagnostic_only`)

65/70 `(pair, lifecycle)` 셀 완료 (`65/65` `valid_all_15_blocks`, `260/260` 감사 수치·`WorkCounters` 동치성 100%; 5셀은 `7,200s` wall cap 보호로 명시적 `not_run_post_c9_wall_cap_guard` 처리).

| Case | Target | Pair | `fresh` 중앙 가속 `[95% CI]` | `reuse` 중앙 가속 `[95% CI]` | `linear_matvecs` (cand/base) | 해석 / 귀속 |
| :--- | :---: | :--- | :---: | :---: | :---: | :--- |
| `NC2` | `1e-4` | `rl-02 vs rl-seed` | `1.630x [1.586, 1.701]` | `3.034x [3.010, 3.046]` | `1,125 / 2,595` | 스텝 `173 → 15` (순수 알고리즘 차수 상승) |
| `NL2` | `1e-8` | `rl-02 vs rl-seed` | `3.032x [2.985, 3.088]` | `5.361x [5.141, 5.395]` | `2,250 / 8,430` | 스텝 `562 → 30` (고전 차수 `2 → 3`) |
| `PR2` | `1e-4` | `rl-02 vs rl-seed` | **`0.807x [0.791, 0.824]`** | **`0.359x [0.355, 0.366]`** | `975 / 195` | **열세**: 느슨한 허용오차에서 2-sweep 스텝당 비용이 스텝 절감을 상회 |
| `PR2` | `1e-6` | `rl-02 vs rl-seed` | `1.451x [1.417, 1.486]` | `1.930x [1.916, 1.983]` | `2,175 / 2,910` | 강성 차수 상승 교차점 돌파 |
| `PR2` | `1e-8` | `rl-02 vs rl-seed` | `3.077x [3.002, 3.139]` | `4.595x [4.546, 4.694]` | `3,300 / 10,665` | tight 강성 구간 강한 우위 |
| `IMEX-5` | `1e-6` | `rl-02 vs rl-seed` | `1.751x [1.746, 1.768]` | `1.786x [1.740, 1.806]` | `1,125 / 1,380` | PDE 스텝 절감 기반 우위 |
| `IMEX-6` | `1e-6` | `rl-02 vs rl-seed` | `1.283x [1.269, 1.292]` | `1.295x [1.289, 1.300]` | `2,175 / 1,770` | LU 분해 감소(`124 → 29`)로 우위 |
| `IMEX-5` | `1e-4` | `kt-03 vs kt-seed` | `1.730x [1.718, 1.740]` | `1.748x [1.736, 1.764]` | `3,310 / 3,494` | matvec `-5.3%` + 워크스페이스 교란 혼재 |
| `IMEX-5` | `1e-6` | `kt-03 vs kt-seed` | `1.804x [1.798, 1.813]` | `1.788x [1.781, 1.793]` | `5,891 / 6,497` | matvec `-9.3%` + 워크스페이스 교란 혼재 |
| `IMEX-5` | `1e-8` | `kt-03 vs kt-seed` | `1.612x [1.600, 1.615]` | `1.598x [1.590, 1.613]` | **`11,288 / 10,918`** | **교란 입증**: matvec `+3.4%` 증가에도 `184` vs `146,936` 할당 차이로 가속 |
| `IMEX-6` | `1e-4` | `kt-03 vs kt-seed` | `2.270x [2.267, 2.303]` | `2.249x [2.241, 2.265]` | `98,817 / 101,886` | matvec `-3.0%` + `184` vs `1.23M` 할당 교란 |
| `IMEX-6` | `1e-6` | `kt-03 vs kt-seed` | `2.141x [2.124, 2.148]` | *(wall cap guard; 1회 감사 125 alloc)* | **`425,999 / 412,000`** | **교란 입증**: matvec `+3.4%` 증가에도 `184` vs `5.54M` 할당 차이로 가속 |
| `NC2/NL2/PR2` | `1e-4..1e-8` | `kt-03 vs kt-seed` | `2.35x–8.43x` | `5.80x–8.18x` | `66–16,879 / 176–44,992` | **퇴화 `k = n = 2`** 전공간 투영(PDE 성능 일반화 불가) |
| 전 케이스 | `1e-4..1e-8` | `kt-06 vs kt-seed` | `0.995x–1.033x` | `0.996x–1.039x` | 거의 동일 | **중립 (`REJECTED_NEUTRAL`)** |

### 4.2 교차 대조군 (`C8` Pre-C9, 권한 구분 필수) 및 진단 `H03–H10`

- **`KT-03` vs `K1` (동일 고정-`L` Krylov)**: `PR2 @ 1e-6` `1.172x fresh` 우위이나, PDE `IMEX-5 @ 1e-6` **`0.437x`** (`mv 5,756 vs 4,522`), `IMEX-6 @ 1e-6` **`0.230x`** (`mv 416,000 vs 224,620`)로 `K1`에 열세 (`K1`은 열별 조기 종료 + `CurrentWProjection(cap=8, prefix=4)` 사용).
- **`RL-02` vs `ark43-direct` / `rodas-mf` (교차 권한)**: `PR2 @ 1e-6`에서 `RL-02`는 `ark43-direct` 대비 **`2.901x fresh / 7.384x reuse`** 우위, `IMEX-5 @ 1e-6`에서 JVP-only `rodas-mf` 대비 **`14.496x`** 우위이나, `ark43-direct` 대비 `IMEX-5` **`0.264x`**·`NL2` **`0.224x`**로 열세.
- **진단 `H03/H05/H06/H08/H10` (`not_fresh_holdout`)**:
  - `H05 @ 1e-8`: 모든 `ARK43`/`KT`/`K1`/`ark43-direct`가 `10,000`-시도 한도 도달(`incomplete`)인 반면 `RL-02`는 **`61` 스텝**으로 완주 (`RL-seed` `546` 스텝). `H03 @ 1e-8`에서도 `RL-seed` `incomplete` 대비 `RL-02` `614` 스텝 완주.
  - `H08 @ 1e-6` (Post-C9 쌍측정): `rl-02 vs rl-seed` **`2.310x fresh / 2.411x reuse`**, `kt-03 vs kt-seed` `1.317x fresh / 1.409x reuse` (`mv 1,703/1,648`, 교란).
  - `H06`(`L(t)`) 및 `H10`(비선형 강성 `G(y)`): 고정-`L` 7개 arm `14/14` 명시적 `unsupported` 거부, `rodas-mf` 정상 완주.

### 4.3 외부 Solver 비교 (`C8_EXTERNAL_COMPARISON.json`, 16개 작업: 성공 14 · `unsupported` 1 · `timeout` 1)

`unavailable`(`fortran_irkc` on `H08`) 및 `timeout`(`diffrax_kencarp4_jit` on `H07`)은 **승리 0건** 처리. 외부 `warm_wall_seconds`는 프로세스 기동·import·JIT 시간을 제외하며 `diagnostic_only`이다. `IMEX-6`은 외부 `12-pt V2` vs 내부 train `11-pt H0` 시계 차이로 별도 표 유지(교차 비율 미산출).

- **`H07` (`rtol=1e-6`, 동일 12-pt V2 clock)**:
  - 고정-`L` Krylov: `VigilODE k1` (`2.94e-6`, `0.0043s`) < `Julia KenCarp4 GMRES` (`5.90e-6`, `0.0078s`) < `Fortran FARKODE` / `C SUNDIALS ARK436 SPGMR` (`3.86e-6`, `0.0177s`) ≈ `wave01 kt-03` (`2.94e-6`, `0.0193s`) < `kt-seed` (`0.0475s`).
  - 희소/분할 `L`: `VigilODE ark43-direct` (`2.94e-6`, `0.00051s`) < `C SUNDIALS KLU` (`3.86e-6`, `0.00087s`) < **`wave01 rl-02`** (`1.26e-7`, `0.00198s`) < `SciPy Radau sparse` (`9.43e-8`, `0.00624s`) < `Fortran PIROCK` (`3.10e-7`, `0.0891s`); `Diffrax KenCarp4 JIT` = `timeout`.
- **`H08` (`rtol=1e-6`, 동일 12-pt V2 clock, `not_fresh_holdout`)**:
  - 고정-`L` Krylov: `VigilODE k1` (`5.50e-6`, `0.0053s`) < `Fortran/C SUNDIALS ARK436 SPGMR` (`2.03e-6`, `0.0076s`) << `wave01 kt-03` (`5.50e-6`, `0.0664s`).
  - 전체/희소/분할: `C CVODE BDF SPGMR` (`3.07e-6`, `0.00325s`), `Julia RODAS5P sparse` (`1.48e-9`, `0.00589s`), `VigilODE ark43-direct` (`5.50e-6`, `0.0101s`), `C KLU` (`2.03e-6`, `0.0137s`), `SciPy BDF sparse` (`1.03e-6`, `0.0207s`), **`wave01 rl-02`** (`4.37e-7`, `0.0269s`) < `rl-seed` (`6.33e-7`, `0.0664s`); `Fortran IRKC` = `unsupported`.

---

## 5. 분리 공진화 원장 및 미해결 조건

- **`ledgers/performance.jsonl`**: `evolution.py record`로 기록된 **`65`건**의 중복 제거 `MATCHED` `train` 동일계약 쌍(`read_ledger` 리플레이 100% 검증; 진단·홀드아웃·실패·스킵 셀 0건).
- **`ledgers/witnesses.jsonl`**: `evolution.py witness`로 기록된 **`5`건**의 중복 제거 증거(`TRI_GARK5` 반증, `RESIDUAL_LIFT` 저완화 반증 및 교차점, `KT-03` 구현 교란 및 `k=n=2` 퇴화, `C9` `VG-1`/실잔차 수정, `H06/H10`·외부 경계).
- **`ledgers/harness_changes.jsonl`**: **`0`건** (`tools/vigilode_evolution`·`tools/mathharness_vigilode` 코드 변경 없음).
- **미해결 조건**: (1) fresh holdout 미실행(`W6` 유보), (2) `KT-03`의 pooled `solve_gmres_into` 비재활용 대조군 및 열별 조기 종료 비교 필요, (3) 원 `G0` 미달성, (4) 차수 5 기반 `TRI_GARK5` 미구축, (5) `wave02`(`SHIFTED_STRUCTURE`, `KRYLOV_TRANSPORT`, `PHI_SOURCE`) 실행은 [NEXT_WAVE_PACKET.json](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave01/NEXT_WAVE_PACKET.json)에 체크포인트만 남기고 경계에서 중단함.
