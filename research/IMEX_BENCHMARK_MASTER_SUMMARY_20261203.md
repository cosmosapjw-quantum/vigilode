# VigilODE IMEX-FRG 통합 및 5개 생태계 적대적 벤치마크 총괄 보고서

> 본 문서는 브랜치 `research/vigilode-imex-frg-20261202`에서 수행된 **내부 통합 비회귀·IMEX-FRG 스위트(`research/imex_frg_20261202/`)**와 **5개 생태계(Rust / C / Fortran / Julia / Python) 57개 암 × 10개 모델 적대적 IMEX 벤치마크(`research/imex_adversarial_20261203/`)**의 모든 검증된 측정 결과를 두 개의 원천 `SUMMARY.json`으로부터 오차 없이(0-mismatch) 집계·정리한 마스터 보고서입니다.

---

## 1. 실험 거버넌스 및 고정 실행 환경

- **Timing Authority**: `"diagnostic_only"` (`STATISTICAL_AUTHORITY_HOLD` — 단일 프로세스 벽시계 시간은 진단 지표로 표기하며, 결정론적 작업량 카운터 및 핫 루프 할당 감사와 병행 평가)
- **CPU / 커널 / 핀 고정**: `AMD Ryzen 9 5900X 12-Core Processor` (24 logical CPUs), `Linux 7.0.0-44-generic`, 전 생태계 `taskset -c 0` 단일 스레드 고정 (`RAYON=OMP=OPENBLAS=MKL=JULIA=1`, `XLA intra_op=1`)
- **컴파일러 & 수치 라이브러리**: `rustc 1.94.1 (e408947bf 2026-03-25)`, `gcc (Ubuntu 13.3.0-6ubuntu2~24.04.1) 13.3.0`, `GNU Fortran (Ubuntu 13.3.0-6ubuntu2~24.04.1) 13.3.0` (`-O3 -march=native -fstack-arrays`), SUNDIALS `6.4.1` (C ARKODE + Fortran 2003 FARKode), FFTW3 `3.3.10` (`FFTW_MEASURE`), OpenBLAS (`/usr/lib/x86_64-linux-gnu/openblas-pthread/libblas.so.3`, `/usr/lib/x86_64-linux-gnu/openblas-pthread/liblapack.so.3`)
- **Julia / Python 환경 (격리 `/tmp` 실행)**: Julia `julia version 1.12.7` (`OrdinaryDiffEq 7.8.1`, `FFTW 1.10.0`, `KenCarp*` `NLNewton(always_new=true)`), Python `3.13.7` (`JAX 0.12.1`, `Diffrax 0.7.2`, `SciPy 1.18.1`, `NumPy 2.5.5`)
- **E4 오프라인 동결**: `Cargo.toml` 및 `Cargo.lock` 변경 `0`바이트 (`tools/test_e4_build_modes.py` 13/13 PASS, `tools/check_ignored_tests_in_ci.py` 176/176 PASS, 제3자 Fortran 소스 Git 미포함·SHA256 검증 스크립트 재현).

---

## 2. 내부 통합 IMEX-FRG 및 비회귀 스위트 (`research/imex_frg_20261202/`)

상세 원문: [`research/imex_frg_20261202/REPORT.md`](imex_frg_20261202/REPORT.md) · [`SUMMARY.json`](imex_frg_20261202/SUMMARY.json)

### 2.1 Track A (`frg_imex_pencil_tx` 공간 라우터 — `20/20` 매칭, `at_into_allocs = 0`)

| 비교 대상 | 중앙 배속 | 기하평균 배속 | 핵심 관찰 및 한계 |
| :--- | ---: | ---: | :--- |
| `a3_cand1_static_tx` | `1.025x` | `1.892x` | 3D Dirichlet `A-H4` `1.024x–1.041x`, 가변 확산 구면 `UC_S1_64x128` `15.69x–15.72x`, `UC_S1_96x192` `25.06x–25.47x`; **주의**: 3D 주기 `A-H6`에서는 `0.843x–0.857x`로 소폭 열세 |
| `sparse_lu_sym_reuse` | `1.041x` | `1.974x` | 3D `A-H4` `2.95x–3.02x`, 3D `A-H6` `11.14x` |
| `s04_dc1` | `1.094x` | `1.137x` | 1-JVP `theta_lon_hi` 화면(`<= 0.45`)으로 가변 구면 오선정 차단 |
| `rc2_banded` | `10.766x` | `12.588x` | 20/20 전 셀 우세 |

### 2.2 Track G (`frg_current_w_v2` & `frg_composite_fastlane` — `84/84` 솔버 핫 루프 무할당)

- **매칭 커버리지**: `G_holdout` **`36/36`** (`12/12`에서 `<= 1e-8` 도달), `P1..P12` **`36/36`**, `IG3` **`12/12`**. 전 `84/84` 행에서 `solver_hot_loop_allocations = 0` 및 `cold_hot_loop_solver_allocations = 0` 검증.
- **`G_holdout` 진단 배속 (중앙값 / 기하평균)**:
  - `frg_current_w_v2`: vs `protected_jf` **`12.78x` / `12.97x`**, vs `p2_reuse` **`1.19x` / `1.13x`**.
  - `frg_composite_fastlane`: vs `protected_jf` **`13.96x` / `23.66x`**, vs `p2_reuse` **`1.22x` / `2.06x`** (`n>=128` 자율 부분집합 `G-H2/4/6/11`에서는 vs `protected_jf` 중앙 **`191.68x`**, vs `p2_reuse` 중앙 **`9.73x`**, `phase_switch_fallback_fraction = 0.0`).
- **비완화 `G0-8 <= 1.20` 스텝 비율 게이트 (투명 공개 — 허용오차 미완화)**:
  - `p2_reuse`: **PASS** (`0/36` 초과, 최대 `1.130`).
  - `frg_current_w_v2`: **FAIL** (`6/36` 초과, 중앙 `1.000`, 최대 `1.439`).
  - `frg_composite_fastlane`: **FAIL** (`12/36` 초과, 중앙 `1.000`, 최대 `4.388` — 비강성 DOPRI5 고속 전환 구간에서 스텝 수는 많으나 스텝당 비용이 훨씬 낮아 벽시계는 빠름).

### 2.3 내부 강성 IMEX PDE 스위트 (`IMEX-1..6`, `18/18` 매칭) 및 차수 사다리

- `ros_imex_ark43` (`ARK4(3)6L[2]SA`, `hot_loop_allocations = 0`): vs `frg_current_w_v2` 중앙 **`25.89x`** (최대 `149.8x`), vs `p2_reuse` 중앙 **`34.10x`** (최대 `248.9x`), vs `sparse_lu_sym_reuse` 중앙 **`9.49x`** (2D/구면 `IMEX-1..4`에서 `5.46x–25.74x` 우세; 1D 삼중대각 `IMEX-5` `0.57x–0.81x` 및 비교환 강성 `IMEX-6` `0.017x–0.21x`에서는 희소 LU가 우세).
- **수렴 차수 사다리**: `frg_current_w_v2` 비강성 `5.36–6.01`차, `ros_imex_ark43` 비교환 비선형 PDE `3.84–3.96`차(비격자 밀집 출력 포함), 강성 Prothero–Robinson(`lambda = -1e4`, `stage_order = 2`)에서 단조 오차 감소 및 차수 감소 기울기(`1.08–1.45`) 확인.

