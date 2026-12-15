# VIGILODE-ADV-BENCH-RUST1100-20261215 보고서

> **거버넌스 상태**: 공식 릴리스 `0.3.0-exp.2` **HOLD 유지** · `OQ-6` **LOCKED** (보호 파일 `0`건) · `original_G0_achieved = false` · `production_default_changed = false` · `no_wave07 = true` · `crates_tree = cef5ae9fac44b10b5835c0b3e8a5319049d4a29d` (`crates/` diff `0`줄) · Epoch v3 불변 핀 **`120/120` PASS** (`119` 바이트 검증 + `1` OQ-6 메타데이터 전용 검증).

---

## 1. 수행 목적 및 이전 빌드 정리·클린 재컴파일

- **목적**: 새로 설치된 `rustc 1.100.1 (20ddd0171 2026-11-25)` (LLVM `23.1.5`) 환경에서 이전 Rust `1.94.1` 빌드를 삭제하고 모든 Rust 러너 및 내부 벤치마크 바이너리를 클린 재컴파일한 뒤, 2026-12-15 새벽 03:00 KST부터 전체 5-생태계 적대적 벤치마크(`benchmarks/adversarial_v03_exp2`)와 내부 벤치마크(`H30` C8 Mass 비용, `M46` 10-arm 범용 G0 리허설)를 수행·검증한다.
- **이전 빌드 정리**: 기존 Rust `1.94.1` 미고정 ELF 바이너리 `33`개 및 `.mypy_cache` 삭제 (약 `381.3 MB` 회수).
- **클린 재컴파일 (`--profile measurement --locked --offline`)**:
  - `rust_bench` (`a7bfb0ba3b486f2e65e9c913bba7b3a02b6664a1e3dbc2937f5a7b9d17b8aeaf`)
  - `rust_bench_alloc` (`a1d9fc95bebf4878897c791c0867c7511417c27f91100c7a52cb9ca1c29216de`)
  - `cost_guard_1100` (`90d8d7e77a3c9b4a4ff6b7e581497b11a2e0fae60113ea0172eee8fa234dd1c6`)
  - `cost_final_1100` (`017445ab5818bea382c991badfd6c1110ef7feb69f835d74d963ca607b335d93`)
  - `m46_generic_g0_10arm` (`20e232940f675041fffe5bfc820fd3fe713ff6429410c08f8efcfae8199c7ada`)
- **`rustc 1.100.1` 신규 컴파일러 경고 (`crates/` 미수정 유지)**:
  1. `crates/rodas5p-integrators/src/packet_trajectory.rs:1096`: `Atomic::<u64>::fetch_update` deprecated (`try_update`로 개명).
  2. `crates/rodas5p-integrators/src/retro_dae_evolution.rs:1629`: `residual_radius` 초기값 `0.` 미사용 덮어쓰기.
- **외부 툴체인(동결 유지)**: `gcc 13.3.0`, `gfortran 13.3.0`, `SUNDIALS 6.4.1`, `Julia 1.12.7`, `Python 3.12.13` (`numpy 2.5.5`, `scipy 1.18.1`, `jax 0.12.1`, `diffrax 0.7.2`).

---

## 2. 실행 시간대·부하 및 Timing Authority

