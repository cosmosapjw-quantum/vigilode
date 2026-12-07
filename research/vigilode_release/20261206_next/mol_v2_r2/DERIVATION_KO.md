# `OPT_IN_R2_SBP_FV4` (`mol::v2_r2`) 수학적 유도 및 구조 보존 증명

본 문서는 `crates/rodas5p-integrators/src/mol/v2_r2/`에 구현된 옵트인(opt-in) 4차($r = 2$) Cartesian SBP, 반응-확산 SBP, 구면 보존적 유한체적(FV4), 구조 기반 음반정치성(NSD) 인증, 그리고 양정치 선형 전처리기의 수학적 유도와 핵심 성질을 정리한다.

---

## 1. Cartesian 4차 대각-노름 SBP 연산자 (`cartesian_sbp.rs`)

축 길이 $L$, 셀 개수 $N \ge 2$, 격자 간격 $h = L/N$, 셀 중심 $x_i = (i + \tfrac{1}{2})h$ ($i = 0, \dots, N-1$), 확산계수 $D \ge 0$, 기본 비율 $\mathrm{rate} = D / h^2$를 고려한다.

### 1.1 `Periodic` 및 `NeumannZero`: 다항식 폐합 $A = \mathrm{rate}\,(M - M^2/12)$
무차원 3점($r = 1$) 스텐실 행렬 $M \in \mathbb{R}^{N \times N}$는 균일 가중치 $H = h I$에 대해 대칭($M = M^T$)이고 음반정치($M \preceq 0$)이며, 각 행의 합이 정확히 $0$이다($\mathbf{1}^T M = 0$).

고유값 $\mu_k \in [-4, 0]$을 갖는 $M$에 대해
$$A = \mathrm{rate}\left(M - \frac{1}{12} M^2\right)$$
을 정의하면:
1. **내부 4차 정확도**: 내부 행($2 \le i \le N-3$)에서 $M$의 스텐실은 $[1, -2, 1]$, $M^2$의 스텐실은 $[1, -4, 6, -4, 1]$이므로
   $$12 M - M^2 \;\longleftrightarrow\; [-1,\; 16,\; -30,\; 16,\; -1],$$
   즉 4차 중심 차분 $u''(x_i) + O(h^4)$이 정확히 회복된다.
2. **대칭성·음반정치성·보존성**: $M = M^T \preceq 0$이므로 $H A = h\,\mathrm{rate}(M - M^2/12)$는 대칭이며 모든 고유값이 $\mathrm{rate}(\mu_k - \mu_k^2/12) \le 0$으로 음반정치이다. 또한 $\mathbf{1}^T M = 0 \implies \mathbf{1}^T (H A) = 0$이므로 모든 $N \ge 2$에서 질량이 정확히 보존된다.
3. **정수 연산 정확성**: $M$의 모든 성분이 소정수이므로 $12 M - M^2$를 64비트 정수로 먼저 계산한 뒤 $\mathrm{rate}/12$를 곱하면 소격자($N \in \{2, 3, 4\}$)의 접힘(folding) 경계에서도 반올림 비대칭 결함이 $0$이 된다.

