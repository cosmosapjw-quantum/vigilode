# VIGILODE-EVO-v1.0 — `wave02` (`W2`) 종합 완료 보고서 (`R1–R10` 및 `C1–C10`)

- **실행 단위**: `wave02` (`W2`: `SHIFTED_STRUCTURE`, `KRYLOV_TRANSPORT`, `PHI_SOURCE`)
- **브랜치**: `research/vigilode-coevolution-20261204-wave02`
- **출발 베이스**: `wave01` closeout `eb23798283e6723ba22e7a1a414b71e26b387934` (P0: `7086b2021b6092ddb77f646b797c701154ba5f00`, 계보 앵커: `a890b8c9f7f68765897f9856f6bcdceb74cb943e`)
- **측정 실행 커밋 (`EXEC_SHA`)**: `3e283493bf559ff49f73c6630c49e267d85f2a23`
- **거버넌스 상태**:
  - `timing_authority`: `"diagnostic_only"` (공유 로컬 리눅스 호스트, Core 0, 단일 수치 스레드)
  - `original_G0_achieved`: `false` (원래 G0 계약 미달성 및 무변경)
  - `production_default_changed`: `false` (모든 신규 커널은 opt-in 추가 모듈)
  - `fresh_holdout_executed`: `false` (`H08`은 기지 진단 케이스로 `eligible_learning: false` 격리 유지)
  - `unavailable_external_wins`: `0`
  - **경계 준수**: `wave02` 종료 시점에서 정지 (`wave03`–`wave06` 자동 실행 금지 준수)

---

## 1. 핵심 결론 요약 (Executive Summary)

`wave02`는 3개 문법(`SHIFTED_STRUCTURE`, `KRYLOV_TRANSPORT`, `PHI_SOURCE`)의 12개 활성 제안(+ 4개 비활성 alias 폐기)을 `R1–R10` 엄밀 이론 검증과 `C1–C10` 무할당 구현·동일오차 벤치마킹·독립 적대적 감사(`C9`)까지 완결하였다.

| 선정 후보 (Recipe ID) | 핵심 구성 | 최종 판정 | 핵심 실증 결과 (`diagnostic_only`) |
| :--- | :--- | :--- | :--- |
| **`SS-07`** (`248a3c00...`) | `SHIFTED_STRUCTURE`: `band-lowrank, rank=0`, `LowRankBorderedPreconditioner`, 실시간 CSC 잔차 검사 | **`HOLD_NARROW_BAND_CONTROL`** | 엄격 삼중대각(`NC2/NL2/PR2/IMEX-6/H03/H05`)만 수락, 비삼중대각/주기 경계(`IMEX-5/H07/H08/H09`)·`H06/H10`은 `unsupported` 명시 거절. `VG-1` `(0,0)` 무할당·정확 궤적 동치. `NC2/NL2/PR2`에서 `SS-seed` 대비 `1.096x–1.297x` 빠르나, `IMEX-6` (`n=256`)에서는 실시간 잔차 matvec 및 버퍼 복사 비용으로 `0.938x–0.953x` (단 `K1` 대비 `5.326x–17.533x` 고속). |
| **`KT-05`** (`58617e31...`) | `KRYLOV_TRANSPORT`: `recycle_dimension=4`, `every-shift`, `inner_fraction=1/10` + 필수 비혼란 대조군 **`KT-pooled-0`** | **`HOLD_POOLED_NOT_RECYCLING`** | **`wave01` C9-F01 완전 해명**: 할당형 `KT-seed` 대비 `IMEX-5` `1.491x–1.776x`, `IMEX-6` `2.149x–2.307x`, `H08@1e-6` `1.329x/1.400x` 빠르지만, **동일 풀링 워크스페이스 비재활용 대조군 `KT-pooled-0` (`k=0`) 대비** `IMEX-5` `0.927x–1.083x`, `IMEX-6` `0.981x–1.044x`, `H08@1e-6` `0.999x (fresh) / 0.974x (reuse)`로 대규모 PDE에서 순수 재활용 이득은 중립(퇴화 `2x2`인 `NC2/NL2/PR2`에서만 `1.316x–3.280x`). `KT-03` (`k=2`) 대비 `0.882x–1.023x`, `K1` 대비 `0.226x–0.562x` (`H08` `0.056x–0.062x`). |
| **`PS-12`** (`c3615910...`) | `PHI_SOURCE`: 4단 강강성 3차 VoC ETD3RK (`c=(0, 1/2, 1/2, 1)`), 인증 희소 Newton-Leja `degree=8` | **`CARRY_FORWARD_SCOPED_NEEDS_HIGHER_DEGREE`** | `R7`에서 순진한 3단 ETD3RK(비선형 2차 붕괴 `1.987`)와 HO05 Eq.(5.8)(강성 2차 붕괴)을 기각하고 도출한 4단 강강성 3차 적분기. `IMEX-5`에서 `1.016e-9` 도달 (`PS-seed` 1차 바닥 `6.332e-6` 대비 **`6,233x` 고정밀**), `H03@1e-6` **`684x` 고정밀·`6.32x` 고속**(`1e-8`에서 `PS-seed`는 미완료, `PS-12`는 `4.768e-8` 완료), `H08@1e-6` **`7,247x` 고정밀·`3.40x` 고속** (`1e-8`에서 `8,672x` 고정밀·`12.09x` 고속). 단 고정 `degree=8` 상한으로 극강성 `IMEX-6` (`rho=200,001.5`)에서 `10,000` 시도 상한 도달(`incomplete`) 및 `H08@1e-6`에서 `SS-seed` 대비 `0.044x–0.048x`. `H09`의 실제 1-ULP 주기 경계 비대칭(`L != L^T`)을 정확히 포착해 `unsupported` 거절. |

