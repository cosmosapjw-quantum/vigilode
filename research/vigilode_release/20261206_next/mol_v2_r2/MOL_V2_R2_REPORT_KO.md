# Decision 1 (`OPT_IN_R2_SBP_FV4`) 구현 및 정량 검증 보고서

- **단위**: `VIGILODE-REL-NEXT-20261206` (Owner Decision 1: `HANDOFF_PROMPT_KO.txt` MOL Option A)
- **패키지 / 릴리즈 자세**: `0.3.0-exp.2` / 공식 릴리즈 및 기본 해법 승격 **`HOLD`** (`original_G0_achieved: false`)
- **비파괴 경계**: 기존 `r=1` 연산자(`cartesian.rs`, `reaction.rs`, `sphere.rs`, `advection.rs`, `line.rs`), `c1_secondary`, frozen MOL 계약 테스트(`mol_*_contracts.rs`), 기존 threshold, 그리고 `crates/rodas5p-integrators/src/lib.rs`는 바이트 단위로 무변경 보존됨(`verify_immutable_pins.py`: `52/52` 일치).

---

## 1. 구현 범위 및 수학적 구조

신규 opt-in 모듈 `rodas5p_integrators::mol::v2_r2` (및 `vigilode::spatial::mol::v2_r2` 재노출, `SpatialOrder::Fourth` 추가)에 아래 구성을 구현했다 (`crates/rodas5p-integrators/src/mol/v2_r2/`).

1. **Cartesian SBP24 연산자 (`cartesian_sbp.rs`, `reaction_sbp.rs`)**:
   - `CartesianLaplacian4Sbp` 및 반응-확산 연산자 4종(`GrayScott4Sbp`, `Brusselator4Sbp`, `AllenCahn4Sbp`, `SineGordon4Sbp`).
   - `Periodic` / `NeumannZero`: 균일 가중치 $w_i = h$, 정확한 정수 행렬 다항식 $L = \frac{D}{12 h^2}(12 M - M^2)$ (`stencil_radius = 2`).
   - `DirichletZero` ($N \ge 4$): 대각 SBP 가중치 $w_{\mathrm{rel}} = [\frac{25}{24}, \frac{23}{24}, 1, \dots, 1, \frac{23}{24}, \frac{25}{24}]$ 와 대칭 음반정치 강성 행렬 $S$ (`S[0,0]=-55`, `S[0,1]=S[1,0]=20`, `S[1,1]=-31`, 그리고 band-2 결합 `S[0,2]=S[2,0]=-1` 보존).
   - **Dirichlet $N < 4$ 처리**: 기본값 `DirichletSmallGridPolicy::RefuseUnsupported`는 명시적 `CoreError::InvalidInput` 거부; 명시적 opt-in `FallbackUniformWPoly` 선택 시 `AxisDiscretizationIdentity::FallbackDirichletUniformWPolyNlt4` 및 `OperatorStructure::order() == SpatialOrder::Second`로 실제 방법 identity를 투명하게 공개.
   - **Difference-form 핫루프 커널**: 모든 내부/경계 행을 `wall_coeff * u0 + sum c_q * (u_q - u0)` (내부 SIMD 루프 `cm1*((um1-u0)+(up1-u0)) + cm2*((um2-u0)+(up2-u0))`)로 평가해 상수장 exact `0.0`, 19–21비트 DC 소거 오차 제거, 곱셈 5회→2회 절감, `Serial`↔`RayonParallel` 비트 동일성을 동시에 달성.
2. **Sphere FV4 연산자 (`sphere_fv4.rs`)**:
   - `SphereLaplacian4Fv`: 정확한 구면 링 면적 $A_i = R^2 \Delta\phi (\cos\theta_{i-1/2} - \cos\theta_{i+1/2})$, 대칭 쌍전도도 $(c_1, c_2)$ 차분 형태 평가(`apply_into`/`jvp_into` 상수장 exact `0.0`, `Serial`↔`RayonParallel` 비트 동일), `transition_ring_metadata()`로 극/전이 링 메타데이터 공개.
3. **구조 기반 NSD 인증기 (`certify_nsd.rs`)**:
   - 기존 Gershgorin 기반 `certify_weighted_self_adjoint`가 `r=2` 광역 스텐실(양수 `i±2` 계수 부호)을 거부함을 재확인하고, 구조 기반 인증기 3종을 신설:
     - `certify_weighted_self_adjoint_nsd`: CSC 대칭성(`<= 64 * EPSILON`) + shifted `LDL^T` (`K(sigma) = -S + sigma H`, banded/dense 자동 분기, `Indefinite` 부정 대조군 명시 거부).
     - `certify_separable_axis_nsd`: $O(\sum_a N_a)$ 분리축 Kronecker 합 인증.
     - `certify_pair_conductance_nsd` / `certify_sphere_fv4_nsd`: $O(N_\theta)$ 쌍전도도 제곱합(SOS) 대수 증명.
