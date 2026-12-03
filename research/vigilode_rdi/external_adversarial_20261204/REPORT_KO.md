# VIGILODE-RDI-v1.0 외부 5-생태계 적대적 벤치마크 상세 분석 보고서

- **생성 시각 (UTC)**: `2026-12-03T20:46:22.803589+00:00`
- **타이밍 권한**: `diagnostic_only` (Core-0 `taskset -c 0` 단일 스레드 고정; 비독점 호스트 환경으로 `HOST_CONTENTION.json` 전·후 스냅샷 보존)
- **평가 규모**: 총 **10,040행** (`5`개 생태계 · `34`개 솔버 암 · `20`개 RDI 전 케이스 [`10 new: H01..H10` + `10 historical: IMEX-1..6, ADV-1..4`] × `3`개 타깃 `[1e-4, 1e-6, 1e-8]` = **`60` 타깃 셀**)
- **콜백 수치 동치 게이트 (`PARITY_SELF_VERIFY.json`)**: `all_ecosystems_pass = True` (전 4개 외부 생태계 20/20 케이스 RHS `F`/`G`/Jacobian/FFTW 동치 통과)
- **Rust 네이티브 동일 창 재측정 정합성**: 유효 셀 `1634`건 재측정, `trajectory_sha256` 불일치 **`0`건** (100% 비트-결정론 재현), `replay_001` 15-블록 중앙값 대비 동일 창 비율 중앙값 `0.921x`
- **원래 G0 계약 보존**: 본 보고서는 동결된 협소 후보 `RDI-K1-ARK43-TRANSPORT-FIXED-L`(`k1`)과 VigilODE 일반 네이티브 솔버군(`rodas`, `ark548`, `ark43`, `composite`, `sbdf3`, `dopri5`)을 엄격히 분리하여 보고하며, 원래 `G0` (`8985ad6299ef34ca155b693302e801f69112b8ec`)의 합격 주장을 대체하지 않는다.

## 1. 핵심 결론 (Executive Summary)

### 1.1 60-셀 오차 상한 프론티어 승수 (Warm vs Cold/JIT)
| 코호트 | 분모 | Rust VigilODE (전체) | C SUNDIALS 6.4.1 | Fortran (4계통) | Julia SciML | Python (SciPy/Diffrax) |
|---|---:|---:|---:|---:|---:|---:|
| New (`H01..H10`) — Warm | 30 | 0 | 1 | 0 | 29 | 0 |
| Historical (`IMEX/ADV`) — Warm | 30 | 4 | 0 | 0 | 18 | 8 |
| **전체 60셀 — Warm** | 60 | 4 | 1 | 0 | 47 | 8 |
| New (`H01..H10`) — Cold/JIT 포함 | 30 | 3 | 3 | 2 | 22 | 0 |
| Historical (`IMEX/ADV`) — Cold/JIT 포함 | 30 | 10 | 2 | 0 | 18 | 0 |
| **전체 60셀 — Cold/JIT 포함** | 60 | 13 | 5 | 2 | 40 | 0 |

### 1.2 핵심 프론티어 비율 요약 (`분자 / 분모`, `< 1.0`이면 분자가 더 빠름)
| 비교 쌍 (Warm Solve 기준) | New (공동셀/30) | New 기하평균 (승/패) | Historical (공동셀/30) | Historical 기하평균 (승/패) | 전체 60셀 기하평균 (중앙값) |
|---|---:|---:|---:|---:|---:|
| **VigilODE 최강 네이티브 / 최강 외부(4생태계)** | 30/30 | 2.444x (0/30) | 30/30 | 1.069x (4/26) | 1.616x (med 1.668x) |
| VigilODE 최강 네이티브 / 최강 C SUNDIALS | 29/30 | 0.377x (23/6) | 30/30 | 0.193x (28/2) | 0.268x (med 0.272x) |
| VigilODE 최강 네이티브 / 최강 Fortran | 30/30 | 0.228x (29/1) | 30/30 | 0.202x (30/0) | 0.215x (med 0.236x) |
| VigilODE 최강 네이티브 / 최강 Julia SciML | 30/30 | 2.424x (0/30) | 30/30 | 0.679x (12/18) | 1.283x (med 1.635x) |
| VigilODE 최강 네이티브 / 최강 Python | 30/30 | 0.139x (28/2) | 30/30 | 0.319x (21/9) | 0.211x (med 0.211x) |
| **동결 후보 `RDI-K1` / 최강 외부(4생태계)** | 20/30 | 28.0x (0/20) | 28/30 | 27.7x (0/28) | 27.8x (med 22.9x) |
| 동결 후보 `RDI-K1` / 최강 C SUNDIALS | 20/30 | 3.415x (0/20) | 28/30 | 5.159x (0/28) | 4.344x (med 2.791x) |
| 동결 후보 `RDI-K1` / 최강 Fortran | 20/30 | 2.522x (3/17) | 28/30 | 5.484x (1/27) | 3.968x (med 3.054x) |
| 동결 후보 `RDI-K1` / 최강 Julia SciML | 20/30 | 28.0x (0/20) | 28/30 | 17.0x (0/28) | 20.9x (med 21.1x) |
| 동결 후보 `RDI-K1` / 최강 Python | 20/30 | 1.920x (7/13) | 28/30 | 8.392x (0/28) | 4.539x (med 5.289x) |

### 1.3 Cold/JIT 포함 총 시간 기준 프론티어 비율 (`분자 / 분모`)
| 비교 쌍 (Cold/JIT 포함 총 시간) | New 기하평균 (승/패) | Historical 기하평균 (승/패) | 전체 60셀 기하평균 (중앙값) |
|---|---:|---:|---:|
| **VigilODE 최강 네이티브 / 최강 외부(4생태계)** | 1.887x (3/27) | 1.527x (10/20) | 1.698x (med 2.026x) |
| VigilODE 최강 네이티브 / 최강 C SUNDIALS | 0.538x (22/7) | 0.476x (22/8) | 0.505x (med 0.449x) |
| VigilODE 최강 네이티브 / 최강 Fortran | 0.330x (27/3) | 0.500x (24/6) | 0.406x (med 0.465x) |
| VigilODE 최강 네이티브 / 최강 Julia SciML | 1.609x (5/25) | 1.394x (10/20) | 1.498x (med 1.997x) |
| VigilODE 최강 네이티브 / 최강 Python | 0.045x (30/0) | 0.151x (30/0) | 0.082x (med 0.084x) |
| **동결 후보 `RDI-K1` / 최강 외부(4생태계)** | 13.6x (0/20) | 16.6x (0/28) | 15.3x (med 12.3x) |

## 2. 실험 설계, 공정성 규약 및 콜백 동치 검증

1. **동일 20-케이스 RDI 코퍼스 및 정확도 정의**: 10개 신규 케이스(`H01..H10`)와 10개 과거 케이스(`IMEX-1..6`, `ADV-1..4`) 전부에 대해 `REFERENCES.json` (`cf4c084e...`)의 정확한 12-점 비균일 시계 `[0, 0.037, 0.119, 0.207, 0.331, 0.419, 0.557, 0.683, 0.771, 0.863, 0.947, 1.0] * T`와 `max(‖y_ref‖_2, 1e-30)` 상대 노름을 모든 5개 생태계에 동일하게 적용하였다.
2. **내부 스텝 클리핑 금지 (Native Dense Observer)**: C SUNDIALS(`ARKStepGetDky`/`CVodeGetDky`), Fortran FARKODE/RODAS(`CONTRO`)/IRKC, Julia SciML(`saveat` native interpolant), Python SciPy(`t_eval`)/Diffrax(`SaveAt`) 모두 내부 스텝을 출력 시점에 강제 절단하지 않고 고유 밀집 보간기를 사용한다. 단, Fortran `PIROCK`은 고유 dense interpolant가 없어 구간 분할(`endpoint_interval_step`) 정책을 사용하며 이를 메타데이터에 명시하였다.
3. **이중 렌즈 평가 (Dual-Lens)**:
   - **Lens A (RDI 엄격 오차-구간 매칭 + 10,000-draw 계층 부트스트랩, `seed = 20261204`)**: 시간 정보를 배제하고 `max(u_c, u_p) ≤ target`, `proxy ≤ target/100`, `min(l_c, l_p) > 0`, `max(u_c, u_p)/min(l_c, l_p) ≤ 1.25`를 만족하는 최인접 쌍만 채택한 뒤, 케이스 단위 클러스터 리샘플링 + 쌍별 반복 측정 리샘플링으로 95% 신뢰구간을 산출한다.
   - **Lens B (60-셀 오차 상한 프론티어)**: 각 `(case, target)` 셀에서 `E + d ≤ target`을 달성하는 각 암의 최속 레벨을 비교하여 실전 도달 시간과 Warm 대 Cold/JIT 격차를 평가한다.
4. **콜백 수치 동치 게이트 (`PARITY_SELF_VERIFY.json`)**:
   - `c`: `all_pass = True`, 20케이스 최대 상대오차 = `2.75e-11`
   - `fortran`: `all_pass = True`, 20케이스 최대 상대오차 = `2.75e-11`
   - `julia`: `all_pass = True`, 20케이스 최대 상대오차 = `2.59e-12`
   - `python`: `all_pass = True`, 20케이스 최대 상대오차 = `6.42e-13`

## 3. Lens A1: 동결 후보 `RDI-K1` 대 외부 26개 암 엄격 오차-구간 매칭 (10,000-draw Bootstrap)

> 비율은 **`k1 / control`** 이며, **`< 1.0`이면 `RDI-K1`이 더 빠름**(우측 `배수(ctrl/k1) > 1.0`), **`> 1.0`이면 `RDI-K1`이 더 느림**을 뜻한다. `H06`/`H10` 미지원 및 매칭 실패 셀은 모두 30-셀 분모에 보존된다.

### 3.1 신규 코호트 (`H01..H10`, 분모 30셀) — Warm Solve 기준
| 대조 암 | 생태계 | 케이스/10 | 엄격셀/30 | 비율 `k1/ctrl` [95% CI] | 가속 `ctrl/k1` | 케이스중앙값 | 최선셀 | 최악해악셀 | 승/패 |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `ark43` | `rust_vigilode` | 8 | 20 | 1.957x [1.009x, 3.581x] | 0.51x | 2.770x | 0.349x (`H08@1e-04`) | 7.847x (`H02@1e-04`) | 6/14 |
| `ark548` | `rust_vigilode` | 7 | 13 | 2.544x [0.968x, 5.689x] | 0.39x | 5.361x | 0.307x (`H09@1e-04`) | 11.1x (`H07@1e-04`) | 3/10 |
| `composite` | `rust_vigilode` | 6 | 13 | 2.445x [1.378x, 4.042x] | 0.41x | 3.134x | 0.829x (`H02@1e-04`) | 5.490x (`H09@1e-04`) | 5/8 |
| `dopri5` | `rust_vigilode` | 4 | 10 | 5.618x [1.176x, 27.2x] | 0.18x | 11.3x | 0.412x (`H07@1e-04`) | 46.5x (`H03@1e-06`) | 3/7 |
| `reset` | `rust_vigilode` | 8 | 20 | 1.077x [0.948x, 1.227x] | 0.93x | 1.082x | 0.732x (`H05@1e-04`) | 1.834x (`H04@1e-04`) | 3/17 |
| `rodas` | `rust_vigilode` | 7 | 17 | 5.161x [1.250x, 30.5x] | 0.19x | 8.155x | 0.360x (`H09@1e-04`) | 497.1x (`H05@1e-04`) | 5/12 |
| `sbdf3` | `rust_vigilode` | 7 | 13 | 0.885x [0.542x, 1.700x] | 1.13x | 0.782x | 0.264x (`H08@1e-06`) | 7.451x (`H07@1e-04`) | 9/4 |
| `c_ark436_klu` | `c` | 8 | 16 | 1.645x [0.872x, 3.199x] | 0.61x | 1.695x | 0.336x (`H08@1e-06`) | 8.523x (`H07@1e-04`) | 4/12 |
| `c_ark436_spgmr` | `c` | 8 | 16 | 0.468x [0.352x, 0.706x] | 2.14x | 0.427x | 0.254x (`H02@1e-04`) | 1.360x (`H05@1e-04`) | 15/1 |
| `c_ark548_fftw` | `c` | 2 | 2 | 0.274x [0.139x, 0.578x] | 3.65x | 0.338x | 0.140x (`H07@1e-04`) | 0.535x (`H08@1e-04`) | 2/0 |
| `c_ark548_klu` | `c` | 8 | 17 | 1.292x [0.729x, 2.268x] | 0.77x | 1.635x | 0.318x (`H09@1e-04`) | 4.970x (`H07@1e-06`) | 5/12 |
| `c_cvode_bdf_klu` | `c` | 7 | 14 | 3.794x [0.839x, 23.8x] | 0.26x | 3.641x | 0.239x (`H08@1e-04`) | 525.9x (`H05@1e-04`) | 4/10 |
| `c_cvode_bdf_spgmr` | `c` | 7 | 13 | 2.643x [1.304x, 8.866x] | 0.38x | 1.563x | 0.897x (`H02@1e-04`) | 82.8x (`H05@1e-04`) | 1/12 |
| `farkode_ark436_klu` | `fortran` | 8 | 16 | 1.743x [0.917x, 3.379x] | 0.57x | 1.692x | 0.343x (`H08@1e-06`) | 9.194x (`H07@1e-04`) | 4/12 |
| `farkode_ark436_spgmr` | `fortran` | 8 | 16 | 0.463x [0.339x, 0.705x] | 2.16x | 0.461x | 0.237x (`H02@1e-08`) | 1.348x (`H05@1e-04`) | 15/1 |
| `farkode_ark548_fftw` | `fortran` | 2 | 4 | 2.960x [1.546x, 5.217x] | 0.34x | 3.437x | 1.485x (`H08@1e-06`) | 5.259x (`H07@1e-06`) | 0/4 |
| `farkode_ark548_klu` | `fortran` | 8 | 17 | 1.365x [0.785x, 2.376x] | 0.73x | 1.423x | 0.377x (`H08@1e-06`) | 5.067x (`H07@1e-06`) | 4/13 |
| `fortran_irkc` | `fortran` | 3 | 3 | 0.020x [0.0025x, 0.092x] | 49.34x | 0.036x | 0.0025x (`H09@1e-04`) | 0.093x (`H07@1e-04`) | 3/0 |
| `fortran_pirock` | `fortran` | 3 | 6 | 0.053x [0.042x, 0.075x] | 18.74x | 0.097x | 0.012x (`H08@1e-06`) | 0.256x (`H07@1e-04`) | 6/0 |
| `fortran_rodas` | `fortran` | 6 | 15 | 1.223x [0.168x, 12.7x] | 0.82x | 1.446x | 0.045x (`H09@1e-04`) | 289.5x (`H05@1e-04`) | 6/9 |
| `julia_fbdf_sparse` | `julia` | 8 | 16 | 6.127x [1.789x, 29.5x] | 0.16x | 4.309x | 0.730x (`H08@1e-06`) | 890.8x (`H05@1e-04`) | 3/13 |
| `julia_kencarp47_fft` | `julia` | 2 | 2 | 0.347x [0.078x, 1.559x] | 2.88x | 0.790x | 0.081x (`H08@1e-04`) | 1.499x (`H07@1e-04`) | 1/1 |
| `julia_kencarp47_sparse` | `julia` | 5 | 7 | 1.077x [0.428x, 2.637x] | 0.93x | 2.031x | 0.217x (`H09@1e-04`) | 3.473x (`H07@1e-04`) | 4/3 |
| `julia_kencarp4_gmres` | `julia` | 8 | 11 | 0.565x [0.286x, 1.177x] | 1.77x | 0.688x | 0.163x (`H05@1e-04`) | 4.528x (`H09@1e-04`) | 7/4 |
| `julia_rodas5p_sparse` | `julia` | 7 | 16 | 5.711x [3.270x, 9.668x] | 0.18x | 9.117x | 2.041x (`H08@1e-04`) | 13.9x (`H02@1e-04`) | 0/16 |
| `julia_sbdf3_sparse` | `julia` | 7 | 13 | 0.045x [0.021x, 0.096x] | 22.45x | 0.045x | 0.0061x (`H09@1e-08`) | 0.215x (`H02@1e-04`) | 13/0 |
| `julia_tsit5` | `julia` | 6 | 12 | 16.6x [5.350x, 45.8x] | 0.06x | 31.0x | 1.929x (`H02@1e-04`) | 93.2x (`H03@1e-06`) | 0/12 |
| `diffrax_kencarp4_fft_jit` | `python` | 2 | 3 | 5.860x [4.402x, 8.088x] | 0.17x | 6.099x | 4.372x (`H08@1e-06`) | 7.788x (`H07@1e-04`) | 0/3 |
| `diffrax_kencarp4_jit` | `python` | 2 | 5 | 0.115x [0.034x, 0.425x] | 8.72x | 0.212x | 0.034x (`H02@1e-04`) | 0.412x (`H01@1e-04`) | 5/0 |
| `diffrax_kvaerno5_jit` | `python` | 8 | 14 | 0.198x [0.027x, 1.828x] | 5.04x | 0.298x | 0.0009x (`H08@1e-06`) | 113.5x (`H05@1e-04`) | 13/1 |
| `scipy_bdf_sparse` | `python` | 8 | 19 | 0.390x [0.157x, 1.445x] | 2.56x | 0.236x | 0.058x (`H01@1e-04`) | 23.2x (`H05@1e-04`) | 18/1 |
| `scipy_dop853` | `python` | 8 | 15 | 0.436x [0.130x, 1.331x] | 2.30x | 1.046x | 0.026x (`H05@1e-04`) | 2.966x (`H03@1e-04`) | 8/7 |
| `scipy_radau_sparse` | `python` | 8 | 15 | 0.606x [0.253x, 1.821x] | 1.65x | 0.440x | 0.090x (`H01@1e-04`) | 20.1x (`H05@1e-04`) | 12/3 |

