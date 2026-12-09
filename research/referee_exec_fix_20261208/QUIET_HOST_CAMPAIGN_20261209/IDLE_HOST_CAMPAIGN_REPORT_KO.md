# VigilODE 유휴 호스트 전체 타이밍 및 모델 비용 재측정 보고서 (2026-12-09)

- 실행 시각(KST): `2026-12-09T18:56:15+09:00` (총 소요 `849.6s`)
- 검증 대상 커밋: `e8fa0cc04b841fce66afab96ac9dfd9c5bc0fbc2` (`crates/` 트리 `6e15309287d6387d22aacc141e4d8f6d9a6fc4b2`)
- 거버넌스: `official_release=HOLD`, `original_G0_achieved=false`, `production_default_changed=false`, `no_wave07=true`, `timing_authority=diagnostic_only`, `external_wins_substitute_for_G0=false`

## 1. 호스트 유휴 상태 및 프로토콜 준수 투명 공개

- 65초 안정화 후 기저 호스트 상태: `loadavg=0.37 0.58 0.65 1/2420 251101`, `CPU 2=1.0%`, `CPU 14=0.33%`, `CCD 0 SMT(12..17) max=10.4%`, 외부 연산 작업 수=`0`건.
- 원격 데스크톱(`Xorg :20` + `chrome-remote-desktop-host`) 및 본 세션을 호스팅하는 IDE(`code`) 기저 스레드와 다중 스레드/장시간 벤치마크 자체의 60초 지수 이동 평균 잔향 때문에 전역 `/proc/loadavg` `load_1m`과 코어 로컬 유휴(`CCD 0` 핀 코어 및 SMT sibling `< 5%`, 외부 연산 프로세스 `0`건)를 **분리해 함께 기록**하며 혼동하지 않는다.
- 동결 스크립트 `AF-5/prereg_r3/run_af5_quiet_paired_timing_r3.py`는 1바이트도 수정하지 않고 원형 그대로 먼저 실행했다(결과: `COMPLETED_QUIET_PAIRED_DIAGNOSTIC`).

## 2. Phase 1 — AF-5 Attempt 3 Paired Timing (`S=8` × `C=5` × `2w+21` AB/BA 쌍)

- `strict_r1_load_lt_0_5`: `8/8`, `ccd0_core_idle`: `8/8`
- 코퍼스 기하평균 배속 중앙값: **`2.977x`** (분포무관 이항 정확 구간 `[m_(1), m_(8)]` = **`[2.963x, 3.034x]`**, 동시 신뢰수준 `>= 96.09%`)
- `>= 1.15x` exact LCL 충족 셀: **`5/5`**, `meets_diagnostic_target=True`

| 케이스 (`rtol=1e-6`) | 중앙 배속 (`seq/fast`) | Exact LCL `m_(1)` | Exact UCL `m_(8)` | `>= 1.15x` |
| --- | ---: | ---: | ---: | --- |
| `CM2R3_linear_semiexplicit_s3` | 2.399x | 2.388x | 2.450x | PASS |
| `CM4R3a_rd_dirichlet_alg_n52` | 5.724x | 5.683x | 5.843x | PASS |
| `CM4R3b_rd_dirichlet_alg_n112` | 3.031x | 3.004x | 3.066x | PASS |
| `CM5R3_p1fem_heat_multimode_n175` | 1.698x | 1.686x | 1.708x | PASS |
| `CM4R3c_rd_dirichlet_alg_n224` | 3.332x | 3.213x | 3.465x | PASS |

## 3. Phase 2 — ADV_R2 9-Arm Mass-DAE 회전 타이밍 (`E1..E3` × `{1e-4, 1e-6, 1e-8}`)

- 실행 셀: `9/9` (`strict_r1`: `0/9`, `ccd0_idle`: `3/9`).
- **`E3_transistor_amplifier_dae`는 이중 기준해 분쟁(`2.72e-8`)으로 `REFERENCE_DISPUTED_QUARANTINED` 처리**하여 정확도 순위에서 제외하며, 동일 오차 보간 비교는 기준해가 합의된 `E1`, `E2`에서만 수행한다.