---

## 2. `R1–R10` 이론 동결 및 12개 제안 전수 처분

`evolution.py prepare --wave 2`는 `82/82` `source_pins` 무결성(`PREFLIGHT_VERIFIED`)을 확인한 뒤 12개 활성 제안과 4개 비활성 alias를 생성했다. `R1–R10` 산출물 16종(`theory/R10_THEORY_FREEZE.json` SHA-256 15/15 검증)은 다음 처분을 확정했다:

- **선정 및 네이티브 구현 (3/12, `implementation_budget = 3`)**:
  - `#07` **`SS-07`** (`248a3c00...`): `band-lowrank, rank=0, every-change`
  - `#05` **`KT-05`** (`58617e31...`): `recycle_dimension=4, every-shift, inner_fraction=1/10` (+ 필수 비혼란 대조군 `KT-pooled-0`)
  - `#12` **`PS-12`** (`c3615910...`): `leja, degree=8, source_order=3` (4단 강강성 3차 VoC ETD3RK)
- **이론 게이트 기각 (5/12, `REFUTED_THEORY_GATE`)**:
  - `#01` (`0882fbea...`), `#04` (`6245a8cb...`): `kernel="generic"`에 `rank=2, 1` 보더 추가는 `rank=0` 일반 CSC LU 대비 백솔브·연산량 엄격 열위.
  - `#06` (`45d06854...`): `action="laguerre", degree=8, source_order=1`은 `EstimateOnly`이며 1차 상한 + `h*rho >= 50`에서 절단 상계 `> 1`.
  - `#09` (`a0d9755e...`): `action="leja", degree=12, source_order=1`은 전역 1차에 머물면서 다항식 비용만 `+50%` 증가.
  - `#11` (`0f0cae71...`): `recycle_dimension=0, inner_fraction=1/20`은 선형 허용오차를 절반으로 조여 matvec이 `KT-seed` 이상으로 악화.
- **선행 `wave01` 실증 기각 (1/12, `REJECTED_PRIOR_WAVE01_EVIDENCE`)**:
  - `#02` (`321a6a52...`): `wave01` `KT-06`과 동일 레시피(65개 훈련 블록에서 `0.995x–1.039x` 중립 실증 완료).
- **예산 상한 보류 (3/12, `DEFERRED_BUDGET`)**:
  - `#03` (`257cca5a...`): 유효한 2차 ETD2RK이나 `budget=3` 하에서 3차 `#12` (`PS-12`)에 차수 열위.
  - `#08` (`3031cf0c...`): `wave01` `KT-03` (`k=2`)로 이미 구현되어 라이브 교차 대조군으로 포함.
  - `#10` (`5dba194f...`): P0에서 이미 구축·검증된 `checked-periodic` Fourier 커널(`imex_spatial.rs`).