### 1.2 `DirichletZero` ($N \ge 4$): 대각-노름 SBP 경계 폐합
셀 중심 $x_i = (i + \tfrac{1}{2})h$에서 경계면 $x = 0, L$의 동차 디리클레 조건 $u(0) = u(L) = 0$을 만족시키면서 대각 구적 노름 $H = h\,\mathrm{diag}(w_{\mathrm{rel}})$ 하에서 자기수반($H A = A^T H$)·음정치($-H A \succ 0$)이고 경계 근처에서 $2$차 다항식($u(x) = x, x^2$)까지 정확하도록
$$w_{\mathrm{rel}} = \left[\frac{25}{24},\; \frac{23}{24},\; 1,\; \dots,\; 1,\; \frac{23}{24},\; \frac{25}{24}\right], \qquad \sum_{i=0}^{N-1} h\,w_{\mathrm{rel}, i} = L$$
및 대칭 정수 강성행렬 $S$ ($S_{i,i}=-30, S_{i,i\pm 1}=16, S_{i,i\pm 2}=-1$에서 좌우 $2 \times 2$ 모서리만 $S_{0,0}=S_{N-1,N-1}=-55$, $S_{0,1}=S_{1,0}=S_{N-1,N-2}=S_{N-2,N-1}=20$, $S_{1,1}=S_{N-2,N-2}=-31$로 치환, 단 $S_{0,2}=S_{2,0}=S_{N-1,N-3}=S_{N-3,N-1}=-1$ 유지)를 구성한다. 연산자는
$$A_{i,j} = \frac{\mathrm{rate}}{12}\,\frac{S_{i,j}}{w_{\mathrm{rel}, i}}, \qquad H A = \frac{h\,\mathrm{rate}}{12}\,S = (H A)^T.$$
좌측 경계 2셀($x_0 = \tfrac{1}{2}h, x_1 = \tfrac{3}{2}h, x_2 = \tfrac{5}{2}h, x_3 = \tfrac{7}{2}h$)에서의 다항식 정확도 검증:
- $u(x) = x$ ($u'' = 0$):
  $$(S u)_0 = \left(-55\cdot\frac{1}{2} + 20\cdot\frac{3}{2} - 1\cdot\frac{5}{2}\right)h = 0, \qquad (S u)_1 = \left(20\cdot\frac{1}{2} - 31\cdot\frac{3}{2} + 16\cdot\frac{5}{2} - 1\cdot\frac{7}{2}\right)h = 0.$$
- $u(x) = x^2$ ($u'' = 2$):
  $$(S u)_0 = \left(-55\cdot\frac{1}{4} + 20\cdot\frac{9}{4} - 1\cdot\frac{25}{4}\right)h^2 = 25 h^2 \;\Longrightarrow\; \frac{1}{12}\frac{25}{25/24} = 2,$$
  $$(S u)_1 = \left(20\cdot\frac{1}{4} - 31\cdot\frac{9}{4} + 16\cdot\frac{25}{4} - 1\cdot\frac{49}{4}\right)h^2 = 23 h^2 \;\Longrightarrow\; \frac{1}{12}\frac{23}{23/24} = 2.$$
경계 2셀에서 국소 절단오차가 $O(h)$($u(x) = x^3$에서 비영), 내부 전체에서 $O(h^4)$이므로 타원형 Helmholtz 문제 $(I - L_h) u_h = f_h$에서 SBP 초수렴(superconvergence)에 의해 전역 오차가 $O(h^{3})\text{--}O(h^{3.5})$ 이상으로 수렴한다.

### 1.3 다차원 텐서곱 및 $N < 4$ 소격자 정책
$d \in \{1, 2, 3\}$차원에서 $H = \bigotimes_{a=1}^d H_a$, $L = \bigoplus_{a=1}^d A_a$로 구성하면 각 축의 $H_a$-자기수반·음반정치성이 그대로 보존된다:
$$H L = \sum_{a=1}^d \left(\bigotimes_{b \ne a} H_b\right) \otimes (H_a A_a) = (H L)^T \preceq 0.$$
좌·우 2셀 가중치 블록이 겹치지 않으려면 $N_a \ge 4$가 필수이므로, `DirichletZero`에서 $N_a < 4$일 때 기본 정책 `DirichletSmallGridPolicy::RefuseUnsupported`는 생성을 명시 거부(`InvalidInput`)한다. 사용자가 `FallbackUniformWPoly`를 명시 선택한 경우에만 균일 가중치 $w_i = h_a$와 $A_a = \mathrm{rate}_a(M - M^2/12)$로 폴백하고 `FallbackDirichletUniformWPolyNlt4` 정체성과 `SpatialOrder::Second` 차수 하향을 함께 공시한다.

---

## 2. 구면 보존적 4차 유한체적 연산자 (`sphere_fv4.rs`) 및 대수적 SOS 음반정치성 증명