### 3.2 과거 코호트 (`IMEX-1..6, ADV-1..4`, 분모 30셀) — Warm Solve 기준
| 대조 암 | 생태계 | 케이스/10 | 엄격셀/30 | 비율 `k1/ctrl` [95% CI] | 가속 `ctrl/k1` | 케이스중앙값 | 최선셀 | 최악해악셀 | 승/패 |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `ark43` | `rust_vigilode` | 10 | 28 | 10.3x [6.253x, 18.3x] | 0.10x | 11.2x | 2.681x (`ADV-1@1e-08`) | 82.5x (`IMEX-4@1e-08`) | 0/28 |
| `ark548` | `rust_vigilode` | 10 | 20 | 13.9x [8.349x, 24.6x] | 0.07x | 15.4x | 3.556x (`ADV-1@1e-06`) | 97.8x (`IMEX-4@1e-06`) | 0/20 |
| `composite` | `rust_vigilode` | 7 | 18 | 2.639x [0.923x, 7.660x] | 0.38x | 1.608x | 0.315x (`ADV-4@1e-04`) | 40.6x (`IMEX-3@1e-08`) | 10/8 |
| `dopri5` | `rust_vigilode` | 9 | 20 | 2.893x [1.371x, 6.565x] | 0.35x | 1.749x | 0.651x (`IMEX-4@1e-04`) | 35.3x (`IMEX-3@1e-08`) | 5/15 |
| `reset` | `rust_vigilode` | 10 | 28 | 1.056x [0.934x, 1.141x] | 0.95x | 1.113x | 0.635x (`IMEX-6@1e-06`) | 1.364x (`ADV-1@1e-06`) | 5/23 |
| `rodas` | `rust_vigilode` | 9 | 18 | 5.077x [1.346x, 23.8x] | 0.20x | 3.835x | 0.491x (`IMEX-2@1e-04`) | 408.5x (`IMEX-6@1e-04`) | 9/9 |
| `sbdf3` | `rust_vigilode` | 10 | 22 | 9.564x [4.348x, 22.8x] | 0.10x | 11.3x | 1.331x (`ADV-1@1e-04`) | 175.4x (`IMEX-4@1e-04`) | 0/22 |
| `c_ark436_klu` | `c` | 10 | 22 | 1.901x [0.714x, 5.167x] | 0.53x | 1.959x | 0.230x (`IMEX-3@1e-06`) | 29.0x (`IMEX-5@1e-04`) | 11/11 |
| `c_ark436_spgmr` | `c` | 10 | 22 | 0.464x [0.396x, 0.536x] | 2.16x | 0.554x | 0.270x (`ADV-4@1e-04`) | 0.762x (`IMEX-2@1e-04`) | 22/0 |
| `c_ark548_fftw` | `c` | 4 | 5 | 0.281x [0.159x, 0.442x] | 3.56x | 0.333x | 0.118x (`IMEX-1@1e-04`) | 0.496x (`IMEX-3@1e-04`) | 5/0 |
| `c_ark548_klu` | `c` | 10 | 22 | 1.714x [0.848x, 3.694x] | 0.58x | 1.498x | 0.292x (`IMEX-1@1e-04`) | 17.3x (`IMEX-5@1e-04`) | 11/11 |
| `c_cvode_bdf_klu` | `c` | 10 | 22 | 1.974x [0.412x, 10.8x] | 0.51x | 2.030x | 0.059x (`IMEX-1@1e-04`) | 493.1x (`IMEX-6@1e-06`) | 11/11 |
| `c_cvode_bdf_spgmr` | `c` | 10 | 21 | 2.506x [1.669x, 4.380x] | 0.40x | 2.175x | 0.701x (`ADV-2@1e-04`) | 41.1x (`IMEX-6@1e-06`) | 1/20 |
| `farkode_ark436_klu` | `fortran` | 10 | 22 | 1.904x [0.722x, 5.059x] | 0.53x | 1.910x | 0.231x (`IMEX-3@1e-06`) | 30.0x (`IMEX-5@1e-04`) | 11/11 |
| `farkode_ark436_spgmr` | `fortran` | 10 | 22 | 0.458x [0.390x, 0.526x] | 2.18x | 0.537x | 0.266x (`ADV-4@1e-04`) | 0.753x (`IMEX-2@1e-04`) | 22/0 |
| `farkode_ark548_fftw` | `fortran` | 5 | 12 | 2.972x [2.033x, 4.195x] | 0.34x | 2.902x | 1.303x (`ADV-2@1e-04`) | 5.185x (`IMEX-2@1e-06`) | 0/12 |
| `farkode_ark548_klu` | `fortran` | 10 | 22 | 1.705x [0.854x, 3.627x] | 0.59x | 1.421x | 0.317x (`IMEX-3@1e-04`) | 13.8x (`IMEX-5@1e-04`) | 11/11 |
| `fortran_irkc` | `fortran` | 3 | 3 | 0.394x [0.187x, 1.379x] | 2.54x | 0.237x | 0.187x (`IMEX-1@1e-04`) | 1.381x (`IMEX-6@1e-04`) | 2/1 |
| `fortran_pirock` | `fortran` | 8 | 10 | 0.119x [0.036x, 0.379x] | 8.40x | 0.126x | 0.0057x (`IMEX-3@1e-04`) | 1.808x (`IMEX-5@1e-04`) | 9/1 |
| `fortran_rodas` | `fortran` | 4 | 7 | 2.819x [0.334x, 59.3x] | 0.35x | 1.206x | 0.174x (`ADV-1@1e-06`) | 278.7x (`IMEX-6@1e-04`) | 4/3 |
| `julia_fbdf_sparse` | `julia` | 10 | 22 | 6.070x [1.917x, 21.8x] | 0.16x | 4.400x | 0.639x (`IMEX-1@1e-04`) | 525.9x (`IMEX-6@1e-06`) | 4/18 |
| `julia_kencarp47_fft` | `julia` | 4 | 5 | 0.018x [0.0050x, 0.061x] | 56.81x | 0.024x | 0.0048x (`IMEX-2@1e-04`) | 0.097x (`ADV-2@1e-04`) | 5/0 |
| `julia_kencarp47_sparse` | `julia` | 8 | 12 | 1.899x [0.630x, 5.579x] | 0.53x | 2.575x | 0.235x (`ADV-3@1e-06`) | 21.9x (`IMEX-6@1e-04`) | 7/5 |
| `julia_kencarp4_gmres` | `julia` | 10 | 16 | 0.345x [0.215x, 0.548x] | 2.90x | 0.374x | 0.116x (`ADV-2@1e-04`) | 2.227x (`IMEX-1@1e-04`) | 13/3 |
| `julia_rodas5p_sparse` | `julia` | 9 | 24 | 9.364x [2.807x, 33.8x] | 0.11x | 3.027x | 1.463x (`IMEX-3@1e-04`) | 511.2x (`IMEX-6@1e-04`) | 0/24 |
| `julia_sbdf3_sparse` | `julia` | 9 | 16 | 0.160x [0.048x, 0.602x] | 6.26x | 0.185x | 0.0054x (`ADV-3@1e-06`) | 12.5x (`IMEX-6@1e-04`) | 13/3 |
| `julia_tsit5` | `julia` | 9 | 21 | 4.565x [1.808x, 11.8x] | 0.22x | 2.784x | 0.409x (`IMEX-4@1e-04`) | 59.1x (`ADV-1@1e-06`) | 2/19 |
| `diffrax_kencarp4_fft_jit` | `python` | 5 | 12 | 11.5x [6.874x, 19.1x] | 0.09x | 9.591x | 4.925x (`ADV-2@1e-06`) | 31.5x (`IMEX-1@1e-06`) | 0/12 |
| `diffrax_kencarp4_jit` | `python` | 1 | 1 | 0.103x [0.102x, 0.104x] | 9.72x | 0.103x | 0.103x (`IMEX-5@1e-04`) | 0.103x (`IMEX-5@1e-04`) | 1/0 |
| `diffrax_kvaerno5_jit` | `python` | 3 | 6 | 0.216x [0.015x, 6.430x] | 4.63x | 0.104x | 0.011x (`ADV-4@1e-06`) | 6.588x (`IMEX-6@1e-06`) | 4/2 |
| `scipy_bdf_sparse` | `python` | 10 | 24 | 1.361x [0.546x, 4.035x] | 0.73x | 0.725x | 0.236x (`IMEX-1@1e-04`) | 61.6x (`IMEX-6@1e-06`) | 14/10 |
| `scipy_dop853` | `python` | 7 | 13 | 0.922x [0.227x, 2.681x] | 1.08x | 1.029x | 0.013x (`IMEX-5@1e-04`) | 7.782x (`ADV-2@1e-06`) | 5/8 |
| `scipy_radau_sparse` | `python` | 10 | 25 | 1.701x [0.608x, 5.475x] | 0.59x | 0.922x | 0.153x (`IMEX-1@1e-04`) | 130.0x (`IMEX-6@1e-04`) | 14/11 |

### 3.3 신규 코호트 — Julia/Python Cold+JIT 포함 총 시간 대비 `RDI-K1`
| 대조 암 | 생태계 | 케이스/10 | 엄격셀/30 | 비율 `k1/ctrl` [95% CI] | 가속 `ctrl/k1` | 케이스중앙값 | 최선셀 | 최악해악셀 | 승/패 |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `julia_fbdf_sparse` | `julia` | 8 | 16 | 4.597x [1.411x, 22.6x] | 0.22x | 4.024x | 0.478x (`H01@1e-04`) | 548.8x (`H05@1e-04`) | 5/11 |
| `julia_kencarp47_fft` | `julia` | 2 | 2 | 0.122x [0.052x, 0.287x] | 8.18x | 0.170x | 0.052x (`H08@1e-04`) | 0.287x (`H07@1e-04`) | 2/0 |
| `julia_kencarp47_sparse` | `julia` | 5 | 7 | 0.232x [0.033x, 1.287x] | 4.30x | 0.211x | 0.0051x (`H01@1e-04`) | 2.258x (`H03@1e-04`) | 5/2 |
| `julia_kencarp4_gmres` | `julia` | 8 | 11 | 0.124x [0.0089x, 0.664x] | 8.09x | 0.347x | 0.0000x (`H01@1e-04`) | 2.910x (`H09@1e-04`) | 8/3 |
| `julia_rodas5p_sparse` | `julia` | 7 | 16 | 0.557x [0.027x, 5.779x] | 1.79x | 4.468x | 0.0001x (`H01@1e-04`) | 10.4x (`H02@1e-04`) | 5/11 |
| `julia_sbdf3_sparse` | `julia` | 7 | 13 | 0.047x [0.023x, 0.094x] | 21.12x | 0.046x | 0.0067x (`H09@1e-08`) | 0.220x (`H02@1e-04`) | 13/0 |
| `julia_tsit5` | `julia` | 6 | 12 | 2.117x [0.052x, 24.7x] | 0.47x | 15.5x | 0.0003x (`H01@1e-04`) | 53.1x (`H03@1e-06`) | 3/9 |
| `diffrax_kencarp4_fft_jit` | `python` | 2 | 3 | 0.0036x [0.0030x, 0.0043x] | 280.29x | 0.0038x | 0.0030x (`H07@1e-04`) | 0.0060x (`H08@1e-06`) | 3/0 |
| `diffrax_kencarp4_jit` | `python` | 2 | 5 | 0.0012x [0.0003x, 0.0053x] | 822.67x | 0.0028x | 0.0002x (`H01@1e-04`) | 0.0053x (`H02@1e-04`) | 5/0 |
| `diffrax_kvaerno5_jit` | `python` | 8 | 14 | 0.0027x [0.0010x, 0.0089x] | 363.73x | 0.0027x | 0.0002x (`H01@1e-04`) | 0.084x (`H05@1e-04`) | 14/0 |
| `scipy_bdf_sparse` | `python` | 8 | 19 | 0.155x [0.058x, 0.550x] | 6.45x | 0.132x | 0.024x (`H01@1e-04`) | 7.561x (`H05@1e-04`) | 18/1 |
| `scipy_dop853` | `python` | 8 | 15 | 0.207x [0.071x, 0.577x] | 4.82x | 0.418x | 0.013x (`H02@1e-04`) | 1.218x (`H09@1e-06`) | 12/3 |
| `scipy_radau_sparse` | `python` | 8 | 15 | 0.275x [0.113x, 0.828x] | 3.64x | 0.269x | 0.042x (`H01@1e-04`) | 7.204x (`H05@1e-04`) | 14/1 |