---

## 3. 5개 생태계 적대적 IMEX 벤치마크 (`research/imex_adversarial_20261203/`, 총 `57`개 암 × `10`개 모델)

상세 원문 (1,906줄 전체 셀별 프론티어 포함): [`research/imex_adversarial_20261203/REPORT.md`](imex_adversarial_20261203/REPORT.md) · [`SUMMARY.json`](imex_adversarial_20261203/SUMMARY.json)

### 3.1 5개 생태계 `--self-verify` 패리티 및 핫 루프 할당 감사 요약

| 생태계 | `--self-verify` 상태 | 검증 상세 | 주요 핫 루프 할당 감사 결과 |
| :--- | :---: | :--- | :--- |
| `rust_vigilode` | `PASS` | 10/10 reference trajectories cross-verified (max_disagreement=7.77e-11); pos_ctrl_allocs=1 | `CountingAlloc` (`[0, 0.15*tf]`, `pos_ctrl=1`): VigilODE 및 Rust 피어 전 암 **`0 allocs`** |
| `c_sundials` | `PASS` | L_csc_err=1.37e-12, N_err=2.77e-14, FFTW_err=1.67e-14; LD_PRELOAD pos_ctrl={'calls': 1, 'bytes': 64} | `LD_PRELOAD` (`[0, tf]`, `pos_ctrl=1/64B`): `FFTW` 및 `SPGMR` 전 암 **`0 calls / 0 B`**; `KLU` 1회 분석 할당 |
| `fortran_imex` | `PASS` | 10/10 PASS (L_csc=1.37e-12, N=2.77e-14, split=1.02e-12, FFTW=1.67e-14, FFTW_vs_KLU IMEX3=3.50e-16/IMEX4=1.82e-14; LD_PRELOAD pos_ctrl={'calls': 1, 'bytes': 64}) | `LD_PRELOAD` (`[0, tf]`, `pos_ctrl=1/64B`): `FARKode-FFTW`(6/6)·`FARKode-SPGMR`(5/5)·`PIROCK`(10/10)·`Hairer RODAS`(4/4) 모두 **`0 calls / 0 B`**; `IRKC` 원본 F90 `EYE`/`SOLVE` `3.98M–25.13M calls` |
| `julia_sciml` | `PASS` | 10/10 cases PASS (max L_err=1.37e-12, max N_err=7.64e-15) | `@allocated` (`pos_ctrl=192B`): FFT `KenCarp*` `~2.4–4.2 KB/step`, Sparse `~200 KB–7.4 MB/step` |
| `python_diffrax` | `PASS` | 10/10 cases PASS (jax_x64=True, max L_err=1.64e-12, max N_err=1.92e-17) | `tracemalloc` (CPython 힙 한정, XLA/C++ 버퍼 제외): Diffrax FFT `~14–48 KB`, SciPy Sparse `~62 KB–8.5 MB` |

### 3.2 계층별 정면 비교 — Dense 궤적 프론티어 (`err_dense_l2 <= target`, 10개 비격자 내부점 + 2개 경계점)

#### 3.2.1 동일 런타임 무할당 Rust 피어 대조군

| 비교군 암 | 생태계 | Joint | 중앙 배속 | 기하평균 | Min / Max | W / ±10% Tie / L | Explicit `N` 비 | Total `L+N` 비 |
| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: | ---: |
| `rust_peer_sbdf2` | `rust_vigilode` | 23 | `5.69x` | `3.11x` | 0.13x / 31.22x | 18 / 0 / 5 | 5.43x | 9.24x |
| `vigilode_ros_imex_ark43_dc` | `rust_vigilode` | 28 | `1.71x` | `1.69x` | 1.15x / 5.28x | 28 / 0 / 0 | 1.00x | 1.00x |
| `rust_peer_imex_ssp3_433` | `rust_vigilode` | 25 | `1.24x` | `1.29x` | 0.45x / 5.44x | 16 / 0 / 9 | 2.08x | 2.14x |
| `rust_peer_bpr353` | `rust_vigilode` | 28 | `1.24x` | `1.39x` | 0.43x / 6.02x | 16 / 3 / 9 | 2.04x | 2.10x |
| `rust_peer_ars443` | `rust_vigilode` | 28 | `1.23x` | `1.29x` | 0.22x / 6.22x | 15 / 3 / 10 | 1.93x | 1.98x |
| `rust_peer_ark324l2sa` | `rust_vigilode` | 28 | `1.20x` | `1.17x` | 0.41x / 4.33x | 16 / 4 / 8 | 1.61x | 1.73x |
| `rust_peer_sbdf3` | `rust_vigilode` | 27 | `1.05x` | `0.99x` | 0.13x / 3.55x | 12 / 4 / 11 | 1.19x | 1.99x |
| `rust_peer_ark548l2sa` | `rust_vigilode` | 21 | `0.83x` | `0.89x` | 0.63x / 1.42x | 4 / 6 / 11 | 1.19x | 1.16x |

#### 3.2.2 동일 백엔드 Spectral FFT 피어 (`C FFTW`, `Fortran FARKode FFTW`, `Julia RFFT`, `Diffrax RFFT`)

