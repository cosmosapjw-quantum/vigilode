# VigilODE 현재 기준선(`c0dfe3683`) 5-생태계 간략 벤치마킹 및 교차 솔버 비교 보고서

> [!IMPORTANT]
> **거버넌스 및 타이밍 비혼동 선언**
> - **거버넌스**: `official_release=HOLD`, `original_G0_achieved=false`, `production_default_changed=false`, `no_wave07=true`, `timing_authority=diagnostic_only`, `external_wins_substitute_for_G0=false`
> - **측정 시각 (KST)**: `2026-12-08T15:45:49+09:00` | **Live 호스트 부하**: `load_1m = 5.64`, `CPU 2 = 10.2%`, `CPU 14 = 10.2%`
> - **타이밍 모드 (`OQ-5` 준수)**: 호스트가 비유휴(`load_1m >= 0.5` 또는 SMT busy `>= 5%`)이므로 **live wall-clock 속도 순위 주장을 배제**하고, (1) 현재 `c0dfe3683`에서 **부하 무관 결정론적 정확도·완주율·이벤트·정규 작업량(`steps`/`rhs`/`jac`/`jvp`/`lu`/`linsol`)**을 5-생태계 실측했으며, (2) 변경 없는 기준 arm의 wall-clock은 **검증된 유휴 호스트 기준선(`VIGILODE-ADV-BENCH-20261206`, `load < 0.5`)**을 병기하고, (3) 2026-12-06 이후 신규 opt-in 경로의 가속 배수는 **비유휴 동일-프로세스 잠정 진단치**로 분리 표기한다.

## 1. 스위트별 5-생태계 Live 결정론적 비교 (`rtol = 1e-6`, 비분쟁 기준해)

### A1_robertson_1e11 — Classic stiff dense ODE (n=3, t in [0, 1e11])

| Arm | 생태계 | 리그 | 상태 | `max_rel_err` | `acc/rej` | `rhs` | `jac` | `lu` | `linsol` | 유휴 2026-12-06 (`ms`) |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `vigilode_rodas5p_dense` | `rust_vigilode` | `L1_blackbox` | `COMPLETE_OK` | `4.31e-07` | 208/2 | 1886 | 208 | 210 | 1888 | `0.220` |
| `diffsol_bdf_dense` | `rust_diffsol` | `L1_blackbox` | `COMPLETE_OK` | `1.13e-06` | 672/19 | 1087 | 93 | 93 | 1085 | `0.409` |
| `cvode_bdf_dense` | `c` | `L1_blackbox` | `COMPLETE_OK` | `2.14e-06` | 911/54 | 1358 | 16 | 158 | 1357 | `0.959` |
| `dvode_mf21` | `fortran` | `L1_blackbox` | `COMPLETE_OK` | `1.97e-06` | 913/59 | 1312 | 17 | 166 | 1311 | `4.455` |
| `radau5_dense` | `fortran` | `L1_blackbox` | `COMPLETE_OK` | `3.10e-04` | 208/2 | 1495 | 201 | 210 | 429 | `0.468` |
| `rodas_dense` | `fortran` | `L1_blackbox` | `COMPLETE_OK` | `2.35e-07` | 326/1 | 1961 | 326 | 327 | 1962 | `0.612` |
| `julia_rodas5p_dense` | `julia` | `L1_blackbox` | `COMPLETE_OK` | `2.98e-08` | 313/2 | 2522 | 313 | 315 | 2520 | `0.480` |
| `julia_fbdf_dense` | `julia` | `L1_blackbox` | `COMPLETE_OK` | `5.61e-07` | 729/19 | 2198 | 9 | 170 | 2195 | `1.415` |
| `julia_radauiia5_dense` | `julia` | `L1_blackbox` | `COMPLETE_OK` | `2.33e-07` | 209/3 | 2375 | 23 | 214 | 1652 | `0.425` |
| `scipy_radau` | `python` | `L1_blackbox` | `COMPLETE_OK` | `2.09e-08` | None/None | 2875 | 78 | 384 | None | `70.740` |
| `scipy_bdf` | `python` | `L1_blackbox` | `COMPLETE_OK` | `1.15e-06` | None/None | 1826 | 17 | 131 | None | `65.880` |
| `diffrax_kvaerno5_jit` | `python` | `L1_blackbox` | `COMPLETE_OK` | `2.61e-07` | 400/351 | None | None | None | None | `8.765` |