### 핵심 `R7` 이론 발견 (`PS-12` 강강성 3차 VoC ETD3RK)
1. `c = (0, 1/2, 1/2, 1)`이 아닌 순진한 3단 ETD3RK(`c = (0, 1/2, 1)`)는 `b_2(0) = 2/3 != 0`이 `psi_{2,2} != 0`에 곱해져 비선형 ODE에서 2차(`slope = 1.987`)로 강등됨을 `R7`에서 포착했다.
2. Hochbruck-Ostermann (2005) Eq. (5.8) 역시 `lambda = -1e5` 강성 영역에서 강성 차수 `2.00`으로 강등됨을 확인했다.
3. 이에 `b_2 == 0`, `psi_{2,3} == 0`, `psi_{2,4} == 0`을 모든 `z = hL`과 비가환 `J_N`에 대해 항등 만족하는 4단 강강성 3차 VoC ETD3RK (`y_{n+1} = Y_4 + h (phi_3 - 1/4 phi_2) d_2`)를 도출해 `R7`에서 `L=0` (`3.000`), 비강성 main/dense (`2.959 / 2.945`), 강성 `lambda=-1e5` main/dense (`3.055 / 2.983`)을 검증하고 독립 감사(`C9`)에서 5개 강성 차수 조건의 해석적 항등성을 재확인했다.

---

## 3. `C1–C7` 구현 및 무할당(`VG-1`)·계약 검증

- **변경 파일 격리**: 기존 파일 수정은 `crates/rodas5p-integrators/src/lib.rs`의 `pub mod evo_wave02;` 단 `+1`줄뿐이며, 82개 `source_pins`, `Cargo.toml`, `Cargo.lock`, `20261204/**`, `wave01/**`, `vigilode_rdi/**`는 1바이트도 수정하지 않았다.
- **신규 코드 (`#![forbid(unsafe_code)]`, `clippy` 0건, `rustfmt --edition 2024` 통과)**:
  - 커널: [evo_wave02.rs](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/crates/rodas5p-integrators/src/evo_wave02.rs)
  - 계약 및 무할당 테스트: [evo_wave02_contracts.rs](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/crates/rodas5p-integrators/tests/evo_wave02_contracts.rs) (`5/5 PASS`), [evo_wave02_alloc_contracts.rs](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/crates/rodas5p-integrators/tests/evo_wave02_alloc_contracts.rs) (`3/3 PASS`, **`SS-07`, `KT-05`, `KT-pooled-0`, `PS-12`, `PS-seed` 전 핫 루프 `(0 allocs, 0 reallocs)`**).
  - 측정 하네스: [rdi_evo_wave02.rs](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/crates/vigilode/examples/rdi_evo_wave02.rs), [rdi_evo_wave02_alloc.rs](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/crates/vigilode/examples/rdi_evo_wave02_alloc.rs), [mod.rs](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/crates/vigilode/examples/rdi_evo_wave02_support/mod.rs).
- **의미적 `C1 RED` → `C6/C7 GREEN`**: 구현 전 계약 테스트 `0 passed / 7 failed` (`C1_RED_UNIMPLEMENTED`, 컴파일 오류 0건) 기록 후 구현·통과.

---

## 4. `C8` 동일오차 네이티브 및 외부 비교 캠페인

### 4.1 캠페인 규모 및 벽시계 상한(`7,200s`) 관리
- **교정 동결 ([C8_CALIBRATION_FREEZE.json](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave02/campaigns/C8_CALIBRATION_FREEZE.json))**: 반데케이드 11-점 허용오차 격자(`1e-4 .. 1e-9`) 적용 -> 총 `165` 후보-대조군-목표 조합 중 `86`건 `MATCHED` (`25` 공식 시드 매칭, 중복 제거 후 `83` 고유 훈련 셀 × `fresh/reuse` = `166` 훈련 셀). 공식 시드 `50`셀에서 다중 목표 충돌 `0`건.
- **Option A 상한 보호**: `7,200s` SSOT 벽시계 상한 준수를 위해, 교정 단계에서 이미 `16.4–34.3s` 대 `0.004–0.34s`로 열위가 확정된 비시드 교차 대조군 `6`셀(`IMEX-5 ps-12 vs ss-seed/rodas-mf`, 고유 3쌍 × `fresh/reuse`)만 `SKIPPED_WALL_CAP_CALIBRATION_DOMINATED`로 명시 보존했다. 공식 시드 셀은 `0`건 스킵했다.
- **실행 완료 ([C8_CAMPAIGN_SUMMARY.json](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave02/campaigns/C8_CAMPAIGN_SUMMARY.json))**:
  - 누적 네이티브 벽시계: **`4,982.99s`** (`2,575.0s` 1차 + `2,407.99s` 재개) + 외부 16-작업 `~180s` = `~5,163s < 7,200s`.
  - 시간 측정된 **`168/168` 셀**(`160` 훈련 + `8` `H08` 진단) 전원 `n_pairs = 15`, `parity_ok = true`, `exclusive_accounting_valid = true`, `error_ratio_upper <= 1.25`.