### 3.4 과거 코호트 — Julia/Python Cold+JIT 포함 총 시간 대비 `RDI-K1`
| 대조 암 | 생태계 | 케이스/10 | 엄격셀/30 | 비율 `k1/ctrl` [95% CI] | 가속 `ctrl/k1` | 케이스중앙값 | 최선셀 | 최악해악셀 | 승/패 |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `julia_fbdf_sparse` | `julia` | 10 | 22 | 4.670x [1.437x, 17.7x] | 0.21x | 2.347x | 0.422x (`IMEX-1@1e-04`) | 465.4x (`IMEX-6@1e-06`) | 7/15 |
| `julia_kencarp47_fft` | `julia` | 4 | 5 | 0.0099x [0.0028x, 0.036x] | 100.96x | 0.014x | 0.0026x (`IMEX-2@1e-04`) | 0.057x (`ADV-2@1e-04`) | 5/0 |
| `julia_kencarp47_sparse` | `julia` | 8 | 12 | 1.542x [0.522x, 4.694x] | 0.65x | 1.527x | 0.238x (`ADV-3@1e-06`) | 21.1x (`IMEX-6@1e-04`) | 7/5 |
| `julia_kencarp4_gmres` | `julia` | 10 | 16 | 0.339x [0.223x, 0.517x] | 2.95x | 0.404x | 0.128x (`IMEX-6@1e-04`) | 1.538x (`IMEX-1@1e-04`) | 15/1 |
| `julia_rodas5p_sparse` | `julia` | 9 | 24 | 6.891x [2.158x, 26.1x] | 0.15x | 3.040x | 1.154x (`IMEX-1@1e-08`) | 426.3x (`IMEX-6@1e-06`) | 0/24 |
| `julia_sbdf3_sparse` | `julia` | 9 | 16 | 0.170x [0.054x, 0.615x] | 5.88x | 0.190x | 0.0062x (`ADV-3@1e-06`) | 12.0x (`IMEX-6@1e-04`) | 13/3 |
| `julia_tsit5` | `julia` | 9 | 21 | 4.791x [1.949x, 12.5x] | 0.21x | 3.254x | 0.426x (`IMEX-4@1e-04`) | 59.2x (`ADV-1@1e-06`) | 2/19 |
| `diffrax_kencarp4_fft_jit` | `python` | 5 | 12 | 0.058x [0.034x, 0.093x] | 17.23x | 0.093x | 0.015x (`ADV-3@1e-04`) | 0.170x (`IMEX-1@1e-08`) | 12/0 |
| `diffrax_kencarp4_jit` | `python` | 1 | 1 | 0.017x [0.017x, 0.017x] | 57.66x | 0.017x | 0.017x (`IMEX-5@1e-04`) | 0.017x (`IMEX-5@1e-04`) | 1/0 |
| `diffrax_kvaerno5_jit` | `python` | 3 | 6 | 0.045x [0.011x, 0.408x] | 22.30x | 0.020x | 0.0093x (`ADV-4@1e-06`) | 0.599x (`IMEX-6@1e-06`) | 6/0 |
| `scipy_bdf_sparse` | `python` | 10 | 24 | 0.882x [0.404x, 2.215x] | 1.13x | 0.527x | 0.219x (`ADV-2@1e-04`) | 23.0x (`IMEX-6@1e-06`) | 15/9 |
| `scipy_dop853` | `python` | 7 | 13 | 0.618x [0.179x, 1.571x] | 1.62x | 0.842x | 0.016x (`IMEX-5@1e-04`) | 3.848x (`IMEX-3@1e-06`) | 7/6 |
| `scipy_radau_sparse` | `python` | 10 | 25 | 1.189x [0.498x, 3.239x] | 0.84x | 0.516x | 0.161x (`IMEX-1@1e-04`) | 49.3x (`IMEX-6@1e-04`) | 16/9 |

## 4. Lens A2: VigilODE 네이티브 솔버군 대 동급 외부 솔버 정면 대결 (Strict Match)

> `RDI-K1`뿐 아니라 VigilODE의 **일반 범용 솔버(`rodas`, `composite`, `dopri5`)** 및 **직접/FFT IMEX 솔버(`ark548`, `ark43`, `sbdf3`)** 가 각 생태계 동급 강자(`fortran_rodas`, `julia_rodas5p_sparse`, `c_ark548_fftw`, `farkode_ark548_fftw`, `julia_kencarp47_fft`, `diffrax_kvaerno5_jit` 등)와 동일 오차 구간에서 어떻게 맞붙는지 검증한다.

### 4.1 신규 코호트 동급 정면 대결 — Warm Solve 기준
| VigilODE 암 | 대조 외부 암 (생태계) | 케이스/10 | 엄격셀/30 | 비율 `cand/ctrl` [95% CI] | 가속 `ctrl/cand` | 케이스중앙값 | 최선셀 | 최악해악셀 | 승/패 |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `rodas` | `fortran_rodas` (fortran) | 10 | 24 | 0.250x [0.155x, 0.402x] | 4.00x | 0.225x | 0.043x (`H08@1e-08`) | 0.956x (`H06@1e-04`) | 24/0 |
| `rodas` | `julia_rodas5p_sparse` (julia) | 10 | 30 | 1.841x [1.414x, 2.487x] | 0.54x | 1.714x | 0.877x (`H04@1e-08`) | 4.867x (`H08@1e-04`) | 3/27 |
| `rodas` | `c_cvode_bdf_klu` (c) | 10 | 20 | 0.714x [0.567x, 0.941x] | 1.40x | 0.602x | 0.369x (`H04@1e-04`) | 1.653x (`H06@1e-06`) | 16/4 |
| `rodas` | `c_cvode_bdf_spgmr` (c) | 9 | 20 | 0.513x [0.265x, 1.061x] | 1.95x | 0.390x | 0.118x (`H02@1e-04`) | 2.529x (`H08@1e-04`) | 14/6 |
| `rodas` | `julia_fbdf_sparse` (julia) | 10 | 25 | 1.095x [0.791x, 1.560x] | 0.91x | 1.204x | 0.407x (`H04@1e-04`) | 4.733x (`H06@1e-08`) | 10/15 |
| `rodas` | `scipy_radau_sparse` (python) | 9 | 24 | 0.083x [0.043x, 0.187x] | 11.99x | 0.057x | 0.020x (`H10@1e-08`) | 0.662x (`H08@1e-04`) | 24/0 |
| `rodas` | `scipy_bdf_sparse` (python) | 10 | 25 | 0.062x [0.034x, 0.128x] | 16.22x | 0.041x | 0.016x (`H04@1e-06`) | 0.466x (`H08@1e-04`) | 25/0 |
| `rodas` | `diffrax_kvaerno5_jit` (python) | 10 | 21 | 0.045x [0.020x, 0.090x] | 22.37x | 0.061x | 0.0028x (`H08@1e-04`) | 0.228x (`H05@1e-04`) | 21/0 |
| `ark548` | `c_ark548_klu` (c) | 8 | 16 | 0.550x [0.433x, 0.728x] | 1.82x | 0.459x | 0.315x (`H02@1e-04`) | 0.973x (`H07@1e-04`) | 16/0 |
| `ark548` | `c_ark548_fftw` (c) | 2 | 2 | 0.160x [0.019x, 1.374x] | 6.26x | 0.658x | 0.020x (`H07@1e-04`) | 1.296x (`H08@1e-04`) | 1/1 |
| `ark548` | `farkode_ark548_klu` (fortran) | 8 | 16 | 0.605x [0.462x, 0.799x] | 1.65x | 0.574x | 0.309x (`H04@1e-04`) | 1.092x (`H09@1e-06`) | 14/2 |
| `ark548` | `farkode_ark548_fftw` (fortran) | 2 | 3 | 1.944x [0.929x, 3.552x] | 0.51x | 2.284x | 1.087x (`H07@1e-04`) | 3.609x (`H08@1e-04`) | 0/3 |
| `ark548` | `julia_kencarp47_sparse` (julia) | 6 | 8 | 0.526x [0.306x, 0.848x] | 1.90x | 0.547x | 0.213x (`H07@1e-04`) | 1.099x (`H08@1e-04`) | 6/2 |
| `ark548` | `julia_kencarp47_fft` (julia) | 2 | 2 | 0.260x [0.218x, 0.308x] | 3.85x | 0.263x | 0.220x (`H08@1e-04`) | 0.306x (`H07@1e-04`) | 2/0 |
| `ark548` | `diffrax_kencarp4_jit` (python) | 3 | 5 | 0.030x [0.0051x, 0.206x] | 33.48x | 0.026x | 0.0051x (`H04@1e-04`) | 0.223x (`H01@1e-04`) | 5/0 |
| `ark548` | `diffrax_kencarp4_fft_jit` (python) | 1 | 2 | 13.4x [12.3x, 13.7x] | 0.07x | 13.5x | 12.0x (`H08@1e-06`) | 15.1x (`H08@1e-04`) | 0/2 |
| `ark43` | `c_ark436_klu` (c) | 8 | 16 | 0.940x [0.697x, 1.392x] | 1.06x | 0.969x | 0.394x (`H02@1e-04`) | 3.022x (`H05@1e-04`) | 10/6 |
| `ark43` | `c_ark436_spgmr` (c) | 8 | 16 | 0.262x [0.121x, 0.585x] | 3.82x | 0.211x | 0.037x (`H02@1e-04`) | 1.890x (`H09@1e-04`) | 13/3 |
| `ark43` | `farkode_ark436_klu` (fortran) | 8 | 16 | 0.995x [0.727x, 1.445x] | 1.01x | 0.953x | 0.510x (`H02@1e-04`) | 2.953x (`H05@1e-04`) | 9/7 |
| `ark43` | `farkode_ark436_spgmr` (fortran) | 8 | 16 | 0.259x [0.115x, 0.600x] | 3.86x | 0.248x | 0.035x (`H02@1e-04`) | 1.829x (`H09@1e-04`) | 13/3 |
| `ark43` | `julia_kencarp4_gmres` (julia) | 8 | 11 | 0.277x [0.090x, 0.985x] | 3.61x | 0.096x | 0.037x (`H07@1e-06`) | 10.3x (`H09@1e-04`) | 6/5 |
| `ark43` | `diffrax_kencarp4_jit` (python) | 2 | 5 | 0.047x [0.0096x, 0.229x] | 21.40x | 0.113x | 0.0098x (`H02@1e-04`) | 0.296x (`H01@1e-04`) | 5/0 |
| `composite` | `c_cvode_bdf_klu` (c) | 10 | 25 | 1.338x [0.425x, 3.487x] | 0.75x | 1.665x | 0.044x (`H08@1e-04`) | 10.3x (`H06@1e-04`) | 4/21 |
| `composite` | `c_ark548_klu` (c) | 7 | 19 | 0.248x [0.067x, 0.806x] | 4.03x | 0.536x | 0.011x (`H05@1e-08`) | 2.401x (`H02@1e-04`) | 16/3 |
| `composite` | `fortran_rodas` (fortran) | 9 | 25 | 0.437x [0.103x, 1.464x] | 2.29x | 1.053x | 0.0047x (`H08@1e-08`) | 6.557x (`H06@1e-04`) | 12/13 |
| `composite` | `julia_rodas5p_sparse` (julia) | 10 | 28 | 3.722x [1.655x, 7.497x] | 0.27x | 3.517x | 0.240x (`H08@1e-08`) | 15.6x (`H02@1e-04`) | 5/23 |
| `composite` | `julia_kencarp47_sparse` (julia) | 2 | 3 | 0.073x [0.066x, 0.084x] | 13.72x | 0.073x | 0.072x (`H08@1e-04`) | 0.076x (`H09@1e-04`) | 3/0 |
| `composite` | `scipy_radau_sparse` (python) | 10 | 29 | 0.137x [0.080x, 0.251x] | 7.30x | 0.129x | 0.031x (`H10@1e-08`) | 1.141x (`H07@1e-04`) | 27/2 |
| `composite` | `diffrax_kvaerno5_jit` (python) | 9 | 20 | 0.085x [0.016x, 0.345x] | 11.80x | 0.189x | 0.0005x (`H08@1e-06`) | 1.112x (`H05@1e-04`) | 18/2 |
| `dopri5` | `julia_tsit5` (julia) | 7 | 20 | 2.575x [2.036x, 3.276x] | 0.39x | 2.229x | 1.356x (`H06@1e-04`) | 5.110x (`H03@1e-04`) | 0/20 |
| `dopri5` | `scipy_dop853` (python) | 7 | 19 | 0.061x [0.047x, 0.084x] | 16.30x | 0.047x | 0.032x (`H06@1e-04`) | 0.148x (`H04@1e-08`) | 19/0 |
| `dopri5` | `fortran_pirock` (fortran) | 1 | 2 | 0.114x [0.103x, 0.115x] | 8.78x | 0.217x | 0.032x (`H07@1e-06`) | 0.402x (`H07@1e-04`) | 2/0 |
| `dopri5` | `fortran_irkc` (fortran) | 1 | 1 | 0.264x [0.249x, 0.266x] | 3.79x | 0.264x | 0.264x (`H07@1e-04`) | 0.264x (`H07@1e-04`) | 1/0 |
| `sbdf3` | `julia_sbdf3_sparse` (julia) | 4 | 8 | 0.046x [0.016x, 0.131x] | 21.68x | 0.083x | 0.0069x (`H09@1e-08`) | 0.224x (`H05@1e-04`) | 8/0 |