### A10_kreiss_nonnormal_zerocross — Non-stiff / mildly non-normal ODE (n=6, 12-pt dense trajectory)

| Arm | 생태계 | 리그 | 상태 | `max_rel_err` | `acc/rej` | `rhs` | `jac` | `lu` | `linsol` | 유휴 2026-12-06 (`ms`) |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `vigilode_dopri5_dense` | `rust_vigilode` | `L1_blackbox` | `COMPLETE_OK` | `3.01e-06` | 984/170 | 6925 | 0 | 0 | 0 | `0.775` |
| `vigilode_auto` | `rust_vigilode` | `L1_blackbox` | `COMPLETE_OK` | `8.41e-07` | 1458/380 | 39110 | 1458 | 1838 | 14704 | `신규/미수록` |
| `diffsol_tsit45` | `rust_diffsol` | `L1_blackbox` | `COMPLETE_OK` | `9.21e-07` | 1021/204 | 7352 | 0 | 0 | 0 | `0.624` |
| `cvode_adams` | `c` | `L1_blackbox` | `COMPLETE_OK` | `2.12e-06` | 2695/77 | 4309 | 0 | 0 | 0 | `5.438` |
| `dvode_mf10` | `fortran` | `L1_blackbox` | `COMPLETE_OK` | `1.46e-06` | 2696/83 | 4331 | 0 | 0 | 0 | `13.301` |
| `julia_tsit5` | `julia` | `L1_blackbox` | `COMPLETE_OK` | `5.23e-07` | 1144/2 | 6879 | 0 | 0 | 0 | `0.605` |
| `julia_vern7` | `julia` | `L1_blackbox` | `COMPLETE_OK` | `7.35e-08` | 684/17 | 7012 | 0 | 0 | 0 | `0.541` |
| `julia_auto_tsit5_rodas5p` | `julia` | `L1_blackbox` | `COMPLETE_OK` | `5.23e-07` | 1144/2 | 6879 | 0 | 0 | 0 | `0.508` |
| `scipy_dop853` | `python` | `L1_blackbox` | `COMPLETE_OK` | `5.12e-07` | None/None | 5450 | 0 | 0 | None | `37.587` |
| `diffrax_tsit5_jit` | `python` | `L1_blackbox` | `COMPLETE_OK` | `2.33e-06` | 917/198 | None | None | None | None | `0.545` |

### B1_midpoint_bubble_prothero — Stiff Prothero-Robinson dense-output midpoint bubble (exact ref)

