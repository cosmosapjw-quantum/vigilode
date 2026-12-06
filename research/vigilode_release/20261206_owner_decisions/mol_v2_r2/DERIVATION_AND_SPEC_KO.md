# VigilODE Opt-In Radius-2 (`r = 2`) 4차 SBP / FV4 Method-of-Lines 수학적 유도 및 구현 명세 (`mol::v2_r2`)

본 문서는 `crates/rodas5p-integrators/src/mol/v2_r2/` 에 구현된 opt-in 반경-2 (`r = 2`) 4차 공간 이산화 연산자군, 구조 기반 가중 자기수반 음반정치(NSD) 인증기, 5중대각/저차-SPD 선(line) 전처리기, 그리고 가중 켤레기울기(`WeightedCgWorkspace`) 솔버의 완전한 수학적 유도와 API 계약을 기술한다.

> **비침투적 Opt-In 불변식**: 이 모듈의 어떤 타입도 기본 라우터, 기본 드라이버, 또는 기존 반경-1 (`r = 1`) `mol` 연산자의 동작이나 기본값을 변경하지 않는다. 기존 `certify_weighted_self_adjoint` 및 `r = 1` 연산자는 비트 단위로 보존된다.

---

## 1. 데카르트 4차 중앙 SBP 라플라시안 (`Cand-Cart-R2-Central4-SBP`)

셀 중심 균일 격자 $x_i = (i + \tfrac{1}{2}) h_a$ ($i = 0, \dots, N_a - 1$, $h_a = L_a / N_a$, 확산율 $\mathrm{rate}_a = D_a / h_a^2$) 위에서 1차원 연산자 $A_a \in \mathbb{R}^{N_a \times N_a}$ 와 양의 직교 가중치 $W_a = \operatorname{diag}(w^{(a)})$ 를 구성하고, $d \in \{1, 2, 3\}$ 차원 연산자는 크로네커 합과 텐서곱 가중치로 정의한다:

$$L = \bigoplus_{a=0}^{d-1} A_a = \sum_{a=0}^{d-1} I \otimes \dots \otimes A_a \otimes \dots \otimes I, \qquad W = \bigotimes_{a=0}^{d-1} W_a.$$

### 1.1 `Periodic` 및 `NeumannZero` 축 ($N \ge 2$): 다항식 공식 $M_1 - M_1^2 / 12$

무차원 1차원 반경-1 라플라시안 $M_1$ (내부 행 $[1, -2, 1]$, `Periodic`은 순환 래핑, `NeumannZero`는 경계행 $[-1, 1]$)에 대해 4차 연산자를 다음과 같이 정의한다:

$$A_a = \mathrm{rate}_a \left( M_1 - \frac{1}{12} M_1^2 \right), \qquad w^{(a)}_i = h_a.$$

- **내부 스텐실 ($N \ge 5$, $2 \le i \le N - 3$ 또는 `Periodic` 전 행)**:
  $M_1$ 의 행이 $[1, -2, 1]$ 이고 $M_1^2$ 의 행이 $[1, -4, 6, -4, 1]$ 이므로
  $$M_1 - \frac{1}{12} M_1^2 = \frac{1}{12}[-1, \; 16, \; -30, \; 16, \; -1]$$
  이 되어 정확히 4차 중앙 차분 $u''(x_i) + O(h^4)$ 와 일치한다.
- **`NeumannZero` 경계행 ($N \ge 5$)**:
  - 행 $0$: $M_1[0] = [-1, 1]$, $M_1^2[0] = [2, -3, 1]$ $\implies$ $\frac{1}{12}[-14, \; 15, \; -1]$.
  - 행 $1$: $M_1[1] = [1, -2, 1]$, $M_1^2[1] = [-3, 6, -4, 1]$ $\implies$ $\frac{1}{12}[15, \; -30, \; 16, \; -1]$.
  - 행 $N-2, N-1$ 은 대칭 반사.
- **소격자 폴딩 ($N \in \{2, 3, 4\}$)**: 정확한 정수 행렬 $B = 12 M_1 - M_1^2$ 을 계산한 뒤 $(\mathrm{rate}_a / 12) B$ 로 평가한다.
  - 예: `Periodic` $N=2$: $\frac{1}{12}[-32, 32]$; $N=3$: $\frac{1}{12}[-30, 15, 15]$; $N=4$: $\frac{1}{12}[-30, 16, -2, 16]$.
- **보존성, 대칭성, 스펙트럼 음반정치성 (NSD)**:
  1. $M_1 \mathbf{1} = \mathbf{0}$ 이므로 $(M_1 - \frac{1}{12} M_1^2)\mathbf{1} = \mathbf{0}$ 이고, $M_1 = M_1^T$ 이므로 $\mathbf{1}^T W_a A_a = \mathbf{0}^T$ (정확 보존).
  2. $M_1$ 의 모든 고유값 $\mu_k = -4 \sin^2(\theta_k / 2) \in [-4, 0]$ 에 대해 $A_a$ 의 고유값은
     $$\lambda_k = \mathrm{rate}_a \left(\mu_k - \frac{1}{12}\mu_k^2\right) = -\mathrm{rate}_a |\mu_k|\left(1 + \frac{|\mu_k|}{12}\right) \in \left[-\frac{16}{3}\mathrm{rate}_a, \; 0\right]$$
     이므로 정확히 $W_a$-자기수반 음반정치(NSD)이다.

### 1.2 `DirichletZero` 축: 균일 가중치 그린 항등식 장애물과 대각 노름 SBP 유도

#### 균일 가중치 장애물 (Green Obstruction)

`DirichletZero` 경계에서 $u(0) = 0$ 을 만족하는 다항식 $u(x) = x$, $v(x) = x^2$ 를 격자점 $x_i = (i + \tfrac{1}{2})h$ 에서 표본화하자. 내부 5점 스텐실 $12 h^2 A_{\mathrm{int}} = [-1, 16, -30, 16, -1]$ 을 $i \ge K$ 에 두고, 임의의 유한 경계 블록 $0 \le i \le K-1$ ($K \ge 2$) 에서 $W A$ 가 대칭($W A = (W A)^T$)이고 $u, v$ 에 대해 정확($A u = 0$, $A v = 2$) 하다고 가정하자. 이산 그린 항등식을 절단면 $(K-1 \mid K)$ 에 적용하면:

$$\sum_{i=0}^{K-1} w_i \big( u_i (Av)_i - v_i (Au)_i \big) + \text{Cut}_{K-1|K}(u, v) = 0.$$

무차원 좌표 $x_i/h = i + \tfrac{1}{2}$ 에서 내부 절단항은 모든 $K \ge 2$ 에 대해 정확히 다음과 같다:

$$\text{Cut}_{K-1|K}(u, v) = \frac{1}{12} \Big[ (u_{K-2} v_K - v_{K-2} u_K) - 16(u_{K-1} v_K - v_{K-1} u_K) + (u_{K-1} v_{K+1} - v_{K-1} u_{K+1}) \Big]$$
$$= -K^2 + \frac{1}{12}.$$

반면 균일 가중치 $w_i = h$ 를 쓰면 부피항은

$$2 \sum_{i=0}^{K-1} \left(i + \frac{1}{2}\right) = K^2$$

이므로, 모든 유한 경계 폭 $K \ge 2$ 에 대해 그린 결함(defect)이 불변량

$$12 \left( K^2 + \left(-K^2 + \frac{1}{12}\right) \right) = +1 \neq 0$$

으로 고착된다. 따라서 **균일 가중치 $W = hI$ 와 5점 내부 스텐실의 조합으로는 `DirichletZero` 에서 2차 이상의 대칭 경계 블록을 구성할 수 없다** (실제로 `Cand-Cart-R2-UniformW-Poly` 는 3D 비등방성 상자 `[P, N, D]` 에서 헬름홀츠 수렴 차수가 $1.8414 < 1.9$ 에 머문다).

#### 정확한 대각 노름 SBP 해 ($N \ge 4$)

경계 2셀의 상대 가중치 $w_{\mathrm{rel}} = [w_0, w_1, 1, \dots, 1, w_1, w_0]$ 에 총 부피 보존 조건 $w_0 + w_1 = 2$ 를 부과하고 그린 결함을 0으로 놓으면:

$$2 \left( w_0 \cdot \frac{1}{2} + w_1 \cdot \frac{3}{2} \right) = 2 \left( \frac{1}{2} + \frac{3}{2} \right) - \frac{1}{12} \implies w_0 + 3 w_1 = 4 - \frac{1}{12}.$$

$w_0 + w_1 = 2$ 와 연립하면 유일한 유리수 해가 얻어진다:

$$w_0 = \frac{25}{24}, \qquad w_1 = \frac{23}{24}, \qquad w_i = 1 \; (2 \le i \le N-3), \qquad \sum_{i=0}^{N-1} w_i = N \implies \sum_{i=0}^{N-1} h w_i = L.$$

이제 대칭 강성 행렬 $S = 12 (h/\mathrm{rate}) W_a A_a$ 를 내부 행 $[-1, 16, -30, 16, -1]$ 로 초기화하고 좌/우 $2 \times 2$ 경계 블록 $(s_{00}, s_{01}, s_{11})$ 을 $u(x) = x$ (즉 $x_i/h = \tfrac{1}{2}, \tfrac{3}{2}, \tfrac{5}{2}, \tfrac{7}{2}$ 에서 $S u = 0$) 및 $v(x) = x^2$ (즉 $S v = 24 w_{\mathrm{rel}}$) 조건으로 결정한다:

- 행 0 ($S u = 0$): $\tfrac{1}{2} s_{00} + \tfrac{3}{2} s_{01} - 1 \cdot \tfrac{5}{2} = 0 \implies s_{00} + 3 s_{01} = 5$.
- 행 0 ($S v = 24 \cdot \tfrac{25}{24} = 25$): $\tfrac{1}{4} s_{00} + \tfrac{9}{4} s_{01} - 1 \cdot \tfrac{25}{4} = 25 \implies s_{00} + 9 s_{01} = 125$.
- 두 식을 빼면 $6 s_{01} = 120 \implies s_{01} = 20$, $s_{00} = -55$.
- 행 1 ($S u = 0$): $\tfrac{1}{2}(20) + \tfrac{3}{2} s_{11} + 16(\tfrac{5}{2}) - 1(\tfrac{7}{2}) = 0 \implies \tfrac{3}{2} s_{11} = -\tfrac{93}{2} \implies s_{11} = -31$.
- 검산 (행 1, $S v = 24 \cdot \tfrac{23}{24} = 23$): $20(\tfrac{1}{4}) - 31(\tfrac{9}{4}) + 16(\tfrac{25}{4}) - 1(\tfrac{49}{4}) = \tfrac{20 - 279 + 400 - 49}{4} = \tfrac{92}{4} = 23$ (정확 일치!).

따라서 양쪽 경계 블록은 정확히

$$S_{0:2, 0:2} = \begin{pmatrix} -55 & 20 \\ 20 & -31 \end{pmatrix}, \qquad S_{N-2:N, N-2:N} = \begin{pmatrix} -31 & 20 \\ 20 & -55 \end{pmatrix}, \qquad A_a = \frac{\mathrm{rate}_a}{12} \operatorname{diag}(w_{\mathrm{rel}}^{-1}) S$$

이며, $N = 4$ 에서도 좌/우 $2 \times 2$ 블록이 겹치지 않는다. 또한 IEEE-754 이진 부동소수점에서 $12 \cdot \frac{25}{24} = 12.5$, $12 \cdot \frac{23}{24} = 11.5$ 가 모두 정확한 2진수이므로, $s_0 = \mathrm{rate}_a / 12.5$, $s_1 = \mathrm{rate}_a / 11.5$ 로 스케일링하면 단 1회 반올림만으로 $W_a A_a$ 의 가중 대칭 결함이 $\le 2\epsilon_{\mathrm{mach}}$ 내에 유지된다.