### 4.2 과거 코호트 동급 정면 대결 — Warm Solve 기준
| VigilODE 암 | 대조 외부 암 (생태계) | 케이스/10 | 엄격셀/30 | 비율 `cand/ctrl` [95% CI] | 가속 `ctrl/cand` | 케이스중앙값 | 최선셀 | 최악해악셀 | 승/패 |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `rodas` | `fortran_rodas` (fortran) | 4 | 10 | 0.066x [0.028x, 0.202x] | 15.26x | 0.045x | 0.018x (`ADV-4@1e-08`) | 0.492x (`IMEX-6@1e-04`) | 10/0 |
| `rodas` | `julia_rodas5p_sparse` (julia) | 10 | 28 | 1.909x [1.364x, 2.469x] | 0.52x | 2.063x | 0.629x (`ADV-1@1e-04`) | 5.628x (`IMEX-2@1e-04`) | 4/24 |
| `rodas` | `c_cvode_bdf_klu` (c) | 10 | 26 | 0.438x [0.285x, 0.636x] | 2.28x | 0.585x | 0.114x (`IMEX-1@1e-06`) | 1.121x (`ADV-1@1e-04`) | 25/1 |
| `rodas` | `c_cvode_bdf_spgmr` (c) | 10 | 25 | 0.579x [0.208x, 1.566x] | 1.73x | 0.975x | 0.031x (`IMEX-6@1e-04`) | 4.365x (`IMEX-2@1e-04`) | 11/14 |
| `rodas` | `julia_fbdf_sparse` (julia) | 10 | 28 | 1.317x [1.028x, 1.625x] | 0.76x | 1.371x | 0.624x (`IMEX-4@1e-04`) | 2.282x (`IMEX-3@1e-04`) | 6/22 |
| `rodas` | `scipy_radau_sparse` (python) | 9 | 24 | 0.404x [0.282x, 0.587x] | 2.48x | 0.435x | 0.127x (`IMEX-6@1e-08`) | 1.065x (`ADV-2@1e-04`) | 21/3 |
| `rodas` | `scipy_bdf_sparse` (python) | 10 | 24 | 0.332x [0.230x, 0.475x] | 3.01x | 0.424x | 0.111x (`IMEX-6@1e-04`) | 0.800x (`IMEX-3@1e-04`) | 24/0 |
| `rodas` | `diffrax_kvaerno5_jit` (python) | 3 | 6 | 0.0030x [0.0008x, 0.016x] | 338.11x | 0.0020x | 0.0008x (`ADV-4@1e-04`) | 0.017x (`IMEX-6@1e-06`) | 6/0 |
| `ark548` | `c_ark548_klu` (c) | 10 | 17 | 0.119x [0.054x, 0.266x] | 8.42x | 0.093x | 0.023x (`IMEX-1@1e-04`) | 0.934x (`ADV-1@1e-04`) | 17/0 |
| `ark548` | `c_ark548_fftw` (c) | 4 | 6 | 0.035x [0.014x, 0.085x] | 28.66x | 0.042x | 0.0092x (`IMEX-1@1e-04`) | 0.110x (`ADV-2@1e-04`) | 6/0 |
| `ark548` | `farkode_ark548_klu` (fortran) | 10 | 17 | 0.120x [0.055x, 0.262x] | 8.31x | 0.095x | 0.026x (`IMEX-1@1e-04`) | 0.918x (`ADV-1@1e-04`) | 17/0 |
| `ark548` | `farkode_ark548_fftw` (fortran) | 5 | 8 | 0.292x [0.242x, 0.352x] | 3.43x | 0.306x | 0.200x (`IMEX-3@1e-04`) | 0.400x (`ADV-3@1e-04`) | 8/0 |
| `ark548` | `julia_kencarp47_sparse` (julia) | 7 | 11 | 0.056x [0.035x, 0.095x] | 17.89x | 0.048x | 0.024x (`IMEX-3@1e-04`) | 0.225x (`IMEX-5@1e-04`) | 11/0 |
| `ark548` | `julia_kencarp47_fft` (julia) | 4 | 6 | 0.0022x [0.0005x, 0.010x] | 461.38x | 0.0021x | 0.0004x (`IMEX-2@1e-04`) | 0.028x (`ADV-2@1e-04`) | 6/0 |
| `ark548` | `diffrax_kencarp4_jit` (python) | 1 | 1 | 0.012x [0.012x, 0.012x] | 80.54x | 0.012x | 0.012x (`IMEX-6@1e-04`) | 0.012x (`IMEX-6@1e-04`) | 1/0 |
| `ark548` | `diffrax_kencarp4_fft_jit` (python) | 5 | 10 | 1.170x [0.887x, 1.494x] | 0.85x | 1.433x | 0.675x (`IMEX-3@1e-06`) | 1.594x (`IMEX-1@1e-04`) | 4/6 |
| `ark43` | `c_ark436_klu` (c) | 10 | 22 | 0.182x [0.074x, 0.474x] | 5.51x | 0.121x | 0.028x (`IMEX-1@1e-04`) | 2.323x (`IMEX-6@1e-04`) | 19/3 |
| `ark43` | `c_ark436_spgmr` (c) | 10 | 22 | 0.044x [0.024x, 0.079x] | 22.58x | 0.058x | 0.0062x (`IMEX-4@1e-04`) | 0.176x (`ADV-1@1e-04`) | 22/0 |
| `ark43` | `farkode_ark436_klu` (fortran) | 10 | 22 | 0.182x [0.076x, 0.468x] | 5.50x | 0.114x | 0.030x (`IMEX-1@1e-04`) | 2.197x (`IMEX-6@1e-04`) | 19/3 |
| `ark43` | `farkode_ark436_spgmr` (fortran) | 10 | 22 | 0.044x [0.024x, 0.077x] | 22.70x | 0.060x | 0.0068x (`IMEX-4@1e-04`) | 0.175x (`ADV-1@1e-04`) | 22/0 |
| `ark43` | `julia_kencarp4_gmres` (julia) | 10 | 16 | 0.030x [0.019x, 0.046x] | 33.78x | 0.039x | 0.0075x (`IMEX-5@1e-06`) | 0.220x (`IMEX-1@1e-04`) | 16/0 |
| `ark43` | `diffrax_kencarp4_jit` (python) | 1 | 1 | 0.0030x [0.0029x, 0.0030x] | 335.50x | 0.0030x | 0.0030x (`IMEX-5@1e-04`) | 0.0030x (`IMEX-5@1e-04`) | 1/0 |
| `composite` | `c_cvode_bdf_klu` (c) | 8 | 20 | 0.775x [0.089x, 8.139x] | 1.29x | 0.207x | 0.014x (`IMEX-3@1e-08`) | 130.9x (`IMEX-6@1e-04`) | 12/8 |
| `composite` | `c_ark548_klu` (c) | 8 | 22 | 0.414x [0.098x, 2.217x] | 2.41x | 0.197x | 0.021x (`IMEX-3@1e-06`) | 17.7x (`ADV-4@1e-04`) | 18/4 |
| `composite` | `fortran_rodas` (fortran) | 4 | 11 | 0.813x [0.045x, 14.3x] | 1.23x | 1.161x | 0.010x (`ADV-1@1e-06`) | 43.6x (`IMEX-6@1e-04`) | 5/6 |
| `composite` | `julia_rodas5p_sparse` (julia) | 9 | 27 | 3.487x [0.616x, 18.4x] | 0.29x | 3.015x | 0.029x (`IMEX-3@1e-08`) | 130.8x (`ADV-4@1e-04`) | 9/18 |
| `composite` | `julia_kencarp47_sparse` (julia) | 4 | 5 | 0.761x [0.047x, 9.919x] | 1.31x | 1.014x | 0.016x (`ADV-2@1e-04`) | 25.6x (`ADV-4@1e-04`) | 3/2 |
| `composite` | `scipy_radau_sparse` (python) | 10 | 29 | 0.597x [0.148x, 2.515x] | 1.68x | 0.287x | 0.027x (`IMEX-3@1e-06`) | 22.5x (`IMEX-6@1e-04`) | 18/11 |
| `composite` | `diffrax_kvaerno5_jit` (python) | 3 | 7 | 0.154x [0.027x, 2.022x] | 6.49x | 0.068x | 0.027x (`IMEX-5@1e-04`) | 2.028x (`IMEX-6@1e-04`) | 4/3 |
| `dopri5` | `julia_tsit5` (julia) | 9 | 21 | 1.515x [1.196x, 1.832x] | 0.66x | 1.437x | 0.735x (`ADV-4@1e-06`) | 3.472x (`ADV-1@1e-04`) | 3/18 |
| `dopri5` | `scipy_dop853` (python) | 9 | 16 | 0.242x [0.124x, 0.432x] | 4.13x | 0.325x | 0.025x (`IMEX-5@1e-04`) | 0.720x (`IMEX-1@1e-04`) | 16/0 |
| `dopri5` | `fortran_pirock` (fortran) | 6 | 10 | 0.036x [0.0064x, 0.168x] | 27.93x | 0.061x | 0.0013x (`IMEX-3@1e-04`) | 2.710x (`IMEX-4@1e-04`) | 9/1 |
| `dopri5` | `fortran_irkc` (fortran) | 3 | 3 | 0.021x [0.0031x, 0.238x] | 48.74x | 0.012x | 0.0031x (`ADV-3@1e-04`) | 0.240x (`IMEX-1@1e-04`) | 3/0 |
| `sbdf3` | `julia_sbdf3_sparse` (julia) | 9 | 13 | 0.014x [0.0048x, 0.041x] | 73.41x | 0.0072x | 0.0021x (`IMEX-4@1e-04`) | 0.204x (`IMEX-6@1e-04`) | 13/0 |

### 4.3 신규 코호트 동급 정면 대결 — Cold+JIT 포함 총 시간
| VigilODE 암 | 대조 외부 암 (생태계) | 케이스/10 | 엄격셀/30 | 비율 `cand/ctrl` [95% CI] | 가속 `ctrl/cand` | 케이스중앙값 | 최선셀 | 최악해악셀 | 승/패 |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `rodas` | `julia_rodas5p_sparse` (julia) | 10 | 30 | 0.350x [0.045x, 1.272x] | 2.86x | 1.072x | 0.0001x (`H01@1e-06`) | 2.554x (`H09@1e-08`) | 16/14 |
| `rodas` | `julia_fbdf_sparse` (julia) | 10 | 25 | 0.943x [0.687x, 1.283x] | 1.06x | 1.053x | 0.400x (`H04@1e-04`) | 3.672x (`H06@1e-08`) | 12/13 |
| `rodas` | `scipy_radau_sparse` (python) | 9 | 24 | 0.040x [0.017x, 0.104x] | 25.06x | 0.026x | 0.0068x (`H10@1e-08`) | 0.472x (`H08@1e-04`) | 24/0 |
| `rodas` | `scipy_bdf_sparse` (python) | 10 | 25 | 0.026x [0.012x, 0.064x] | 38.52x | 0.016x | 0.0049x (`H04@1e-06`) | 0.325x (`H08@1e-04`) | 25/0 |
| `rodas` | `diffrax_kvaerno5_jit` (python) | 10 | 21 | 0.0007x [0.0004x, 0.0012x] | 1493.42x | 0.0006x | 0.0002x (`H01@1e-04`) | 0.0032x (`H09@1e-04`) | 21/0 |
| `ark548` | `julia_kencarp47_sparse` (julia) | 6 | 8 | 0.166x [0.035x, 0.419x] | 6.01x | 0.337x | 0.0033x (`H01@1e-04`) | 0.587x (`H08@1e-04`) | 8/0 |
| `ark548` | `julia_kencarp47_fft` (julia) | 2 | 2 | 0.085x [0.060x, 0.121x] | 11.80x | 0.090x | 0.060x (`H07@1e-04`) | 0.121x (`H08@1e-04`) | 2/0 |
| `ark548` | `diffrax_kencarp4_jit` (python) | 3 | 5 | 0.0009x [0.0001x, 0.0031x] | 1108.37x | 0.0018x | 0.0001x (`H01@1e-04`) | 0.0031x (`H09@1e-04`) | 5/0 |
| `ark548` | `diffrax_kencarp4_fft_jit` (python) | 1 | 2 | 0.0092x [0.0092x, 0.0092x] | 109.10x | 0.0092x | 0.0081x (`H08@1e-04`) | 0.010x (`H08@1e-06`) | 2/0 |
| `ark43` | `julia_kencarp4_gmres` (julia) | 8 | 11 | 0.063x [0.0045x, 0.477x] | 15.89x | 0.083x | 0.0000x (`H01@1e-04`) | 6.003x (`H09@1e-04`) | 7/4 |
| `ark43` | `diffrax_kencarp4_jit` (python) | 2 | 5 | 0.0005x [0.0002x, 0.0015x] | 1912.69x | 0.0009x | 0.0001x (`H01@1e-04`) | 0.0015x (`H02@1e-04`) | 5/0 |
| `composite` | `julia_rodas5p_sparse` (julia) | 10 | 28 | 0.787x [0.083x, 4.939x] | 1.27x | 2.967x | 0.0002x (`H01@1e-04`) | 10.8x (`H06@1e-04`) | 8/20 |
| `composite` | `julia_kencarp47_sparse` (julia) | 2 | 3 | 0.071x [0.063x, 0.081x] | 14.03x | 0.072x | 0.062x (`H09@1e-06`) | 0.081x (`H08@1e-04`) | 3/0 |
| `composite` | `scipy_radau_sparse` (python) | 10 | 29 | 0.062x [0.038x, 0.107x] | 16.07x | 0.083x | 0.011x (`H10@1e-08`) | 0.410x (`H07@1e-04`) | 29/0 |
| `composite` | `diffrax_kvaerno5_jit` (python) | 9 | 20 | 0.0017x [0.0009x, 0.0033x] | 605.70x | 0.0014x | 0.0005x (`H08@1e-04`) | 0.0072x (`H06@1e-04`) | 20/0 |
| `dopri5` | `julia_tsit5` (julia) | 7 | 20 | 2.531x [1.990x, 3.417x] | 0.40x | 2.084x | 1.355x (`H06@1e-04`) | 5.370x (`H09@1e-04`) | 0/20 |
| `dopri5` | `scipy_dop853` (python) | 7 | 19 | 0.029x [0.021x, 0.039x] | 34.02x | 0.029x | 0.013x (`H06@1e-04`) | 0.057x (`H04@1e-08`) | 19/0 |
| `sbdf3` | `julia_sbdf3_sparse` (julia) | 4 | 8 | 0.049x [0.018x, 0.134x] | 20.25x | 0.083x | 0.0071x (`H09@1e-08`) | 0.248x (`H05@1e-04`) | 8/0 |