| 케이스 | `rtol` | `MassFast` (ms) | `Default` (ms) | `Default/Fast` | `RADAU5` (ms) | `Julia Rodas5P` (ms) | `IDA` (ms) | 기준해 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `E1_robertson_dae` | `1e-04` | 0.055 | 0.452 | **8.16x** | 0.123 | 0.133 | 0.253 | `REFERENCE_AGREED` |
| `E1_robertson_dae` | `1e-06` | 0.099 | 0.908 | **9.12x** | 0.225 | 0.244 | 0.521 | `REFERENCE_AGREED` |
| `E1_robertson_dae` | `1e-08` | 0.226 | 2.063 | **9.13x** | 0.437 | 0.490 | 1.136 | `REFERENCE_AGREED` |
| `E2_akzo_nobel_dae` | `1e-04` | 0.043 | 0.258 | **5.92x** | 0.083 | 0.103 | 0.144 | `REFERENCE_AGREED` |
| `E2_akzo_nobel_dae` | `1e-06` | 0.092 | 0.602 | **6.54x** | 0.139 | 0.186 | 0.296 | `REFERENCE_AGREED` |
| `E2_akzo_nobel_dae` | `1e-08` | 0.251 | 1.671 | **6.66x** | 0.260 | 0.487 | 0.532 | `REFERENCE_AGREED` |
| `E3_transistor_amplifier_dae` | `1e-04` | 3.634 | 21.573 | **5.94x** | 2.920 | 4.405 | 7.148 | `REFERENCE_DISPUTED_QUARANTINED` |
| `E3_transistor_amplifier_dae` | `1e-06` | 10.264 | 64.486 | **6.28x** | 5.645 | 12.251 | 71.555 | `REFERENCE_DISPUTED_QUARANTINED` |
| `E3_transistor_amplifier_dae` | `1e-08` | 30.707 | 204.390 | **6.66x** | 10.763 | 35.711 | STEP_LIMIT_EXCEEDED | `REFERENCE_DISPUTED_QUARANTINED` |

### Phase 2 동일 목표 오차 보간 요약 (`E1`, `E2` — `ref_wall / MassFast_wall`, `>1`이면 `MassFast`가 빠름)

- **`E1_robertson_dae`**:
  - vs `vigilode_rodas5p_mass` (오차 `2.77e-09`..`7.19e-06`): `8.16x` ~ `9.13x` (중간점 `9.13x`)
  - vs `diffsol_bdf_mass` (오차 `9.20e-09`..`7.19e-06`): `2.18x` ~ `2.62x` (중간점 `2.30x`)
  - vs `ida_dense` (오차 `1.62e-08`..`7.19e-06`): `5.61x` ~ `6.70x` (중간점 `5.61x`)
  - vs `radau5_mass` (오차 `1.70e-08`..`7.19e-06`): `1.82x` ~ `2.60x` (중간점 `1.82x`)
  - vs `rodas_mass` (오차 `2.77e-09`..`7.19e-06`): `2.62x` ~ `4.26x` (중간점 `3.11x`)
  - vs `julia_rodas5p_mass` (오차 `2.77e-09`..`9.78e-07`): `1.57x` ~ `1.71x` (중간점 `1.57x`)
  - vs `julia_radauiia5_mass` (오차 `1.89e-08`..`1.99e-06`): `1.64x` ~ `2.08x` (중간점 `1.91x`)
  - vs `julia_fbdf_mass` (오차 `6.36e-09`..`7.19e-06`): `7.30x` ~ `8.18x` (중간점 `7.30x`)
- **`E2_akzo_nobel_dae`**:
  - vs `vigilode_rodas5p_mass` (오차 `2.81e-10`..`2.90e-06`): `5.92x` ~ `6.66x` (중간점 `6.56x`)
  - vs `diffsol_bdf_mass` (오차 `6.56e-09`..`2.90e-06`): `1.91x` ~ `2.66x` (중간점 `2.15x`)
  - vs `ida_dense` (오차 `2.57e-09`..`2.90e-06`): `3.13x` ~ `4.77x` (중간점 `3.89x`)
  - vs `radau5_mass` (오차 `1.04e-08`..`2.90e-06`): `1.79x` ~ `1.96x` (중간점 `1.79x`)
  - vs `rodas_mass` (오차 `6.37e-09`..`2.90e-06`): `2.89x` ~ `4.44x` (중간점 `3.42x`)
  - vs `julia_rodas5p_mass` (오차 `2.81e-10`..`3.40e-07`): `1.42x` ~ `1.50x` (중간점 `1.42x`)
  - vs `julia_radauiia5_mass` (오차 `1.13e-08`..`2.90e-06`): `1.70x` ~ `2.23x` (중간점 `1.82x`)
  - vs `julia_fbdf_mass` (오차 `1.26e-09`..`2.90e-06`): `3.52x` ~ `4.21x` (중간점 `3.52x`)

## 4. Phase 3 — AF-3 Block 1 (`RL-N13`: `D1 12^3` & `D7 n=4096` 6T 병렬화)

- `all_parity_ok_le_1e11=True`, `all_meets_l0331_1_5x_vs_fast_1t=True`, `ccd0_core_idle_pass=True`, `strict_r1_quiet_pass=False`