**음정치성**: $S$ 의 경계 블록에서 $S_{00} = -55 < 0$, $\det\begin{pmatrix}-55 & 20 \\ 20 & -31\end{pmatrix} = 1705 - 400 = 1305 > 0$ 이며, 내부 5점 블록과 결합된 전체 $S$ 는 모든 $N \ge 4$ 에서 엄밀히 음정치($\lambda_{\max}(W_a^{1/2} A_a W_a^{-1/2}) < 0$)이다. 다만 행 1의 부호 있는 행합이 $20 - 31 + 16 - 1 = +4 > 0$ 이므로 행별 Gershgorin 원판은 양수 마진($+3/34 \approx +0.08824$)을 갖는다. 이 때문에 단순 Gershgorin 인증 대신 제3절의 구조 기반 스펙트럼 인증이 필요하다.

### 1.3 소격자 `DirichletZero` 정책 (`DirichletSmallNPolicy`)

$N \in \{2, 3\}$ 에서는 2셀 좌/우 경계 가중치가 겹치므로 SBP 가중치를 정의할 수 없다:
- `DirichletSmallNPolicy::RefuseUnsupported` (기본값): `Err(CoreError::InvalidInput)` 으로 명시적 거부.
- `DirichletSmallNPolicy::FallbackUniformWPoly`: 해당 축에 한해 균일 가중치 $w_i = h_a$ 와 다항식 연산자 $\mathrm{rate}_a(M_1 - M_1^2/12)$ 를 적용하고, `OperatorStructure::order()` 를 `SpatialOrder::Second` 로 강등하며, `method_identity()` (`CartesianR2MethodIdentity`) 에 `requested_method`, `effective_method`, `fallback_axes`, `declared_order` 를 투명하게 공시한다.

---

## 2. 구면 4차 보존형 유한체적 라플라스-벨트라미 연산자 (`Cand-Sphere-R2-FV4`)

위도-경도 구면 격자 `SphereGrid(N_t, N_p, R)` ($\Delta\theta = \pi / N_t$, $\Delta\phi = 2\pi / N_p$, 셀 중심 $\theta_i = (i + \tfrac{1}{2})\Delta\theta$, $\phi_j = (j + \tfrac{1}{2})\Delta\phi$, 경도 우선 배열 `idx = ring * N_p + j`):

### 2.1 정확한 링 면적과 자오선(Meridional) Richardson 쌍-전도도

정확한 구면 링 셀 면적은 극점 부근 자릿수 소실을 피하는 항등식으로 정의된다:

$$A_i = R^2 \Delta\phi \big(\cos\theta_{i-1/2} - \cos\theta_{i+1/2}\big) = \left(R \sin\frac{\Delta\theta}{2}\right)(R \Delta\phi)\big(2 \sin\theta_i\big), \qquad \sum_{i,j} A_i = 4\pi R^2.$$

자오선 대칭 강성 행렬 $S_\theta \in \mathbb{R}^{N_t \times N_t}$ 는 인접 쌍($|i-j|=1$, 전도도 $c_1[k]$)과 2칸 쌍($|i-j|=2$, 전도도 $c_2[i]$)의 대칭 플럭스 합으로 조립한다:

$$\mathrm{pref} = D \Delta\phi \frac{2 \sin(\Delta\theta / 2)}{\Delta\theta^2},$$

$$c_2[i] = \begin{cases} -\dfrac{1}{12} \mathrm{pref} \sin\!\big((i + 1.5)\Delta\theta\big), & 1 \le i \le N_t - 4, \\ 0, & i = 0 \text{ 또는 } i = N_t - 3 \text{ (및 } N_t \le 4 \text{ 전체)}, \end{cases}$$

$$c_1[k] = \begin{cases} \dfrac{4}{3} \mathrm{pref} \sin\!\big((k + 1)\Delta\theta\big), & c_2[k-1] \neq 0 \;\land\; c_2[k] \neq 0, \\ \mathrm{pref} \sin\!\big((k + 1)\Delta\theta\big) - 2\big(c_2[k-1] + c_2[k]\big), & \text{그 외 } (0 \le k \le N_t - 2). \end{cases}$$

각 쌍 $(a, b)$ 에 대해 $S_\theta[a, a] \mathrel{-}= c$, $S_\theta[b, b] \mathrel{-}= c$, $S_\theta[a, b] \mathrel{+}= c$, $S_\theta[b, a] \mathrel{+}= c$ 를 누적하고 $L_\theta = \operatorname{diag}(A)^{-1} S_\theta$ 로 정의한다.

### 2.2 경도(Azimuthal) 4차 주기 연산자

각 위도 링 $i$ 에 대해

$$\mathrm{az\_rate}_i = \frac{D}{R^2 \sin^2(\theta_i) \Delta\phi^2}, \qquad L_{\phi, i} = \mathrm{az\_rate}_i \left( M_1^{\mathrm{per}} - \frac{1}{12} (M_1^{\mathrm{per}})^2 \right).$$

$N_p \ge 5$ 에서 내부 스텐실은 $\frac{\mathrm{az\_rate}_i}{12}[-1, 16, -30, 16, -1]$ 이며 $N_p \in \{2, 3, 4\}$ 는 정확한 주기 다항식으로 폴딩된다.

### 2.3 보존성, 가중 대칭성, 그리고 NSD 증명