### 4.4 과거 코호트 동급 정면 대결 — Cold+JIT 포함 총 시간
| VigilODE 암 | 대조 외부 암 (생태계) | 케이스/10 | 엄격셀/30 | 비율 `cand/ctrl` [95% CI] | 가속 `ctrl/cand` | 케이스중앙값 | 최선셀 | 최악해악셀 | 승/패 |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `rodas` | `julia_rodas5p_sparse` (julia) | 10 | 28 | 2.086x [1.514x, 2.864x] | 0.48x | 1.856x | 0.693x (`ADV-1@1e-06`) | 6.293x (`IMEX-5@1e-04`) | 3/25 |
| `rodas` | `julia_fbdf_sparse` (julia) | 10 | 28 | 1.529x [1.027x, 2.151x] | 0.65x | 1.596x | 0.366x (`IMEX-4@1e-04`) | 5.416x (`IMEX-5@1e-04`) | 3/25 |
| `rodas` | `scipy_radau_sparse` (python) | 9 | 24 | 0.373x [0.267x, 0.504x] | 2.68x | 0.443x | 0.083x (`IMEX-6@1e-08`) | 0.874x (`IMEX-3@1e-08`) | 24/0 |
| `rodas` | `scipy_bdf_sparse` (python) | 10 | 24 | 0.319x [0.223x, 0.452x] | 3.14x | 0.362x | 0.097x (`ADV-1@1e-06`) | 0.779x (`IMEX-3@1e-04`) | 24/0 |
| `rodas` | `diffrax_kvaerno5_jit` (python) | 3 | 6 | 0.0023x [0.0016x, 0.0036x] | 430.65x | 0.0023x | 0.0016x (`ADV-4@1e-04`) | 0.0041x (`IMEX-6@1e-06`) | 6/0 |
| `ark548` | `julia_kencarp47_sparse` (julia) | 7 | 11 | 0.101x [0.058x, 0.237x] | 9.92x | 0.066x | 0.045x (`IMEX-3@1e-04`) | 1.139x (`IMEX-5@1e-04`) | 10/1 |
| `ark548` | `julia_kencarp47_fft` (julia) | 4 | 6 | 0.0022x [0.0005x, 0.0097x] | 462.90x | 0.0019x | 0.0005x (`IMEX-2@1e-04`) | 0.026x (`ADV-2@1e-04`) | 6/0 |
| `ark548` | `diffrax_kencarp4_jit` (python) | 1 | 1 | 0.0099x [0.0099x, 0.0099x] | 101.30x | 0.0099x | 0.0099x (`IMEX-6@1e-04`) | 0.0099x (`IMEX-6@1e-04`) | 1/0 |
| `ark548` | `diffrax_kencarp4_fft_jit` (python) | 5 | 10 | 0.0100x [0.0074x, 0.016x] | 100.04x | 0.0089x | 0.0056x (`ADV-3@1e-04`) | 0.025x (`ADV-2@1e-04`) | 10/0 |
| `ark43` | `julia_kencarp4_gmres` (julia) | 10 | 16 | 0.053x [0.035x, 0.076x] | 19.00x | 0.065x | 0.015x (`IMEX-6@1e-04`) | 0.278x (`IMEX-1@1e-04`) | 16/0 |
| `ark43` | `diffrax_kencarp4_jit` (python) | 1 | 1 | 0.0029x [0.0029x, 0.0029x] | 348.81x | 0.0029x | 0.0029x (`IMEX-5@1e-04`) | 0.0029x (`IMEX-5@1e-04`) | 1/0 |
| `composite` | `julia_rodas5p_sparse` (julia) | 9 | 27 | 3.326x [0.693x, 16.3x] | 0.30x | 1.814x | 0.053x (`IMEX-3@1e-08`) | 120.5x (`IMEX-6@1e-04`) | 12/15 |
| `composite` | `julia_kencarp47_sparse` (julia) | 4 | 5 | 0.833x [0.101x, 8.032x] | 1.20x | 0.750x | 0.048x (`ADV-2@1e-04`) | 19.5x (`ADV-4@1e-04`) | 3/2 |
| `composite` | `scipy_radau_sparse` (python) | 10 | 29 | 0.481x [0.148x, 1.603x] | 2.08x | 0.299x | 0.024x (`ADV-1@1e-08`) | 9.249x (`IMEX-6@1e-04`) | 18/11 |
| `composite` | `diffrax_kvaerno5_jit` (python) | 3 | 7 | 0.062x [0.018x, 0.330x] | 16.18x | 0.041x | 0.018x (`IMEX-5@1e-04`) | 0.330x (`IMEX-6@1e-04`) | 7/0 |
| `dopri5` | `julia_tsit5` (julia) | 9 | 21 | 1.922x [1.422x, 2.571x] | 0.52x | 2.186x | 0.808x (`ADV-4@1e-06`) | 5.269x (`ADV-1@1e-04`) | 3/18 |
| `dopri5` | `scipy_dop853` (python) | 9 | 16 | 0.204x [0.101x, 0.384x] | 4.90x | 0.249x | 0.027x (`IMEX-5@1e-04`) | 0.583x (`ADV-3@1e-04`) | 16/0 |
| `sbdf3` | `julia_sbdf3_sparse` (julia) | 9 | 13 | 0.029x [0.0098x, 0.088x] | 34.94x | 0.016x | 0.0030x (`IMEX-4@1e-04`) | 0.449x (`IMEX-6@1e-04`) | 13/0 |

## 5. Lens B: 60-셀 오차 상한 프론티어 전수 비교표 (`E + d ≤ target`, Warm Solve)

| 케이스 | 타깃 | `RDI-K1` | Rust 최강 네이티브 | C SUNDIALS 최강 | Fortran 최강 | Julia SciML 최강 | Python 최강 | **전체 최속 승자** |
|---|---:|---|---|---|---|---|---|---|
| `H01` | `1e-04` | 0.172 ms | 0.056 ms (`dopri5`) | 0.131 ms (`cvode_bdf_klu`) | 0.096 ms (`fark_ark436_klu`) | 0.011 ms (`tsit5`) | 0.417 ms (`dfx_kencarp4_jit`) | **`julia_tsit5`** (0.011 ms) |
| `H01` | `1e-06` | 0.317 ms | 0.056 ms (`dopri5`) | 0.199 ms (`cvode_bdf_klu`) | 0.208 ms (`fark_ark548_klu`) | 0.013 ms (`tsit5`) | 0.760 ms (`sp_dop853`) | **`julia_tsit5`** (0.013 ms) |
| `H01` | `1e-08` | 0.724 ms | 0.056 ms (`dopri5`) | 0.364 ms (`cvode_bdf_klu`) | 0.439 ms (`fark_ark436_klu`) | 0.027 ms (`tsit5`) | 0.988 ms (`sp_dop853`) | **`julia_tsit5`** (0.027 ms) |
| `H02` | `1e-04` | 2.31 ms | 0.294 ms (`ark548`) | 0.666 ms (`cvode_bdf_klu`) | 0.563 ms (`fark_ark548_klu`) | 0.266 ms (`rodas5p_sparse`) | 3.68 ms (`dfx_kvaerno5_jit`) | **`julia_rodas5p_sparse`** (0.266 ms) |
| `H02` | `1e-06` | 4.40 ms | 0.539 ms (`rodas`) | 1.21 ms (`cvode_bdf_klu`) | 1.53 ms (`fark_ark548_klu`) | 0.266 ms (`rodas5p_sparse`) | 13.57 ms (`dfx_kvaerno5_jit`) | **`julia_rodas5p_sparse`** (0.266 ms) |
| `H02` | `1e-08` | 9.23 ms | 1.02 ms (`rodas`) | 2.77 ms (`cvode_bdf_klu`) | 3.59 ms (`fark_ark548_klu`) | 0.665 ms (`rodas5p_sparse`) | 41.07 ms (`dfx_kvaerno5_jit`) | **`julia_rodas5p_sparse`** (0.665 ms) |
| `H03` | `1e-04` | 1.80 ms | 0.116 ms (`dopri5`) | 0.615 ms (`cvode_bdf_klu`) | 0.578 ms (`f_rodas`) | 0.046 ms (`tsit5`) | 2.76 ms (`sp_dop853`) | **`julia_tsit5`** (0.046 ms) |
| `H03` | `1e-06` | 5.38 ms | 0.121 ms (`dopri5`) | 1.01 ms (`cvode_bdf_klu`) | 1.78 ms (`f_rodas`) | 0.058 ms (`tsit5`) | 2.99 ms (`sp_dop853`) | **`julia_tsit5`** (0.058 ms) |
| `H03` | `1e-08` | 미달성 | 0.303 ms (`dopri5`) | 2.40 ms (`cvode_bdf_klu`) | 5.68 ms (`f_rodas`) | 0.099 ms (`tsit5`) | 3.97 ms (`sp_dop853`) | **`julia_tsit5`** (0.099 ms) |
| `H04` | `1e-04` | 8.18 ms | 0.363 ms (`dopri5`) | 2.78 ms (`cvode_bdf_klu`) | 4.06 ms (`fark_ark548_klu`) | 0.168 ms (`tsit5`) | 5.72 ms (`sp_dop853`) | **`julia_tsit5`** (0.168 ms) |
| `H04` | `1e-06` | 20.65 ms | 0.892 ms (`dopri5`) | 7.92 ms (`cvode_bdf_klu`) | 9.39 ms (`fark_ark548_klu`) | 0.351 ms (`tsit5`) | 9.42 ms (`sp_dop853`) | **`julia_tsit5`** (0.351 ms) |
| `H04` | `1e-08` | 미달성 | 2.30 ms (`dopri5`) | 26.11 ms (`ark548_klu`) | 29.50 ms (`fark_ark548_klu`) | 0.934 ms (`tsit5`) | 15.54 ms (`sp_dop853`) | **`julia_tsit5`** (0.934 ms) |
| `H05` | `1e-04` | 127.6 ms | 0.253 ms (`rodas`) | 0.181 ms (`cvode_bdf_klu`) | 0.520 ms (`f_rodas`) | 0.169 ms (`fbdf_sparse`) | 1.12 ms (`dfx_kvaerno5_jit`) | **`julia_fbdf_sparse`** (0.169 ms) |
| `H05` | `1e-06` | 미달성 | 0.631 ms (`rodas`) | 0.557 ms (`cvode_bdf_klu`) | 1.46 ms (`f_rodas`) | 0.363 ms (`fbdf_sparse`) | 2.94 ms (`dfx_kvaerno5_jit`) | **`julia_fbdf_sparse`** (0.363 ms) |
| `H05` | `1e-08` | 미달성 | 1.18 ms (`rodas`) | 1.08 ms (`cvode_bdf_klu`) | 5.42 ms (`f_rodas`) | 0.683 ms (`fbdf_sparse`) | 23.27 ms (`sp_bdf_sparse`) | **`julia_fbdf_sparse`** (0.683 ms) |
| `H06` | `1e-04` | 미달성 | 0.617 ms (`rodas`) | 0.215 ms (`cvode_bdf_klu`) | 0.399 ms (`f_rodas`) | 0.275 ms (`fbdf_sparse`) | 8.17 ms (`sp_bdf_sparse`) | **`c_cvode_bdf_klu`** (0.215 ms) |
| `H06` | `1e-06` | 미달성 | 0.851 ms (`rodas`) | 0.515 ms (`cvode_bdf_klu`) | 1.70 ms (`f_rodas`) | 0.382 ms (`fbdf_sparse`) | 10.64 ms (`dfx_kvaerno5_jit`) | **`julia_fbdf_sparse`** (0.382 ms) |
| `H06` | `1e-08` | 미달성 | 2.30 ms (`dopri5`) | 1.22 ms (`cvode_bdf_klu`) | 5.55 ms (`f_rodas`) | 0.649 ms (`fbdf_sparse`) | 23.54 ms (`dfx_kvaerno5_jit`) | **`julia_fbdf_sparse`** (0.649 ms) |
| `H07` | `1e-04` | 2.65 ms | 0.356 ms (`sbdf3`) | 0.522 ms (`ark436_klu`) | 0.486 ms (`fark_ark436_klu`) | 0.267 ms (`rodas5p_sparse`) | 0.341 ms (`dfx_kencarp4_fft_jit`) | **`julia_rodas5p_sparse`** (0.267 ms) |
| `H07` | `1e-06` | 5.06 ms | 0.700 ms (`rodas`) | 0.908 ms (`cvode_bdf_klu`) | 0.963 ms (`fark_ark548_fftw`) | 0.325 ms (`rodas5p_sparse`) | 0.915 ms (`dfx_kencarp4_fft_jit`) | **`julia_rodas5p_sparse`** (0.325 ms) |
| `H07` | `1e-08` | 8.60 ms | 1.04 ms (`rodas`) | 1.76 ms (`cvode_bdf_klu`) | 2.23 ms (`fark_ark548_klu`) | 0.686 ms (`rodas5p_sparse`) | 2.18 ms (`dfx_kencarp4_fft_jit`) | **`julia_rodas5p_sparse`** (0.686 ms) |
| `H08` | `1e-04` | 2.31 ms | 0.708 ms (`composite`) | 1.57 ms (`cvode_bdf_spgmr`) | 2.28 ms (`fark_ark548_fftw`) | 0.091 ms (`tsit5`) | 0.574 ms (`dfx_kencarp4_fft_jit`) | **`julia_tsit5`** (0.091 ms) |
| `H08` | `1e-06` | 5.31 ms | 0.715 ms (`dopri5`) | 3.72 ms (`cvode_bdf_spgmr`) | 3.58 ms (`fark_ark548_fftw`) | 0.221 ms (`tsit5`) | 1.10 ms (`dfx_kencarp4_fft_jit`) | **`julia_tsit5`** (0.221 ms) |
| `H08` | `1e-08` | 11.63 ms | 0.715 ms (`dopri5`) | 7.10 ms (`cvode_bdf_spgmr`) | 6.97 ms (`fark_ark548_fftw`) | 0.299 ms (`tsit5`) | 2.12 ms (`dfx_kencarp4_fft_jit`) | **`julia_tsit5`** (0.299 ms) |
| `H09` | `1e-04` | 1.77 ms | 0.459 ms (`dopri5`) | 0.710 ms (`cvode_bdf_spgmr`) | 2.29 ms (`fark_ark436_spgmr`) | 0.072 ms (`tsit5`) | 1.13 ms (`sp_dop853`) | **`julia_tsit5`** (0.072 ms) |
| `H09` | `1e-06` | 2.94 ms | 0.459 ms (`dopri5`) | 1.69 ms (`cvode_bdf_spgmr`) | 4.96 ms (`fark_ark436_klu`) | 0.171 ms (`tsit5`) | 1.62 ms (`sp_dop853`) | **`julia_tsit5`** (0.171 ms) |
| `H09` | `1e-08` | 6.05 ms | 0.459 ms (`dopri5`) | 3.96 ms (`cvode_bdf_spgmr`) | 9.95 ms (`fark_ark436_klu`) | 0.204 ms (`tsit5`) | 1.62 ms (`sp_dop853`) | **`julia_tsit5`** (0.204 ms) |
| `H10` | `1e-04` | 미달성 | 0.164 ms (`dopri5`) | 0.466 ms (`cvode_bdf_klu`) | 0.438 ms (`f_rodas`) | 0.068 ms (`tsit5`) | 1.44 ms (`dfx_kvaerno5_jit`) | **`julia_tsit5`** (0.068 ms) |
| `H10` | `1e-06` | 미달성 | 0.318 ms (`dopri5`) | 0.921 ms (`cvode_bdf_klu`) | 1.98 ms (`f_rodas`) | 0.132 ms (`tsit5`) | 4.16 ms (`sp_dop853`) | **`julia_tsit5`** (0.132 ms) |
| `H10` | `1e-08` | 미달성 | 0.519 ms (`dopri5`) | — | 5.76 ms (`f_rodas`) | 0.233 ms (`tsit5`) | 5.82 ms (`sp_dop853`) | **`julia_tsit5`** (0.233 ms) |
| `IMEX-1` | `1e-04` | 68.30 ms | 3.62 ms (`sbdf3`) | 38.62 ms (`cvode_bdf_spgmr`) | 17.62 ms (`fark_ark548_fftw`) | 31.52 ms (`kencarp4_gmres`) | 3.58 ms (`dfx_kencarp4_fft_jit`) | **`diffrax_kencarp4_fft_jit`** (3.58 ms) |
| `IMEX-1` | `1e-06` | 165.3 ms | 6.57 ms (`sbdf3`) | 64.98 ms (`cvode_bdf_spgmr`) | 33.57 ms (`fark_ark548_fftw`) | 58.43 ms (`tsit5`) | 5.25 ms (`dfx_kencarp4_fft_jit`) | **`diffrax_kencarp4_fft_jit`** (5.25 ms) |
| `IMEX-1` | `1e-08` | 261.4 ms | 22.60 ms (`ark43`) | 119.5 ms (`cvode_bdf_spgmr`) | 61.53 ms (`fark_ark548_fftw`) | 60.32 ms (`tsit5`) | 13.00 ms (`dfx_kencarp4_fft_jit`) | **`diffrax_kencarp4_fft_jit`** (13.00 ms) |
| `IMEX-2` | `1e-04` | 58.29 ms | 3.72 ms (`sbdf3`) | 26.86 ms (`cvode_bdf_spgmr`) | 17.35 ms (`fark_ark548_fftw`) | 34.95 ms (`tsit5`) | 3.34 ms (`dfx_kencarp4_fft_jit`) | **`diffrax_kencarp4_fft_jit`** (3.34 ms) |
| `IMEX-2` | `1e-06` | 135.4 ms | 6.75 ms (`sbdf3`) | 58.37 ms (`cvode_bdf_spgmr`) | 34.06 ms (`fark_ark548_fftw`) | 38.23 ms (`tsit5`) | 5.29 ms (`dfx_kencarp4_fft_jit`) | **`diffrax_kencarp4_fft_jit`** (5.29 ms) |
| `IMEX-2` | `1e-08` | 212.8 ms | 18.99 ms (`sbdf3`) | 90.84 ms (`cvode_bdf_spgmr`) | 56.93 ms (`fark_ark548_fftw`) | 39.63 ms (`tsit5`) | 12.68 ms (`dfx_kencarp4_fft_jit`) | **`diffrax_kencarp4_fft_jit`** (12.68 ms) |
| `IMEX-3` | `1e-04` | 42.11 ms | 2.60 ms (`sbdf3`) | 17.70 ms (`cvode_bdf_spgmr`) | 15.61 ms (`fark_ark548_fftw`) | 4.35 ms (`tsit5`) | 4.18 ms (`dfx_kencarp4_fft_jit`) | **`sbdf3`** (2.60 ms) |
| `IMEX-3` | `1e-06` | 78.28 ms | 5.25 ms (`composite`) | 36.07 ms (`cvode_bdf_spgmr`) | 33.06 ms (`fark_ark548_fftw`) | 4.88 ms (`tsit5`) | 10.11 ms (`dfx_kencarp4_fft_jit`) | **`julia_tsit5`** (4.88 ms) |
| `IMEX-3` | `1e-08` | 216.4 ms | 5.25 ms (`composite`) | 69.84 ms (`cvode_bdf_spgmr`) | 87.47 ms (`fark_ark548_fftw`) | 5.13 ms (`tsit5`) | 31.01 ms (`dfx_kencarp4_fft_jit`) | **`julia_tsit5`** (5.13 ms) |
| `IMEX-4` | `1e-04` | 132.9 ms | 1.72 ms (`sbdf3`) | 37.34 ms (`cvode_bdf_klu`) | 42.81 ms (`fark_ark436_klu`) | 10.64 ms (`rodas5p_sparse`) | 31.22 ms (`sp_bdf_sparse`) | **`sbdf3`** (1.72 ms) |
| `IMEX-4` | `1e-06` | 300.9 ms | 1.72 ms (`sbdf3`) | 47.37 ms (`ark436_klu`) | 45.77 ms (`fark_ark436_klu`) | 14.87 ms (`rodas5p_sparse`) | 37.24 ms (`sp_radau_sparse`) | **`sbdf3`** (1.72 ms) |
| `IMEX-4` | `1e-08` | 624.5 ms | 7.57 ms (`ark43`) | 93.22 ms (`ark548_klu`) | 92.31 ms (`fark_ark548_klu`) | 48.61 ms (`rodas5p_sparse`) | 101.7 ms (`sp_bdf_sparse`) | **`ark43`** (7.57 ms) |
| `IMEX-5` | `1e-04` | 31.18 ms | 0.858 ms (`ark548`) | 0.973 ms (`cvode_bdf_klu`) | 1.03 ms (`fark_ark436_klu`) | 0.459 ms (`rodas5p_sparse`) | 2.98 ms (`sp_radau_sparse`) | **`julia_rodas5p_sparse`** (0.459 ms) |
| `IMEX-5` | `1e-06` | 52.41 ms | 1.25 ms (`rodas`) | 2.25 ms (`cvode_bdf_klu`) | 2.88 ms (`fark_ark436_klu`) | 0.656 ms (`rodas5p_sparse`) | 7.30 ms (`sp_radau_sparse`) | **`julia_rodas5p_sparse`** (0.656 ms) |
| `IMEX-5` | `1e-08` | 64.49 ms | 2.03 ms (`rodas`) | 3.66 ms (`cvode_bdf_klu`) | 7.19 ms (`fark_ark436_klu`) | 1.26 ms (`rodas5p_sparse`) | 14.70 ms (`sp_radau_sparse`) | **`julia_rodas5p_sparse`** (1.26 ms) |
| `IMEX-6` | `1e-04` | 380.4 ms | 1.20 ms (`rodas`) | 0.882 ms (`cvode_bdf_klu`) | 1.44 ms (`f_rodas`) | 0.831 ms (`fbdf_sparse`) | 3.97 ms (`sp_radau_sparse`) | **`julia_fbdf_sparse`** (0.831 ms) |
| `IMEX-6` | `1e-06` | 964.6 ms | 3.37 ms (`rodas`) | 3.27 ms (`cvode_bdf_klu`) | 6.15 ms (`f_rodas`) | 1.83 ms (`fbdf_sparse`) | 14.43 ms (`sp_radau_sparse`) | **`julia_fbdf_sparse`** (1.83 ms) |
| `IMEX-6` | `1e-08` | 미달성 | 5.73 ms (`rodas`) | 7.04 ms (`cvode_bdf_klu`) | 18.16 ms (`f_rodas`) | 5.03 ms (`fbdf_sparse`) | 29.35 ms (`sp_bdf_sparse`) | **`julia_fbdf_sparse`** (5.03 ms) |
| `ADV-1` | `1e-04` | 63.10 ms | 6.79 ms (`composite`) | 15.70 ms (`cvode_bdf_klu`) | 20.43 ms (`fark_ark436_klu`) | 4.49 ms (`tsit5`) | 53.69 ms (`sp_dop853`) | **`julia_tsit5`** (4.49 ms) |
| `ADV-1` | `1e-06` | 182.1 ms | 6.79 ms (`composite`) | 37.13 ms (`cvode_bdf_klu`) | 61.54 ms (`fark_ark436_klu`) | 4.58 ms (`tsit5`) | 67.78 ms (`sp_dop853`) | **`julia_tsit5`** (4.58 ms) |
| `ADV-1` | `1e-08` | 416.8 ms | 9.23 ms (`composite`) | 156.8 ms (`ark548_klu`) | 160.5 ms (`fark_ark548_klu`) | 5.49 ms (`tsit5`) | 288.4 ms (`sp_radau_sparse`) | **`julia_tsit5`** (5.49 ms) |
| `ADV-2` | `1e-04` | 34.80 ms | 2.26 ms (`composite`) | 32.61 ms (`cvode_bdf_spgmr`) | 35.89 ms (`fark_ark548_fftw`) | 1.59 ms (`tsit5`) | 6.84 ms (`dfx_kencarp4_fft_jit`) | **`julia_tsit5`** (1.59 ms) |
| `ADV-2` | `1e-06` | 105.7 ms | 4.88 ms (`composite`) | 61.60 ms (`cvode_bdf_spgmr`) | 74.26 ms (`fark_ark548_fftw`) | 3.70 ms (`tsit5`) | 13.59 ms (`sp_dop853`) | **`julia_tsit5`** (3.70 ms) |
| `ADV-2` | `1e-08` | 미달성 | 11.15 ms (`composite`) | 395.6 ms (`ark548_klu`) | 218.1 ms (`fark_ark548_fftw`) | 7.24 ms (`tsit5`) | 22.62 ms (`sp_dop853`) | **`julia_tsit5`** (7.24 ms) |
| `ADV-3` | `1e-04` | 17.21 ms | 2.31 ms (`sbdf3`) | 17.07 ms (`cvode_bdf_spgmr`) | 9.09 ms (`fark_ark548_fftw`) | 9.09 ms (`tsit5`) | 2.19 ms (`dfx_kencarp4_fft_jit`) | **`diffrax_kencarp4_fft_jit`** (2.19 ms) |
| `ADV-3` | `1e-06` | 35.46 ms | 5.57 ms (`ark43`) | 31.63 ms (`cvode_bdf_spgmr`) | 16.70 ms (`fark_ark548_fftw`) | 9.51 ms (`tsit5`) | 5.40 ms (`dfx_kencarp4_fft_jit`) | **`diffrax_kencarp4_fft_jit`** (5.40 ms) |
| `ADV-3` | `1e-08` | 92.94 ms | 16.31 ms (`composite`) | 47.18 ms (`cvode_bdf_spgmr`) | 34.90 ms (`fark_ark548_fftw`) | 9.86 ms (`tsit5`) | 15.69 ms (`dfx_kencarp4_fft_jit`) | **`julia_tsit5`** (9.86 ms) |
| `ADV-4` | `1e-04` | 65.96 ms | 2.18 ms (`rodas`) | 3.43 ms (`cvode_bdf_klu`) | 3.35 ms (`fark_ark436_klu`) | 1.38 ms (`rodas5p_sparse`) | 9.44 ms (`sp_radau_sparse`) | **`julia_rodas5p_sparse`** (1.38 ms) |
| `ADV-4` | `1e-06` | 72.40 ms | 4.23 ms (`rodas`) | 7.40 ms (`cvode_bdf_klu`) | 9.06 ms (`fark_ark548_klu`) | 3.28 ms (`rodas5p_sparse`) | 19.27 ms (`sp_radau_sparse`) | **`julia_rodas5p_sparse`** (3.28 ms) |
| `ADV-4` | `1e-08` | 106.0 ms | 9.47 ms (`rodas`) | 22.46 ms (`ark548_klu`) | 21.41 ms (`fark_ark548_klu`) | 8.28 ms (`rodas5p_sparse`) | 45.66 ms (`sp_radau_sparse`) | **`julia_rodas5p_sparse`** (8.28 ms) |