4. **선형 전처리기 및 $W$-가중 CG (`preconditioners.rs`, `weighted_cg.rs`)**:
   - **부정부호 삼중대각 truncation 절대 배제**: `shift < D / (6 h^2)`에서 부정부호가 발생하는 naive tridiagonal truncation은 구현·사용하지 않고 테스트에서 반례로 대조.
   - `LinePentadiagonalPreconditioner`: 비주기 band-2 LU, 주기 $m \ge 5$ exact `(m-2)+2` 블록 Schur 보수, 주기 $m \le 4$ stack `[f64; 16]` pivoted LU.
   - `LineLowOrderSpdPreconditioner`: 보존적 $r=1$ 삼중대각 $M_1(s) = s I - H^{-1} S_{r=1,\text{axis}}$ (+ 타축 $r=1$ 대각); 모든 $s > 0$에서 $H$-SPD 및 1D 균일 스펙트럼 동치 $\kappa \le 4/3$ 수학적 보증.
   - `LinePentadiagonalStagePreconditioner` / `LineLowOrderSpdStagePreconditioner`: `Rodas5pMfFastWorkspace::set_stage_preconditioner`에 핫루프 0-할당으로 직접 연결.
   - `WeightedCgWorkspace`: 재사용 0-할당 $W$-가중 CG/PCG (`<z,r>_W > 0`, `<p,Ap>_W > 0` 검사 + 종료 시 진잔차 재계산).

---

## 2. Native 계약 테스트 결과 (`mol_v2_r2_contracts`, 9/9 PASS)

실행 로그: `research/vigilode_release/20261206_next/mol_v2_r2/logs/mol_v2_r2_contracts.{receipt.json,stdout.log}` (`exit_code = 0`, `18.30s`, `9 passed; 0 failed; 0 ignored`).

| 계약 항목 | 결과 | 핵심 측정치 |
|---|---|---|
| `c1_v2_cartesian_sbp` (11개 1D/2D/3D 케이스) | **11/11 PASS** | 최소 수렴 차수 **`2.513`** (`> 1.9` 기준 통과); 1D P `3.996`, 1D N `3.999`, 1D D(SBP24) `2.957`, 2D P/P `3.984`, 2D N/N `3.996`, 2D D/D `2.888`, 3D P/N/D 이방성 `2.561` |
| `c7_v2_reaction_sbp` (5개 반응-확산 케이스) | **5/5 PASS** | 최소 수렴 차수 **`2.496`** (`> 1.9`); 2D GrayScott `3.972`, Brusselator `3.980`, AllenCahn `3.981`, SineGordon `3.978`, 3D GrayScott `3.564` |
| `c2_v2_sphere_fv4` (5개 구면조화 + 극점 + 시간적분) | **PASS** | 중위도 band 차수 `3.899–4.000` (`Y10..Y22` 5/5); 극점 `Y10/Y20/Y22 ~ 1.999`, `Y11/Y21 ~ 0.998`; `t in [0, 0.2]` 질량 보존 오차 `1.41e-16` |
| `c3_c4_c5_c6` (보존·JVP·CSC·FD·패턴·NSD 인증/거부) | **PASS** | `JVP == apply` 비트 일치, CSC 오차 `<= 1e-12`, NSD 인증기 전수 통과, `Indefinite` 대조군 및 구 Gershgorin 인증기 거부 확인 |
| `dirichlet_small_grid_n_lt_4` | **PASS** | 기본 거부(`RefuseUnsupported`) + `FallbackUniformWPoly` 시 `SpatialOrder::Second` 및 `FallbackDirichletUniformWPolyNlt4` 공개 확인 |
| `line_pentadiagonal_and_low_order_spd_preconditioners` | **PASS** | 1D 주기/비주기 `m in {2,3,4,5,16,64}` exact 역연산, `s=1` 삼중대각 truncation 부정부호 반례 vs `LineLowOrderSpd` 양정치성 및 `rtol=1e-13` W-PCG 수렴 확인 |
| `serial_and_rayon_parallel_are_bitwise_identical` | **PASS** | 1D/2D/3D Cartesian, 다종 반응-확산, Sphere 전수 `to_bits()` 완전 일치 |
| `hot_loop_zero_heap_allocations` | **PASS** | `CountingAllocator` 기준 핫루프 힙 할당 **`0` requests / `0` bytes** |
| `actual_ode_time_integrator_consumers` | **PASS** | `Rodas5pMfFastWorkspace` 실소비자 3종(`CartesianLaplacian4Sbp`, `GrayScott4Sbp`, `SphereLaplacian4Fv`) 모두 전처리기 적용 시 GMRES 반복·JVP 감소 및 해 일치(`1.7e-15..3.7e-12`) |