1. **정확한 면적 가중 보존성**: $S_\theta$ 가 쌍-전도도 그래프 라플라시안 합이므로 $\mathbf{1}^T S_\theta = \mathbf{0}^T$ 이고 $S_\theta \mathbf{1} = \mathbf{0}$ 이다. 경도 방향도 $\mathbf{1}^T M_\phi = \mathbf{0}^T$ 이므로 전체 연산자 $L$ 은 $\sum_{i,j} A_i (Lu)_{i,j} = 0$ 및 $L\mathbf{1} = \mathbf{0}$ 을 만족한다.
2. **가중 자기수반성**: $S_\theta = S_\theta^T$ 이고 각 링 $i$ 의 모든 경도 셀이 동일 면적 $A_i$ 를 가지므로 $W L = (W L)^T$ 이다.
3. **스펙트럼 NSD 증명**: 임의의 자오선 벡터 $v \in \mathbb{R}^{N_t}$ 에 대해 이차형식은
   $$-v^T S_\theta v = \sum_{k=0}^{N_t - 2} c_1[k] (v_{k+1} - v_k)^2 + \sum_{i=1}^{N_t - 4} c_2[i] (v_{i+2} - v_i)^2.$$
   $c_2[i] < 0$ 이므로 $(v_{i+2} - v_i)^2 = \big((v_{i+2} - v_{i+1}) + (v_{i+1} - v_i)\big)^2 \le 2(v_{i+2} - v_{i+1})^2 + 2(v_{i+1} - v_i)^2$ (코시-슈바르츠 부등식)를 대입하면:
   $$-v^T S_\theta v \ge \sum_{k=0}^{N_t - 2} \underbrace{\Big( c_1[k] + 2 c_2[k-1] + 2 c_2[k] \Big)}_{\tilde{c}_1[k]} (v_{k+1} - v_k)^2.$$
   이제 모든 면 $k$ 에서 $\tilde{c}_1[k] > 0$ 임을 직접 확인한다:
   - 전이/극점 면 (`else` 분기): $\tilde{c}_1[k] = \mathrm{pref}\sin((k+1)\Delta\theta) > 0$.
   - 내부 면 ($2 \le k \le N_t - 4$):
     $$\tilde{c}_1[k] = \mathrm{pref} \left[ \frac{4}{3} \sin((k+1)\Delta\theta) - \frac{1}{6}\sin((k + 0.5)\Delta\theta) - \frac{1}{6}\sin((k + 1.5)\Delta\theta) \right]$$
     $$= \mathrm{pref} \sin((k+1)\Delta\theta) \left( \frac{4}{3} - \frac{1}{3}\cos\frac{\Delta\theta}{2} \right) \ge \mathrm{pref} \sin((k+1)\Delta\theta) > 0!$$
   따라서 모든 $N_t \ge 2$ 에 대해 $-v^T S_\theta v \ge 0$ 이며 등호는 상수 벡터 $v = \alpha \mathbf{1}$ 에서만 성립한다! 경도 블록 $A_i \mathrm{az\_rate}_i M_\phi$ 역시 $M_1 - M_1^2/12 \preceq 0$ 이므로 전체 구면 연산자 $L$ 은 **무조건적·정확한 면적-가중 NSD** 이다.

### 2.4 전이 링(Transition Rings 1, 2) 절단 오차와 PDE 해 오차 분석

$c_2[0] = 0$ 으로 극점 링 0과 링 2 사이의 2칸 결합을 차단함에 따라, 전이 링 $i \in \{1, 2, N_t-3, N_t-2\}$ 의 면 플럭스에서는 $O(\Delta\theta^2)$ 차수 보정이 불연속적으로 전환되어 **정적 절단 잔차(static truncation residual)** $L_h u - L u$ 에 $O(1)$ 국소 스파이크가 발생한다. 이 링들의 면적 가중치가 $A_i = O(\Delta\theta^3)$ 이고 둘레 합이 $O(\Delta\theta^2)$ 이므로, 구면 전체 $L^2_W$ 정적 절단 잔차 노름에서는 zonal 모드($Y_{10}, Y_{20}$)의 관측 차수가 약 $1.0$ 으로 내려간다.

그러나 실제 타원형 헬름홀츠 방정식 $(I - \tau L_h) u_h = f$ 및 포물선형 확산 방정식 $u_h(t) = e^{t L_h} u_0$ 에서는 역연산자/반군의 스무딩 효과와 극점 면적 가중치 $O(\Delta\theta^2)$ 의 상호작용으로 전이 링의 국소 잔차가 크게 감쇠한다. 정적 절단 잔차와 실제 타원형/포물선형 PDE 해 오차의 정량적 비교는 동봉된 독립 연구 스크립트 `sphere_transition_ring_study.py` (`SPHERE_TRANSITION_RING_IMPACT.json`) 에서 수행한다.

---

## 3. 구조 기반 가중 자기수반 NSD 인증 (`certify_weighted_self_adjoint_nsd`)

반경-2 연산자는 거리-2 항의 부호가 양수($+1/12$ 등)이므로 $S = \frac{1}{2}(W L + (W L)^T)$ 가 행별 대각 지배 조건(Gershgorin)을 만족하지 않는다 (내부 행 마진 $+1/16 = +0.0625$, `DirichletZero` 행 1 마진 $+3/34 \approx +0.08824$). 그러나 3차원 연산자($N \sim 3 \times 10^4$)에 대해 $O(N^3)$ 밀집 고유값 분해를 실행하는 것은 비현실적이다. 따라서 `certify_weighted_self_adjoint_nsd` 는 다음 3단계 구조적 경로로 NSD를 엄밀히 인증한다:

1. **선형성 및 가중 대칭성 검증**:
   비선형 연산자는 즉시 `NsdCertificateRefusal::Nonlinear` 로 거부한다. CSC 야코비안을 조립해 유한성과 모든 저장 쌍의 상대 가중 대칭 결함 $|w_i L_{ij} - w_j L_{ji}| / \max(|w_i L_{ij}|, |w_j L_{ji}|) \le 64\epsilon_{\mathrm{mach}}$ 를 검증하며, 위반 시 `Asymmetric` 으로 거부한다.