### 4.2 훈련 코퍼스(`NC2, NL2, PR2, IMEX-5, IMEX-6`) 및 `H08` 핵심 결과 (`diagnostic_only`)

| 비교 쌍 | 케이스 | 셀 수 | 중앙값 속도비 범위 (`candidate / baseline`) | 핵심 해석 |
| :--- | :--- | :---: | :--- | :--- |
| **`kt-05` vs `kt-seed`** (공식 시드) | `NC2 / NL2 / PR2` | 18 | `2.483x – 9.639x` | `k=4 >= n=2` 퇴화 완전투영 + 할당 제거 효과 혼재 |
| **`kt-05` vs `kt-seed`** (공식 시드) | `IMEX-5 / IMEX-6` | 10 | `1.491x – 1.776x` / `2.149x – 2.307x` | `solve_gmres` 할당·열별 QR 제거 효과가 지배 |
| **`kt-05` vs `kt-pooled-0`** (**비혼란 핵심**) | `NC2 / NL2 / PR2` | 18 | `1.316x – 3.280x` | `2x2` 퇴화 차원(`k=4 >= n=2`)에서만 투영 이득 |
| **`kt-05` vs `kt-pooled-0`** (**비혼란 핵심**) | **`IMEX-5 / IMEX-6`** | **10** | **`0.927x – 1.083x` / `0.981x – 1.044x`** | **대규모 PDE에서 순수 `k=4` 재활용 이득 없음(중립)** |
| **`kt-05` vs `kt-pooled-0`** (진단 `H08@1e-6`) | `H08` (`fresh/reuse`) | 2 | **`0.999x` / `0.974x`** (`kt-seed` 대비 `1.329x/1.400x`) | `wave01` C9-F01의 풀링 혼란 가설을 최종 확정 |
| **`kt-05` vs `kt-03`** (`k=4` vs `k=2`) | `IMEX-5 / IMEX-6` | 10 | `0.882x – 1.023x` / `0.972x – 1.000x` | 재활용 차원 `2 -> 4` 증가 이득 없음 |
| **`kt-05` vs `k1`** | `IMEX-5 / IMEX-6` / `H08` | 12 | `0.278x–0.562x` / `0.226x–0.378x` / `0.056x–0.062x` | `inner_fraction=1/10` (~60배 더 엄격한 GMRES 공차) 비용 |
| **`ss-07` vs `ss-seed`** (공식 시드) | `NC2 / NL2 / PR2` | 18 | `1.096x – 1.297x` | `2x2`에서 경량 삼중대각 직접풀이 소폭 우위 |
| **`ss-07` vs `ss-seed`** (공식 시드) | **`IMEX-6`** (`n=256`) | **4** | **`0.938x – 0.953x`** | 실시간 CSC 잔차 검사·복사 비용으로 `SparseDirect` 대비 ~5% 열위 |
| **`ss-07` vs `k1`** | `IMEX-6` (`n=256`) | 4 | `5.326x – 17.533x` | 삼중대각 직접풀이가 비전처리 Krylov 대비 압도적 우위 |
| **`ps-12` vs `ps-seed`** (정밀도 도약) | `IMEX-5` / `H03` / `H07` / `H08` | 교정·진단 | `IMEX-5`: `1.02e-9` vs `6.33e-6` (`6,233x`); `H03@1e-6`: `684x`·`6.32x` 고속; `H08@1e-6`: `7,247x`·`3.40x` 고속 | 오차 곡선이 겹치지 않아 `match_curves`는 `UNMATCHED`; `IMEX-6`는 `deg=8` 한계로 `incomplete`, `H08@1e-6`에서 `SS-seed` 대비 `0.044x–0.048x` |