| 비교군 암 | 생태계 | Joint | 중앙 배속 | 기하평균 | Min / Max | W / ±10% Tie / L | Explicit `N` 비 | Total `L+N` 비 |
| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: | ---: |
| `julia-sbdf2-fft` | `julia_sciml` | 11 | `24.35x` | `15.02x` | 1.87x / 74.86x | 11 / 0 / 0 | 10.68x | 36.60x |
| `julia-imexssp222-fft` | `julia_sciml` | 12 | `15.83x` | `13.32x` | 1.89x / 148.18x | 12 / 0 / 0 | 7.81x | 20.10x |
| `julia-sbdf4-fft` | `julia_sciml` | 11 | `11.77x` | `12.89x` | 1.95x / 76.93x | 11 / 0 / 0 | 5.35x | 18.31x |
| `julia-sbdf3-fft` | `julia_sciml` | 11 | `11.55x` | `11.96x` | 1.95x / 45.44x | 11 / 0 / 0 | 5.35x | 18.31x |
| `fortran-farkode-ark324-fftw` | `fortran_imex` | 17 | `5.33x` | `4.59x` | 1.58x / 12.29x | 17 / 0 / 0 | 1.71x | 4.02x |
| `c-sundials_ark324_fftw` | `c_sundials` | 17 | `5.31x` | `4.78x` | 1.58x / 12.03x | 17 / 0 / 0 | 1.71x | 4.02x |
| `fortran-farkode-ark548-fftw` | `fortran_imex` | 17 | `4.11x` | `3.78x` | 1.43x / 7.19x | 17 / 0 / 0 | 1.42x | 3.35x |
| `c-sundials_ark437_fftw` | `c_sundials` | 16 | `4.07x` | `3.83x` | 1.64x / 6.05x | 16 / 0 / 0 | 1.25x | 3.04x |
| `c-sundials_ark548_fftw` | `c_sundials` | 17 | `4.07x` | `3.86x` | 1.42x / 7.12x | 17 / 0 / 0 | 1.42x | 3.35x |
| `diffrax-sil3-fft` | `python_diffrax` | 12 | `3.42x` | `3.14x` | 0.67x / 10.21x | 10 / 0 / 2 | — | — |
| `c-sundials_ark436_fftw` | `c_sundials` | 17 | `3.39x` | `3.18x` | 1.32x / 4.92x | 17 / 0 / 0 | 1.15x | 2.79x |
| `julia-imexssp3433-fft` | `julia_sciml` | 14 | `3.37x` | `4.01x` | 2.36x / 17.65x | 14 / 0 / 0 | 1.64x | 4.21x |
| `fortran-farkode-ark436-fftw` | `fortran_imex` | 17 | `3.06x` | `3.09x` | 1.33x / 4.99x | 17 / 0 / 0 | 1.07x | 2.55x |
| `julia-kencarp3-fft` | `julia_sciml` | 11 | `1.79x` | `1.82x` | 0.89x / 3.14x | 9 / 1 / 1 | 1.12x | 2.01x |
| `diffrax-kencarp3-fft` | `python_diffrax` | 14 | `1.54x` | `1.53x` | 0.53x / 4.37x | 9 / 3 / 2 | — | — |
| `julia-kencarp5-fft` | `julia_sciml` | 13 | `1.52x` | `1.48x` | 0.68x / 2.29x | 12 / 0 / 1 | 0.83x | 1.71x |
| `julia-kencarp47-fft` | `julia_sciml` | 10 | `1.43x` | `1.40x` | 1.00x / 1.93x | 8 / 2 / 0 | 0.72x | 1.41x |
| `julia-kencarp4-fft` | `julia_sciml` | 13 | `1.13x` | `1.13x` | 0.52x / 1.51x | 8 / 3 / 2 | 0.68x | 1.29x |
| `diffrax-kencarp5-fft` | `python_diffrax` | 14 | `1.04x` | `1.02x` | 0.36x / 1.60x | 6 / 6 / 2 | — | — |
| `diffrax-kencarp4-fft` | `python_diffrax` | 14 | `0.96x` | `0.91x` | 0.51x / 1.29x | 2 / 6 / 6 | — | — |

#### 3.2.3 역분할 명시적 확산 IMEX-Chebyshev 피어 (`Fortran PIROCK`, `Fortran IRKC`)

| 비교군 암 | 생태계 | Joint | 중앙 배속 | 기하평균 | Min / Max | W / ±10% Tie / L | Explicit `N` 비 | Total `L+N` 비 |
| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: | ---: |
| `fortran-pirock` | `fortran_imex` | 13 | `94.37x` | `88.21x` | 20.58x / 1192.89x | 13 / 0 / 0 | — | 22.49x |
| `fortran-irkc` | `fortran_imex` | 3 | `65.04x`* | `38.07x` | 12.28x / 69.09x | 3 / 0 / 0 | — | 9.65x |

_*주: `Joint < 5` 생존 편향 소표본이므로 Section 3.6 커버리지·실패 분류표와 함께 해석해야 합니다._

#### 3.2.4 교차 백엔드 일반 희소 LU 비교군 (`C KLU`, `Fortran FARKode KLU`, `Julia KLU`, `SciPy Sparse`)

| 비교군 암 | 생태계 | Joint | 중앙 배속 | 기하평균 | Min / Max | W / ±10% Tie / L | Explicit `N` 비 | Total `L+N` 비 |
| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: | ---: |
| `julia-imexssp3433-sparse` | `julia_sciml` | 20 | `100.43x` | `44.90x` | 2.97x / 282.29x | 20 / 0 / 0 | 1.90x | 4.92x |
| `julia-imexssp222-sparse` | `julia_sciml` | 14 | `80.50x` | `50.87x` | 1.67x / 460.90x | 14 / 0 / 0 | 2.67x | 6.87x |
| `julia-kencarp3-sparse` | `julia_sciml` | 15 | `65.03x` | `29.39x` | 1.45x / 181.26x | 15 / 0 / 0 | 0.89x | 1.68x |
| `julia-kencarp5-sparse` | `julia_sciml` | 15 | `62.41x` | `21.89x` | 1.35x / 141.34x | 15 / 0 / 0 | 0.74x | 1.55x |
| `julia-kencarp47-sparse` | `julia_sciml` | 15 | `62.18x` | `24.52x` | 0.60x / 152.10x | 14 / 0 / 1 | 0.63x | 1.24x |
| `julia-kencarp4-sparse` | `julia_sciml` | 18 | `43.14x` | `15.45x` | 0.35x / 162.41x | 16 / 1 / 1 | 0.53x | 1.07x |
| `julia-sbdf4-sparse` | `julia_sciml` | 14 | `25.69x` | `18.08x` | 0.17x / 309.43x | 12 / 0 / 2 | 1.74x | 5.93x |
| `julia-sbdf2-sparse` | `julia_sciml` | 13 | `25.26x` | `18.56x` | 0.15x / 420.86x | 11 / 0 / 2 | 3.57x | 12.21x |
| `julia-sbdf3-sparse` | `julia_sciml` | 14 | `23.12x` | `17.60x` | 0.16x / 300.02x | 12 / 0 / 2 | 1.74x | 5.93x |
| `fortran-farkode-ark436-klu` | `fortran_imex` | 28 | `14.98x` | `7.43x` | 0.55x / 70.26x | 25 / 0 / 3 | 1.04x | 2.50x |
| `c-sundials_ark436_klu` | `c_sundials` | 28 | `14.92x` | `7.52x` | 0.51x / 67.81x | 25 / 0 / 3 | 1.07x | 2.54x |
| `scipy-bdf-sparse` | `python_scipy` | 27 | `13.55x` | `7.98x` | 0.03x / 80.64x | 24 / 0 / 3 | — | 0.56x |
| `fortran-farkode-ark548-klu` | `fortran_imex` | 28 | `9.67x` | `8.90x` | 1.30x / 87.07x | 28 / 0 / 0 | 1.31x | 3.15x |
| `scipy-radau-sparse` | `python_scipy` | 28 | `9.46x` | `7.33x` | 0.04x / 121.12x | 25 / 0 / 3 | — | 0.53x |
| `c-sundials_ark548_klu` | `c_sundials` | 28 | `9.22x` | `8.79x` | 1.27x / 82.77x | 28 / 0 / 0 | 1.31x | 3.15x |

### 3.3 계층별 정면 비교 — Endpoint 프론티어 (`err_endpoint_l2 <= target`)

#### 3.3.1 동일 런타임 무할당 Rust 피어 대조군