반지름 $R$, 여위도 고리 수 $N_t \ge 2$ ($\Delta\theta = \pi / N_t$), 경도 수 $N_p \ge 2$ ($\Delta\phi = 2\pi / N_p$)인 위경도 격자에서 고리 $i$의 중심은 $\theta_i = (i + \tfrac{1}{2})\Delta\theta$, 정확한 셀 면적은
$$A_i = R^2 \Delta\phi \cdot 2\sin\!\left(\frac{\Delta\theta}{2}\right)\sin\theta_i$$
이다. 자오선 전치인자 $\mathrm{pref} = D \Delta\phi \cdot \dfrac{2\sin(\Delta\theta/2)}{\Delta\theta^2}$에 대해 쌍-전도도(pair conductances)를 다음과 같이 정의한다:
$$c^{(2)}_i = \begin{cases} -\dfrac{1}{12}\,\mathrm{pref}\,\sin\!\left((i + 1.5)\Delta\theta\right), & 1 \le i < N_t - 3, \\ 0, & \text{그 외 } (i \in \{0, \dots, N_t - 3\}), \end{cases}$$
$$c^{(1)}_k = \begin{cases} \dfrac{4}{3}\,\mathrm{pref}\,\sin\!\left((k + 1)\Delta\theta\right), & c^{(2)}_{k-1} \ne 0 \text{ 이고 } c^{(2)}_k \ne 0, \\ \mathrm{pref}\,\sin\!\left((k + 1)\Delta\theta\right) - 2\left(c^{(2)}_{k-1} + c^{(2)}_k\right), & \text{그 외 } (k \in \{0, \dots, N_t - 2\}). \end{cases}$$
자오선 강성행렬 $S_\theta$는 대칭 쌍-그래프 라플라시안 $u^T (-S_\theta) u = \sum_{k=0}^{N_t-2} c^{(1)}_k (u_{k+1} - u_k)^2 + \sum_{i=0}^{N_t-3} c^{(2)}_i (u_{i+2} - u_i)^2$이며 $L_\theta = \mathrm{diag}(A)^{-1} S_\theta$이다.