2. **경로 A (`ZeroRowSumLineDecomposition`)** — 구면 FV4 및 닫힌 데카르트 (`P`/`N`) 대상:
   - 모든 비대각 비영 원소 $S_{ij}$ 가 선언된 유일한 `LineLayout` 축 $a$ 에 속하는지 검증한다.
   - 각 선 $(a, \ell)$ 마다 행합이 0인 대칭 선 블록 $\tilde{S}^{(a,\ell)}$ 을 구성하면, 대각 잔여항은 정확히 부호 있는 행합 $R_{ii} = \sum_j S_{ij}$ 가 된다:
     $$W^{1/2} L W^{-1/2} = \operatorname{diag}\!\left(\frac{R_{ii}}{w_i}\right) + \sum_{a} \bigoplus_{\ell} M^{(a, \ell)}, \qquad M^{(a, \ell)} = W_{a,\ell}^{-1/2} \tilde{S}^{(a, \ell)} W_{a,\ell}^{-1/2}.$$
   - 각 축의 선들은 서로소 인덱스 분할을 이루므로 Weyl 부등식에 의해 엄밀한 상계가 성립한다:
     $$\lambda_{\max}(W^{1/2} L W^{-1/2}) \le \max_i \frac{R_{ii}}{w_i} + \sum_a \max_\ell \lambda_{\max}(M^{(a, \ell)}).$$
   - 각 $M^{(a, \ell)}$ 을 항목 최대값 $\sigma$ 로 정규화($\widehat{M} = M/\sigma$)한 뒤, 직전 해결된 기준 선 $\widehat{M}_{\mathrm{ref}}$ 와 희소 패턴이 일치하고 $\|\widehat{M} - \widehat{M}_{\mathrm{ref}}\|_\infty \le 64\epsilon_{\mathrm{mach}}$ 이면, 대칭 행렬의 $\|\Delta\|_2 \le \|\Delta\|_\infty$ 및 Weyl 정리에 의해 $\lambda_{\max}(\widehat{M}) \le \lambda_{\max}(\widehat{M}_{\mathrm{ref}}) + \|\widehat{M} - \widehat{M}_{\mathrm{ref}}\|_\infty$ 로 추가 $O(m^3)$ 분해 없이 엄밀히 재사용한다. (구면 `128x256` 에서 축당 단 1회 `faer` 대칭 고유값 분해만 수행!)
3. **경로 B (`SeparableTensorLineDecomposition`)** — 1D/2D/3D `DirichletZero` SBP 대상:
   - 경로 A가 $R_{ii} > 0$ (`DirichletZero` 행 1)으로 종료되면 텐서곱 격자 구조를 검사한다.
   - 원점 축선에서 $W_a$ 와 이동된 1D 연산자 $\tilde{A}^{(0)}_{pp} = L_{(p,0,\dots),\mathrm{diag}}$, $\tilde{A}^{(a)}_{pp} = L_{(0,\dots,p,\dots),\mathrm{diag}} - L_{0,\mathrm{diag}}$ ($a \ge 1$) 을 복원하고, **$W$ 의 모든 원소와 CSC $L$ 의 모든 대각/비대각 원소 및 누락 여부**를 $O(\mathrm{nnz})$ 로 전수 검증한다.
   - 검증이 통과되면 $W^{1/2} L W^{-1/2} = \bigoplus_a M^{(a)}$ 이므로 최대·최소 고유값이 **정확히**
     $$\lambda_{\max} = \sum_a \lambda_{\max}(M^{(a)}), \qquad \lambda_{\min} = \sum_a \lambda_{\min}(M^{(a)})$$
     로 주어지며, `faer` 대칭 고유값 분해를 1차원 크기 $m_a \times m_a$ 에 대해서만 수행한다. $\lambda_{\max} > 1024\epsilon_{\mathrm{mach}} \max(|\lambda_{\max}|, |\lambda_{\min}|)$ 이면 `PositiveEigenmode` 로 거부한다.
4. **경로 C (`DirectSmallSymmetric`)**:
   $n \le 512$ 인 사용자 정의 소규모 선형 연산자에 대해서는 $W^{1/2} L W^{-1/2}$ 의 직접 `faer` 대칭 고유값 분해로 판정한다. $n > 512$ 이고 구조 분해에 해당하지 않으면 `UnsupportedStructure` 로 fail-closed 거부한다.

---

## 4. 선 전처리기 (`line_penta.rs`)

### 4.1 반경-2 스텐실의 단순 3중대각 절단이 부정치(Indefinite)가 되는 이유

1차원 주기 4차 연산자 $L_{r=2}$ 에서 $W = s I - L_{r=2}$ 를 취한 뒤 거리-2 비대각 원소 $+D/(12 h^2)$ 를 버려 3중대각 행렬 $M_{\mathrm{tri}}$ 만 남기면, 행합이

$$\left(s + \frac{30 D}{12 h^2}\right) - 2 \cdot \frac{16 D}{12 h^2} = s - \frac{2 D}{12 h^2} = s - \frac{D}{6 h^2}$$

가 된다. 따라서 **$s < D / (6 h^2)$ 인 모든 스테이지 시프트(대부분의 강성 시간적분 스텝)에서 상수 모드 고유값이 음수가 되어 $M_{\mathrm{tri}}$ 는 부정치(indefinite)가 되며**, Thomas 피벗 붕괴 및 CG/GMRES 발산을 유발한다. 따라서 `mol::v2_r2` 는 반경-2 연산자에 대해 절단 3중대각을 **절대 사용하지 않으며**, 다음 두 가지 안전한 선 전처리기를 제공한다.

### 4.2 정확한 5중대각 선 전처리기 (`LinePentadiagonalPreconditioner`)

모든 작업 버퍼를 `new` 에서 1회 사전 할당하여 `update`, `update_from_values`, `apply` 에서 힙 할당 0회를 보장한다:

1. **$m \le 5$**: 선마다 스택 배열 `[f64; 25]` / `[usize; 5]` 위에서 부분 피벗팅 밀집 LU 분해 (`SmallDense`) — 주기/비주기 소격자 래핑 예외를 원천 차단.
2. **$m \ge 6$, 비주기**: 정확한 $O(m)$ 밴드 5중대각 LU 분해 ($M = L U$, 하위 대역 `l1, l2`, 상위 대역 `d, u1, u2`). $W$-SPD 행렬의 모든 선행 주부분행렬식이 양수이므로 모든 $s > 0$ 에서 양의 피벗이 보장된다 (분해 약 11 FLOP/미지수, 풀이 9 FLOP/미지수).
3. **$m \ge 6$, 주기 — Bordered-2 Schur 보수(Complement) 분해**:
   미지수를 내부 $I = \{0, \dots, k-1\}$ ($k = m - 2 \ge 4$) 와 경계 $J = \{k, k+1\} = \{m-2, m-1\}$ 로 분할하면
   $$M = \begin{pmatrix} B & U \\ V & C \end{pmatrix}$$
   에서 $B \in \mathbb{R}^{k \times k}$ 는 **순수 비주기 5중대각** 행렬이 되고, $U \in \mathbb{R}^{k \times 2}$ 는 열 0이 행 $\{0, k-2, k-1\}$, 열 1이 행 $\{0, 1, k-1\}$ 에서만 비영이며, $V \in \mathbb{R}^{2 \times k}$ 도 동일한 3개 열에서만 비영이다 ($k \ge 4$ 이므로 인덱스가 서로 겹치지 않는다).
   - **분해**: $B = L_B U_B$ 를 분해하고 $B Z = U$ ($Z = [z_0, z_1]$) 를 푼 뒤 $2 \times 2$ Schur 보수
     $$S_2 = C - V Z$$
     의 역행렬 $S_2^{-1}$ 을 명시적으로 저장한다.
   - **무조건 안정성 증명**: $W M$ 이 대칭 양정치($s > 0$)이면 주부분행렬 $W_I B$ 도 대칭 양정치이므로 $B$ 의 밴드 LU 피벗이 모두 엄밀히 양수이고, 대칭 Schur 보수 $W_J S_2 = W_J C - (W_J V)(W_I B)^{-1}(W_I U)$ 역시 대칭 양정치이므로 $\det(S_2) > 0$ 이 무조건 보장된다.
   - **풀이 ($M y = r$)**: (1) $B \tilde{y}_I = r_I$, (2) $g = r_J - V \tilde{y}_I$, (3) $y_J = S_2^{-1} g$, (4) $y_I = \tilde{y}_I - Z y_J$.

### 4.3 수학적으로 보장된 $W$-SPD 저차 보조 전처리기 (`LineLowOrderSpdPreconditioner`)

반경-2 연산자와 **동일한 직교 가중치 $W$** 를 공유하면서 양의 인접 전도도만으로 구성된 반경-1 보조 연산자 $L_{\mathrm{aux}}^{(a)}$ 를 구축한다:

- **데카르트 축**: `Periodic`/`NeumannZero` 는 인접 전도도 1, `DirichletZero` 는 경계 벽면 전도도 2 를 갖는 대칭 M-행렬 강성 $S_{\mathrm{aux}}$ 로부터 $L_{\mathrm{aux}}^{(a)} = \mathrm{rate}_a \operatorname{diag}(w_{\mathrm{rel}}^{-1}) S_{\mathrm{aux}}$ 를 정의하고, 타 축의 비음수 대각 기여 $\sum_{b \neq a}(-L_{\mathrm{aux}}^{(b)}[c_b, c_b]) \ge 0$ 를 대각에 합산한다.
- **구면 축**: 동일 `SphereGrid` 의 면적 $A_i$ 위에서 반경-1 자오선 전도도 $D \sin((k+1)\Delta\theta)\Delta\phi/\Delta\theta$ 및 경도율 $D/(R^2 \sin^2\theta_i \Delta\phi^2)$ 로 3중대각(또는 주기 3중대각) $M_{\mathrm{aux}} = s I - L_{\mathrm{aux}}^{(a)} + \operatorname{diag}(\mathrm{extra})$ 를 구성한다.

**보장 성질**:
1. $W M_{\mathrm{aux}}$ 는 모든 $s > 0$ 에 대해 **엄밀히 대각 지배적인 대칭 양정치 M-행렬**이다.
2. 주기 축($m \ge 3$)은 Bordered-1 Schur 보수 ($k = m - 1 \ge 2$, 순수 비주기 3중대각 $B$ + 스칼라 Schur 보수 $s_1 > 0$) 로 분해하여 모든 $s > 0$ 에서 양의 피벗과 0회 힙 할당을 보장한다.
3. 1차원 `Periodic`/`NeumannZero` 에서 $-L_{\mathrm{aux}}$ 의 고유값 $\mu \in [0, 4\mathrm{rate}]$ 에 대해 $-L_{r=2}$ 의 고유값이 $\mu(1 + \mu / (12\mathrm{rate}))$ 이므로, 모든 $s > 0$ 및 모든 격자 크기 $h$ 에 대해 균일 스펙트럼 동치성이 성립한다:
   $$1 \le \lambda\!\left(M_{\mathrm{aux}}^{-1}(s I - L_{r=2})\right) = \frac{s + \mu(1 + \mu/(12\mathrm{rate}))}{s + \mu} \le \frac{4}{3} \implies \kappa\!\left(M_{\mathrm{aux}}^{-1}(s I - L_{r=2})\right) \le \frac{4}{3}.$$

### 4.4 `MolLineStagePreconditioner` (`StagePreconditioner` 어댑터)

`LinePentadiagonalPreconditioner` (초기 참조 상태 $(t_{\mathrm{ref}}, y_{\mathrm{ref}})$ 에서 1회 조립된 CSC 야코비안 캐시) 또는 `LineLowOrderSpdPreconditioner` 를 사전 할당된 `scratch: Vec<f64>` 와 함께 감싸 `rodas5p_integrators::StagePreconditioner` 를 구현한다. `prepare(shift)` 와 `apply(&mut [f64])` 모두 힙 할당 0회로 `integrate_rodas5p_mf_fast_observed_preconditioned` 에 직접 결합된다.