| 단계 | 시작 (KST) | 종료 (KST) | 호스트 `loadavg` (1m) | Timing Authority |
|---|---|---|---|---|
| `run_selftests.py` (5종) | `03:04:30` | `03:04:55` | `1.97 -> 1.94` | 결정론적 자기검증 |
| `--phase main` (`2w/7r`, `3,130`행) | `03:05:12` | `10:28:05` | `1.51 -> 2.42` | 야간 저부하 블록교차 (`diagnostic_only`) |
| `--phase cold` | `10:28:17` | `10:29:55` | `2.77 -> 2.50` | 저부하 (`diagnostic_only`) |
| `--phase reuse` | `10:29:55` | `10:36:09` | `2.50 -> 3.00` | 저부하 (`diagnostic_only`) |
| `--phase scaling6t` | `10:36:09` | `11:41:54` | `3.00 -> 28.56` | 중반 이후 외부 주간 작업 유입 (`diagnostic_only`) |
| `--phase alloc` | `11:41:54` | `11:42:02` | `28.56 -> 27.87` | 결정론적 할당 카운터 |
| `H30` C8 Williams 12블록 (`216`회) | `11:45:24` | `11:45:29` | `27.94 -> 27.63` (CPU 21) | 외부 주간 작업 병행, 블록쌍 비교 (`diagnostic_only`) |
| `M46` 10-arm `--check` + 8블록 | `11:45:29` | `11:53:28` | `27.63 -> 29.95` (CPU 21) | 정확도/게이트 결정론적, 시간은 `diagnostic_only` |

> `10:40 KST` 전후 외부 주간 프로세스(`fbc_perf2_campa`, `c30_survey_xc1_`)가 24코어 호스트에서 기동되어 `scaling6t` 후반 및 내부 `H30`/`M46` 시간 측정 구간의 `loadavg`가 `25~37`로 상승했다. 이에 모든 시간 지표는 `diagnostic_only`로 표기하며, 반대로 핵심 5-생태계 `--phase main`, `cold`, `reuse`는 모두 `loadavg 1.51~3.32`의 조용한 호스트에서 완주했다.

---

## 3. 결정론적 자기검증 (`run_selftests.py`, 5/5 PASS)

- `PARITY_SELF_VERIFY.json`: **PASS** (`max_err = 2.818e-14 <= 1e-12`, `failures = 0`)
- `DVODE_BUDGET_SELFTEST.json`: **PASS**
- `ARKODE_GAMMA_SELFTEST.json`: **PASS**
- `NO_STEP_CLIPPING_SELFTEST.json`: **PASS**
- `ALLOC_AUDIT_SELFTEST.json`: **PASS**

---

## 4. 전체 5-생태계 적대적 벤치마크 결과 (`20261215` Rust `1.100.1` vs `20261206` Rust `1.94.1`)

- 원시 레코드: **`3,176`건** (중복 키 **`0`건**), `RAW_RUNS.jsonl.xz` (`15,665,008 B`) 압축 및 `aggregate.py` 재현 검증 완료 (`3176`건 / `245` 반례 / `549` Lens A 쌍 완전 일치).
- **VigilODE 완료 안정성**: 모든 VigilODE arm의 `COMPLETE_OK` 건수가 `20261206` 대비 **단 1건의 회귀 없이 동일** (`failure_ledger` `+3` 증가는 외부 `fortran_irkc` +1, `fortran_pirock` +2 타임아웃에 기인).
- **오차 변화 원인**: 외부 4개 생태계 및 Diffsol의 매칭 오차 상대변화는 `0.0`이며, VigilODE의 `>1e-12` 오차 변화 21건은 전부 `vigilode_rodas5p_mass` (`E1/E2/E3` DAE)에서 발생했다(최대 `2.91%`, 예: `E3 rtol=1e-9`에서 `4.4278e-9 -> 4.2989e-9`로 소폭 개선). 이는 `20261206` 이후 현재 정본 `crates_tree = cef5ae9f`에 반영된 MassFast 안전성·coupled DAE 수정의 영향이다.