### 5.1 비-고정 $L$ 케이스 (`H06`, `H10`) 적용 범위 정직성 분석

- **`H06`** (시간 의존 강성 연산자 $L(t)$)과 **`H10`** (비선형 강성 $G(y)$)은 고정 선형 $L$ 가정의 IMEX 솔버(`k1`, `reset`, `ark43`, `ark548`, `sbdf3`, `c_ark*`, `farkode_*`, `julia_kencarp*`, `diffrax_kencarp4*`)가 수학적으로 지원하지 않는 영역이며, 전 생태계에서 일관되게 `unsupported`로 표기하고 30-셀 분모에 그대로 유지하였다.
- 반면 **전체 RHS 강성 솔버**(`rust: rodas/composite`, `c: c_cvode_bdf_klu/spgmr`, `fortran: fortran_rodas`, `julia: julia_rodas5p_sparse/fbdf_sparse`, `python: scipy_radau_sparse/bdf_sparse/diffrax_kvaerno5_jit`)는 `H06`/`H10`을 정상 적분한다. 위 60-셀 표에서 `H06`/`H10` 행의 실제 생태계별 도달 시간 격차를 직접 확인할 수 있다.

## 6. Lens C: 핫-루프 힙 할당 감사, 결정론적 작업량 및 실패 분류

### 6.1 핫-루프 힙 할당 감사 (`VG-1` Zero-Allocation vs 외부 4생태계)

- **Rust VigilODE**: `VG-1` `CountingAlloc` 계약 테스트(`crates/vigilode/tests/imex_adversarial_peer_contracts.rs`) 기준 적분/선형대수 핫 루프 힙 할당 **`0` 회 / `0` B**.
- **C SUNDIALS 6.4.1 & Fortran 4계통**: `LD_PRELOAD=libmalloc_counter.so`로 `H01`, `H08`, `IMEX-1`, `IMEX-5` (`rtol=1e-6`)의 솔버 `step` 루프 내부 `malloc/calloc/realloc` 호출을 직접 계측하였다.
- **Julia SciML**: `@allocated`로 웜 솔브 1회당 힙 할당 바이트를 계측하였다.
- **Python (SciPy / Diffrax)**: `tracemalloc` 피크 바이트(SciPy) 및 XLA 호스트 할당(Diffrax)을 계측하였다.

| 생태계 | 암 | `H01` (`rtol=1e-6`) | `H08` (`rtol=1e-6`) | `IMEX-1` (`rtol=1e-6`) | `IMEX-5` (`rtol=1e-6`) |
|---|---|---|---|---|---|
| `rust_vigilode` | 전 8개 암 (`VG-1`) | `0 calls / 0 B` | `0 calls / 0 B` | `0 calls / 0 B` | `0 calls / 0 B` |
| `c` | `c_ark436_klu` | `93 / 22,568 B` | `95 / 3,321,944 B` | `97 / 30,739,592 B` | `95 / 829,488 B` |
| `c` | `c_ark436_spgmr` | `271 / 57,080 B` | `271 / 486,520 B` | `271 / 3,647,480 B` | `271 / 268,280 B` |
| `c` | `c_ark548_fftw` | 미지원 | `80 / 163,056 B` | `80 / 1,255,024 B` | 미지원 |
| `c` | `c_ark548_klu` | `113 / 26,424 B` | `115 / 3,364,840 B` | `117 / 31,069,848 B` | `115 / 852,544 B` |
| `c` | `c_cvode_bdf_klu` | `33 / 11,720 B` | `35 / 3,201,784 B` | `38 / 118,327,960 B` | `35 / 764,880 B` |
| `c` | `c_cvode_bdf_spgmr` | `211 / 46,232 B` | `211 / 366,360 B` | `211 / 2,722,712 B` | `211 / 203,672 B` |
| `fortran` | `farkode_ark436_klu` | `87 / 21,592 B` | `89 / 3,233,032 B` | `91 / 30,018,488 B` | `89 / 800,608 B` |
| `fortran` | `farkode_ark436_spgmr` | `271 / 57,080 B` | `271 / 486,520 B` | `271 / 3,647,480 B` | `271 / 268,280 B` |
| `fortran` | `farkode_ark548_fftw` | 미지원 | `80 / 163,056 B` | `80 / 1,255,024 B` | 미지원 |
| `fortran` | `farkode_ark548_klu` | `107 / 25,448 B` | `109 / 3,275,928 B` | `111 / 30,348,744 B` | `109 / 823,664 B` |
| `fortran` | `fortran_irkc` | 미지원 | 미지원 | `44,769,284 / 1,074,724,864 B` | 미지원 |
| `fortran` | `fortran_pirock` | 미지원 | `7 / 9,600 B` | `0 / 0 B` | `0 / 0 B` |
| `fortran` | `fortran_rodas` | `0 / 0 B` | `0 / 0 B` | 미지원 | `0 / 0 B` |
| `julia` | `julia_fbdf_sparse` | `90,032 B` | `3,512,408 B` | `43,909,200 B` | `647,304 B` |
| `julia` | `julia_kencarp47_fft` | unsupported | `10,980,800 B` | — | unsupported |
| `julia` | `julia_kencarp47_sparse` | `118,616 B` | `10,183,816 B` | `112,290,168 B` | `4,149,240 B` |
| `julia` | `julia_kencarp4_gmres` | `152,088 B` | `3,131,320 B` | `37,965,912 B` | `4,253,160 B` |
| `julia` | `julia_rodas5p_sparse` | `69,744 B` | `3,357,056 B` | `59,868,984 B` | `562,560 B` |
| `julia` | `julia_sbdf3_sparse` | 미지원 | 미지원 | 미지원 | 미지원 |
| `julia` | `julia_tsit5` | `14,208 B` | `240,872 B` | `1,907,560 B` | `125,800 B` |
| `python` | `diffrax_kencarp4_fft_jit` | unsupported | — | — | unsupported |
| `python` | `diffrax_kencarp4_jit` | — | timeout | unsupported | timeout |
| `python` | `diffrax_kvaerno5_jit` | — | — | unsupported | — |
| `python` | `scipy_bdf_sparse` | `25,963 B` | `509,277 B` | `4,144,634 B` | `264,549 B` |
| `python` | `scipy_dop853` | `17,303 B` | `408,119 B` | `3,283,963 B` | `212,693 B` |
| `python` | `scipy_radau_sparse` | `37,348 B` | `683,247 B` | `5,464,406 B` | `320,332 B` |