### Sphere 전이 링 전역 가중 $L^2$ 정확도 및 물리적 영향 정량 평가

`c2_v2_sphere_fv4` 및 `SAME_ERROR_COST_RESULT.json`에서 전이 링(`ring in {1, 2, nt-3, nt-2}`)의 영향을 정량 분리했다:
- **정적 연산자 오차**: 중위도 band에서는 5개 구면조화함수 모두 **3.90–4.00차** 수렴을 달성했으나, 전역 가중 $L^2$ 노름에서는 `Y10`/`Y20`/`Y22`가 **`0.987–0.998`차**(1차), `Y11`/`Y21`이 **`1.995–1.999`차**(2차)로, 전이 링의 $O(1)$ 국소 절단오차가 면적 $O(\Delta\theta^2)$에 적분되어 전역 가중 $L^2$ 1차($O(\Delta\theta)$) 오차로 나타남이 확인된다.
- **물리적 시간적분(`t in [0, 0.2]`, `Rodas5pMfFastWorkspace`, `16x32 -> 32x64`)**:
  - 질량 보존 오차: `2.83e-16 -> 1.41e-16` (기계정밀도 보존).
  - 중위도 band $L^2$ 오차: `4.087e-5 -> 1.677e-6` (**`24.4x` 감소**, 4차 이상 효과).
  - 주 모드 감쇠율 상대 오차(`max_modal_decay_rel_error`): `1.468e-3 -> 3.210e-4` (**`4.57x` 감소**, >2차).
  - 극+전이 링 국소 $L^2$ 오차: `8.028e-4 -> 4.231e-4` (**`1.90x` 감소**, ~1차).
- **결론**: `SphereLaplacian4Fv`는 중위도 물리 정확도와 질량 보존에서 강력한 이점을 제공하지만, 극/전이 링 전역 $L^2$ 1차 저하는 실제로 존재하며 `r1` 대비 전역 $L^2$ 동일오차에서 항상 우세하지 않다(아래 §3 참조). 해당 전이 링 보정은 후속 독립 연구 과제로 유지한다.

---

## 3. 동일 PDE 오차 전체 비용 벤치마크 (`--profile measurement`, `RAYON_NUM_THREADS=6`)

원시 데이터: `research/vigilode_release/20261206_next/mol_v2_r2/SAME_ERROR_COST_RESULT.json` (`reps = 3`, 중앙값 기준, 단독 타이밍 소유자 실행).

### 3.1 2D Helmholtz (`[Periodic, DirichletZero]`, W-PCG)
| 기법 | 격자 (DOFs) | PDE 상대 $L_\infty$ 오차 | W-PCG 반복 | 중앙 Wall-Clock (ms) |
|---|---:|---:|---:|---:|
| `r1` `CartesianLaplacian` + `LineTridiagonal` | `128×128` (`16384`) | `2.095e-4` | `376` | `79.687` |
| `r2` `CartesianLaplacian4Sbp` + `LineLowOrderSpd` | `32×32` (`1024`) | **`5.939e-5`** (`3.53x` 정밀) | `107` | **`1.097`** |
| `r2` `CartesianLaplacian4Sbp` + `LineLowOrderSpd` | `64×64` (`4096`) | `8.265e-6` | `213` | `8.340` |

- **동일 오차 비교**: `r2 32×32`가 `r1 128×128`보다 **오차 `3.53x` 감소**, **DOF `16.0x` 절감**, **전체 wall-clock `72.66x` 단축**.