| 지표 | `20261206` (`rustc 1.94.1`) | `20261215` (`rustc 1.100.1`) | 변화 |
|---|---:|---:|---:|
| 원시 레코드 / 중복 키 | `3,176` / `0` | `3,176` / `0` | 동일 |
| 반례 원장 (`COUNTEREXAMPLE_LEDGER`) | `263` | **`245`** | **`-18`** |
| **Lens A `L1_blackbox`** 중앙값 우세 (`516`쌍) | `398 / 516` (`77.1%`) | **`415 / 516` (`80.4%`)** | **`+17`** |
| Lens A `L1_blackbox` Exact-98.4% 엄격 우세 / 열세 | `381` / `104` | **`387` / `90`** | **`+6` / `-14`** |
| Lens A `L1_blackbox` vs DVODE (`65`쌍) | `48 / 65` | `48 / 65` | 동일 |
| **Lens A `L2_structured`** 중앙값/Exact-98.4% 우세 (`33`쌍) | `25 / 33` (`75.8%`) | `25 / 33` (`75.8%`) | 동일 |
| **Lens B `L1_blackbox`** 최고 외부 solver 대비 우세 (`99`셀) | `47 / 99` (`47.5%`) | **`52 / 99` (`52.5%`)** | **`+5`** |
| Lens B `L1_blackbox` Dense 궤적 (`74`셀) | `33 / 74` | **`38 / 74`** | **`+5`** |
| Lens B `L1_blackbox` 종점 (`25`셀) | `14 / 25` | `14 / 25` | 동일 |
| Lens B `L1_blackbox` vs DVODE (`69`셀) | `55 / 69` | **`56 / 69` (`81.2%`)** | **`+1`** |
| **Lens B `L2_structured`** (`50`셀: 우세 + 단독통과) | `25 + 15 = 40 / 50` | `25 + 15 = 40 / 50` | 동일 |
| **Suite D MOL 2×2** 동일 `r` 우세 (`20`케이스) | `2 / 20` | `2 / 20` (`D4_r2_24x48` `0.966x`, `D5_r1_24x48` `0.961x`) | 동일 |

- **Cold Process**: `A1` `vigilode_rodas5p_dense` `7.77 ms` (vs `cvode_bdf_dense` `47.2 ms`, `diffrax_kvaerno5_jit` `2.56 s`, `julia_rodas5p_dense` `23.1 s`); `C3` `vigilode_w6_c2_quintic_fourier` `28.0 ms` (vs `arkode_imex_fftw` `57.3 ms`, `diffrax_kencarp4_fft_jit` `2.05 s`).
- **Workspace Reuse (`C4/C5/C6`)**: `vigilode_rodas5p_prepared_sparse`는 전 6개 셀에서 `reuse_vs_fresh_rel_diff = 0.0` (비트 수준 일치), 할당 감사(`C4`) `6 calls / 827 B` 유지 (vs `vigilode_rodas5p_sparse` `6,622 calls / 4.88 MB`, `diffsol_bdf_sparse` `2,343 calls / 17.08 MB`).
- **Suite E Events**: `E4` (`rtol=1e-6`)에서 `vigilode_rodas5p_events` `9/9` 근 적중 (`missed=0`, `spurious=0`, `max_dt=1.84e-7`, `0.352 ms` — `cvode_root` `0.643 ms` 및 `julia_callback` `0.644 ms` 대비 우세). `E5` 이중근(`B` 4근)에서 `vigilode_poly_events` `4/4` 적중 (`missed=0`, `max_dt=2.14e-6`), `cvode_root`/`scipy_events`는 `0/4`.
- **Allocation Audit**: 전 VigilODE/Diffsol 셀에서 할당 호출 수 100% 동일 (`A1` `303 calls / 136,152 B`, `C4 prepared` `6 calls / 827 B`, `D6 banded` `60 calls / 99,014 B`).
- **6T Scaling (`SCALING_6T_SUMMARY.json`)**: 전 셀 `state_1t_vs_6t_rel_diff = 0.0`, `D7_adr_2d_mf_n4096` `vigilode_mf_precond_separable` `1.174x` (단, 호스트 부하 `loadavg 3.0 -> 38.8` 구간으로 엄격 `diagnostic_only`).

---

## 5. Rust `1.100.1` 내부 벤치마크 결과 (`H30` C8 & `M46` 10-arm)