| 비교군 암 | 생태계 | Joint | 중앙 배속 | 기하평균 | Min / Max | W / ±10% Tie / L | Explicit `N` 비 | Total `L+N` 비 |
| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: | ---: |
| `rust_peer_sbdf2` | `rust_vigilode` | 25 | `5.38x` | `3.58x` | 0.30x / 52.82x | 19 / 0 / 6 | 3.07x | 5.19x |
| `rust_peer_bpr353` | `rust_vigilode` | 29 | `1.89x` | `1.75x` | 0.63x / 6.02x | 22 / 5 / 2 | 2.72x | 2.80x |
| `rust_peer_imex_ssp3_433` | `rust_vigilode` | 27 | `1.86x` | `1.91x` | 0.51x / 213.70x | 19 / 1 / 7 | 3.51x | 3.61x |
| `rust_peer_ark324l2sa` | `rust_vigilode` | 29 | `1.79x` | `1.55x` | 0.36x / 4.48x | 20 / 2 / 7 | 2.05x | 2.20x |
| `rust_peer_ars443` | `rust_vigilode` | 29 | `1.77x` | `1.60x` | 0.54x / 6.22x | 20 / 4 / 5 | 2.72x | 2.80x |
| `vigilode_ros_imex_ark43_dc` | `rust_vigilode` | 29 | `1.71x` | `1.68x` | 1.15x / 5.28x | 29 / 0 / 0 | 1.00x | 1.00x |
| `rust_peer_sbdf3` | `rust_vigilode` | 28 | `1.16x` | `1.03x` | 0.08x / 3.79x | 15 / 4 / 9 | 1.16x | 1.95x |
| `rust_peer_ark548l2sa` | `rust_vigilode` | 29 | `0.76x` | `0.76x` | 0.40x / 1.91x | 4 / 3 / 22 | 1.05x | 1.02x |

#### 3.3.2 동일 백엔드 Spectral FFT 피어 (`C FFTW`, `Fortran FARKode FFTW`, `Julia RFFT`, `Diffrax RFFT`)

| 비교군 암 | 생태계 | Joint | 중앙 배속 | 기하평균 | Min / Max | W / ±10% Tie / L | Explicit `N` 비 | Total `L+N` 비 |
| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: | ---: |
| `julia-imexssp222-fft` | `julia_sciml` | 12 | `15.73x` | `13.25x` | 1.89x / 148.18x | 12 / 0 / 0 | 8.29x | 21.31x |
| `julia-sbdf4-fft` | `julia_sciml` | 12 | `14.53x` | `9.47x` | 1.01x / 43.29x | 10 / 2 / 0 | 5.94x | 20.35x |
| `julia-sbdf3-fft` | `julia_sciml` | 12 | `10.89x` | `8.35x` | 1.03x / 42.81x | 11 / 1 / 0 | 4.46x | 15.27x |
| `julia-sbdf2-fft` | `julia_sciml` | 12 | `8.42x` | `8.80x` | 0.99x / 42.36x | 10 / 2 / 0 | 4.17x | 14.26x |
| `fortran-farkode-ark324-fftw` | `fortran_imex` | 17 | `6.04x` | `5.24x` | 1.60x / 12.29x | 17 / 0 / 0 | 2.13x | 4.98x |
| `c-sundials_ark324_fftw` | `c_sundials` | 17 | `5.00x` | `5.08x` | 1.58x / 12.03x | 17 / 0 / 0 | 1.98x | 4.64x |
| `c-sundials_ark548_fftw` | `c_sundials` | 17 | `4.62x` | `4.18x` | 1.35x / 7.95x | 17 / 0 / 0 | 1.59x | 3.73x |
| `fortran-farkode-ark548-fftw` | `fortran_imex` | 17 | `4.39x` | `3.72x` | 1.22x / 5.49x | 17 / 0 / 0 | 1.44x | 3.37x |
| `c-sundials_ark437_fftw` | `c_sundials` | 17 | `4.15x` | `3.83x` | 1.90x / 5.72x | 17 / 0 / 0 | 1.25x | 3.05x |
| `diffrax-sil3-fft` | `python_diffrax` | 12 | `3.91x` | `3.74x` | 0.67x / 15.08x | 10 / 0 / 2 | — | — |
| `julia-imexssp3433-fft` | `julia_sciml` | 14 | `3.70x` | `4.71x` | 2.46x / 17.65x | 14 / 0 / 0 | 1.90x | 4.92x |
| `c-sundials_ark436_fftw` | `c_sundials` | 17 | `3.41x` | `3.28x` | 1.89x / 5.02x | 17 / 0 / 0 | 1.07x | 2.55x |
| `fortran-farkode-ark436-fftw` | `fortran_imex` | 17 | `3.12x` | `3.18x` | 1.69x / 4.84x | 17 / 0 / 0 | 1.07x | 2.57x |
| `julia-kencarp3-fft` | `julia_sciml` | 11 | `2.54x` | `2.16x` | 0.91x / 3.58x | 9 / 2 / 0 | 1.28x | 2.44x |
| `diffrax-kencarp3-fft` | `python_diffrax` | 14 | `1.94x` | `1.69x` | 0.46x / 4.37x | 12 / 0 / 2 | — | — |
| `julia-kencarp5-fft` | `julia_sciml` | 14 | `1.33x` | `1.22x` | 0.54x / 1.86x | 9 / 4 / 1 | 0.75x | 1.44x |
| `julia-kencarp4-fft` | `julia_sciml` | 13 | `1.23x` | `1.25x` | 1.03x / 1.82x | 11 / 2 / 0 | 0.67x | 1.33x |
| `julia-kencarp47-fft` | `julia_sciml` | 12 | `1.18x` | `1.26x` | 0.93x / 1.93x | 8 / 4 / 0 | 0.59x | 1.27x |
| `diffrax-kencarp4-fft` | `python_diffrax` | 14 | `0.82x` | `0.89x` | 0.66x / 1.43x | 1 / 5 / 8 | — | — |
| `diffrax-kencarp5-fft` | `python_diffrax` | 14 | `0.82x` | `0.81x` | 0.39x / 1.59x | 2 / 4 / 8 | — | — |

#### 3.3.3 역분할 명시적 확산 IMEX-Chebyshev 피어 (`Fortran PIROCK`, `Fortran IRKC`)

| 비교군 암 | 생태계 | Joint | 중앙 배속 | 기하평균 | Min / Max | W / ±10% Tie / L | Explicit `N` 비 | Total `L+N` 비 |
| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: | ---: |
| `fortran-pirock` | `fortran_imex` | 13 | `91.77x` | `98.68x` | 20.58x / 879.39x | 13 / 0 / 0 | — | 22.49x |
| `fortran-irkc` | `fortran_imex` | 3 | `61.62x`* | `64.00x` | 61.59x / 69.09x | 3 / 0 / 0 | — | 11.33x |

_*주: `Joint < 5` 생존 편향 소표본이므로 Section 3.6 커버리지·실패 분류표와 함께 해석해야 합니다._

#### 3.3.4 교차 백엔드 일반 희소 LU 비교군 (`C KLU`, `Fortran FARKode KLU`, `Julia KLU`, `SciPy Sparse`)