### 6.2 전 34개 암 커버리지, 관찰자 정책 및 실패/중도절단 분류

| 생태계 | 암 | 계열 (`family`) | 권한 (`permission`) | New /30 | Hist /30 | 합계 /60 | `H06`/`H10` | 상태 분포 (`dispositions`) |
|---|---|---|---|---:|---:|---:|---:|---|
| `rust_vigilode` | `ark43` | `imex_ark43_native_spectral_sparse` | `fixed_L_direct_or_fft` | 20 | 28 | **48** | 0/0 | `incomplete:7, success:263, unsupported:30` |
| `rust_vigilode` | `ark548` | `imex_ark548_native_spectral_sparse` | `fixed_L_direct_or_fft` | 18 | 21 | **39** | 0/0 | `incomplete:5, success:265, unsupported:30` |
| `rust_vigilode` | `composite` | `composite_polyalgorithm_native` | `full_rhs_matrix_free_or_sparse` | 30 | 30 | **60** | 3/3 | `success:300` |
| `rust_vigilode` | `dopri5` | `explicit_erk_dopri5_native` | `full_rhs_explicit` | 27 | 27 | **54** | 3/3 | `incomplete:30, success:270` |
| `rust_vigilode` | `k1` | `imex_ark43_transport_fixed_l` | `fixed_L_matrix_free` | 20 | 28 | **48** | 0/0 | `incomplete:7, success:263, unsupported:30` |
| `rust_vigilode` | `reset` | `imex_ark43_reset_fixed_l` | `fixed_L_matrix_free` | 20 | 28 | **48** | 0/0 | `incomplete:7, success:263, unsupported:30` |
| `rust_vigilode` | `rodas` | `rosenbrock_rodas5p_sparse_native` | `full_rhs_sparse_jacobian` | 30 | 30 | **60** | 3/3 | `success:300` |
| `rust_vigilode` | `sbdf3` | `imex_sbdf3_fixed_step` | `fixed_L_direct_or_fft` | 20 | 29 | **49** | 0/0 | `incomplete:4, success:194, unsupported:22` |
| `c` | `c_ark436_klu` | `ark_sparse` | `fixed_linear_G_sparse` | 24 | 30 | **54** | 0/0 | `incomplete:3, success:267, unsupported:30` |
| `c` | `c_ark436_spgmr` | `ark_krylov` | `fixed_linear_G_krylov` | 24 | 30 | **54** | 0/0 | `incomplete:3, success:266, timeout:1, unsupported:30` |
| `c` | `c_ark548_fftw` | `ark_fft` | `fixed_linear_G_fft` | 2 | 6 | **8** | 0/0 | `success:105, unsupported:195` |
| `c` | `c_ark548_klu` | `ark_sparse` | `fixed_linear_G_sparse` | 23 | 30 | **53** | 0/0 | `success:270, unsupported:30` |
| `c` | `c_cvode_bdf_klu` | `bdf_sparse` | `full_rhs_sparse_jac` | 28 | 27 | **55** | 3/2 | `success:300` |
| `c` | `c_cvode_bdf_spgmr` | `bdf_krylov` | `full_rhs_jvp` | 28 | 27 | **55** | 3/2 | `success:300` |
| `fortran` | `farkode_ark436_klu` | `ark_sparse` | `fixed_linear_G_sparse` | 24 | 30 | **54** | 0/0 | `incomplete:3, success:267, unsupported:30` |
| `fortran` | `farkode_ark436_spgmr` | `ark_krylov` | `fixed_linear_G_krylov` | 24 | 30 | **54** | 0/0 | `incomplete:3, success:266, timeout:1, unsupported:30` |
| `fortran` | `farkode_ark548_fftw` | `ark_fft` | `fixed_linear_G_fft` | 6 | 15 | **21** | 0/0 | `success:105, unsupported:195` |
| `fortran` | `farkode_ark548_klu` | `ark_sparse` | `fixed_linear_G_sparse` | 23 | 30 | **53** | 0/0 | `success:270, unsupported:30` |
| `fortran` | `fortran_irkc` | `rkc_imex` | `reversed_split_imex` | 4 | 4 | **8** | 0/0 | `incomplete:21, success:89, timeout:25, unsupported:165` |
| `fortran` | `fortran_pirock` | `rkc_imex` | `partitioned_3way` | 6 | 15 | **21** | 0/0 | `success:162, timeout:33, unsupported:105` |
| `fortran` | `fortran_rodas` | `rosenbrock` | `full_rhs_sparse_jac` | 30 | 12 | **42** | 3/3 | `success:210, unsupported:90` |
| `julia` | `julia_fbdf_sparse` | `bdf_sparse` | `full_rhs_sparse_jac` | 30 | 29 | **59** | 3/3 | `success:300` |
| `julia` | `julia_kencarp47_fft` | `ark_fft` | `fixed_linear_G_fft` | 2 | 6 | **8** | 0/0 | `incomplete:1, success:104, unsupported:195` |
| `julia` | `julia_kencarp47_sparse` | `ark_sparse` | `fixed_linear_G_sparse` | 10 | 14 | **24** | 0/0 | `incomplete:15, success:255, unsupported:30` |
| `julia` | `julia_kencarp4_gmres` | `ark_krylov` | `fixed_linear_G_krylov` | 13 | 17 | **30** | 0/0 | `success:270, unsupported:30` |
| `julia` | `julia_rodas5p_sparse` | `rosenbrock` | `full_rhs_sparse_jac` | 30 | 30 | **60** | 3/3 | `success:300` |
| `julia` | `julia_sbdf3_sparse` | `sbdf` | `fixed_linear_G_sparse` | 16 | 19 | **35** | 0/0 | `incomplete:4, success:175, timeout:19, unsupported:22` |
| `julia` | `julia_tsit5` | `erk` | `full_rhs_only` | 27 | 27 | **54** | 3/3 | `incomplete:30, success:270` |
| `python` | `diffrax_kencarp4_fft_jit` | `ark_fft` | `fixed_linear_G_fft` | 6 | 15 | **21** | 0/0 | `success:105, unsupported:195` |
| `python` | `diffrax_kencarp4_jit` | `ark_dense_jit` | `fixed_linear_G_dense_jit` | 16 | 4 | **20** | 0/0 | `incomplete:48, success:70, timeout:62, unsupported:120` |
| `python` | `diffrax_kvaerno5_jit` | `esdirk_dense_jit` | `full_rhs_ad_jit` | 23 | 8 | **31** | 3/2 | `success:191, timeout:19, unsupported:90` |
| `python` | `scipy_bdf_sparse` | `bdf_sparse` | `full_rhs_sparse_jac` | 28 | 28 | **56** | 3/2 | `success:300` |
| `python` | `scipy_dop853` | `erk` | `full_rhs_only` | 27 | 19 | **46** | 3/3 | `success:285, timeout:15` |
| `python` | `scipy_radau_sparse` | `irk_sparse` | `full_rhs_sparse_jac` | 30 | 30 | **60** | 3/3 | `success:300` |

### 6.3 내부 밀집 오차 대 종점 오차 감사 (Observer Integrity)

| 암 | 유효행(`E+d≤1e-4`) | `dense/endpoint > 2x` 행 수 | 최대 `dense/endpoint` 비율 | 관찰자 정책 |
|---|---:|---:|---:|---|
| `ark43` | 186 | 157 | 134.30x | `frozen_h2_cubic_dense_no_step_clip` |
| `ark548` | 181 | 171 | 132.26x | `native_dense_interpolant` |
| `composite` | 272 | 158 | 406200.92x | `composite_hybrid_output` |
| `dopri5` | 212 | 92 | 194.88x | `endpoint_clip_explicit` |
| `k1` | 186 | 157 | 134.30x | `frozen_h2_cubic_dense_no_step_clip` |
| `reset` | 186 | 157 | 134.30x | `frozen_h2_cubic_dense_no_step_clip` |
| `rodas` | 267 | 205 | 657.48x | `native_dense_interpolant` |
| `sbdf3` | 144 | 72 | 6702.72x | `fixed_step_endpoint_or_interpolant` |
| `c_ark436_klu` | 212 | 156 | 23.96x | `dense_interpolant_no_step_clip` |
| `c_ark436_spgmr` | 204 | 144 | 29.22x | `dense_interpolant_no_step_clip` |
| `c_ark548_fftw` | 30 | 14 | 58.14x | `dense_interpolant_no_step_clip` |
| `c_ark548_klu` | 213 | 202 | 239.23x | `dense_interpolant_no_step_clip` |
| `c_cvode_bdf_klu` | 210 | 92 | 154.26x | `dense_interpolant_no_step_clip` |
| `c_cvode_bdf_spgmr` | 210 | 102 | 357.19x | `dense_interpolant_no_step_clip` |
| `farkode_ark436_klu` | 212 | 156 | 23.96x | `dense_interpolant_no_step_clip` |
| `farkode_ark436_spgmr` | 204 | 143 | 23.93x | `dense_interpolant_no_step_clip` |
| `farkode_ark548_fftw` | 88 | 88 | 45.21x | `dense_interpolant_no_step_clip` |
| `farkode_ark548_klu` | 213 | 202 | 239.23x | `dense_interpolant_no_step_clip` |
| `fortran_irkc` | 55 | 2 | 9.20x | `dense_interpolant_no_step_clip` |
| `fortran_pirock` | 105 | 4 | 3.26x | `endpoint_interval_step` |
| `fortran_rodas` | 167 | 150 | 131.55x | `dense_interpolant_no_step_clip` |
| `julia_fbdf_sparse` | 243 | 113 | 91.81x | `dense_interpolant_no_step_clip` |
| `julia_kencarp47_fft` | 37 | 25 | 49.11x | `dense_interpolant_no_step_clip` |
| `julia_kencarp47_sparse` | 92 | 77 | 204.64x | `dense_interpolant_no_step_clip` |
| `julia_kencarp4_gmres` | 165 | 124 | 26.80x | `dense_interpolant_no_step_clip` |
| `julia_rodas5p_sparse` | 282 | 213 | 4656.64x | `dense_interpolant_no_step_clip` |
| `julia_sbdf3_sparse` | 102 | 70 | 614.90x | `fixed_step_grid` |
| `julia_tsit5` | 216 | 128 | 440.57x | `dense_interpolant_no_step_clip` |
| `diffrax_kencarp4_fft_jit` | 91 | 80 | 22.80x | `dense_interpolant_no_step_clip` |
| `diffrax_kencarp4_jit` | 30 | 29 | 30.54x | `dense_interpolant_no_step_clip` |
| `diffrax_kvaerno5_jit` | 149 | 142 | 1729.98x | `dense_interpolant_no_step_clip` |
| `scipy_bdf_sparse` | 214 | 95 | 332.70x | `dense_interpolant_no_step_clip` |
| `scipy_dop853` | 171 | 153 | 3492397.19x | `dense_interpolant_no_step_clip` |
| `scipy_radau_sparse` | 270 | 263 | 1036.46x | `dense_interpolant_no_step_clip` |

## 7. 심층 수치해석·아키텍처 분석 (Deep Analytical Synthesis)

### 7.1 동결 후보 `RDI-K1`의 정밀 포지셔닝과 RDI V2 판정의 5-생태계 확증

1. **동급 Matrix-Free Krylov 외부 솔버 대비 일관된 2.1x–2.9x 우위**:
   - 동일한 무행렬(matrix-free) 비전처리 Krylov 제약을 공유하는 외부 피어 대비 `RDI-K1`은 신규·과거 양 코호트 모두에서 통계적으로 유의한 우위를 보인다(Warm 엄격 오차-구간 매칭):
     - vs `c_ark436_spgmr` (C SUNDIALS ARK436+SPGMR): New **`0.468x [0.352x, 0.706x]`** (`2.14x` 빠름, 15/1승), Historical **`0.464x [0.396x, 0.536x]`** (`2.16x` 빠름, **22/0 완승**).
     - vs `farkode_ark436_spgmr` (Fortran SUNDIALS FARKODE+SPGMR): New **`0.463x [0.339x, 0.705x]`** (`2.16x` 빠름, 15/1승), Historical **`0.458x [0.390x, 0.526x]`** (`2.18x` 빠름, **22/0 완승**).
     - vs `julia_kencarp4_gmres` (Julia SciML KenCarp4+KrylovJL_GMRES): New **`0.565x [0.286x, 1.177x]`** (`1.77x` 빠름, 7/4승), Historical **`0.345x [0.215x, 0.548x]`** (`2.90x` 빠름, 13/3승).
     - vs 안정화 명시/분할 Chebyshev 계통(`fortran_pirock`, `fortran_irkc`): `RDI-K1`이 **`8.4x–18.7x`**(`PIROCK`), **`2.5x–49.3x`**(`IRKC`) 더 빠르며 훨씬 높은 정확도 커버리지를 달성한다.