### 3.2 2D 이방성 열방정식 시간적분 (`Rodas5pMfFastWorkspace`, $D=[1.0, 0.05]$, $t \in [0, 0.05]$)
| Arm | 격자 (DOFs) | 상대 $L^2$ 오차 | Linear Iters / JVPs | 중앙 Wall-Clock (ms) |
|---|---:|---:|---:|---:|
| `r1_64x64_unpreconditioned` | `64×64` (`4096`) | `1.591e-3` | `1379 / 1837` | `99.398` |
| `r1_64x64_line_tridiagonal` | `64×64` (`4096`) | `1.591e-3` | `1469 / 1901` | `160.256` |
| `r2_24x24_pentadiagonal` | `24×24` (`576`) | **`1.064e-4`** (`15.0x` 정밀) | `1056 / 1488` | **`13.941`** |
| `r2_24x24_low_order_spd` | `24×24` (`576`) | **`1.064e-4`** | `1034 / 1466` | **`13.989`** |
| `r2_64x64_unpreconditioned` | `64×64` (`4096`) | `3.494e-6` | `2177 / 2686` | `119.166` |
| `r2_64x64_low_order_spd` | `64×64` (`4096`) | `3.494e-6` | `1621 / 2053` | `146.454` |
| `r2_64x64_pentadiagonal` | `64×64` (`4096`) | `3.494e-6` | `1658 / 2090` | `146.001` |

- **동일 오차 비교**: `r2 24×24`가 `r1 64×64`보다 **오차 `15.0x` 감소**, **DOF `7.11x` 절감**, **wall-clock `7.13x` 단축**(unpreconditioned 대비; `line_tridiagonal` 대비 `11.50x`).
- **불리한/혼재 조건 보존**: 동일 `64×64` 격자에서는 line 전처리기가 GMRES 반복/JVP를 `25.5%` 줄였으나(`2177 -> 1621`), `4096` DOF의 difference-form JVP가 매우 빠르기 때문에 전처리기 호출 오버헤드로 wall-clock은 `119.2 ms -> 146.0 ms`로 증가했다.

### 3.3 구면 열방정식 시간적분 (`Rodas5pMfFastWorkspace`, $R=2.0$, $D=0.5$, $t \in [0, 0.15]$)
| Arm | 격자 (DOFs) | Band $L_\infty$ 오차 | Global $L^2$ 오차 | Linear Iters / JVPs | 중앙 Wall-Clock (ms) |
|---|---:|---:|---:|---:|---:|
| `r1_sphere_32x64_line_tridiag` | `32×64` (`2048`) | `7.477e-5` | `7.092e-5` | `305 / 416` | `14.526` |
| `r1_sphere_64x128_line_tridiag` | `64×128` (`8192`) | `1.874e-5` | `1.774e-5` | `443 / 570` | `83.131` |
| `r2_sphere_16x32_pentadiagonal` | `16×32` (`512`) | `8.474e-5` | `3.352e-4` | `255 / 365` | `2.781` |
| `r2_sphere_32x64_unpreconditioned` | `32×64` (`2048`) | `6.677e-6` | `9.623e-5` | `2809 / 3040` | `140.586` |
| `r2_sphere_32x64_low_order_spd` | `32×64` (`2048`) | **`6.677e-6`** | `9.623e-5` | **`397 / 525`** | **`18.451`** |
| `r2_sphere_32x64_pentadiagonal` | `32×64` (`2048`) | **`6.677e-6`** | `9.623e-5` | **`419 / 552`** | **`18.957`** |

- **구면 전처리기 효과**: 극 근처 경도선 강성이 큰 구면 문제에서 `LineLowOrderSpd`는 무전처리 대비 **wall-clock `7.62x` 단축**(`140.59 ms -> 18.45 ms`), `LinePentadiagonal`은 **`7.42x` 단축**(`18.96 ms`).
- **동일 오차 구분**: 중위도 Band $L_\infty$ 기준 `r2 32×64` (`6.68e-6`, `18.45 ms`)는 `r1 64×128` (`1.87e-5`, `83.13 ms`) 대비 **`4.51x` 빠르고 `2.81x` 정밀**하나, 전역 가중 $L^2$ 기준으로는 전이 링 1차 오차 때문에 `r2 32×64` (`9.62e-5`)가 `r1 32×64` (`7.09e-5`, `14.53 ms`)보다 크다.

### 3.4 핫루프 힙 할당 및 병렬화 (`RAYON_NUM_THREADS=6`)
- **핫루프 할당 감사**: `cartesian_plus_precond_plus_wcg`, `gray_scott_4sbp`, `sphere_fv4_plus_precond` 모두 **`0` requests / `0` bytes**.
- **Rayon 병렬 가속 (비트 동일성 `true`)**:
  - `CartesianLaplacian4Sbp 3D 48×48×48` (`110,592` DOFs): `5.595 ms -> 1.498 ms` (**`3.74x`**, `bitwise_identical: true`).
  - `SphereLaplacian4Fv 128×256` (`32,768` DOFs): `0.717 ms -> 0.411 ms` (**`1.75x`**, `bitwise_identical: true`).
