# `VIGILODE-AUTOSIM-EVOLUTION-v1.0` 수학적 유도 및 정확 증명서 (`THEORY_KO.md`)

본 문서는 **정확 대수 증명(`PROVED_EXACT_CERTIFICATE`)**과 **수치 검증(`IMPLEMENTATION_VERIFIED`)**을 엄격히 분리하여 기록합니다.

---

## 1. F01 (`G3–FRG Hybrid`) 잔차 바닥 원인 분석
`crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs` 및 `current_w_projection.rs`의 정적·실행 분석 결과:
1. `FrgCurrentWConfig`는 `frg_stage_threshold(stage_safety, eta_w)`로 선형 풀이 허용오차를 클램핑하고, 완화 조건(`min_projection_cosine = 0.1`, `max_basis_amplification = 1000`, `exact_exit = true`) 하에서 비직교 투영 기저가 증폭될 때 `osc_stiff @ 1e-8` 등에서 정밀도 바닥(`3.56e-10`)이 발생합니다.
2. 반면 `G3CurrentWConfig`는 `stage_safety` 클램핑 없이 표준 `gmres_rtol`로 수렴시켜 `osc_stiff @ 1e-8`에서 `1.14e-10`의 정밀도를 유지합니다.
3. **`F01G3FrgHybridConfig`**는 물리 기저 조건 제어(`min_projection_cosine = 0.25`, `max_basis_amplification = 128.0`, `stage_safety = 1e-4`, `exact_exit = false`, `poly_degree = 1`)와 결정론적 정밀 가드(`tight_g3_rtol_guard = 1e-7`)를 결합하여 `osc_stiff @ 1e-8`에서 `G3`와 동일한 `1.14e-10` 오차를 보존하면서도 `regular_stiff_n64`/`n128`/`nonnormal_n64`에서 `G3` 대비 `+14~16%` 빠른 벽시계 성능을 달성했습니다(`diagnostic_only`).

---

## 2. F02/F03 (`Kutta38-RosW43L`): 정확 이진유리수 4-단계 L-안정 W-방법 및 IMEX 유도

### 2.1 통합 단계 대수 (`F04 UnifiedRdiStageEngine`)
`F04`는 아래의 통합 분할 선형암시적 단계식을 구현합니다(`K_i`는 증분 단위, `W = M - h \gamma J_I`):
$$Y_i^E = y_n + \sum_{j<i} a_{ij}^E K_j, \qquad Y_i^I = y_n + \sum_{j<i} a_{ij}^I K_j$$
$$(M - h \gamma J_I) K_i = h \big(f_E(t_n + c_i^E h, Y_i^E) + f_I(t_n + c_i^I h, Y_i^I)\big) + h J_I \sum_{j<i} \Gamma_{ij} K_j + h^2 d_i f_t(t_n, y_n)$$
$$y_{n+1} = y_n + \sum_{i=1}^s b_i K_i, \qquad \hat{y}_{n+1} = y_n + \sum_{i=1}^s \hat{b}_i K_i$$

- **특수화 복원 (`IMPLEMENTATION_VERIFIED`)**: $\gamma = 0, J_I = 0, M = I, f_I = 0$에서 정확히 `DOPRI5` 7-단계 FSAL을 복원하며, `vigilode::Dopri5::solve`와 `< 1e-9` 일치합니다(`autosim_evolution_contracts::f02_f03_f04`).

