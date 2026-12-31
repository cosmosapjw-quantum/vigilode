# G1 · 시간 의존 Bianchi I 다중극 결합·감쇠 폐쇄 상계 일반화

- 판정: `PASS_SCOPED`
- 변경: `crates/rodas5p-integrators/examples/physics_s25/g1_bianchi_damped_closure.rs`, `main.rs`, `f1_integration_gate.rs`, `research/vigilode_physics/s25/formal/s25_upgraded_theorems.lean`

## 핵심 정리 및 증명 근거
1. **전단 대칭부 정확 항등식 (`MathHarness 3.2.2` + `Wolfram/xAct` + `Lean 4.36.0`)**
   - `M1a` (`C22edd4ec02`): `PROVED_EXACT_CERTIFICATE` (`identity`), `defined_where: ["(2 * l + 1) * (2 * l + 3) != 0", "(2 * l - 1) * (2 * l + 1) != 0"]`
   - `M1b` (`C154b0f8ae0`): `PROVED_EXACT_CERTIFICATE` (`identity`), `defined_where: ["(2 * l + 1) * (2 * l + 3) != 0", "(2 * l - 1) * (2 * l + 1) != 0"]`
   - `M1c` (`Cb00ab214b1`): `PROVED_FORMAL_KERNEL` (`mh_b00ab214b16055bc`, Lean 4.36.0)
   - `M1c_pos` (`C78ec2aa55c`): `PROVED_EXACT_CERTIFICATE` (`sos_deep`)
   - `s25_upgraded_theorems.lean`: `bianchi_shear_diag_s0_cleared`, `bianchi_shear_diag_s2_cleared`, `metzler_two_block_monotone` (표준 공리만 사용, `sorry` 0건).
   - `WolframBatch` (`xTensor`, `xCoba`): `dlnE`, `dmu` 지오데식 잔차 `0`, 대칭 전단 행렬 vs $-\frac{5}{2}P_2(\mu)$ 잔차 `{{0,0},{2,0}}` (CAS 근거).
2. **2-블록 감쇠 Metzler 상계 ($\mathcal{H}_{\le 2} \oplus \mathcal{H}_{\ge 3}$)**
   - $\mathcal{H}_{\ge 3}$에서 Thomson 충돌은 엄밀히 $-\nu(t) I_{\ge 3}$이므로 $\mu_{\ge 3}(t) = \mu_\infty(\sigma_\parallel(t)) - \nu(t)$.
   - 결합 노름: $\kappa_{2\leftarrow 3}(t) = \sqrt{\frac{9}{35}k_{\mathrm{phys}}^2 + \frac{36}{245}\sigma_\parallel^2}$, $\kappa_{3\leftarrow 2}(t) = \max_{s\in\{0,2\}} \|M_{3\leftarrow 2,s}(t)\|_2$.
   - 닫힌형 $2\times 2$ 행렬지수 $\exp(h M_{\mathrm{damp}})$로 강성 $\nu(t)$에서도 무조건 안정·비음수이며, `zero_shear_timedep_nu`는 $(L+2)$-shell 비음수 전이 행렬지수(`timedep_tridiag_metzler_bound`)로 S24의 상수-$\nu$ 한계를 일반화함.
3. **실행 중 발견·수정 사항**
   - 초기 `psi_c` 거친 수반 점검 루프가 역순(`n_steps -> 0`)이 아닌 순방향으로 진행되고 전체 행렬 노름에 `max_stiff * t_end`를 곱하던 과도 보수성·버그를 수정하여, 역순 `psi_c`로 페어링 적분 `g_norms` 및 꼬리 블록 차분만 마진에 반영함.
   - `metzler_2x2_exp` 테스트에서 결합 항이 있으면 정상상태 tight-coupling 잔류량 $\frac{bc}{(a-d)^2} e^{ah} \approx 2.96\times 10^{-6}$이 나타남을 확인하고, 순수 감쇠(`k=sigma=0`, `< 1e-18`)와 결합 강성(`k=1, sigma=0.5, nu=500`)을 분리 검증함.

## 독립 기준 검증 (`scipy.linalg.expm`, `L_ref = 40` vs `L = 8`, `n_seg = 160`)
| case | true_err | undamped_B4_ref | damped_T1 | damped_T2 | T1 개선배 | T2 개선배 | sound |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | :---: |
| `osc_shear_nu0` | `4.584e-06` | `5.502e-2` | `1.150e-2` | `7.871e-6` | `4.78×` | `6,991×` | `True` |
| `osc_shear_nu2` | `4.230e-07` | `2.610e-2` | `2.136e-3` | `7.750e-7` | `12.22×` | `33,675×` | `True` |
| `osc_shear_nu10` | `5.497e-10` | `2.254e-3` | `4.563e-5` | `7.240e-10` | `49.40×` | `3,112,708×` | `True` |
| `osc_shear_nu25` | `2.378e-12` | `1.784e-4` | `1.495e-6` | `3.628e-12` | `119.34×` | `49,184,922×` | `True` |
| `step_switch_nu_shear` | `8.832e-09` | `1.431e-1` | `3.996e-3` | `7.957e-8` | `35.82×` | `1,798,989×` | `True` |
| `zero_shear_timedep_nu` | `0.000e+00` | `1.169e-7` | `1.106e-10` | `1.000e-12` | `1,056×` | `116,861×` | `True` |

## 유효범위 및 한계
- 비기울어진 축대칭 Bianchi I, 볼로메트릭 적분 경계항 소거, `top_adj >= top + 6`, `InitialTail::{KnownZero, Bounded(eta)}` 범위에서만 인증하며 `Unknown` 및 미패딩 수반은 명시적으로 거부한다.
- 기울어진(tilted) Bianchi, 비축대칭 전단, 주파수 의존 Compton 산란은 범위 밖이다.