| Arm | 생태계 | 리그 | 상태 | `max_rel_err` | `acc/rej` | `rhs` | `jac` | `lu` | `linsol` | 유휴 2026-12-06 (`ms`) |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `vigilode_rodas5p_dense` | `rust_vigilode` | `L1_blackbox` | `COMPLETE_OK` | `4.63e-08` | 54/1 | 494 | 54 | 55 | 495 | `0.092` |
| `vigilode_rodas5p_dense_off` | `rust_vigilode` | `L1_blackbox` | `COMPLETE_OK` | `1.03e-05` | 19/2 | 166 | 19 | 21 | 168 | `0.030` |
| `diffsol_bdf_dense` | `rust_diffsol` | `L1_blackbox` | `COMPLETE_OK` | `3.86e-08` | 142/13 | 189 | 32 | 32 | 187 | `0.136` |
| `cvode_bdf_dense` | `c` | `L1_blackbox` | `COMPLETE_OK` | `3.03e-08` | 110/7 | 149 | 2 | 25 | 146 | `0.159` |
| `dvode_mf21` | `fortran` | `L1_blackbox` | `COMPLETE_OK` | `3.03e-08` | 110/7 | 149 | 2 | 25 | 146 | `0.571` |
| `radau5_dense` | `fortran` | `L1_blackbox` | `COMPLETE_OK` | `9.81e-04` | 13/1 | 67 | 2 | 13 | 18 | `0.061` |
| `julia_rodas5p_dense` | `julia` | `L1_blackbox` | `COMPLETE_OK` | `2.05e-06` | 33/0 | 266 | 33 | 33 | 264 | `0.122` |
| `julia_radauiia5_dense` | `julia` | `L1_blackbox` | `COMPLETE_OK` | `3.83e-03` | 6/0 | 36 | 1 | 6 | 24 | `0.074` |
| `scipy_radau` | `python` | `L1_blackbox` | `COMPLETE_OK` | `1.02e-04` | None/None | 129 | 1 | 22 | None | `3.975` |

### C1_imex6_noncommuting_band_n256 — 1D stiff non-commuting banded PDE (n=256)

| Arm | 생태계 | 리그 | 상태 | `max_rel_err` | `acc/rej` | `rhs` | `jac` | `lu` | `linsol` | 유휴 2026-12-06 (`ms`) |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `vigilode_rodas5p_banded` | `rust_vigilode` | `L1_blackbox` | `COMPLETE_OK` | `5.40e-07` | 38/3 | 363 | 38 | 41 | 366 | `4.179` |
| `vigilode_imex_ark` | `rust_vigilode` | `L2_structured` | `COMPLETE_OK` | `3.90e-07` | 268/2 | 1620 | 0 | 270 | 1350 | `10.099` |
| `cvode_bdf_band` | `c` | `L1_blackbox` | `COMPLETE_OK` | `3.84e-06` | 139/0 | 160 | 3 | 18 | 157 | `3.048` |
| `dvode_mf24` | `fortran` | `L2_structured` | `COMPLETE_OK` | `3.84e-06` | 139/0 | 160 | 3 | 18 | 157 | `1.558` |
| `radau5_band` | `fortran` | `L2_structured` | `COMPLETE_OK` | `1.13e-06` | 42/0 | 276 | 26 | 39 | 78 | `1.277` |
| `rodas_band` | `fortran` | `L2_structured` | `COMPLETE_OK` | `3.98e-07` | 71/0 | 426 | 71 | 71 | 426 | `1.720` |

### C3_periodic_burgers_react_n256 — 1D periodic Burgers-reaction PDE (n=256, 12-pt dense trajectory)

| Arm | 생태계 | 리그 | 상태 | `max_rel_err` | `acc/rej` | `rhs` | `jac` | `lu` | `linsol` | 유휴 2026-12-06 (`ms`) |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `vigilode_reg_sparse_dense` | `rust_vigilode` | `L2_structured` | `COMPLETE_OK` | `1.62e-06` | 40/8 | 416 | 40 | 48 | 424 | `신규/미수록` |
| `vigilode_rodas5p_dense` | `rust_vigilode` | `L1_blackbox` | `COMPLETE_OK` | `1.62e-06` | 40/8 | 416 | 40 | 48 | 424 | `17.267` |
| `diffsol_bdf_sparse` | `rust_diffsol` | `L1_blackbox` | `COMPLETE_OK` | `4.46e-05` | 100/6 | 145 | 17 | 17 | 143 | `1.609` |
| `cvode_bdf_klu` | `c` | `L1_blackbox` | `COMPLETE_OK` | `7.55e-05` | 81/6 | 113 | 2 | 17 | 110 | `2.122` |
| `arkode_imex_fftw` | `c` | `L2_structured` | `COMPLETE_OK` | `7.10e-05` | 63/8 | 1213 | 0 | 0 | 355 | `5.459` |
| `julia_rodas5p_klu` | `julia` | `L2_structured` | `COMPLETE_OK` | `4.67e-07` | 42/10 | 418 | 42 | 52 | 416 | `2.292` |
| `julia_fbdf_klu` | `julia` | `L2_structured` | `COMPLETE_OK` | `2.61e-05` | 100/8 | 250 | 1 | 23 | 247 | `1.904` |
| `julia_kencarp4_rfft` | `julia` | `L2_structured` | `COMPLETE_OK` | `2.11e-02` | 26/9 | 536 | 5 | 20 | 393 | `3.091` |

