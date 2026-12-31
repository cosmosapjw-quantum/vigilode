# G2 · 구면 비음수성·고차 정확도·가중 질량 보존 동시 달성 (`SphereFctSspRk104`)

- 판정: `PASS_SCOPED`
- 변경: `crates/rodas5p-integrators/examples/physics_s25/g2_sphere_fct_rk4.rs`, `main.rs`, `f1_integration_gate.rs`

## 핵심 정리 및 증명 근거
- **불가능성 장벽 (`M2a`, `C215340cb4c`)**: `PROVED_FORMAL_KERNEL` (Lean 4.36.0 `mh_215340cb4c5c3202`). 모든 정수 `j`에 대해 `j^4 >= j^2`이므로 고정 선형 국소 비음수 생성자는 $M_4 \ge 2 D h^2 > 0$을 피할 수 없다. 따라서 비선형 플럭스 제한이 수학적으로 필수적이다.
- **보존·비음수성 (`M2b`, `C57356e8fd3`)**: `PROVED_FORMAL_KERNEL` (Lean 4.36.0 `mh_57356e8fd345a6b3`). 면별 반대부호 쌍대 질량 이동으로 $\sum_c A_c u_c$를 정확히 보존하고(클리핑·전역 재정규화 0), donor outflow 제한(`alpha * p_out <= m_low`)과 볼록 SSP 결합으로 비음수성을 전 단계에서 유지한다.
- **4차 볼록 시간 적분 (`SSP-RK(10,4)`, Ketcheson 2008)**: Lean `ssp_rk104_weights_convex`, `ssp_rk104_butcher_trees_order4_exact`(공리 0건) 및 `Wolfram W2` 8개 Butcher 나무 방정식 정확 일치. 유효 매크로 스텝 한계 `dt <= 6 * cfl_safety * dt_pos`로 `SSP-RK2/RK3` 대비 스텝 수를 크게 줄이면서 시간 4차 정확도를 확보한다.
- **2-pass 반복 Zalesak 제한기**: 매끄러운 양의 영역에서는 1차 패스 `alpha == 1`로 `FV4`와 완전히 일치(`limiter_active_ratio = 0.0`)하며, 충격 전면에서는 2차 패스가 잔여 반확산 플럭스를 추가 복원한다(`polar_shock` `nt=64`에서 `36,182,050`회).

## 검증 결과
1. **시간 차수 분리 (`nt=12, np=24, T=0.12`, 고정 격자)**
   - `ssp_rk2` (`23→45→89→177` 스텝): `1.716e-7 → 4.311e-8 → 1.081e-8 → 2.707e-9` (차수 약 `2.00`)
   - `ssp_rk3` (`23→45→89→177` 스텝): `4.289e-9 → 5.442e-10 → 6.857e-11 → 8.668e-12` (차수 약 `2.98`)
   - `ssp_rk104` (`4→8→15→30` 스텝): `7.852e-9 → 4.338e-10 → 3.302e-11 → 1.933e-12` (차수 약 `4.09`)
2. **시공간 동시 수렴 및 6개 장군 (`T = 0.02`, `nt in {16, 32, 64}`, 총 18행)**
   - 전 행 `min_val >= 0.0`, `|mass_drift| <= 7.674e-13`.
   - 평활 양의 장(`constant`, `smooth_pos`, `rotated_smooth`) 전 행 `limiter_active_ratio == 0.0`.
   - 내부 `[pi/6, 5pi/6]` `32→64` `L_inf` 수렴차수: `smooth_pos` `4.37`, `rotated_smooth` `3.99` (`16→32`는 `4.04`). `smooth_pos`의 `16→32`가 `3.15`인 이유는 `nt=16`에서 2차 극 경계 2링(`0.393 rad`)이 `pi/6 = 0.524 rad`에 인접하기 때문이다.

## 유효범위 및 한계
- 극 링 2개(`i = 0, 1, nt-2, nt-1`)는 `SphereLaplacian4Fv` 자체의 2차 경계 축퇴 때문에 전역 `L_inf`가 `O(h^2)`로 남는다(극 부근 4차 정확도는 미해결 범위).
- `dt > dt_pos` 단일 오일러 스텝과 음수 초기 상태는 명시적으로 거부된다.