### 4.3 외부 16-작업 비교 ([C8_EXTERNAL_COMPARISON.json](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave02/campaigns/C8_EXTERNAL_COMPARISON.json))
- **전수 분모**: 총 16작업(`C 6, Fortran 5, Python 3, Julia 2`) 중 **`14 success`**, **`1 unsupported`** (`fortran_irkc` on `H08`), **`1 timeout`** (`diffrax_kencarp4_jit` on `H07`), 가용 실패 승리 인정 **`0`건**.
- **`H08` (`12`-점 동일 시계, `rtol=1e-6`)**: `c_cvode_bdf_spgmr` (`3.73 ms`, `3.07e-6`), `julia_rodas5p_sparse` (`6.11 ms`, `1.48e-9`), `farkode_ark436_spgmr` (`8.05 ms`, `2.03e-6`), `c_ark436_spgmr` (`8.26 ms`, `2.03e-6`) 대비 네이티브 `k1` (`3.84 ms`, `5.50e-6`), `ss-seed` (`14.74 ms`, `5.50e-6`), `kt-05` (`63.14 ms`, `5.50e-6`), `ps-12` (`543.58 ms`, `1.33e-8`). `wave02` 후보들은 외부 솔버 대비 범용 벽시계 우위나 원 `G0` 달성을 주장하지 않는다.

---

## 5. `C9` 독립 적대적 감사 및 단일 외과적 수정 패스

독립 읽기 전용 감사 서브에이전트(`Wave02 Independent Adversarial Auditor`, `8f136eac-fe00-4d3a-9e08-d0d1e1c96aa5`)가 `EXEC_SHA`를 전수 감사한 결과:
- **최초 판정**: `BLOCKED` (`0 BLOCKER`, **`1 MAJOR`**, `5 MINOR`, `3 INFO`).
  - **`C9-W2-MAJOR-01`**: `div_up_inl`/`div_down_inl`이 `q.abs() < EXACT_FMA_FLOOR`만 검사하고 `|| (q * b).abs() < EXACT_FMA_FLOOR`를 누락해 극미소 비정규 곱 영역(`(1e-308, 7e-30)` 등)에서 외향 반올림이 깨짐 (`C8` 전 셀의 스케일은 `>= 1e-2`이므로 `C8` 결과 영향 `0`).
  - **건전성 확인 항목**: `R10` 15/15 SHA-256 일치, `PS-12` 강성 3차 5개 항등 조건, `16*eps*rho` Gershgorin ULP 슬랙의 정직한 `[a,b]`·`exp_interval(b.max(0))` 보존, `unsafe` 0건, 보호 파일 무수정, `C8` 168/168 parity·callback 회계 전원 통과.
- **단일 외과적 수정 패스 및 비트-동치 검증 ([C9_REVIEW.json](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave02/review/C9_REVIEW.json), [C9_REVIEW.md](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave02/review/C9_REVIEW.md))**:
  - `MAJOR #1` (`|| (q * b).abs() < EXACT_FMA_FLOOR` + 비정규 곱 회귀 테스트) 및 `MINOR #1` (스칼라 분기 Lipschitz 구간폭 항), `MINOR #2` (주석 `-16*eps*rho`), `MINOR #4` (`SS-07` `safe_l2`), `MINOR #5` (`fort.17` 삭제) 수정 완료.
  - 수정 후 `evo_wave02_contracts` **`5/5 PASS`**, `evo_wave02_alloc_contracts` **`3/3 PASS (0 allocs, 0 reallocs)`**, `clippy` 0건, 재빌드된 `--profile measurement` 바이너리로 `EXEC_SHA` 대비 `IMEX-6 ss-07`, `IMEX-5 kt-05`, `IMEX-5 ps-12`, `H08 ps-12` **4/4 `vector_sha256` 및 `WorkCounters` 완전 비트 일치** 확인.

---

## 6. 분리 원장 및 `W3` 인계

- [performance.jsonl](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave02/ledgers/performance.jsonl): **`50`건** (중복 제거 공식 훈련 시드 `ss-07 vs ss-seed` 22 + `kt-05 vs kt-seed` 28; `read_ledger` 리플레이 50/50 검증 통과, `eligible_learning: true`).
- [witnesses.jsonl](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave02/ledgers/witnesses.jsonl): **`7`건** (`W-W2-01`..`W-W2-07`, 비홀드아웃 이론·실측·구현·경계 증인).
- [harness_changes.jsonl](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave02/ledgers/harness_changes.jsonl): **`0`건** (`0` 바이트; 평가 하네스 의미 변경 없음).
- **`W3` 인계 패킷 ([NEXT_WAVE_PACKET.json](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave02/NEXT_WAVE_PACKET.json))**: `W3` (`DENSE_DEFECT`, `PHI_SOURCE`, `RESIDUAL_LIFT`) 준비 명령 및 5개 교훈 인계 (`auto_executed: false`, `stop_boundary_honored: true`). **`wave03`은 실행하지 않고 본 경계에서 정지한다.**