### C4_brusselator_2d_sparse_n512 — 2D stiff Brusselator sparse PDE (n=512)

| Arm | 생태계 | 리그 | 상태 | `max_rel_err` | `acc/rej` | `rhs` | `jac` | `lu` | `linsol` | 유휴 2026-12-06 (`ms`) |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `vigilode_rodas5p_sparse` | `rust_vigilode` | `L1_blackbox` | `COMPLETE_OK` | `1.08e-07` | 25/2 | 214 | 25 | 27 | 216 | `12.093` |
| `diffsol_bdf_sparse` | `rust_diffsol` | `L1_blackbox` | `COMPLETE_OK` | `6.20e-07` | 84/1 | 108 | 14 | 14 | 106 | `13.053` |
| `diffsol_esdirk34_sparse` | `rust_diffsol` | `L1_blackbox` | `COMPLETE_OK` | `1.99e-06` | 76/0 | 822 | 6 | 6 | 820 | `18.568` |
| `cvode_bdf_klu` | `c` | `L1_blackbox` | `COMPLETE_OK` | `1.02e-06` | 72/1 | 88 | 2 | 12 | 85 | `6.482` |
| `julia_rodas5p_klu` | `julia` | `L2_structured` | `COMPLETE_OK` | `5.80e-08` | 32/0 | 258 | 32 | 32 | 256 | `6.822` |
| `julia_fbdf_klu` | `julia` | `L2_structured` | `COMPLETE_OK` | `5.17e-07` | 85/0 | 147 | 1 | 18 | 144 | `4.716` |

### D7_adr_2d_mf_n4096 — 2D advection-diffusion-reaction matrix-free Krylov PDE (n=4096)

| Arm | 생태계 | 리그 | 상태 | `max_rel_err` | `acc/rej` | `rhs` | `jvp` | `lin_iters` | `linsol` | 유휴 2026-12-06 (`ms`) |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `vigilode_reg_mf_column_tested_fast` | `rust_vigilode` | `L2_structured` | `COMPLETE_OK` | `2.17e-07` | 21/0 | 168 | 2850 | 2514 | 168 | `신규/미수록` |
| `vigilode_mf_precond_line_spd` | `rust_vigilode` | `L2_structured` | `COMPLETE_OK` | `2.17e-07` | 21/0 | 168 | 2977 | 2512 | 168 | `204.664` |
| `vigilode_rodas5p_mf` | `rust_vigilode` | `L1_blackbox` | `COMPLETE_OK` | `2.17e-07` | 21/0 | 168 | 7056 | 6720 | 168 | `1011.877` |
| `cvode_bdf_spgmr` | `c` | `L1_blackbox` | `COMPLETE_OK` | `1.08e-06` | 84/3 | 127 | 181 | 181 | 124 | `48.300` |
| `cvode_bdf_spgmr_bandpre` | `c` | `L2_structured` | `COMPLETE_OK` | `1.10e-06` | 81/2 | 361 | 82 | 82 | 100 | `774.369` |
| `fortran_pirock` | `fortran` | `L2_structured` | `COMPLETE_OK` | `3.15e-05` | 1006/0 | 3018 | 0 | 0 | 5946 | `4370.464` |
| `julia_rodas5p_gmres` | `julia` | `L2_structured` | `COMPLETE_OK` | `1.43e-04` | 116/3 | 4659 | 3705 | 3705 | 952 | `69.661` |
| `julia_fbdf_gmres` | `julia` | `L2_structured` | `COMPLETE_OK` | `1.66e-07` | 91/0 | 969 | 866 | 866 | 100 | `22.417` |