| 비교군 암 | 생태계 | Joint | 중앙 배속 | 기하평균 | Min / Max | W / ±10% Tie / L | Explicit `N` 비 | Total `L+N` 비 |
| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: | ---: |
| `julia-imexssp3433-sparse` | `julia_sciml` | 22 | `113.17x` | `52.09x` | 3.39x / 355.10x | 22 / 0 / 0 | 2.22x | 5.73x |
| `julia-imexssp222-sparse` | `julia_sciml` | 15 | `92.22x` | `59.15x` | 1.90x / 586.27x | 15 / 0 / 0 | 2.96x | 7.63x |
| `julia-sbdf2-sparse` | `julia_sciml` | 17 | `51.71x` | `30.00x` | 0.32x / 370.23x | 15 / 0 / 2 | 2.97x | 10.17x |
| `julia-kencarp3-sparse` | `julia_sciml` | 16 | `48.38x` | `27.88x` | 1.65x / 256.77x | 16 / 0 / 0 | 1.03x | 2.04x |
| `julia-kencarp4-sparse` | `julia_sciml` | 20 | `44.43x` | `16.38x` | 1.04x / 129.14x | 19 / 1 / 0 | 0.58x | 1.23x |
| `julia-kencarp47-sparse` | `julia_sciml` | 19 | `41.36x` | `18.72x` | 1.20x / 131.45x | 19 / 0 / 0 | 0.50x | 1.09x |
| `julia-sbdf3-sparse` | `julia_sciml` | 16 | `40.49x` | `17.92x` | 0.08x / 376.46x | 14 / 0 / 2 | 1.50x | 5.10x |
| `julia-kencarp5-sparse` | `julia_sciml` | 21 | `39.49x` | `21.52x` | 1.16x / 122.13x | 21 / 0 / 0 | 0.53x | 1.16x |
| `julia-sbdf4-sparse` | `julia_sciml` | 16 | `27.89x` | `11.40x` | 0.04x / 320.11x | 13 / 0 / 3 | 1.50x | 5.10x |
| `fortran-farkode-ark436-klu` | `fortran_imex` | 29 | `13.22x` | `8.31x` | 0.89x / 80.20x | 28 / 0 / 1 | 1.07x | 2.55x |
| `c-sundials_ark436_klu` | `c_sundials` | 29 | `12.58x` | `8.90x` | 0.97x / 79.55x | 28 / 1 / 0 | 1.08x | 2.57x |
| `scipy-bdf-sparse` | `python_scipy` | 29 | `12.05x` | `9.77x` | 0.09x / 91.75x | 27 / 0 / 2 | — | 0.70x |
| `c-sundials_ark548_klu` | `c_sundials` | 29 | `10.92x` | `9.52x` | 0.77x / 101.86x | 27 / 0 / 2 | 1.53x | 3.62x |
| `fortran-farkode-ark548-klu` | `fortran_imex` | 29 | `10.10x` | `8.39x` | 0.71x / 66.98x | 27 / 0 / 2 | 1.44x | 3.37x |
| `scipy-radau-sparse` | `python_scipy` | 29 | `7.01x` | `8.30x` | 0.11x / 96.72x | 27 / 0 / 2 | — | 0.47x |

### 3.4 Matrix-Free Krylov 트랙 (`vigilode_mf_krylov_current_w_v2` vs 비전처리 `GMRES(30)` 피어)

| 비교군 암 | 생태계 | Joint | 중앙 배속 | 기하평균 | Min / Max | W / ±10% Tie / L | 중앙 JVP 비 |
| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: |
| `vigilode_mf_krylov_no_recycling` | `rust_vigilode` | 10 | `1.15x` | `1.15x` | 0.99x / 1.32x | 6 / 4 / 0 | 1.15x |
| `c-sundials_ark436_spgmr` | `c_sundials` | 10 | `2.72x` | `2.34x` | 0.57x / 4.51x | 9 / 0 / 1 | 0.70x |
| `c-sundials_ark548_spgmr` | `c_sundials` | 9 | `4.57x` | `4.07x` | 2.68x / 5.03x | 9 / 0 / 0 | 1.09x |
| `fortran-farkode-ark436-spgmr` | `fortran_imex` | 10 | `2.73x` | `2.32x` | 0.57x / 4.50x | 9 / 0 / 1 | 0.68x |
| `fortran-farkode-ark548-spgmr` | `fortran_imex` | 9 | `4.30x` | `4.04x` | 2.62x / 5.02x | 9 / 0 / 0 | 1.08x |

### 3.5 비동등 밀집/밴드 비분할 스케일링 비교군 (`diffrax_verychord`, `fortran-hairer-rodas`)

| 비교군 암 | 생태계 | Joint | 중앙 배속 | 기하평균 | Min / Max | W / ±10% Tie / L | Explicit `N` 비 | Total `L+N` 비 |
| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: | ---: |
| `diffrax-kencarp3` | `python_diffrax` | 5 | `2050.41x` | `1689.86x` | 324.00x / 6632.82x | 5 / 0 / 0 | — | — |
| `diffrax-kencarp4` | `python_diffrax` | 4 | `892.20x`* | `753.90x` | 249.59x / 2245.05x | 4 / 0 / 0 | — | — |
| `diffrax-kencarp5` | `python_diffrax` | 4 | `490.47x`* | `602.55x` | 400.55x / 1370.20x | 4 / 0 / 0 | — | — |
| `diffrax-sil3` | `python_diffrax` | 2 | `276.88x`* | `132.31x` | 33.66x / 520.09x | 2 / 0 / 0 | — | — |
| `fortran-hairer-rodas` | `fortran_imex` | 11 | `16.24x` | `3.44x` | 0.01x / 32.44x | 8 / 0 / 3 | — | 0.54x |

_*주: `Joint < 5` 생존 편향 소표본이므로 Section 3.6 커버리지·실패 분류표와 함께 해석해야 합니다._

- **Hairer `RODAS` 2체제 분리 결과**: 삼중대각 `IMEX-6` (`O(n)` 밴드 OpenBLAS/LAPACK, `3/3` 매칭)에서는 **`fortran-hairer-rodas`가 VigilODE를 3/3 전 셀에서 `15.57x`–`67.92x` (중앙 `32.14x`) 앞선 5개 생태계 전체 최속**을 기록했습니다. 반면 주기 1D `IMEX-5, ADV-1, ADV-4` (`O(n^3)` 밀집 OpenBLAS/LAPACK, `8` 공동 매칭)에서는 **VigilODE가 8/8 전 셀에서 `14.94x`–`32.44x` (중앙 `20.05x`)** 우세했습니다.
- **대규모 밀집 XLA 프로브**: `diffrax-kencarp4-dense-probe` on `IMEX-3` (`n=4096`) -> `WALL_CAP` (`8.12s`, Dense Jacobian XLA compilation/solve exceeded subprocess wall cap).

### 3.6 적대적 단층선, VigilODE 미매칭 셀 및 경쟁 솔버 승전 투명 공개 (`err_dense_l2`)