---

## 5. 가중 켤레기울기 (`WeightedCgWorkspace`) 및 실행 정책 (`MolExecPolicy`)

- **`WeightedCgWorkspace`**: 비균일 SBP 가중치(`25/24`, `23/24`) 하에서 $A = s I - L$ 은 유클리드 내적이 아닌 $W$-내적 $\langle u, v \rangle_W = \sum_i w_i u_i v_i$ 에서 대칭 양정치이다. 유클리드 CG는 $W$-대칭성 상실로 반복 수가 최대 $4\times$ 이상 폭증하거나 붕괴하는 반면, `WeightedCgWorkspace` 는 사전 할당 버퍼 `r, z, p, ap, weights` 위에서 0회 할당으로 수렴하며, 임의의 $W$-SPD 전처리기(`LineLowOrderSpdPreconditioner`, `LinePentadiagonalPreconditioner`)를 지원하고, `p^T W A p <= 0` / `r^T W z <= 0` 붕괴 감지 및 최종 진잔차(true residual) 검증을 수행한다.
- **`MolExecPolicy`**: `Serial` (기본값, 핫 루프 0회 힙 할당)과 `RayonParallel` (`par_chunks_exact_mut` 기반 독립 외곽 선/위도 링 병렬화)을 제공하며, 모든 출력 행이 동일한 순서의 부동소수점 연산을 수행하므로 두 모드의 출력은 **IEEE-754 비트 단위(`to_bits`)로 완전히 동일**하다.

---

## 6. 네이티브 검증 및 동일 오차 전체 비용 실측 결과 (`--profile measurement`)

모든 수치 계약과 벤치마크는 고정 스레드 제어(`RUST_TEST_THREADS=1`, `RAYON_NUM_THREADS=1`, `OMP_NUM_THREADS=1`, `OPENBLAS_NUM_THREADS=1`, `MKL_NUM_THREADS=1`, `CARGO_NET_OFFLINE=true`) 하에서 비경합 실행되었다.

### 6.1 네이티브 계약 테스트 및 보존 대조군

- `cargo test --locked -p rodas5p-integrators --test mol_v2_r2_contracts -- --nocapture --test-threads=1`: **13/13 PASS** (`16.93s`, `mol_v2_r2_contracts.stdout.log`)
  - **C1 Cartesian 4차 SBP 헬름홀츠 (11/11 케이스)**: 최소 관측 차수 `2.5127` (`3D [D,D,D]`, 기준 `>= 2.5`), `3D-anisotropic-box [P,N,D]` 관측 차수 `[3.1323, 2.5611]`, `1D/2D P,N` 차수 `3.94–4.00`.
  - **C7 Reaction-Diffusion 4차 SBP (5/5 케이스)**: 최소 관측 차수 `2.4964` (`GrayScott 3D`, 기준 `>= 2.49`), 2D 4모델(`GrayScott`, `Brusselator`, `AllenCahn`, `SineGordon`) 차수 `3.56–3.98`.
  - **C2 Sphere FV4 (5/5 모드)**: 위도 대역 $[\pi/6, 5\pi/6]$ 최소 차수 `3.4949` (`Y20`), `Y11` 극점 링 차수 `[0.9805, 0.9952, 0.9988]` 통과, zonal 정적 전역 $L^2_W$ 차수 `~1.0` 정직 보고.
  - **C3 질량/적분 보존**: 최대 상대 결함 `3.012e-18 <= 1e-12`.
  - **C4/C5/C6 일관성·인증**: JVP vs CSC vs FD, 희소 패턴, 대역폭, 가중치 일치 및 `certify_weighted_self_adjoint_nsd` 양·음성 대조군 통과.
  - **소격자 Dirichlet 정책**: `N < 4` 기본 거부(`RefuseUnsupported`) 및 명시적 fallback 신원 공시(`FallbackUniformWPoly` -> `SpatialOrder::Second`) 통과.
  - **전처리기·CG·소비자·병렬·할당**: 5중대각 1-step 정확 역연산(`m in {2..8, 64}`, `P/N/D`), 저차 $W$-SPD vs 절단 3중대각 부정치성 입증, $W$-CG `2D [D,D]` 반복비 `1.165` (이론 `1.155`) vs 유클리드 CG 붕괴 입증, `Rodas5pMfFastWorkspace` + `MolLineStagePreconditioner` 실제 ODE 소비자 결합 (구면 반복 `965 -> 293/303`, 데카르트 2D `682 -> 330/334`), `Serial == RayonParallel` 비트 단위 일치, 핫 루프 **0회 힙 할당** 검증.
- **보존 대조군 (`r = 1` 무변경 및 동결 실패 유지)**:
  - `mol_cartesian_contracts::c1_secondary_eigenvectors_are_exact_and_periodic_truncation_is_second_order`: **PASS** (`1/1`).
  - 동결 `r = 1` MOL 테스트 3종 (`mol_cartesian_contracts`, `mol_reaction_contracts`, `mol_sphere_contracts`): 모두 원래대로 **exit `101` (`FAIL_PRESERVED`)** 유지 (`preserved_*.stdout.log`).

### 6.2 동일 PDE 오차 전체 비용 실측 (`SAME_ERROR_BENCH.json`, `17.85s`)