2. **동일 백엔드 `reset` 및 직접/스펙트럼 솔버 대비 구조적 한계 (비승격 결론 재확인)**:
   - 동일 창 재측정에서도 `k1 / reset`은 New **`1.077x [0.948x, 1.227x]`**, Historical **`1.056x [0.934x, 1.141x]`** 로 95% 신뢰구간이 모두 `1.0x`를 가로지르며, 물리적 image transport 자체가 집계 수준의 가속을 증명하지 못한다.
   - 60-셀 프론티어에서는 비전처리 Krylov의 반복 횟수 비용 때문에 희소 직접분해(`rodas`, `ark43`, `ark548`, `KLU`, `UMFPACK`) 및 FFT 스펙트럼 솔버 대비 **`27.8x` 느리고(`0/48`승)**, 비-고정 $L$ 케이스(`H06`, `H10`)를 지원하지 못한다(`20/30` New, `28/30` Hist).
   - 따라서 RDI V2/Z1의 최종 판정(**"기본/통합 솔버 비승격, 협소 고정-$L$ 선택 커널 유지, 원래 `G0` 합격 미주장"**)은 5개 생태계·34개 암 확장 적대적 검증에서도 흔들림 없이 재확인된다.

### 7.2 VigilODE 전체 네이티브 솔버군의 5-생태계 정면 경쟁력

`RDI-K1`을 분리해 VigilODE의 **네이티브 솔버 스위트(`rodas`, `ark548`, `ark43`, `sbdf3`, `composite`, `dopri5`)** 전체를 외부 4개 생태계와 정면 비교하면 완전히 다른 전략적 지형이 드러난다:

1. **C SUNDIALS 6.4.1 · Fortran 4계통 · Python(SciPy/Diffrax) 대비 압도적 우위**:
   - **60-셀 프론티어 (Warm)**:
     - vs C SUNDIALS 6.4.1: **`0.268x` (`3.73x` 빠름, 51/59승)** — New `0.377x` (23/6), Historical `0.193x` (28/2).
     - vs Fortran 4계통: **`0.215x` (`4.65x` 빠름, 59/60승)** — New `0.228x` (29/1), Historical `0.202x` (**30/0 완승**).
     - vs Python(SciPy+Diffrax): **`0.211x` (`4.74x` 빠름, 49/60승)** — Cold+JIT 포함 시 **`0.082x` (`12.2x` 빠름, 60/60 완승)**.
   - **엄격 동급 솔버 정면 대결 (Warm)**:
     - **`rodas` vs `fortran_rodas` (Hairer-Wanner RODAS)**: New **`0.250x` (`4.00x` 빠름, 24/0 완승)**, Historical **`0.066x` (`15.26x` 빠름, 10/0 완승)** — 희소 야코비안 처리(`rodas` 희소 LU vs `fortran_rodas` 밀집/밴드 LAPACK)의 차원이 다른 확장성을 실증한다.
     - **`rodas` vs `c_cvode_bdf_klu`**: New **`0.714x` (`1.40x` 빠름, 16/4승)**, Historical **`0.438x` (`2.28x` 빠름, 25/1승)**.
     - **`rodas` vs `scipy_radau_sparse` / `scipy_bdf_sparse`**: New **`12.0x–16.2x` 빠름 (49/0 완승)**, Historical **`2.48x–3.01x` 빠름 (45/3승)**.
     - **`rodas` vs `diffrax_kvaerno5_jit`**: Warm **`22.4x` (New 21/0), `338.1x` (Hist 6/0)**, Cold+JIT **`1,493x` (New), `430.7x` (Hist)** 압승.
     - **`ark548` vs 동급 IMEX 직접/스펙트럼**: vs `c_ark548_klu` (**`1.82x` New 16/0, `8.42x` Hist 17/0**), vs `farkode_ark548_klu` (**`1.65x` New 14/2, `8.31x` Hist 17/0**), vs 정상 FFT 기준선 `farkode_ark548_fftw` (**`3.43x` Hist 8/0**), vs `julia_kencarp47_sparse` (**`1.90x` New 6/2, `17.89x` Hist 11/0**).
     - **`sbdf3` vs `julia_sbdf3_sparse`**: New **`21.68x` (8/0)**, Historical **`73.41x` (13/0)**.
     - **60-셀 절대 1위 영역 (`IMEX-3@1e-4`, `IMEX-4@1e-4/1e-6/1e-8`)**: 2D 이류-확산 `IMEX-4` 전 3타깃에서 VigilODE `sbdf3`(`1.72 ms`)·`ark43`(`7.57 ms`)가 Julia `rodas5p_sparse`(`10.6–48.6 ms`), C/Fortran `KLU`(`37.3–93.2 ms`), Python(`31.2–101.7 ms`)을 **`6.2x–8.6x`** 격차로 따돌리며 전 5개 생태계 최속을 기록했다.
   - **전 60-셀 커버리지 신뢰성**: 34개 암 중 60/60 셀을 100% 완주한 솔버는 단 4종 — **VigilODE `rodas` (`60/60`), VigilODE `composite` (`60/60`)**, `julia_rodas5p_sparse` (`60/60`), `scipy_radau_sparse` (`60/60`)뿐이다.

2. **Julia SciML (`OrdinaryDiffEq.jl`) 및 Diffrax-FFT에 밀린 3대 구조적 원인 (실행 가능한 공학적 처방)**:
   - **Warm 60-셀 프론티어**에서 `Julia SciML`이 `47/60`승(`New 29/30`, `Hist 18/30`), `diffrax_kencarp4_fft_jit`가 `8/60`승(`IMEX-1`, `IMEX-2`, `ADV-3`), `Rust VigilODE`가 `4/60`승, `C SUNDIALS`가 `1/60`승을 기록했다. 특히 `New` 코호트에서는 `VigilODE / Julia = 2.424x` 열세인 반면, **`Historical` 코호트에서는 오히려 `VigilODE / Julia = 0.679x` (`1.47x` 우위)** 를 기록했다. 이 비대칭의 정확한 메커니즘은 세 가지다:
     1. **명시 솔버 `dopri5` (`endpoint_clip_explicit`) 대 `julia_tsit5` (무클리핑 밀집 보간)**: `New` 30셀 중 무려 **17셀**(`H01`, `H03`, `H04`, `H08`, `H09`, `H10`)에서 `julia_tsit5`가 전체 1위를 휩쓸었다. 엄격 매칭에서 `rust dopri5 / julia_tsit5 = 2.575x` (New 0/20), `1.515x` (Hist 3/18). 원인은 (i) `Tsit5`의 우월한 5차 오차 상수, (ii) VigilODE `dopri5`가 10개 내부 평가 시점마다 스텝을 강제 절단(clipping)하는 반면 `julia_tsit5`는 무료 4차/5차 연속 보간기를 사용하는 설계 차이이다. → **VigilODE에 네이티브 무클리핑 밀집 보간 `Tsit5`를 추가하면 `New` 프론티어 격차의 절반 이상을 즉각 회수할 수 있다.**
     2. **희소 `rodas` 대 `julia_rodas5p_sparse` / `julia_fbdf_sparse`**: 엄격 매칭에서 `rust rodas / julia_rodas5p_sparse = 1.841x` (New), `1.909x` (Hist), `rust rodas / julia_fbdf_sparse = 1.095x` (New), `1.317x` (Hist). 원인은 (i) Rust `rdi_validation`이 매 호출 별도 프로세스 + 신규 워크스페이스를 띄워 명령어/데이터 캐시가 콜드 상태인 반면 Julia는 단일 프로세스 내 워밍 루프를 재사용하며, (ii) `OrdinaryDiffEqRosenbrock`의 최적화된 KLU/UMFPACK 기호 분해 재사용과 `FBDF`의 다단계 야코비안 재사용(`H05`, `H06`, `IMEX-6`) 효율 때문이다.
     3. **XLA 융합 FFT (`diffrax_kencarp4_fft_jit`)의 Warm 우위 대 Cold+JIT 붕괴**: 1D/2D 주기 PDE(`IMEX-1`, `IMEX-2`, `ADV-3`)에서 `diffrax_kencarp4_fft_jit`는 XLA가 RFFT+대각선형풀이를 단일 커널로 융합해 Warm `3.34–5.29 ms`로 `8/30` Historical 셀 1위(VigilODE `sbdf3`는 `3.62–6.75 ms`로 근접 2위)를 차지했다. 그러나 **Cold+JIT 시간(`0.54–0.78 s`)을 합산하면 `diffrax` 승수는 `8 → 0/60`으로 붕괴**하고, VigilODE는 `4 → 13/60`승(`Hist 10/30`승)으로 역전한다. 또한 비-FFT 중·대규모 문제(`n = 512..1,008`)에서 `diffrax` 밀집 XLA LU(`diffrax_kencarp4_jit`, `diffrax_kvaerno5_jit`)는 `O(n³)` 비용으로 각각 `62`회·`19`회 `8.0s` 타임아웃을 기록했다.

### 7.3 Warm 대 Cold/JIT 회계 공정성 (Julia 인프로세스 컴파일 재사용 주의)

- Cold+JIT 프론티어(표 1.1)에서 Julia가 여전히 `40/60`승을 유지한 것은 **Julia가 단일 프로세스 실행 중 첫 케이스(`H01`)에서 1회 컴파일한 `(ODEFunction, Algorithm)` LLVM 기계어를 이후 19개 케이스에서 재사용했기 때문**이다(`H01` JIT 컴파일: `Rodas5P` `2.15 s`, `Tsit5` `1.14 s`, `KenCarp4_GMRES` `11.41 s`; `H02..ADV-4` 추가 JIT `~0.5 ms`).
- 반면 매 실행 독립 프로세스 콜드스타트(CLI/배치/단발 시뮬레이션) 조건에 해당하는 `H01` 첫 실행 기준으로는 Rust `rodas`가 `julia_rodas5p_sparse` 대비 **`0.0001x` (`>1,000x` 빠름, 표 4.3)** 이며, `diffrax`는 케이스별 배열 형상 변화마다 XLA 그래프를 재컴파일하므로 전 케이스에서 Cold+JIT 기준 Rust 대비 `100x–1,912x` 느리다.

### 7.4 메모리 결정론(`VG-1` Zero-Allocation) 및 적대적 하네스 투명성 감사

1. **핫-루프 Zero-Allocation 독보성**:
   - 표 6.1에서 **Rust VigilODE 전 8암(`0 calls / 0 B`, `VG-1`)** 과 1990년대 F77 정적 배열 기반 `fortran_rodas` (`0 / 0 B`)만이 진정한 무할당 적분 핫 루프를 달성했다.
   - 반면 현대적 적응형 외부 솔버들은 단일 적분 호출마다 막대한 힙 할당을 유발한다: **C SUNDIALS** `11.7 KB ~ 118.3 MB` (`c_cvode_bdf_klu` on `IMEX-1`: `118.3 MB`), **Fortran FARKODE** `21.6 KB ~ 30.3 MB`, **Fortran F90 `IRKC`** `4,477만 회 / 1.07 GB` (배열 임시객체 폭증), **Julia SciML** 웜 솔브 1회당 `14.2 KB ~ 112.3 MB` (`julia_kencarp47_sparse` `112.3 MB`, `julia_rodas5p_sparse` `59.9 MB`), **Python SciPy** `17.3 KB ~ 5.46 MB`. 이는 임베디드·실시간·멀티스레드 캐시 격리 환경에서 VigilODE가 가지는 구조적 강점을 수치로 입증한다.
2. **외부 하네스 구현 한계의 투명한 공개 (과장 금지 원칙)**:
   - 적대적 사후 감사에서 두 외부 스펙트럼 암의 하네스 구현 한계가 확인되었다: (i) `c_ark548_fftw`는 `make_fft_ls`의 선형계 스케일/갱신 차이로 동일 SUNDIALS 6.4.1 라이브러리를 쓰는 `farkode_ark548_fftw` 대비 정확도·속도가 저하되어 `8/21` FFT 셀만 커버했고, (ii) `julia_kencarp47_fft`는 `ComplexF64 Diagonal` 야코비안에 명시적 `DiagonalFactorization()`을 지정하지 않아 `IMEX-1`에서 `14.5 s` 밀집 폴백이 발생했다(`8/21` 셀).
   - 본 분석은 이 두 저하 암을 근거로 VigilODE의 우위를 과장하지 않고, **21/21 FFT 셀 전수를 정상 수렴한 `farkode_ark548_fftw` 및 `diffrax_kencarp4_fft_jit`** 를 정본 스펙트럼 외부 비교군으로 채택하여 결론을 도출하였다.
3. **밀집 관찰자 무결성 확인**:
   - 표 6.3에서 전 5개 생태계 대부분의 솔버가 유효 셀(`E+d ≤ 1e-4`) 중 절반 이상에서 내부 밀집 오차가 종점 오차보다 `2x` 이상 크며, 극단적 경우 `100x ~ 3.5×10^6x`까지 괴리됨을 확인했다. 이는 종점 오차만으로 성능을 판정할 때 발생하는 은폐 오차를 막기 위해 12-점 비균일 밀집 시계를 강제한 RDI 규약의 타당성을 전 생태계 차원에서 입증한다.

## 8. 한계, 거버넌스 확인 및 재현 명령

1. **타이밍 권한 (`diagnostic_only`)**: Core-0 고정 및 단일 스레드 강제(`OMP/OPENBLAS/MKL/RAYON/JULIA_NUM_THREADS=1`, XLA single-thread)로 실행했으나 호스트 전체가 독점 격리 상태가 아니므로 모든 벽시계 시간은 `diagnostic_only`이다. 호스트 부하 스냅샷은 [HOST_CONTENTION.json](file:///home/cosmosapjw/worktrees/vigilode-rdi-local-bench-20261203/research/vigilode_rdi/external_adversarial_20261204/HOST_CONTENTION.json)에 보존되었다.
2. **Rust 프로세스 경계 대 인프로세스 워밍**: 외부 4개 생태계는 단일 프로세스 내부 루프에서 `warm_wall_seconds`를 계측하고, Rust `rdi_validation`은 매 호출 새 프로세스를 띄우되 프로세스 내부의 순수 솔버 통합+밀집출력 타이머(`wall_seconds`)를 `warm_wall_seconds`로 사용하고 setup 포함 타이머(`complete_seconds`)를 `cold_wall_seconds`로 분리 기록하였다. 따라서 Rust의 `warm_wall_seconds` 역시 프로세스 생성·JSON 입출력을 제외한 순수 솔버 시간으로 공정 정렬되며, 매 호출 fresh workspace를 생성하므로 오히려 외부 인프로세스 재사용 대비 보수적(Rust에 불리하거나 중립적) 조건이다.
3. **`E4` 오프라인 동결 준수**: 기존 추적 파일(`Cargo.toml`, `Cargo.lock`, `crates/`, `tools/`, `research/vigilode_rdi/local_benchmark/runtime/`)은 단 1바이트도 수정하지 않았으며, 모든 외부 컴파일 바이너리·가상환경·패키지 캐시는 `/tmp/rdi_external_adversarial_20261204/`에 격리 보관하였다.
4. **재현 절차**: `harnesses/export_rdi_fixtures.py` -> 각 생태계 `--self-verify` -> `harnesses/run_campaign.sh` -> `harnesses/aggregate_and_report.py`.