#### 3.6.1 `vigilode_ros_imex_ark43` 미매칭 셀 (`3/31`) — 경쟁 솔버 능력 승전

| 케이스 | 목표 오차 | VigilODE 상태 | 매칭 경쟁 암 수 | 최속 매칭 Top 5 |
| :--- | :---: | :---: | :---: | :--- |
| `ADV-2` | `<= 1e-08` | `UNMATCHED` | 17 | `diffrax-kencarp4-fft` (72.00 ms), `diffrax-kencarp5-fft` (90.28 ms), `rust_peer_ark324l2sa` (198.91 ms), `c-sundials_ark548_fftw` (204.34 ms), `fortran-farkode-ark548-fftw` (206.69 ms) |
| `ADV-3` | `<= 1e-09` | `UNMATCHED` | 14 | `diffrax-kencarp4-fft` (30.00 ms), `fortran-farkode-ark436-fftw` (74.75 ms), `c-sundials_ark436_fftw` (84.08 ms), `rust_peer_imex_ssp3_433` (93.34 ms), `rust_peer_sbdf3` (107.09 ms) |
| `ADV-4` | `<= 1e-08` | `UNMATCHED` | 13 | `fortran-farkode-ark436-klu` (34.27 ms), `c-sundials_ark436_klu` (35.68 ms), `scipy-radau-sparse` (37.89 ms), `scipy-bdf-sparse` (46.52 ms), `rust_peer_ark324l2sa` (60.88 ms) |

#### 3.6.2 `vigilode_ros_imex_ark43_dc` 부정적 결과 (`ADV-1` 및 전체 28개 셀)

- `vigilode_ros_imex_ark43_dc`는 비보상 `vigilode_ros_imex_ark43`와 동일한 `N` 평가 횟수를 소비하면서 스텝당 프로브 오버헤드만 추가되어 **28/28 전 매칭 셀에서 `1.15x–5.28x` 느렸으며**(`ADV-1`에서 `0.69x–0.73x`), 정확도·속도 이득이 없음을 확인했습니다.

#### 3.6.3 공동 매칭 셀 중 경쟁 솔버가 VigilODE를 앞선 사례 요약 (총 `119`건 — 전체 목록은 [`REPORT.md`](imex_adversarial_20261203/REPORT.md) Section 4.3 참조)

| 케이스 | 목표 | 해당 셀 최속 경쟁 암 | 생태계 | 경쟁 시간 | VigilODE 시간 | 경쟁 우세 배속 | 해당 셀 경쟁 승전 총 암 수 |
| :--- | :---: | :--- | :--- | ---: | ---: | ---: | :---: |
| `IMEX-1` | `<= 1e-08` | `diffrax-kencarp4-fft` | `python_diffrax` | 14.83 ms | 29.24 ms | `1.97x` | 6 |
| `IMEX-1` | `<= 1e-06` | `rust_peer_imex_ssp3_433` | `rust_vigilode` | 2.90 ms | 6.47 ms | `2.23x` | 5 |
| `IMEX-1` | `<= 1e-04` | `rust_peer_ark324l2sa` | `rust_vigilode` | 2.15 ms | 5.20 ms | `2.42x` | 12 |
| `IMEX-2` | `<= 1e-08` | `rust_peer_sbdf3` | `rust_vigilode` | 16.56 ms | 17.28 ms | `1.04x` | 1 |
| `IMEX-2` | `<= 1e-06` | `rust_peer_ars443` | `rust_vigilode` | 3.40 ms | 7.11 ms | `2.09x` | 6 |
| `IMEX-2` | `<= 1e-04` | `rust_peer_ark324l2sa` | `rust_vigilode` | 2.13 ms | 5.23 ms | `2.45x` | 11 |
| `IMEX-3` | `<= 1e-08` | `diffrax-kencarp5-fft` | `python_diffrax` | 18.72 ms | 52.69 ms | `2.82x` | 7 |
| `IMEX-3` | `<= 1e-06` | `rust_peer_ark548l2sa` | `rust_vigilode` | 6.37 ms | 9.94 ms | `1.56x` | 1 |
| `IMEX-3` | `<= 1e-04` | `rust_peer_sbdf3` | `rust_vigilode` | 2.50 ms | 4.70 ms | `1.88x` | 8 |
| `IMEX-4` | `<= 1e-06` | `rust_peer_sbdf3` | `rust_vigilode` | 1.68 ms | 3.24 ms | `1.93x` | 3 |
| `IMEX-4` | `<= 1e-04` | `rust_peer_sbdf2` | `rust_vigilode` | 1.31 ms | 2.84 ms | `2.16x` | 6 |
| `IMEX-5` | `<= 1e-06` | `rust_peer_ark548l2sa` | `rust_vigilode` | 1.47 ms | 1.84 ms | `1.25x` | 1 |
| `IMEX-5` | `<= 1e-04` | `rust_peer_imex_ssp3_433` | `rust_vigilode` | 678.6 us | 853.9 us | `1.26x` | 6 |
| `IMEX-6` | `<= 1e-08` | `fortran-hairer-rodas` | `fortran_imex` | 16.87 ms | 1.146 s | `67.92x` | 10 |
| `IMEX-6` | `<= 1e-06` | `fortran-hairer-rodas` | `fortran_imex` | 5.57 ms | 179.00 ms | `32.14x` | 13 |
| `IMEX-6` | `<= 1e-04` | `fortran-hairer-rodas` | `fortran_imex` | 1.44 ms | 22.38 ms | `15.57x` | 15 |
| `ADV-1` | `<= 1e-06` | `rust_peer_ark548l2sa` | `rust_vigilode` | 28.97 ms | 42.99 ms | `1.48x` | 1 |
| `ADV-2` | `<= 1e-06` | `rust_peer_ark548l2sa` | `rust_vigilode` | 17.09 ms | 22.23 ms | `1.30x` | 1 |
| `ADV-2` | `<= 1e-04` | `rust_peer_ark548l2sa` | `rust_vigilode` | 5.84 ms | 7.65 ms | `1.31x` | 1 |
| `ADV-3` | `<= 1e-08` | `diffrax-kencarp4-fft` | `python_diffrax` | 16.96 ms | 18.99 ms | `1.12x` | 1 |
| `ADV-3` | `<= 1e-04` | `rust_peer_imex_ssp3_433` | `rust_vigilode` | 1.54 ms | 2.69 ms | `1.75x` | 3 |
| `ADV-4` | `<= 1e-04` | `rust_peer_bpr353` | `rust_vigilode` | 2.01 ms | 2.27 ms | `1.13x` | 1 |

### 3.7 전체 57개 암 커버리지 및 실패 분류표 (`err_dense_l2`)