### E4_high_freq_oscillator_events — High-frequency oscillator event root-finding (9 analytical crossings)

| Arm | 생태계 | 리그 | 상태 | `max_rel_err` | 이벤트 수 | `acc/rej` | `rhs` | `jac` | `lu` | 유휴 2026-12-06 (`ms`) |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `vigilode_rodas5p_events` | `rust_vigilode` | `L1_blackbox` | `COMPLETE_OK` | `1.40e-07` | 9 | 199/32 | 2015 | 199 | 231 | `0.331` |
| `vigilode_poly_events` | `rust_vigilode` | `L2_structured` | `COMPLETE_OK` | `1.40e-07` | 9 | 199/32 | 2015 | 199 | 231 | `128.159` |
| `cvode_root` | `c` | `L1_blackbox` | `COMPLETE_OK` | `1.04e-05` | 9 | 689/0 | 706 | 12 | 47 | `0.629` |
| `julia_callback` | `julia` | `L1_blackbox` | `COMPLETE_OK` | `1.64e-07` | 9 | 324/0 | 1956 | 0 | 0 | `0.597` |
| `scipy_events` | `python` | `L1_blackbox` | `COMPLETE_OK` | `4.50e-08` | None | None/None | 4532 | 2 | 80 | `110.208` |
| `scipy_events_radau` | `python` | `L1_blackbox` | `COMPLETE_OK` | `4.50e-08` | None | None/None | 4532 | 2 | 80 | `신규/미수록` |

### E1_robertson_dae — Index-1 singular mass-matrix Robertson DAE (n=3, diag(1,1,0))

| Arm | 생태계 | 리그 | 상태 | `max_rel_err` | `acc/rej` | `rhs` | `jac` | `lu` | `linsol` | 유휴 2026-12-06 (`ms`) |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `vigilode_reg_mass_fast` | `rust_vigilode` | `L2_structured` | `COMPLETE_OK` | `4.31e-07` | 98/2 | 896 | 98 | 100 | 898 | `신규/미수록` |
| `vigilode_rodas5p_mass` | `rust_vigilode` | `L1_blackbox` | `COMPLETE_OK` | `4.31e-07` | 98/2 | 898 | 100 | 100 | 898 | `0.917` |
| `diffsol_bdf_mass` | `rust_diffsol` | `L1_blackbox` | `COMPLETE_OK` | `7.39e-07` | 362/7 | 607 | 53 | 53 | 604 | `0.264` |
| `ida_dense` | `c` | `L1_blackbox` | `COMPLETE_OK` | `5.54e-07` | 556/4 | 728 | 46 | 46 | 728 | `0.587` |
| `radau5_mass` | `fortran` | `L1_blackbox` | `COMPLETE_OK` | `7.39e-08` | 107/2 | 758 | 100 | 109 | 217 | `0.262` |
| `rodas_mass` | `fortran` | `L1_blackbox` | `COMPLETE_OK` | `2.35e-07` | 182/1 | 1097 | 182 | 183 | 1098 | `신규/미수록` |
| `julia_rodas5p_mass` | `julia` | `L1_blackbox` | `COMPLETE_OK` | `2.85e-08` | 151/0 | 1210 | 151 | 151 | 1208 | `0.285` |
| `julia_radauiia5_mass` | `julia` | `L1_blackbox` | `COMPLETE_OK` | `2.86e-07` | 107/2 | 1207 | 11 | 110 | 839 | `0.244` |
| `julia_fbdf_mass` | `julia` | `L1_blackbox` | `COMPLETE_OK` | `6.04e-07` | 404/15 | 1018 | 4 | 118 | 1015 | `0.744` |