| 사례 | 목표 / 비교 격자 | 경로 | `r = 1` 중앙값 (`ms`) | `r = 2` 중앙값 (`ms`) | `r = 1` 오차 | `r = 2` 오차 | 속도비 (`r1/r2`) | 비고 |
|---|---|---|---:|---:|---:|---:|---:|---|
| 3D 비등방 `[P,N,D]` 헬름홀츠 | `err <= 5e-3` (`32x32x16` vs `12x12x6`, 미지수 `18.96x` 감소) | `unpreconditioned` | `31.689` | `0.628` | `4.91e-3` | `3.37e-3` | **`50.47x`** | 반복 `246 -> 104` |
| 3D 비등방 `[P,N,D]` 헬름홀츠 | `err <= 5e-3` | `line_low_order_spd` | `21.105` | `0.454` | `4.91e-3` | `3.37e-3` | **`46.53x`** | 반복 `111 -> 45` |
| 3D 비등방 `[P,N,D]` 헬름홀츠 | `err <= 5e-3` | `line_pentadiagonal` | `20.709` | `0.482` | `4.91e-3` | `3.37e-3` | **`42.95x`** | 반복 `111 -> 45` |
| 3D 비등방 `[P,N,D]` 헬름홀츠 | `err <= 5e-4` (`64x64x32` vs `24x24x12`) | `line_low_order_spd` | `346.294` | `7.160` | `1.23e-3` | `4.61e-4` | **`48.36x`** | `r=2`가 더 낮은 오차 달성 |
| 3D 비등방 `[P,N,D]` 헬름홀츠 | `err <= 5e-4` | `line_pentadiagonal` | `347.716` | `7.183` | `1.23e-3` | `4.61e-4` | **`48.41x`** | 반복 `222 -> 93` |
| 2D Allen-Cahn IVP (`t=0.2`) | `24x24` vs `8x8` | `mf_fast_unprec` / `low_order_spd` / `penta` / `vigilode_solve` | `1.713` / `2.164` / `2.020` / `23.177` | `0.149` / `0.194` / `0.191` / `3.073` | `7.05e-4` | `8.62e-4` | **`7.54–11.50x`** | 4경로 모두 3스텝 수렴 |
| 2D Gray-Scott IVP (`t=0.5`) | `24x24` vs `8x8` | `mf_fast_unprec` / `low_order_spd` / `penta` / `vigilode_solve` | `2.920` / `4.866` / `4.497` / `58.791` | `0.347` / `0.460` / `0.474` / `7.452` | `7.53e-5` | `5.02e-5` | **`7.89–10.58x`** | `r=2`가 더 낮은 오차 달성 |
| Sphere 다중조화 확산 IVP (`t=0.5`) | `32x64` vs `16x32` | `mf_fast_low_order_spd_lon` | `17.706` | `3.457` | band `3.07e-4` / global `3.23e-4` | band `8.75e-5` / global `1.13e-3` | **`5.12x`** (대역 오차 기준) | **주의**: zonal 전역 $L^2_W$ 트레이드오프 공시 |
| Sphere 다중조화 확산 IVP (`t=0.5`) | `32x64` vs `16x32` | `mf_fast_pentadiagonal_lon` | `17.368` | `3.548` | band `3.07e-4` / global `3.23e-4` | band `8.75e-5` / global `1.13e-3` | **`4.90x`** (대역 오차 기준) | 질량 드리프트 `6.62e-14` |
| Sphere 다중조화 확산 IVP (`t=0.5`) | `32x64` vs `16x32` | `mf_fast_unprec` / `vigilode_solve` | `417.486` / `595.022` | `9.658` / `31.439` | band `3.07e-4` | band `8.75e-5` | **`43.23x`** / **`18.93x`** | 대역 오차 `3.5x` 개선 |

### 6.3 구면 전이 링(Transition Ring) 물리적 영향 정량 평가 (`SPHERE_TRANSITION_RING_IMPACT.json`)

독립 파이썬 해석(`sphere_transition_ring_study.py`, `0.787s`)은 정적 절단 잔차와 실제 PDE 해 오차를 5개 구면조화모드(`Y10`, `Y20`, `Y11`, `Y21`, `Y22`, $N_t \in \{16, 32, 64, 128\}$)에서 분리 측정하였다:
- **정적 절단 잔차**: 대역 $[\pi/6, 5\pi/6]$ 에서는 모든 모드가 `3.49–3.98`차(4차)이나, 전이 링 1–2의 $O(1)$ 스파이크 때문에 zonal 모드(`Y10`, `Y20`)와 `Y22`의 전역 $L^2_W$ 정적 차수가 `0.80–1.00`으로 제한된다.
- **실제 타원형 헬름홀츠($\tau=0.5$) 및 포물선형 확산($t=0.5$) PDE 해 오차**:
  - 비zonal 모드 **`Y11`, `Y21`**: 전역 $L^2_W$ PDE 차수가 **`3.65–4.00`차**로 복원되어 $N_t=128$에서 `r=2`가 `r=1`보다 **105–149배** 낮은 오차(`5.70e-8` vs `6.69e-6` on `Y11`; `4.27e-7` vs `6.37e-5` on `Y21`).
  - **`Y22`**: 전역 $L^2_W$ PDE 차수 **`2.81–2.99`차**, $N_t=128$에서 `r=1` 대비 **26–36배** 낮은 오차(`1.88e-6` vs `6.69e-5`).
  - **Zonal 모드 (`Y10`, `Y20`)**: 타원형/포물선형 역연산자의 평활화로 전역 $L^2_W$ PDE 차수가 정적 `~1.0`에서 **`~2.06`차**로 상승한다. `Y20` ($N_t=128$, $t=0.5$)은 `r=2`가 `r=1`보다 우세(`8.36e-5` vs `1.16e-4`)하나, **`Y10` ($N_t=128$, $t=0.5$)에서는 `r=2` 전역 $L^2_W$ 오차(`1.96e-5`)가 `r=1`(`1.25e-5`)보다 여전히 약 `1.57배` 크다**. 또한 다중조화 IVP(`16x32` vs `32x64`)에서도 대역 오차는 `r=2`가 `3.5x` 낮지만 전역 $L^2_W$ 오차는 `1.13e-3` vs `3.23e-4`로 열세이다.
- **결론**: `Cand-Sphere-R2-FV4`는 opt-in 4차 구면 대역 연산자 및 비zonal/보존형 용도로 검증되었으나, **zonal 전역 $L^2_W$ 트레이드오프는 해소되지 않은 잔여 한계로 명시 보존**하며, 기본 구면 연산자 승격이나 기존 `r = 1` 기준 변경을 주장하지 않는다.