### 2.2 정확 이진유리수 계수 (`PROVED_EXACT_CERTIFICATE`)
- $\gamma = \tfrac{1}{2}$, $c^E = c^I = [0, \tfrac{1}{3}, \tfrac{2}{3}, 1]$, $d = [\tfrac{1}{2}, -\tfrac{1}{2}, \tfrac{1}{2}, -\tfrac{1}{2}]$
- $b = [\tfrac{1}{8}, \tfrac{3}{8}, \tfrac{3}{8}, \tfrac{1}{8}]$, $\hat{b} = [0, \tfrac{1}{2}, \tfrac{1}{2}, 0]$
- $A^E = A^I = \begin{pmatrix} 0&0&0&0 \\ \tfrac{1}{3}&0&0&0 \\ -\tfrac{1}{3}&1&0&0 \\ 1&-1&1&0 \end{pmatrix}$ ($W=0$ 극한에서 고전 Kutta 3/8 RK4 — **4차 정확**)
- $\Gamma = \begin{pmatrix} 0&0&0&0 \\ -1&0&0&0 \\ \tfrac{3}{4}&-\tfrac{3}{4}&0&0 \\ \tfrac{3}{4}&\tfrac{1}{4}&-2&0 \end{pmatrix}$ ($\max|\Gamma_{ij}| = 2$, 모든 항목이 `binary64` 정확 표현 가능!)

### 2.3 정확 유리수 차수 증명 (`fractions.Fraction` 결손 `0/1`)
`tools/autosim_vigilode/autosim_vigilode/exact_screen.py`가 아래 전 조건의 결손이 정확히 `0/1`임을 증명했습니다:
1. 임의의 근사 행렬 $W$에 대한 **W-방법 3차 조건 8개 전부** ($\sum b_i = 1$, $b^T c = \tfrac{1}{2}$, $b^T \beta \mathbf{1} = \tfrac{1}{2}$, $b^T c^2 = \tfrac{1}{3}$, $b^T A c = \tfrac{1}{6}$, $b^T A \beta \mathbf{1} = \tfrac{1}{6}$, $b^T \beta c = \tfrac{1}{6}$, $b^T \beta^2 \mathbf{1} = \tfrac{1}{6}$).
2. 비자율 3차 조건 4개 ($b^T d = 0$, $b^T(c+d) = \tfrac{1}{2}$, $b^T A d = 0$, $b^T \beta d = 0$) 및 내장 비자율 조건 ($\hat{b}^T d = 0$).
3. 2-색 분할 IMEX 교차 조건 6개 및 **비가환 $2\times 2$ 행렬쌍 $(E_{H0}, L_{H0})$**에서의 정확 $h^0..h^3$ 전개 결손 `0/1` (반면 `BROKEN_SCALAR_SPLIT_EXACT`와 동적으로 생성·검증된 `CE_GARK_CROSS_COUPLING_DYNAMIC`은 모두 정확히 기각).
4. 내장 추정기 $\hat{b}$의 2차 W-조건 3개 + 비자율 조건 전부 및 1-매개변수 정확 영공간 족:
   $$\hat{b}(\alpha) = \big[0, \tfrac{1}{2}, \tfrac{1}{2}, 0\big] + \alpha \big[1, -1, -1, 1\big], \qquad \alpha \neq \tfrac{1}{8}$$
   (`EXACT_SCREEN.json`: `4,096`개 100% 고유 정규 tableau 중 `1,024`개 정확 증명 통과, `512`개 정확 3차 비-L-안정 $\Gamma(\gamma)=2\gamma\Gamma(\tfrac{1}{2})$ 안정성 기각, `2,560`개 대수 차수/IMEX/비자율 기각).
5. `W = 0` 순수 명시적 극한(`use_implicit = false`)에서는 Rosenbrock 자율화 항 $h^2 d_i f_t$를 비활성화하여 비자율 ODE에서 `df_dt = Some(...)`가 주어져도 고전 Kutta 3/8 RK4의 정확한 **4차 수렴(`p > 3.95`)**을 보존합니다.

### 2.4 대수적 A-안정성 및 L-안정성 증명 (`PROVED_EXACT_CERTIFICATE`)
`stability.py`의 정확 유리수 Sturm 열 검증 결과:
$$R(z) = \frac{P(z)}{Q(z)} = \frac{1 - z + \tfrac{1}{6} z^3}{(1 - \tfrac{1}{2} z)^4}$$
- 모든 극점은 $z = 2 > 0$ (엄격한 우반평면).
- 강성 극한: $R(\infty) = \lim_{|z|\to\infty} \frac{\deg 3}{\deg 4} = 0$ (**정확 L-안정**).
- 허수축 비음성 다항식 ($u = y^2 \ge 0$):
  $$E(u) = |Q(i\sqrt{u})|^2 - |P(i\sqrt{u})|^2 = \frac{1}{24} u^2 + \frac{5}{144} u^3 + \frac{1}{256} u^4 \ge 0 \quad (\forall u \ge 0)$$
  모든 계수가 엄격히 비음이며 Sturm 양근 개수 = `0` → **전역 A-안정 및 L-안정 수학적 증명 완료**.