| 케이스 | `strict_1t` (ms) | `fast_1t` (ms) | `parallel_6t` (ms) | `fast/6T` | `strict/6T` | 상태 동치 (`rel_l2`) | `L-0331 >= 1.5x` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `D1_helmholtz_3d_pnd_12x12x12` | 443.36 | 235.82 | 142.09 | **1.660x** | 3.120x | `3.41e-15` | PASS |
| `D7_adr_2d_mf_n4096` | 1064.23 | 468.19 | 252.07 | **1.857x** | 4.222x | `9.31e-16` | PASS |

## 5. Phase 4 — AF-3 Block 2 (`RL-N15`: `D7 n=4096` Peer 1T/6T 및 동일 오차 WPD)

- `peer_1t` vs `peer_6t` (`rtol=1e-6`): 비트 동일 FNV-1a=`True`, `peer_1t` 중앙 `7.366s` vs `peer_6t` 중앙 `1.769s` → **`6T/1T = 4.163x`** (min 기준 `4.220x`)
- 동일 오차 WPD 보간 (`rodas5p_1t / peer_6t`, 겹치는 오차 구간 `0`점):

## 6. Phase 5 — AF-3 Block 3 (`RL-N1`: 14셀 회전 타이밍 및 `Q8` 동결 앵커 검증)

- `Q8` 동결 7-반복 범위 내 적중: **`1/14`**, 동결 중앙값 `±5%` 이내: **`5/14`**, `ccd0_sibling_idle`: `12/14`, `strict_r1`: `0/14`

| 셀 | `rtol` | 후보 vs 앵커 배속 | 앵커 드리프트 vs 12-06 중앙 | `Q8` | `±5%` |
| --- | --- | ---: | ---: | --- | --- |
| `C1_imex6_noncommuting_band_n256` | `1e-06` | **2.14x** | -4.9% | NO | YES |
| `C2_imex6_noncommuting_band_n1024` | `1e-06` | **2.15x** | -1.6% | NO | YES |
| `C3_periodic_burgers_react_n256` | `1e-06` | **6.03x** | -0.8% | NO | YES |
| `D7_adr_2d_mf_n4096` | `1e-04` | **4.22x** | +24.5% | NO | NO |
| `D7_adr_2d_mf_n4096` | `1e-06` | **6.69x** | +24.6% | NO | NO |
| `E1_robertson_dae` | `1e-04` | **8.06x** | -11.1% | NO | NO |
| `E1_robertson_dae` | `1e-06` | **8.43x** | -8.0% | NO | NO |
| `E1_robertson_dae` | `1e-08` | **8.91x** | -0.2% | YES | YES |
| `E2_akzo_nobel_dae` | `1e-04` | **5.83x** | -23.6% | NO | NO |
| `E2_akzo_nobel_dae` | `1e-06` | **6.35x** | -13.8% | NO | NO |
| `E2_akzo_nobel_dae` | `1e-08` | **6.77x** | -4.1% | NO | YES |
| `E3_transistor_amplifier_dae` | `1e-04` | **6.07x** | +7.6% | NO | NO |
| `E3_transistor_amplifier_dae` | `1e-06` | **6.47x** | +12.5% | NO | NO |
| `E3_transistor_amplifier_dae` | `1e-08` | **6.36x** | +6.9% | NO | NO |

## 7. Phase 6 — R2 5-생태계 `MODEL_PARITY_R2` & `MODEL_COST_TABLE` (유휴 재측정)

- 모델 동치성: **`34/34 PASS`** (`max f(y0)=2.60e-14`, `max f(probe)=2.82e-14`, `max Jv=5.31e-16`)
- 컴파일 네이티브 모델 비용 `> 1.25x` (`Q7(c)` 잠정 기준) 플래그: **`34/34`** (RHS `34/34`, Jac `34/34`)
- Julia `< 1.0 ns` 초단기 RHS 측정 아티팩트 케이스 수: `9`건
- Rust `C1`/`C2` 계수 hoisting 단독 RHS 가속: `C1=11.48x`, `C2=11.62x`

## 8. `OQ-7` 기본 질량 경로 승격 의사결정 요약 (소유자 결정 대기)

- **정확도·할당·작업량 사전등록 게이트 (`VERDICT_R3.json`)**: `11/11 PASS` (`G-MF-5` `0 req / 0 B` 전 8케이스, `n=175, 224` 포함).
- **유휴 호스트 paired 타이밍 (`AF-5 S=8`)**: 코퍼스 기하평균 **`2.977x`** (exact `[m_(1), m_(8)]` = `[2.963x, 3.034x]`, `5/5` 셀 `>= 1.15x` LCL).
- **비교/주의사항**: `crates/vigilode/src/solve.rs`는 여전히 불변 핀 60/60으로 보호되며 `production_default_changed=false`, `timing_authority=diagnostic_only`, `official_release=HOLD`가 유지된다. 실제 기본 경로 승격은 소유자의 별도 승인과 Epoch cutover가 필요하다.