| Arm | 생태계 | 모드 | 평가 셀 | `MATCHED` | `DIVERGED` | `WALL_CAP` | `MAX_STEPS` | `UNMATCHED` | `OOM_OR_ERROR` |
| :--- | :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `c-sundials_ark324_fftw` | `c_sundials` | `sundials_fftw` | 19 | 19 | 0 | 0 | 0 | 0 | 0 |
| `c-sundials_ark436_fftw` | `c_sundials` | `sundials_fftw` | 19 | 18 | 0 | 0 | 0 | 1 | 0 |
| `c-sundials_ark436_klu` | `c_sundials` | `sundials_klu` | 31 | 30 | 0 | 0 | 0 | 1 | 0 |
| `c-sundials_ark436_spgmr` | `c_sundials` | `sundials_spgmr` | 15 | 14 | 0 | 1 | 0 | 0 | 0 |
| `c-sundials_ark437_fftw` | `c_sundials` | `sundials_fftw` | 19 | 16 | 0 | 0 | 0 | 3 | 0 |
| `c-sundials_ark548_fftw` | `c_sundials` | `sundials_fftw` | 19 | 18 | 0 | 0 | 0 | 1 | 0 |
| `c-sundials_ark548_klu` | `c_sundials` | `sundials_klu` | 31 | 29 | 0 | 0 | 0 | 2 | 0 |
| `c-sundials_ark548_spgmr` | `c_sundials` | `sundials_spgmr` | 15 | 12 | 0 | 2 | 0 | 1 | 0 |
| `diffrax-kencarp3` | `python_diffrax` | `diffrax_verychord` | 12 | 5 | 0 | 7 | 0 | 0 | 0 |
| `diffrax-kencarp3-fft` | `python_diffrax` | `diffrax_rfft_diag` | 16 | 16 | 0 | 0 | 0 | 0 | 0 |
| `diffrax-kencarp4` | `python_diffrax` | `diffrax_verychord` | 12 | 4 | 0 | 8 | 0 | 0 | 0 |
| `diffrax-kencarp4-fft` | `python_diffrax` | `diffrax_rfft_diag` | 16 | 16 | 0 | 0 | 0 | 0 | 0 |
| `diffrax-kencarp5` | `python_diffrax` | `diffrax_verychord` | 12 | 4 | 0 | 8 | 0 | 0 | 0 |
| `diffrax-kencarp5-fft` | `python_diffrax` | `diffrax_rfft_diag` | 16 | 15 | 0 | 0 | 0 | 1 | 0 |
| `diffrax-sil3` | `python_diffrax` | `diffrax_verychord` | 12 | 2 | 0 | 10 | 0 | 0 | 0 |
| `diffrax-sil3-fft` | `python_diffrax` | `diffrax_rfft_diag` | 16 | 13 | 0 | 0 | 0 | 3 | 0 |
| `fortran-farkode-ark324-fftw` | `fortran_imex` | `farkode_fftw` | 19 | 19 | 0 | 0 | 0 | 0 | 0 |
| `fortran-farkode-ark436-fftw` | `fortran_imex` | `farkode_fftw` | 19 | 18 | 0 | 0 | 0 | 1 | 0 |
| `fortran-farkode-ark436-klu` | `fortran_imex` | `farkode_klu` | 31 | 30 | 0 | 0 | 0 | 1 | 0 |
| `fortran-farkode-ark436-spgmr` | `fortran_imex` | `farkode_spgmr` | 15 | 14 | 0 | 1 | 0 | 0 | 0 |
| `fortran-farkode-ark548-fftw` | `fortran_imex` | `farkode_fftw` | 19 | 18 | 0 | 0 | 0 | 1 | 0 |
| `fortran-farkode-ark548-klu` | `fortran_imex` | `farkode_klu` | 31 | 29 | 0 | 0 | 0 | 2 | 0 |
| `fortran-farkode-ark548-spgmr` | `fortran_imex` | `farkode_spgmr` | 15 | 12 | 0 | 2 | 0 | 1 | 0 |
| `fortran-hairer-rodas` | `fortran_imex` | `hairer_rodas` | 12 | 12 | 0 | 0 | 0 | 0 | 0 |
| `fortran-irkc` | `fortran_imex` | `irkc_chebyshev` | 19 | 3 | 0 | 16 | 0 | 0 | 0 |
| `fortran-pirock` | `fortran_imex` | `pirock_chebyshev` | 31 | 13 | 0 | 18 | 0 | 0 | 0 |
| `julia-imexssp222-fft` | `julia_sciml` | `fft` | 16 | 12 | 0 | 0 | 0 | 4 | 0 |
| `julia-imexssp222-sparse` | `julia_sciml` | `sparse` | 31 | 14 | 0 | 11 | 0 | 6 | 0 |
| `julia-imexssp3433-fft` | `julia_sciml` | `fft` | 16 | 16 | 0 | 0 | 0 | 0 | 0 |
| `julia-imexssp3433-sparse` | `julia_sciml` | `sparse` | 31 | 21 | 0 | 6 | 0 | 4 | 0 |
| `julia-kencarp3-fft` | `julia_sciml` | `fft` | 16 | 11 | 0 | 0 | 0 | 5 | 0 |
| `julia-kencarp3-sparse` | `julia_sciml` | `sparse` | 31 | 15 | 0 | 0 | 0 | 16 | 0 |
| `julia-kencarp4-fft` | `julia_sciml` | `fft` | 16 | 13 | 0 | 0 | 0 | 3 | 0 |
| `julia-kencarp4-sparse` | `julia_sciml` | `sparse` | 31 | 18 | 0 | 0 | 0 | 13 | 0 |
| `julia-kencarp47-fft` | `julia_sciml` | `fft` | 16 | 10 | 0 | 0 | 0 | 6 | 0 |
| `julia-kencarp47-sparse` | `julia_sciml` | `sparse` | 31 | 15 | 0 | 0 | 0 | 16 | 0 |
| `julia-kencarp5-fft` | `julia_sciml` | `fft` | 16 | 13 | 0 | 0 | 0 | 3 | 0 |
| `julia-kencarp5-sparse` | `julia_sciml` | `sparse` | 31 | 15 | 0 | 0 | 0 | 16 | 0 |
| `julia-sbdf2-fft` | `julia_sciml` | `fft` | 16 | 11 | 0 | 0 | 0 | 5 | 0 |
| `julia-sbdf2-sparse` | `julia_sciml` | `sparse` | 31 | 13 | 0 | 13 | 0 | 5 | 0 |
| `julia-sbdf3-fft` | `julia_sciml` | `fft` | 16 | 11 | 0 | 0 | 0 | 5 | 0 |
| `julia-sbdf3-sparse` | `julia_sciml` | `sparse` | 31 | 14 | 0 | 12 | 0 | 5 | 0 |
| `julia-sbdf4-fft` | `julia_sciml` | `fft` | 16 | 11 | 0 | 0 | 0 | 5 | 0 |
| `julia-sbdf4-sparse` | `julia_sciml` | `sparse` | 31 | 14 | 0 | 12 | 0 | 5 | 0 |
| `rust_peer_ark324l2sa` | `rust_vigilode` | `rust_primary` | 31 | 30 | 0 | 0 | 0 | 1 | 0 |
| `rust_peer_ark548l2sa` | `rust_vigilode` | `rust_primary` | 31 | 21 | 0 | 0 | 0 | 10 | 0 |
| `rust_peer_ars443` | `rust_vigilode` | `rust_primary` | 31 | 31 | 0 | 0 | 0 | 0 | 0 |
| `rust_peer_bpr353` | `rust_vigilode` | `rust_primary` | 31 | 31 | 0 | 0 | 0 | 0 | 0 |
| `rust_peer_imex_ssp3_433` | `rust_vigilode` | `rust_primary` | 31 | 28 | 0 | 0 | 0 | 3 | 0 |
| `rust_peer_sbdf2` | `rust_vigilode` | `rust_primary` | 31 | 23 | 0 | 0 | 0 | 8 | 0 |
| `rust_peer_sbdf3` | `rust_vigilode` | `rust_primary` | 31 | 30 | 0 | 0 | 0 | 1 | 0 |
| `scipy-bdf-sparse` | `python_scipy` | `scipy_sparse` | 31 | 28 | 0 | 0 | 0 | 3 | 0 |
| `scipy-radau-sparse` | `python_scipy` | `scipy_sparse` | 31 | 31 | 0 | 0 | 0 | 0 | 0 |
| `vigilode_mf_krylov_current_w_v2` | `rust_vigilode` | `rust_krylov` | 15 | 10 | 0 | 0 | 0 | 5 | 0 |
| `vigilode_mf_krylov_no_recycling` | `rust_vigilode` | `rust_krylov` | 15 | 10 | 0 | 0 | 0 | 5 | 0 |
| `vigilode_ros_imex_ark43` | `rust_vigilode` | `rust_primary` | 31 | 28 | 0 | 0 | 0 | 3 | 0 |
| `vigilode_ros_imex_ark43_dc` | `rust_vigilode` | `rust_primary` | 31 | 28 | 0 | 0 | 0 | 3 | 0 |