### 5.1 `H30` C8 MassFast 비용 (Williams 12블록 × 3차원 × 3회 = `216`회, `H30_C8_RUST1100.json`)

| 차원 `n` | `final / guard` 중앙비 (`rustc 1.100.1`) | 기준 `rustc 1.94.1` | 차이 | `< 1.20` 목표 | 직접·정상구간 할당 | Witness 일치 (`guard == final`) |
|---:|---:|---:|---:|:---:|:---:|:---:|
| `64` | **`1.069418x`** | `1.131642x` | `-0.062224x` | **충족** | `0 req / 0 B` | 일치 (`100%`) |
| `65` | **`1.139164x`** | `1.119477x` | `+0.019687x` | **충족** | `0 req / 0 B` | 일치 (`100%`) |
| `180` | **`1.035831x`** | `1.080657x` | `-0.044826x` | **충족** | `0 req / 0 B` | 일치 (`100%`) |

- 전 `216`회 실행에서 직접 루프 및 정상 반복 구간 할당 **`0 req / 0 B`** 및 `guard == final` 전체 129점 dense witness SHA-256 완전 일치.

### 5.2 `M46` 10-arm 범용 G0 리허설 (`M46_10ARM_RUST1100.json`, 8블록)

- 비합성 arm witness 불일치 **`0`건** (`33/33` 셀), **10개 arm 전체의 `M41` 판정 분류가 `rustc 1.94.1` 대비 100% 불변**.
- 경로 플립 `4`건은 전부 구식 wall-time 기반 `composite_portfolio_abstention`에서 발생했으며, 결정론적 `composite_portfolio_v2_deterministic`의 경로 결정론성은 유지되었다.

| 후보 Arm | `G6` 동일오차 중앙 가속비 (`1.100.1`) | `1.94.1` 기준 | `G5` 강성 수렴 | `G7` 점별 초과 | `M41` 판정 분류 |
|---|---:|---:|:---:|:---:|---|
| `g3_composite_proj8_poly1` | **`11.8355x`** | `11.1078x` | `4/4` | **`0/81`** | `UNQUALIFIED_GENERIC_G0_DEV_PASS` |
| `frg_default` | **`15.0478x`** | `14.3468x` | `2/4` | `0/81` | `UNQUALIFIED_GENERIC_G0_DEV_PASS` |
| `frg_current_w_002a8c19` | `16.2195x` | `16.5193x` | `4/4` | `0/81` | `DIAGNOSTIC_CORNER_FALSIFIED_DEFAULT` |
| `frg_current_w_projection_only_poly1` | `13.9925x` | `13.2101x` | `4/4` | `6/81` | `REGIME_CONDITIONAL_DEV_PASS_POINTWISE_EXCEEDED` |
| `composite_portfolio_v2_deterministic` | `13.6690x` | `13.5417x` | `4/4` | `6/81` | `REGIME_CONDITIONAL_DEV_PASS_POINTWISE_EXCEEDED` |
| `low_depth_row_row54s6d5` | `7.9832x` | `9.5510x` | `4/4` | `81/81` | `REGIME_SPECIALIZED_LOW_DEPTH_MISS_G7` |

---

## 6. 한계 및 미해결 거버넌스 경계

1. `scaling6t`, `H30`, `M46` 시간 구간은 주간 외부 호스트 부하(`loadavg 25~37`)가 동반되어 `diagnostic_only`이며, 단독 점유 호스트 재측정 권한을 대체하지 않는다.
2. Suite D MOL 2×2 동일 `r` 대결은 여전히 `2/20` 우세로 남아 있으며, 기존 `r=1` MOL 공간 수렴 실패 및 `P21` 소유자 판단 경계는 변경되지 않았다.
3. 공식 릴리스 `0.3.0-exp.2` **HOLD**, `OQ-6` **LOCKED**, `original_G0_achieved = false`, `production_default_changed = false`는 그대로 유지된다.