### E2_akzo_nobel_dae — Index-1 singular mass-matrix Akzo-Nobel DAE (n=6, diag(1..1,0))

| Arm | 생태계 | 리그 | 상태 | `max_rel_err` | `acc/rej` | `rhs` | `jac` | `lu` | `linsol` | 유휴 2026-12-06 (`ms`) |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `vigilode_reg_mass_fast` | `rust_vigilode` | `L2_structured` | `COMPLETE_OK` | `8.36e-08` | 56/0 | 504 | 56 | 56 | 504 | `신규/미수록` |
| `vigilode_rodas5p_mass` | `rust_vigilode` | `L1_blackbox` | `COMPLETE_OK` | `8.36e-08` | 56/0 | 504 | 56 | 56 | 504 | `0.697` |
| `diffsol_bdf_mass` | `rust_diffsol` | `L1_blackbox` | `COMPLETE_OK` | `3.16e-07` | 157/6 | 315 | 27 | 27 | 312 | `0.257` |
| `ida_dense` | `c` | `L1_blackbox` | `COMPLETE_OK` | `4.38e-07` | 220/1 | 321 | 25 | 25 | 321 | `0.355` |
| `radau5_mass` | `fortran` | `L1_blackbox` | `COMPLETE_OK` | `1.82e-07` | 46/0 | 403 | 39 | 46 | 119 | `0.173` |
| `rodas_mass` | `fortran` | `L1_blackbox` | `COMPLETE_OK` | `8.62e-07` | 80/0 | 480 | 80 | 80 | 480 | `신규/미수록` |
| `julia_rodas5p_mass` | `julia` | `L1_blackbox` | `COMPLETE_OK` | `1.14e-08` | 92/0 | 738 | 92 | 92 | 736 | `0.257` |
| `julia_radauiia5_mass` | `julia` | `L1_blackbox` | `COMPLETE_OK` | `2.70e-07` | 44/1 | 522 | 8 | 44 | 361 | `0.180` |
| `julia_fbdf_mass` | `julia` | `L1_blackbox` | `COMPLETE_OK` | `8.24e-08` | 156/3 | 460 | 2 | 34 | 457 | `0.377` |

## 2. 2026-12-06 기준선 대비 신규 Opt-In 개선 경로 종합 (결정론적 개선 vs 잠정 비유휴 비율 분리)