---

## 4. 교차 모델 독립 적대적 감사 이력 및 산출물 SHA256 인덱스

모든 벤치마크 라운드는 `Claude Opus 5.5 High`와 독립 읽기 전용 `Pro` 서브에이전트의 이중 적대적 감사를 거쳐 단 1회 집중 수정 패스로 검증되었습니다:

1. **Round 1 — 내부 통합 IMEX-FRG 스위트 (`imex_frg_20261202/`)**: `G0-8 <= 1.20` 비완화 게이트 표기, `frg_composite_fastlane` 콜드 핫 루프 무할당 달성(`0` allocs), 비격자 밀집 출력 검증 추가 ([`adversarial_audit_opus.json`](imex_frg_20261202/adversarial_audit_opus.json), [`adversarial_audit_pro.json`](imex_frg_20261202/adversarial_audit_pro.json)).
2. **Round 2 — 4개 생태계 적대적 벤치마크 (`imex_adversarial_20261203/` v1)**: Julia `KenCarp*` `NLNewton(always_new=true)` 재측정, Julia 양대조군 `Ref{Any}` 이스케이프 복원(`192 B`), 백엔드 계층 분리, 통약 가능 `Explicit N` / `Total L+N` 카운터 도입 ([`adversarial_audit_opus.json`](imex_adversarial_20261203/adversarial_audit_opus.json), [`adversarial_audit_pro.json`](imex_adversarial_20261203/adversarial_audit_pro.json)).
3. **Round 3 — 5번째 Fortran 생태계 통합 (`imex_adversarial_20261203/` v2)**: `PIROCK` `IWORK(3)=0` 연속 제어기 복원 및 비연속 슬라이스 제거(`0 calls / 0 B` 달성), `gfortran -fstack-arrays` 적용(`IRKC` 힙 할당 `>55%` 절감), 비대칭 `ADV-4`의 `IRKC` 제외, 64비트 직접 `FD`/`FA` 카운터, `FARKStepSetStopTime(tf)`, `Hairer RODAS` 2체제 분리 보고 ([`adversarial_audit_fortran_opus.json`](imex_adversarial_20261203/adversarial_audit_fortran_opus.json), [`adversarial_audit_fortran_pro.json`](imex_adversarial_20261203/adversarial_audit_fortran_pro.json), [`AUDIT_FIX_LOG.json`](imex_adversarial_20261203/AUDIT_FIX_LOG.json)).

### 핵심 산출물 SHA256 체크섬

| 산출물 경로 | SHA256 |
| :--- | :--- |
| [`imex_frg_20261202/SUMMARY.json`](imex_frg_20261202/SUMMARY.json) | `bc98013d6396d082d10c9f52671d2279a3e0de41f59c42563213075b7b2994e9` |
| [`imex_frg_20261202/REPORT.md`](imex_frg_20261202/REPORT.md) | `e622655fa714bd9f08f38b8604221a0970d57cd6b3c0e2b3547b7372cb48f2a6` |
| [`imex_adversarial_20261203/ENVIRONMENT_LOCK.json`](imex_adversarial_20261203/ENVIRONMENT_LOCK.json) | `f50ecd9120ad5e66e48408b176a1c87b734bedf0ccce49abd9cb56b166d07926` |
| [`imex_adversarial_20261203/SUMMARY.json`](imex_adversarial_20261203/SUMMARY.json) | `dc85bf62ed0187a797f6f2514c4c09d46b50fa73c6478e3e0875f621fe19445b` |
| [`imex_adversarial_20261203/REPORT.md`](imex_adversarial_20261203/REPORT.md) | `85e80315476b1d0e5b89d5172824f301e66882ca9d44d4590e4f7dadaa747a29` |
| [`imex_adversarial_20261203/AUDIT_FIX_LOG.json`](imex_adversarial_20261203/AUDIT_FIX_LOG.json) | `5401b5cd5ae26150c50af6bec819c77a858206434674cd8e496c131b4f2a8c4f` |
| [`imex_adversarial_20261203/rust_results.json`](imex_adversarial_20261203/rust_results.json) | `9465226634201640ac6123e9a7087469284a6846e2605cdd9a76c638d8969105` |
| [`imex_adversarial_20261203/c_sundials_results.json`](imex_adversarial_20261203/c_sundials_results.json) | `72126d5138ee6c9664d975b6e878d73935b547927080b3daa6d87650e12ae3c3` |
| [`imex_adversarial_20261203/fortran_results.json`](imex_adversarial_20261203/fortran_results.json) | `8c2c332f4abaa797fdeed92224028bd6d90b8ac41c15b5707367cd66fa14f47b` |
| [`imex_adversarial_20261203/fortran_alloc_audit.json`](imex_adversarial_20261203/fortran_alloc_audit.json) | `65d269bb2e475dcac7c17916a12426521ec5170fe906ab8e66c4b5404c16832c` |
| [`imex_adversarial_20261203/julia_results.json`](imex_adversarial_20261203/julia_results.json) | `62caa2683cea4bfed93502488e5f411ff785a0928e7d733541fcdcd275022258` |
| [`imex_adversarial_20261203/python_results.json`](imex_adversarial_20261203/python_results.json) | `89c6613e7805c07a0b10cf47901111789250aee58c1175591b7029bae13a0d72` |