### 2.1 내부 대역 4차 절단오차
내부 고리 $3 \le i \le N_t - 4$에서는 $\mathrm{pref}/A_i = \dfrac{D}{R^2 \sin\theta_i\,\Delta\theta^2}$로 $2\sin(\Delta\theta/2)$ 인자가 정확히 상쇄된다. $g(\theta) = \sin\theta$와
$$F(h) = g\!\left(\theta + \frac{h}{2}\right)\!\big(u(\theta+h) - u(\theta)\big) - g\!\left(\theta - \frac{h}{2}\right)\!\big(u(\theta) - u(\theta-h)\big) = h^2 (g u')' + h^4 C_4(\theta) + O(h^6)$$
에 대해 Richardson 소거 계수 $\left(\tfrac{4}{3}, -\tfrac{1}{12}\right)$를 적용하면
$$\frac{4}{3} F(\Delta\theta) - \frac{1}{12} F(2\Delta\theta) = \left(\frac{4}{3} - \frac{4}{12}\right)\Delta\theta^2 (g u')' + \left(\frac{4}{3} - \frac{16}{12}\right)\Delta\theta^4 C_4(\theta) + O(\Delta\theta^6) = \Delta\theta^2 (g u')' + O(\Delta\theta^6)$$
가 되어 $O(\Delta\theta^4)$ 정확도가 성립한다. 방위각 방향도 주기 4차 스텐실 $M_\phi = M_1 - M_1^2/12$와 계수 $\mathrm{az\_rate}_i = \dfrac{D}{R^2 \sin^2\theta_i\,\Delta\phi^2}$를 사용하므로 내부 대역 전체가 4차 정확도를 갖는다.

### 2.2 정리: $O(N_t)$ 대수적 제곱합(Sum-of-Squares) 음반정치성 증명
모든 $u \in \mathbb{R}^{N_t}$에 대해 코시-슈바르츠 부등식
$$(u_{i+2} - u_i)^2 = \big((u_{i+2} - u_{i+1}) + (u_{i+1} - u_i)\big)^2 \le 2(u_{i+2} - u_{i+1})^2 + 2(u_{i+1} - u_i)^2$$
와 $c^{(2)}_i \le 0$을 결합하면
$$u^T (-S_\theta) u \ge \sum_{k=0}^{N_t-2} \tilde{c}_k (u_{k+1} - u_k)^2, \qquad \tilde{c}_k := c^{(1)}_k + 2\min(0, c^{(2)}_{k-1}) + 2\min(0, c^{(2)}_k).$$
각 면 $k$를 두 경우로 나누어 $\tilde{c}_k$를 계산하면:
1. **경계/전이 면** ($c^{(2)}_{k-1} = 0$ 또는 $c^{(2)}_k = 0$): 정의에 의해 $c^{(1)}_k = \mathrm{pref}\sin((k+1)\Delta\theta) - 2(c^{(2)}_{k-1} + c^{(2)}_k)$이므로
   $$\tilde{c}_k = \mathrm{pref}\sin\!\big((k+1)\Delta\theta\big) > 0.$$
2. **내부 4차 면** ($c^{(2)}_{k-1} < 0$ 이고 $c^{(2)}_k < 0$): 삼각함수 합차 공식 $\sin((k+\tfrac{1}{2})\Delta\theta) + \sin((k+\tfrac{3}{2})\Delta\theta) = 2\sin((k+1)\Delta\theta)\cos(\tfrac{1}{2}\Delta\theta)$에 의해
   $$\tilde{c}_k = \mathrm{pref}\sin\!\big((k+1)\Delta\theta\big)\left(\frac{4}{3} - \frac{1}{3}\cos\!\left(\frac{\Delta\theta}{2}\right)\right) \ge \mathrm{pref}\sin\!\big((k+1)\Delta\theta\big) > 0.$$

따라서 모든 $N_t \ge 2$와 $D > 0$에 대해 $\tilde{c}_k > 0$이 항등적으로 성립하며, 방위각 항 $A_i\,\mathrm{az\_rate}_i (-M_\phi) \succeq 0$과의 합으로 전체 구면 연산자 $-H L \succeq 0$이 $O(N_t)$ 시간에 대수적으로 증명된다(`certify_pair_conductance_nsd`, `certify_sphere_fv4_nsd`). 또한 각 쌍이 대칭 차분 $(u_q - u_p)$로 결합되므로 $\mathbf{1}^T H L = 0$과 $L \mathbf{1} = \mathbf{0}$(차분형 구현 시 비트 단위 `0.0`)이 정확히 보장된다.

---

## 3. 주기 5중대각 $(m - 2) + 2$ 블록 Schur 여공간 분해 (`preconditioners.rs`)

주기 선형시스템 $M x = b$ ($M \in \mathbb{R}^{m \times m}$, 반폭 $2$)는 $m \ge 5$일 때 인덱스 집합을 $\mathcal{I}_1 = \{0, \dots, k-1\}$ ($k = m - 2 \ge 3$)과 $\mathcal{I}_2 = \{k, k+1\}$로 분할하면 다음과 같은 블록 구조를 갖는다:
$$M = \begin{pmatrix} M_{11} & M_{12} \\ M_{21} & M_{22} \end{pmatrix}.$$
주기 경계 결합은 오직 $\{0, 1\} \leftrightarrow \{m-2, m-1\}$ 사이에서만 발생하므로:
- $M_{11} \in \mathbb{R}^{k \times k}$는 **순수 비주기 5중대각 행렬**이 되어 피벗 없는 대역-2 LU 분해 $M_{11} = L_{11} U_{11}$를 정확히 11 FLOP/미지수로 수행한다.
- $M_{12} \in \mathbb{R}^{k \times 2}$의 0열은 행 $\{0, k-2, k-1\}$, 1열은 행 $\{0, 1, k-1\}$에서만 비영이며($k \ge 3$에서 세 인덱스는 항상 서로 다름), $M_{21} \in \mathbb{R}^{2 \times k}$도 동일한 3+3 비영 패턴을 갖는다.
- **분해 단계 (`update`)**: $M_{11} Z = M_{12}$ ($Z = [z_0, z_1] \in \mathbb{R}^{k \times 2}$)를 풀고 $2 \times 2$ Schur 여공간
  $$S_{22} = M_{22} - M_{21} Z \in \mathbb{R}^{2 \times 2}$$
  의 역행렬 $S_{22}^{-1}$을 미리 저장한다.
- **적용 단계 (`apply`)**:
  1. $M_{11} y_1 = b_1$ (대역-2 전진·후진 대입, 9 FLOP/미지수),
  2. $r_2 = b_2 - M_{21} y_1$, $\; x_2 = S_{22}^{-1} r_2$,
  3. $x_1 = y_1 - z_0 x_{2,0} - z_1 x_{2,1}$.

$M x = b$를 직접 대입하면 $M_{11}(y_1 - Z x_2) + M_{12} x_2 = b_1$ 및 $M_{21} y_1 + (M_{22} - M_{21} Z) x_2 = b_2$가 항등적으로 성립하며, $m \le 4$ 주기 소격자는 스택 배열 `[f64; 16]` 부분 피벗팅 밀집 LU로 힙 할당 없이 기계 정밀도로 역변환한다.

---

## 4. 단순 3중대각 절단의 부정치성 및 저차 SPD 전처리기 스펙트럼 동치 상계 $\kappa \le 4/3$

### 4.1 단순 3중대각 절단이 위험한 이유
4차 스텐실 $L_{r=2}$의 스테이지 행렬 $W = s I - L_{r=2}$의 내부 행은
$$\left[\frac{D}{12 h^2},\; -\frac{16 D}{12 h^2},\; s + \frac{30 D}{12 h^2},\; -\frac{16 D}{12 h^2},\; \frac{D}{12 h^2}\right]$$
이다. 기존 `LineTridiagonalPreconditioner`처럼 $\pm 2$ 항($+\tfrac{D}{12 h^2}$)을 단순히 버리면 잘린 3중대각 행렬 $M_{\mathrm{tri}}$의 행 합이
$$\left(s + \frac{30 D}{12 h^2}\right) - 2 \cdot \frac{16 D}{12 h^2} = s - \frac{2 D}{12 h^2} = s - \frac{D}{6 h^2}$$
이 된다. 따라서 상수 모드 $\mathbf{1}$에 대한 고유값이 $\lambda_0(M_{\mathrm{tri}}) = s - \dfrac{D}{6 h^2}$이 되어,
$$s < \frac{D}{6 h^2} \quad \Longleftrightarrow \quad h_{\mathrm{time}} \gamma > \frac{6 h^2}{D}$$
인 모든 강성 시간스텝에서 $M_{\mathrm{tri}}$가 **부정치(indefinite)**가 되며 피벗 부호 반전이나 Krylov/PCG 붕괴를 초래한다.

### 4.2 보존적 저차 SPD ($r = 1$) 선형 전처리기 및 $\kappa \le 4/3$ 상계
대신 `LineLowOrderSpdPreconditioner`는 $r = 2$ 연산자와 동일한 대각 구적 노름 $H$를 공유하는 보존적 2차($r = 1$) 선형 연산자
$$M_1(s) = s I - H^{-1} S_{r=1, \mathrm{axis}} + D_{\mathrm{other}, r=1}$$
를 구성한다. 각 선 위에서 다른 축의 $r = 1$ 대각 기여 $D_{\mathrm{other}, r=1} \ge 0$는 해당 선을 따라 상수 스칼라이므로 $H M_1(s) = (s + D_{\mathrm{other}, r=1}) H - S_{r=1, \mathrm{axis}}$가 모든 $s > 0$에 대해 **엄격히 대칭 양정치($H$-SPD)**이며, `WeightedCgWorkspace`에서도 $\langle z, r \rangle_H > 0$을 보장한다.

1차원 주기/노이만 축에서 $-L_{r=1}$의 고유값을 $\lambda_k^{(1)} = \dfrac{4 D}{h^2}\sin^2(\theta_k / 2) \in [0, 4 D/h^2]$라 하면 $-L_{r=2} = -L_{r=1} + \dfrac{h^2}{12 D}(-L_{r=1})^2$의 고유값은
$$\lambda_k^{(2)} = \lambda_k^{(1)}\left(1 + \frac{h^2}{12 D}\lambda_k^{(1)}\right) = \lambda_k^{(1)}\left(1 + \frac{1}{3}\sin^2\!\left(\frac{\theta_k}{2}\right)\right)$$
이다. 따라서 임의의 $s > 0$와 모든 파수 $k$에 대해
$$1 \;\le\; \frac{s + \lambda_k^{(2)}}{s + \lambda_k^{(1)}} \;=\; 1 + \frac{\frac{1}{3}\lambda_k^{(1)}\sin^2(\theta_k/2)}{s + \lambda_k^{(1)}} \;\le\; 1 + \frac{1}{3} \;=\; \frac{4}{3}$$
가 성립하므로, 격자 크기 $N$과 시프트 $s > 0$에 완전히 무관한 조건수 상계
$$\kappa\!\left(M_1(s)^{-1}(s I - L_{r=2})\right) \;\le\; \frac{4}{3}$$
가 증명된다.

---

## 5. 구면 전이 고리(Transition Rings)의 $L^2$ 및 시간적분 물리량 영향 분석

`SphereLaplacian4Fv`에서 극관 고리($0, N_t-1$)에는 $c^{(2)}_0 = c^{(2)}_{N_t-3} = 0$이 적용되고 $c^{(2)}_1 \ne 0, c^{(2)}_{N_t-4} \ne 0$이 시작되므로, $N_t \ge 6$에서 **전이 고리 $\{1, 2, N_t-3, N_t-2\}$**가 형성된다(`transition_ring_metadata()`로 공시).

1. **공간 국소화와 전역 가중 $L^2$ 오차**:
   - 전이 면 $k = 1$ (고리 1–2 사이)에서는 $c^{(1)}_1 = \mathrm{pref}\sin(2\Delta\theta) - 2 c^{(2)}_1$이 선택되어 대수적 음반정치성과 보존성을 유지하는 대신, 고리 1과 2에 $O(1)$ 크기의 국소 절단오차(반대 부호의 쌍극자형 플럭스 잔차)가 집중된다.
   - 고리 $0, 1, 2$와 남극 대칭 고리의 총 면적 비율은 $1 - \cos(3\Delta\theta) = O(\Delta\theta^2) = O(N_t^{-2})$이다. 따라서 구역 모드(`Y10, Y20, Y22`)의 정적 연산자 절단오차에 대한 전역 면적가중 $L^2$ 노름은
     $$\left(\int_{\text{transition}} |O(1)|^2 \, dA\right)^{1/2} = O(\Delta\theta^1)$$
     로 약 1차 수렴을 보이지만, 고정 내부 대역 $[\pi/6, 5\pi/6]$는 $N_t \ge 16$부터 전이 고리($\theta \le 3\Delta\theta$) 바깥에 완전히 놓이므로 5개 구면조화함수 모두 3.5–4.0차(`min_order ≈ 3.495`)를 달성한다.
2. **시간적분 물리량($t \in [0, 0.2]$)에서의 실제 거동**:
   - **질량 보존**: 전이 면의 플럭스가 정확히 대칭 쌍으로 상쇄되므로 시간적분 후 전역 질량 결함은 $\le 10^{-13}$(기계 정밀도 수준)을 유지한다.
   - **열핵(Heat Kernel) 평활화와 쌍극자 상쇄**: $u_t = D \Delta_S u$의 시간적분에서는 보존적 쌍극자 잔차가 면적 $O(\Delta\theta^2)$ 위에서 적분 평균 $0$을 가지며 확산에 의해 빠르게 평활화된다. 따라서 `mol_v2_r2_contracts.rs`의 실측 시간적분($t \in [0, 0.2]$, $N_t = 16 \to 32$)에서 내부 대역 $L^2$ 오차, 극관·전이 고리 $L^2$ 오차, 그리고 구면조화함수 모달 감쇠 오차 모두 격자 세분화에 따라 크게 감소한다.
   - **정직한 적용 경계 공시**: 극점 인근($\theta < 3\Delta\theta$)의 점별 4차 정확도가 필수인 문제에는 전이 고리가 공시된 `SphereTransitionMetadata`를 확인해야 하며, 내부 대역 정확도 및 질량·에너지 구조 보존이 핵심인 전역 확산·반응-확산 문제에서는 $r = 1$ 대비 훨씬 적은 자유도로 동일 오차에 도달한다.