| 신규 개선 경로 | 해결 대상 2026-12-06 약점 | 부하 무관 검증 결과 (정확도·작업량·할당) | 잠정 비유휴 동일-프로세스 비율 (`OQ-5` 유휴 재측정 대기) |
| --- | --- | --- | --- |
| **MassFast opt-in route (RL-N2 + AF-5 + OQ-7(a) Par::Seq)** | Suite E Mass-DAE 3.2x-5.2x slower than Julia/RADAU5 & high heap allocations | VERDICT_R3 11/11 PASS (0/0 steady-step hot-loop allocs up to n=256 under faer/rayon); Suite-E 12/12 COMPLETE_OK; end-to-end alloc calls reduced 33.4x-261.9x (bytes 8.9x-20.5x); 11/12 strict work <= default, 12/12 within G-MF-3/4 bounds. | E1@1e-6: 10.01x, E2@1e-6: 5.99x, AF-5 Attempt 3 median: 3.08x (awaiting OQ-5 quiet window) |
| **SparseDirectDense opt-in route (RL-N2)** | C3 12-pt dense trajectory degraded to O(N^3) dense (10.25x-12.19x slower than julia_rodas5p_klu) | Eliminates O(N^3) dense fallback on C3 12-pt grid; sparse CSC direct solve with dense output (COMPLETE_OK, exact accuracy parity). | C3@1e-6 vs vigilode_rodas5p_dense: 6.67x (awaiting OQ-5 quiet window) |
| **MatrixFreeRegistered column-tested fast kernels (RL-N2 + AF-1)** | D7_adr_2d_mf_n4096 unpreconditioned MF 4.11x-16.32x slower than CVODE/Julia GMRES | D7@1e-6 cuts JVP/Krylov work substantially vs unpreconditioned default MF; AF-1 cusp1d(400) COMPLETE_OK with 161454 JVPs (0.99995x P1) and <=11 exhausted solves; VR1-B 32/32 passes registered accuracy & budget rules. | D7@1e-4: 4.60x, D7@1e-6: 6.39x (awaiting OQ-5 quiet window) |
| **PreparedSparseBdf variable-order 1..5 reuse (RL-N3 + AF-7b)** | Workspace reuse C4-C6 lost 0/6 vs julia_fbdf_klu_reuse & diffsol_bdf_sparse | Order 4.04 on stiff Prothero-Robinson; cuts sparse LU factorizations 1.76x-4.20x vs Rodas5P (C4@1e-6: 10 vs 27; C6@1e-8: 15 vs 63) and uses 0.44x-0.72x of julia_fbdf_klu_reuse factorizations across all 6 C4-C6 cells. | Same-process vs Rodas5P: 1.81x-2.53x (C5@1e-6 0.931x, C6@1e-6 1.052x of frozen best external wall; 1e-8 cells 1.25x; awaiting matched-error quiet rerun) |
| **Native explicit Dop853 (RL-N7)** | A10_kreiss non-stiff ODE lost 2.25x-3.75x vs julia_vern7 / diffsol_tsit45 | Verified classical order 8.05-8.08 & 7th-order dense output; A10@1e-6 RHS evals 5491 vs Dopri5 6925 (0.79x); A10@1e-8 RHS evals 9391 vs Dopri5 15589 (0.60x) and vs diffsol_tsit45 16,388 (0.57x). | Same-process vs Dopri5: 2.11x (@1e-6), 2.57x (@1e-8), 3.31x (@1e-9); still ~1.27x-2.17x vs frozen julia_vern7 diagnostic. |
| **Outward-interval Bernstein polynomial event pre-filter (RL-N6)** | E4/E5 vigilode_poly_events 100ms+ vs ~0.3-0.6ms sampled/callback events | E4@1e-6 filters 95.5% of steps (92.9%-98.2% across 1e-5..1e-8) with 9/9 roots matching <= 3.3e-14; E5 certifies 2/2 grazing touches & 4/4 double crossings, but grazing intervals remain slow. | E4@1e-6: 25.0x faster than unfiltered poly events (23.7x-42.3x), still 15x-39x slower than sampled events; E5 grazing 0.49x-0.94x. |
| **C1/C2 spatial coefficient hoisting (RL-N12 / RL-N1)** | C1/C2 banded PDE lost 2.2x-2.9x vs RADAU5/DVODE due to unhoisted Rust sin() per RHS | Hoists time-invariant spatial diffusion/advection coefficients with 0.0 <= 1e-12 state diff across C1/C2. | C1@1e-6: 2.13x, C2@1e-6: 1.97x (awaiting OQ-5 quiet window) |

## 3. 현재 시점 종합 평가: 강점 vs 남은 한계