---

## 3. F03 Index-1 DAE 사영 차수 정리 (실행 중 발견·증명된 핵심 결과)
비자율 index-1 DAE $y' = -2y + z,\; 0 = z - y - e^{-t}$ ($M = \mathrm{diag}(1,0)$)에서:
1. **사영 없음(`none`)**: 미분 변수 $y$는 3차 수렴(`order_y = 2.993`, `N=40` 오차 `1.957e-8`), 대수 제약 결손 $g$는 비강성정확(non-stiffly-accurate) 내부 단계로 인해 $O(h^2)$ (`1.602e-5`).
2. **전체 $W$ 사영(`full_W`, $W \delta = [0, h\gamma g]^T$, $u \leftarrow u + \delta$)**: 선형 제약 결손 $g = 1.11 \times 10^{-16}$으로 소거되지만, 결합 항 $\delta_d = (M_{dd} - h\gamma J_{dd})^{-1} h\gamma J_{da} \delta_a = O(h \cdot g) = O(h^3)$이 매 스텝 미분 변수 $y$에 누적되어 **전역 미분 차수가 2차(`order_y = 1.996`)로 강등**됨을 실험·해석적으로 발견했습니다!
3. **정확 대수 블록 사영(`alg_exact`, $y_d$ 고정 후 $J_{aa} \delta_a = -g_A(t+h, y_{\text{next}})$ 풀이)**:
   - 선형 제약 결손: **`0.000e+00`** (기계 정밀도)
   - 미분 변수 $y$ 및 대수 변수 $z$ **모두 전역 3차 수렴 유지 (`order_y = order_z = 2.993`, `N=40` 오차 `1.957e-8`)**!
   - $J_{aa}$가 특이(index $\ge 2$)이면 `SmallLuWorkspace`가 즉시 타입 오류(`LinearSolve`)를 발생시키며, `integrate_fixed`는 즉시 `Err`를 반환하고 `integrate_adaptive`는 스텝 축소 후 `success: false`로 안전 종료합니다(어느 경로에서도 거짓 성공 0건). 본 자동 대수행 검출은 반명시적(semi-explicit) 영행 질량 행렬 $M$에 적용되며, 비영행 결합 특이 $M$은 범위 밖입니다. `UnifiedRdiWorkspace::step_in_place`는 사전 할당 버퍼로 ODE·DAE 모두 정상 스텝당 **`0 req / 0 B`** 힙 할당을 달성했습니다.

---

## 4. F06 영할당 선형대수 및 F07 Opt-in `r=2` 공간-시간 공동설계
- **F06 (`PreallocatedBandDenseWorkspace`)**: 밴드 $(m_l, m_u)$ 지지집합만 $O(n(m_l+m_u+1))$로 지우고 채워 `solve.rs::band_as_dense`와 **100% 비트 동일**하면서 `50`회 반복 힙 할당을 `100 req / 1,766,400 B` → **`0 req / 0 B`**로 제거했습니다.
- **F07 (Opt-in `r=2` 전용, 동결 `r=1` 6개 파일 무변경)**: `CartesianLaplacian4Sbp` 및 `SphereLaplacian4Fv`에서 가중 자기수반성 및 음반정치성(`NSD`)을 인증하고 `LinePenta`/`LineSpd` 전처리기와 `F01` 하이브리드를 결합하여 질량 보존 오차 `0.00e+00`, `L2` 오차 `2.05e-10`을 유지하며 `18.97x–19.08x` (`CPU 9: 18.74x–18.84x`) 가속(`diagnostic_only`)을 확인했습니다.