- **강점 (5-생태계 최상위권 또는 우세 확인)**:
  1. **소·중규모 강성 밀집 ODE (`A1`, `A2`, `A3`, `A5`, `A6`, `A8`)**: 유휴 기준선에서 `vigilode_rodas5p_dense`가 Julia `Rodas5P`, Fortran `RADAU5`/`RODAS`/`DVODE`, C `CVODE`, Rust `diffsol`, Python `SciPy`/`Diffrax` 대비 `0.43x–0.80x` 최속(`DVODE` 대비 `15x–30x` 빠름). 실측 `A1@1e-6`에서도 `max_rel_err=4.31e-07`, `208` 수락 스텝(전 12개 솔버 중 `radau5_dense`와 공동 최소 스텝), 유휴 기준선 `0.220 ms`로 전 12개 arm 중 최속.
  2. **중간점 연속 오차 제어 (`B1`)**: `vigilode_rodas5p_dense` 기본 ON이 `4.63e-8` 오차로 허용오차 비례성을 지키는 반면, `radau5_dense`(`9.81e-4`), `julia_radauiia5_dense`(`3.83e-3`), `vigilode_rodas5p_dense_off`(`1.03e-5`)는 10x–3,800x 중간점 거품 오차 발생.
  3. **신규 등록 경로 (`RL-N2` + `AF-5/OQ-7(a)` + `RL-N3` + `RL-N7`)의 구조적 격차 해소**:
     - **Mass-DAE (`E1–E3`)**: `vigilode_reg_mass_fast`가 12/12 전수 완주(`diffsol` 8/12, `IDA` 10/12, `julia_fbdf` 9/12, `julia_radau` 11/12), `AF-5` `VERDICT_R3` `11/11 PASS` (`0/0` steady-step hot-loop 할당), end-to-end 힙 할당 `33.4x–261.9x` 절감.
     - **주기 12점 PDE (`C3`)**: `vigilode_reg_sparse_dense`가 과거 `O(N^3)` dense 강등(`10.25x` 패배)을 제거.
     - **행렬-자유 Krylov (`D7`)**: `vigilode_reg_mf_column_tested_fast`가 무전처리 `vigilode_rodas5p_mf` 대비 JVP를 `7,056 -> 2,850` (`2.48x` 감축, 선형 반복 `6,720 -> 2,514`)로 대폭 절감하며 `vigilode_mf_precond_line_spd`(`2,977` JVP)와 동등한 수준 달성.
     - **희소 워크스페이스 재사용 (`C4–C6`)**: `PreparedSparseBdf`가 희소 LU 분해 횟수를 `Rodas5P` 대비 `1.76x–4.20x`, `julia_fbdf_klu_reuse` 대비 `0.44x–0.72x`로 감축.
     - **이벤트 검출 (`E4`)**: `vigilode_rodas5p_events`가 9/9 근 정확 검출(`0.331 ms`, 유휴 기준선에서 `julia_callback` `0.597 ms` 대비 우세).
- **남은 한계 (정직한 미해결 과제)**:
  1. **유휴 호스트 wall-clock 확증 대기 (`OQ-5`)**: 신규 opt-in 경로(`MassFast`, `SparseDirectDense`, `MatrixFreeRegistered`, `C1/C2` hoisting, `AF-5` `S=8`, `AF-3`)의 최종 외부 대비 wall-clock 비교는 호스트 유휴 창(`load_1m < 0.5`, SMT `< 5%`)에서 재측정 필요.
  2. **고차 비강성 ODE (`A10`)**: `Dop853`이 `Dopri5` 대비 RHS를 `0.60x`로 줄였으나(`diffsol_tsit45`보다도 적은 RHS), 진단상 `julia_vern7` 대비 `~1.3x–2.2x` 여지 잔존.
  3. **Grazing 이중근 다항식 이벤트 (`E5`)**: `E4`는 Bernstein 프리필터로 `25x–42x` 개선되었으나 `E5` 접선 이중근 인증 구간은 여전히 수백 ms 수준.
  4. **6코어 병렬 스케일링 (`RL-N13` `N<=4096`)**: `L-0331` `>= 1.5x` 기준 미달로 `KILLED_NEGATIVE` 상태(유휴 창 재확인만 대기).
  5. **거버넌스/기본 경로**: 원래 `G0` 미달성(`original_G0_achieved=false`), 공식 릴리즈 `HOLD`, 기본 질량 경로 승격(`solve.rs` Epoch cutover)은 소유자 결정 대기.

