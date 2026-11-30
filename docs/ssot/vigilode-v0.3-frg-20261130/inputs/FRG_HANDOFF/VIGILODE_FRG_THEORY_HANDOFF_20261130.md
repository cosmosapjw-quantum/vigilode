# VigilODE 전용 FRG 이론 전달서
## 단계 잔차, 최종 관측량, 적응 분기와 표현 전환의 합성

**작성일:** 2026-11-30, Asia/Seoul. **단위:** 단일 이론 연구 루프 R1–R10. **기준:** FRG–DAD D8, D10 통합 정식화, D10 최종 보충 정리. FRG는 **Filtered Relational Geometry**다.

## 0. 채택 결과와 프로젝트 적용 지점

이번 연구에서 채택한 핵심은 **현재 연산자에 대한 true residual → 비선형 단계의 오차 구간 → 선택한 출력의 signed error → 시간·표현 전환을 거친 최종 관측량**을 하나의 명시적 계약으로 연결하는 것이다. 같은 계산으로 main output, embedded estimator, dense output을 구별하고, 실제 WRMS metric의 변화까지 포함하여 적응 분기의 보존 조건을 얻는다.

첫 적용 대상으로 `sequential_matrix_free_adaptive_inner`의 내부 solve tolerance 경로를 선택한다. 기존 per-stage heuristic을 보존하면서, 유효한 inverse-gain·derivative witness가 제공되는 문제군에서 출력별 오염 상계를 추가하는 것이 가장 직접적이다. 전역 관측량의 보증은 그 다음 계층이며, 시간 전파와 local truncation 또는 whole-slab reconstruction residual의 근거를 함께 요구한다.

현재 소스에 이미 있는 `VerifiedCorrection`, metric transport, moving-metric observer, full-slab enclosure, signed Laguerre adjoint와 polynomial-resolvent 검사를 재사용한다. 이번 성과는 이 기능들을 실제 단계·출력·분기와 합성하는 정리 및 전달 계약이다. 정리의 결론은 아래 명시한 가정 아래 **derived**, 문헌 기초는 **literature-supported**, 유한 예제는 **exact checked**, 저장소 대응은 **source-inspected**다. 새 합성 경로의 Rust 구현, solver 수렴 실험 및 비용 개선 측정은 후속 프로젝트 작업이다.

### 읽은 프로젝트 기준

| 기준 | 정확한 remote ref / commit | 이번 사용 |
|---|---|---|
| 공개 기본 branch | `main` / `8d0c79184e09efb5bdadc24a6315c60a71a44264` | baseline과 연구 branch 구별 |
| 고급 모듈 적용 기준 | `research/switcher-v2-20261103` / `933922495045796c99c530b0f1f1efd8fec83ed0` | 아래 source/API 대응 |

두 ref는 이번 작업 중 다시 확인했으며 D8의 기준과 같았다. 11개 기존 immutable snapshot을 재사용하고 4개 추가 소스를 읽어 총 15개 소스를 보존했다. 사용자의 로컬 checkout과 미커밋 변경은 이 기준에 포함되지 않는다. 상세 경로·Git blob·SHA-256은 `evidence/current_sources/SOURCE_MANIFEST.json`, 해석은 `work/source_mapping.md`에 있다. [P1–P12]

### 이 문서의 사용 순서

1. §§1–3에서 잔차와 관측량 계약을 정하고, §9의 첫 적용 항목을 선택한다.
2. 전역 ODE 오차가 필요하면 §4의 discrete-map 경로 또는 §5의 dense-reconstruction 경로를 채택한다.
3. 표현·연산자·모델을 바꾸면 §6을 적용하고, 축약과 적응 분기는 §§7–8의 추가 조건을 확인한다.
4. §10의 예제와 `REPRODUCE.md`로 식의 정확 검산을 재현한다. 실제 프로젝트 구현은 §9의 구체적 검증 대상으로 이어진다.

## 1. 수학적 대상과 컨벤션

한 **forward attempt**의 시간 $t$, 시작 상태 $y$, **$h>0$**, 상수 mass matrix $M$, frozen linear operator $L$, coefficient arrays를 고정한다. 기준 단계식은 실제 K-stage 좌표의

\[
D=M-h\gamma L,\qquad Y_i=y+\sum_{j<i}\alpha_{ij}k_j,
\]
\[
Dk_i=h f(t+c_i h,Y_i)
+hL\sum_{j<i}\Gamma_{ij}k_j+h^2g_i f_{t,0},
\qquad \Gamma_{ii}=\gamma.
\tag{1}
\]

이다. $L$은 제공된 frozen operator이며, 별도 근거가 있을 때만 $f_y(t,y)$와 동일시한다. Main, embedded difference 및 dense readout은 각각 다른 stage row다.

\[
y_+=y+\sum_i b_i k_i,
\qquad e_{\rm emb}=\sum_i\widetilde b_i k_i.
\tag{2}
\]

소스의 `btilde`는 이미 difference row다. K-stage에는 상태 단위가 들어 있으므로 식 (2)나 실제 `dense_d`에 $h$를 다시 곱하지 않는다. [P2]

계산된 단계에 hat을 붙이고

\[
r_i=\operatorname{rhs}_i(\widehat k_{<i})-D\widehat k_i,
\qquad d_i=k_i-\widehat k_i
\tag{3}
\]

로 정의한다. $r_i$는 **선언한 target equation**의 residual이다. 상태공간 $X$와 방정식공간 $E$의 norm은 별도로 지정한다. 일반 mass form에서 $[r_i]=[M][y]$, $[d_i]=[y]$, $[L]=[M]/\mathrm{time}$이고 $D^{-1}:E\to X$가 단위를 바꾼다. 물리적으로 서로 다른 단위의 성분은 명시한 reference scale로 정규화한 뒤 norm을 정의한다. 이 문서의 유한 예제는 무차원이다.

단계 정리에는 $D$의 가역성이 필요하다. $M$이 singular이어도 가역인 pencil에 관한 대수식은 성립한다. 전역 **ODE** 정리는 정칙한 finite-dimensional vector field와 초기값 문제에 적용한다. 일반 DAE에 적용할 때는 index, constraint와 consistent initial data에 맞는 flow/error 정리가 별도로 필요하다.

## 2. 정리 V1 — 미지의 정확 단계에 의존하지 않는 비선형 오차 구간

한 attempt에서 공통 norm을 쓰고

\[
\|D^{-1}v\|_X\le\kappa\|v\|_E,
\qquad \|r_i\|_E\le\eta_i
\tag{4}
\]

라는 유효한 witness를 가정한다. 앞선 단계의 오차 반경 $a_j$가 구해졌으면

\[
\widehat Y_i=y+\sum_{j<i}\alpha_{ij}\widehat k_j,
\quad R_i=\sum_{j<i}|\alpha_{ij}|a_j,
\quad Q_i=\overline B_X(\widehat Y_i,R_i)
\tag{5}
\]

를 만든다. $f(t+c_i h,\cdot)$가 $Q_i$의 근방에서 $C^1$이고, 그 안에서

\[
\beta_{ij}\ge
\sup_{z\in Q_i}
\|h(\alpha_{ij}f_y(t+c_i h,z)+\Gamma_{ij}L)\|_{X\to E}
\tag{6}
\]

가 성립한다고 하자. 그러면

\[
\boxed{
a_i=\kappa\left(\eta_i+\sum_{j<i}\beta_{ij}a_j\right)
\quad\Longrightarrow\quad \|d_i\|_X\le a_i.
}
\tag{7}
\]

**증명.** 첫 단계는 평가점이 정확히 같으므로 $d_1=D^{-1}r_1$이다. 앞선 단계의 결론을 가정하면 $Y_i-\widehat Y_i=\sum_{j<i}\alpha_{ij}d_j$로부터 정확 평가점과 연결 선분이 $Q_i$ 안에 있다. 두 단계식을 빼고 그 선분 위에서 미분을 적분하면

\[
Dd_i=r_i+\sum_{j<i}h(\alpha_{ij}\mathcal J_i+\Gamma_{ij}L)d_j,
\quad
\mathcal J_i=\int_0^1 f_y(t_i,\widehat Y_i+\theta(Y_i-\widehat Y_i))d\theta.
\]

식 (4), (6)을 적용하면 (7)이 된다. $Q_i$에는 이전 반경만 들어가므로 현재 미지 단계의 반경을 먼저 가정하는 순환이 없다. 모든 단계는 가역인 $D$와 이미 정해진 이전 단계로 순차적으로 정의된다. □

이 정리는 D8의 정확한 평균-Jacobian 항등식을 **실제로 평가 가능한 enclosure의 순서**로 바꾼다. 계산된 한 점에서의 Jacobian만으로는 식 (6)이 성립하지 않으며, callback의 정칙 영역과 그 구간의 derivative bound가 입력이다. 단계별 norm이 다르면 각 $\beta_{ij}$와 출력 row에 해당 norm transport를 넣는다.

출력 row $C$에 대해서는

\[
B_C=\sum_i\|C_i\|\,a_i
\tag{8}
\]

가 출력 오염의 상계다. Main에 $C=b$, embedded에 $C=\widetilde b$, dense output에 실제 dense row를 사용한다. 이때 $B_{\widetilde b}$는 **embedded estimator의 계산 오염**을 제한한다. Main method의 local truncation error는 별도의 양이다.

## 3. 정리 V2 — 계산된 adjoint까지 오차가 있어도 유지되는 signed 출력식

$f(t_i,\cdot)\in C^2(Q_i)$이고 $|f_{yy}|\le H_i$라 하자. 계산된 평가점의 Jacobian으로 block matrix를 만든다.

\[
\widehat{\mathcal B}_{ii}=D,
\qquad
\widehat{\mathcal B}_{ij}=-h(\alpha_{ij}\widehat J_i+\Gamma_{ij}L),\quad j<i.
\tag{9}
\]

$\widehat J_i=f_y(t_i,\widehat Y_i)$라면 Taylor의 적분 나머지로

\[
\widehat{\mathcal B}d=r+\nu,
\qquad \|\nu_i\|_E\le\zeta_i=\frac h2 H_iR_i^2.
\tag{10}
\]

근사 Jacobian $J_i^{\rm app}$를 쓰고 $|f_y(t_i,\widehat Y_i)-J_i^{\rm app}|\le\epsilon_{J,i}$가 알려져 있으면

\[
\zeta_i=h\left(\epsilon_{J,i}R_i+\frac12H_iR_i^2\right)
\tag{11}
\]

로 바꾼다. 임의의 output covector $\ell$와 계산된 stage adjoint $\psi$에 대해

\[
s^{\rm st}=C^*\ell-\widehat{\mathcal B}^{*}\psi
\tag{12}
\]

를 실제 dual residual로 정의하면

\[
\boxed{\ell^*Cd=\psi^*r+\psi^*\nu+(s^{\rm st})^*d,}
\tag{13}
\]
\[
\boxed{
|\ell^*Cd-\psi^*r|
\le\sum_i\left(\|\psi_i\|_{E^*}\zeta_i
+\|s_i^{\rm st}\|_{X^*}a_i\right).
}
\tag{14}
\]

**증명.** 식 (12)를 $d$와 pairing하고 (10)을 대입하면 (13)이다. 각 pairing에 dual norm inequality와 정리 V1의 반경을 사용하면 (14)가 된다. □

이로써 residual의 부호 상쇄는 중심값 $\psi^*r$에 남기고, 비선형 나머지와 부정확한 adjoint solve는 반경으로 감싼다. Affine field에서는 (
u=0), 정확 adjoint에서는 $s^{\rm st}=0$이며 둘 다 성립하면 signed identity가 정확한 출력 오차다. Residual이 box나 shared-parameter enclosure로 주어지면 $\psi^*r$ 자체를 그 enclosure에서 평가한다. 공통 오차를 독립 확률 변수로 바꾸는 가정은 필요하지 않다.

### 3.1 Target operator와 residual 부호를 맞추는 식

계산에 쓴 양과 target 사이 차이를 $\delta=\mathrm{target}-\mathrm{used}$라 하자. 동일 computed stage arguments와 coefficient arrays에서

\[
r_i^{\rm target}=r_i^{\rm used}
+h\delta f_i+h^2g_i\delta f_{t,0}
+h\sum_{j\le i}\Gamma_{ij}\delta L\widehat k_j
-\delta M\widehat k_i.
\tag{15}
\]

이는 RHS 차이와 $-(D-\widehat D)\widehat k_i$를 전개한 식이다. 특히 $j=i$ 항을 빼면 target shifted operator가 달라진다. 각 항을 한 번씩 $r^{\rm target}$에 넣거나, 같은 식의 별도 defect port로 유지한다.

현재 `residual_first.rs`의 projected residual은 **LHS−RHS**다. 식 (3)의 **RHS−LHS**에 연결할 때 부호를 바꿔야 한다. Projected stop 이후의 full-space validation과 lift/projection defect도 유지해야 한다. 작은 projected residual을 그대로 full-space $\eta_i$로 쓰는 조건은 확보되지 않는다. [P7]

### 3.2 실제 WRMS acceptance를 보호하는 충분조건

계산된 endpoint scale $\widehat S=\operatorname{diag}(\widehat s_a)>0$, $\widehat\varepsilon=\|\widehat e\|_{\widehat S}$를 기준으로

\[
\|e^*-\widehat e\|_{\widehat S}\le\rho,
\qquad
\max_a\frac{|s_a^*-\widehat s_a|}{\widehat s_a}\le\kappa_s<1
\]

이면

\[
\boxed{|\varepsilon^*-\widehat\varepsilon|
\le B_{\rm guard}:=
\frac{\rho+\kappa_s\widehat\varepsilon}{1-\kappa_s}.}
\tag{16}
\]

증명은 $S_*^{-1}\widehat S$와 $S_*^{-1}\widehat S-I$의 diagonal operator bound 및 triangle inequality다. 실제 코드의

\[
s_a=\mathrm{atol}_a+\mathrm{rtol}\max(|y_a|,|y_{+,a}|)
\]

에는 $|\delta s_a|\le\mathrm{rtol}\max(|\delta y_a|,|\delta y_{+,a}|)$가 적용된다. 따라서 main 오염도 embedded guard의 metric에 영향을 준다. $\widehat\varepsilon+B_{\rm guard}<1$이면 이 threshold는 accept 쪽으로, $\widehat\varepsilon-B_{\rm guard}>1$이면 reject 쪽으로 확정된다. Driver 전체를 보존하려면 `report.accepted`, finite-state 검사, endpoint clipping 등 다른 predicate도 보존해야 한다. [P1,P3,P4]

Endpoint의 zero scale은 해당 좌표 error가 정확히 0인 경우에만 0 기여로 처리하는 별도 규칙이다. 식 (16)의 양의 metric 전제로 덮지 않고 exact constraint로 처리한다. Guard interval이 threshold와 겹치면 같은 branch 비교를 확정하지 않고 추가 정밀화 또는 가능한 분기의 enclosure를 선택한다.

## 4. 정리 V3 — 단계의 오차를 최종 비선형 관측량으로 합성

$F_n:X_n\to X_{n+1}$를 유한한 고정 trace의 $C^2$ map이라 하자. 기준 궤적과 계산된 궤적을

\[
u_{n+1}=F_n(u_n),\quad e_n=u_n-Y_n,
\quad d_n=F_n(Y_n)-Y_{n+1}
\tag{17}
\]

로 정의한다. 여기서 $F_n$의 의미를 먼저 선택한다. **Exact ODE flow**를 택하면 ODE 오차를, **exact-stage method**를 택하면 그 numerical method와의 오차를 평가한다. Physical grid가 고정되지 않은 adaptive map을 비교하려면 시간·step size·history를 full state에 포함한다.

튜브 $|e_n|_n\le E_n$가 알려져 있고, 근사 tangent $B_n$이 $|DF_n(Y_n)-B_n|\le\epsilon_n$, $|D^2F_n|\le L_n$를 만족하면

\[
e_{n+1}=B_ne_n+d_n+R_n,
\qquad \|R_n\|_{n+1}\le\rho_n=
\epsilon_nE_n+\frac12L_nE_n^2.
\tag{18}
\]

Terminal goal을 $G$, $c=DG(Y_N)$, $|D^2G|\le L_G$라 하고 임의의 계산된 global adjoint $\lambda_n$에 대해

\[
s_n^{\rm gl}=B_n^*\lambda_{n+1}-\lambda_n,
\qquad s_N^{\rm gl}=c-\lambda_N
\tag{19}
\]

를 둔다. 그러면

\[
\begin{aligned}
G(u_N)-G(Y_N)={}&\lambda_0^*e_0+
\sum_n\lambda_{n+1}^*d_n\\
&+\sum_n\{\lambda_{n+1}^*R_n+(s_n^{\rm gl})^*e_n\}
+(s_N^{\rm gl})^*e_N+R_G,
\end{aligned}
\tag{20}
\]

$|R_G|\le L_GE_N^2/2$다. **증명:** 식 (18)을 $\lambda_{n+1}$와 pairing하고 $\lambda_n^*e_n$를 뺀 뒤 모든 $n$에 대해 합한다. 중간 endpoint가 telescope하며, terminal Taylor 식을 더하면 (20)이 된다. 공간 차원이 바뀌어도 typed map과 pairing이 맞으면 같은 증명이다. □

특히 중심값에서 벗어나는 반경은

\[
\mathcal R_{\rm gl}=
\sum_n(\|\lambda_{n+1}\|_*\rho_n+\|s_n^{\rm gl}\|_*E_n)
+\|s_N^{\rm gl}\|_*E_N+\frac12L_GE_N^2.
\tag{21}
\]

이다. $\Gamma_n\ge\sup\|DF_n\|$, $|d_n|\le D_n$가 동일 tube에서 유효하면 $E_{n+1}=\Gamma_nE_n+D_n$라는 전방 상계로 $E_n$를 만들 수 있다. 필요한 영역을 순차적으로 확보하거나 strict self-containment를 증명해야 한다.

### 4.1 Stage와 global adjoint의 실제 접합

ODE flow $F_n$, exact-stage map $Psi_n$, computed endpoint $Y_{n+1}$에 대해 한 local defect를

\[
d_n=\underbrace{F_n(Y_n)-\Psi_n(Y_n)}_{\tau_n}
+\underbrace{\Psi_n(Y_n)-Y_{n+1}}_{\eta_n}
\tag{22}
\]

로 분해한다. $\eta_n=C_m d_n^{\rm st}+\delta_n^{\rm out}$라면 정리 V2에 $\ell=\lambda_{n+1}$를 넣을 수 있다. 결과적으로 최종 goal의 signed 중심값은

\[
\boxed{
\widehat{\Delta G}=
\lambda_0^*e_0
+\sum_n\lambda_{n+1}^*\tau_n
+\sum_{n,i}\psi_{n,i}^*r_{n,i}
+\sum_n\lambda_{n+1}^*\delta_n^{\rm out}.
}
\tag{23}
\]

여기에 식 (21)과 모든 step의 식 (14)를 더한 반경을 붙인다. $\tau_n$, $e_0$, residual pairing 또는 output defect가 enclosure라면 그 pairing의 평가 반경을 추가한다. 동일 오차 항은 한 port에만 주입한다.

따라서 residual port의 최종 가중치는 $|b_i|$나 한 단계의 inverse gain만으로 정해지지 않는다. **시간 전파된 goal covector를 다시 stage graph로 역전파한 $\psi_{n,i}$**가 해당 port의 signed gain이다. 목표 output이 몇 개이고 그 가치가 충분할 때 사용하는 계산형이며, 보수적인 forward bound로 충분한 경우 global adjoint를 강제하지 않는다.

### 4.2 Tangent가 실제로 미분해야 하는 map

고정 $t,h,M,L$에서 stage tangent는

\[
D\delta k_i=hJ_i\left(v+\sum_{j<i}\alpha_{ij}\delta k_j\right)
+hL\sum_{j<i}\Gamma_{ij}\delta k_j+h^2g_iD_yf_{t,0}v.
\tag{24}
\]

$M,L$이 입력에 따라 재구성되면 추가로

\[
-\delta M\,k_i+h\sum_{j\le i}\Gamma_{ij}\delta L\,k_j
\tag{25}
\]

가 필요하다. Time, $h$, coefficient mode, controller·cache가 변하면 그 미분 또는 defect bound도 포함한다. Frozen-operator tangent는 그 operator를 고정한 map에 관한 것이다. Full adaptive driver의 미분과 연결하려면 실제 future dependencies를 모두 포함해야 한다.

## 5. 정리 V4 — dense reconstruction과 기존 slab observer를 잇는 경로

Exact ODE $y'=F(t,y)$와 piecewise $C^1$ reconstruction $U(t)$를 비교한다. 상수 가역 mass form $M y'=f$는 $F=M^{-1}f$로 정규화한다. $U$에는 유한 개의 알려진 jump를 허용한다. 비교 선분을 포함하는 tube에서 $F\in C^2$라 하고

\[
e=y-U,\quad r=F(t,U)-\dot U,\quad J=F_y(t,U),
\quad \nu=F(t,U+e)-F(t,U)-Je
\tag{26}
\]

로 두면 $\dot e=Je+r+\nu$, $|\nu|\le K_2(t)|e|^2/2$이다. 물리 reference가 연속인 reconstruction jump에서는

\[
j_k=U(t_k^-)-U(t_k^+),\qquad e(t_k^+)=e(t_k^-)+j_k.
\]

Terminal linear goal $\ell^Te(T)$, 연속인 piecewise $C^1$ approximate dual $\psi(t)$에 대해

\[
s=-\dot\psi-J^T\psi,\quad t_d=\ell-\psi(T),
\]
\[
\eta=\psi(0)^Te(0)+\int_0^T\psi^Tr\,dt
+\sum_k\psi(t_k)^Tj_k
\tag{27}
\]

로 정의하면

\[
\boxed{
\ell^Te(T)=\eta+\int_0^T\psi^T\nu\,dt
-\int_0^T s^Te\,dt+t_d^Te(T).
}
\tag{28}
\]

따라서 검증된 tube $|e(t)|\le a(t)$ 아래

\[
|\ell^Te(T)-\eta|
\le \|t_d\|_*a(T)+
\int_0^T\left[\|s\|_*a+\frac12\|\psi\|_*K_2a^2\right]dt.
\tag{29}
\]

**증명.** 각 연속 구간에서 $(\psi^Te)'=\psi^T(r+\nu)-s^Te$다. 적분하고 jump의 pairing 변화를 더하면 (28), dual norm을 취하면 (29)다. 실제 quadrature와 callback 평가에 불확실성이 있으면 $\eta$ 및 우변 적분의 enclosure를 사용한다. 비선형 terminal goal에는 그 Hessian 나머지를 더한다. □

Continuous residual과 adjoint를 통한 error representation은 선행 문헌의 방법이다. 여기서는 residual 부호, reconstruction jump, 계산된 adjoint residual, 비선형 나머지를 명시하여 VigilODE의 provider와 결합한다. [L3,L4]

### 5.1 이동 metric으로 tube를 확보하는 조건

$H(t)>0$가 piecewise $C^1$이고 비교 tube의 모든 mean Jacobian $A$에 대해

\[
\frac12(\dot H+A^TH+HA)\preceq\mu(t)H
\tag{30}
\]

이면

\[
D^+\|e\|_H\le\mu(t)\|e\|_H+\|r\|_H.
\]

$|r|_H\le\rho(t)$라 하고, scalar majorant를 아래 우변 또는 그 유효한 상계로 **정의**한다.

\[
a_{n+1}^{-}=
\exp\!\left(\int_{t_n}^{t_{n+1}}\mu\right)a_n^+
+\int_{t_n}^{t_{n+1}}
\exp\!\left(\int_s^{t_{n+1}}\mu\right)\rho(s)ds.
\tag{31}
\]

경계에서 $e^+=P e^-+j$, $\theta=\|P\|_{H^-\to H^+}$, $\beta\ge\|j\|_{H^+}$이면 $a^+=\theta a^-+\beta$로 잇는다. $\mu$는 $1/\mathrm{time}$, $\rho$는 norm/time, $\theta$는 무차원이다. $P=I$일 때도 metric이 달라지면 $\theta$가 1일 필요는 없다.

비순환적으로 적용하려면 먼저 callback domain 안의 candidate tube를 정하고, 그 전체에서 (30)과 residual bound를 확보한다. 실제 초기 오차에서 시작한 (31)이 candidate boundary에 닿기 전에 엄밀히 안쪽에 머무르면 first-exit argument로 tube 포함이 증명된다. 시간 node의 sample만으로 이 조건을 대신할 수 없다.

현재 `nonnormal_observers.rs`의 `MovingHMetricObserver`는 $\dot H$와 metric jump를 이미 다루며, sampled 경로는 diagnostic이다. `ValidatedSlabEnclosureObserver::step_slab_2x2`는 full-slab enclosure를 받는 **2×2** 경로다. 비선형 global theorem에 쓰는 `j_slab`은 시간 구간뿐 아니라 필요한 state tube의 Jacobian도 포함해야 한다. 이 provider의 source-level `Certified` 표기를 임의 차원·임의 callback의 인증으로 확대하지 않는다. [P8]

### 5.2 오차를 한 번씩 집계하는 두 가지 완전한 표현

| 표현 | total local error를 담는 양 | 필요한 근거 |
|---|---|---|
| §4의 discrete map | $\tau_n+\eta_n$ | ODE flow-minus-method defect, stage/solve 및 output defects, time-map propagation |
| §5의 reconstruction | $F(t,U)-\dot U$, reconstruction jumps | 실제 dense reconstruction, whole-slab residual, tube/stability witness |

Inexact stages로 만든 $U$의 true residual에는 그 stages의 효과가 이미 들어 있다. 이를 사용하면서 동일 solve error를 다시 전부 더하지 않는다. 사용 모델이 $F_{\rm used}$라면

\[
r=(F-F_{\rm used})(t,U)+[F_{\rm used}(t,U)-\dot U]
\tag{32}
\]

로 model defect와 numerical reconstruction defect를 정확히 분해할 수 있다.

## 6. 정리 V5 — 일반 mass form의 connection과 physical readout

State map과 equation map을 구별한다.

\[
P:V\to\bar V,\qquad U:E\to\bar E,
\]
\[
D=M-zL,\quad\bar D=\bar M-z\bar L,\quad z=h\gamma,
\]
\[
E_M=UM-\bar MP,\quad E_L=UL-\bar LP,
\quad E_D=UD-\bar DP=E_M-zE_L.
\tag{33}
\]

$D,\bar D$가 각 state/equation space 사이에서 가역이면

\[
\boxed{PD^{-1}-\bar D^{-1}U
=-\bar D^{-1}E_DD^{-1}.}
\tag{34}
\]

**증명.** 좌변에 왼쪽에서 $\bar D$, 오른쪽에서 $D$를 곱하면 $\bar DP-UD=-E_D$다. □

$M=\bar M=I, U=P$이면 D8의 resolvent connection으로 환원된다. General mass에서는 $P$와 $U$를 같은 map으로 놓을 이유가 없다. 독립적인 state coordinates와 equation preconditioning을 명시할 수 있다.

계산된 두 벡터와 residual

\[
\rho=b-D\widehat u,\qquad
\bar\rho=\bar b-\bar D\widehat{\bar u}
\]

에는 정확해를 모르는 상태에서도

\[
\boxed{
P\widehat u-\widehat{\bar u}
=\bar D^{-1}[Ub-\bar b-E_D\widehat u-U\rho+\bar\rho]
}
\tag{35}
\]

가 성립한다. 양변에 $\bar D$를 곱하고 두 residual 정의를 넣으면 바로 확인된다. Physical readout은

\[
\boxed{
C\widehat u-\bar C\widehat{\bar u}
=(C-\bar CP)\widehat u
+\bar C\bar D^{-1}[Ub-\bar b-E_D\widehat u-U\rho+\bar\rho].
}
\tag{36}
\]

따라서 representation defect, RHS transformation, 두 solve residual, readout mismatch를 각각 실제 위치에 주입할 수 있다. Stage RHS의 차이는 이전 stages에도 의존하므로 정리 V1의 triangular coupling을 함께 사용한다. $M$의 singularity 자체는 (34)–(36)을 막지 않지만, singular pencil에는 역행렬 식을 적용하지 않는다.

현재 `LinearTargetId::shifted`는 `I−hγJ`에 결합된다. 일반 `M−hγL`에는 represented target 또는 입증된 mass normalization이 필요하다. 읽은 small dense witness 생성은 $n\le8$ 범위다. `invariant_module.rs`의 trial-space image invariance $BV=VH$도 global quotient $WB=HW$와 구별하고, 후보의 full-space residual에는 $(I-VW)b$를 보존한다. [P5,P11]

## 7. 정리 V6 — rational observation과 연속적인 shift family

### 7.1 D10의 관계 안정화를 resolvent domain으로 확장

$R$을 commutative Noetherian ring, $A=\Sigma^{-1}R[x_1,\ldots,x_d]$라 하자. 유한 alphabet의 pullback $\alpha_a$가 실제로 $A\to A$의 endomorphism이고, $B_H$가 유한 초기 관측량의 길이 $H$ 이하 orbit으로 생성된 대수라 하자. 그러면

\[
I_H=(b\otimes1-1\otimes b:b\in B_H)
\subset A\otimes_R A
\tag{37}
\]

는 유한 $H_*$에서 안정화한다.

**증명.** $A\otimes_R A$는 두 변수 묶음의 polynomial ring을 양쪽 $\Sigma$에서 localization한 ring이므로 Noetherian이다. $I_H$의 증가열이 정지하며, $I_H=I_{H+1}$이면 $\alpha_a\otimes\alpha_a$가 $I_H$를 보존한다. 모든 더 긴 word의 difference가 같은 ideal 안에 있음을 귀납한다. 따라서 선언한 denominator가 unit인 모든 commutative test algebra에서 같은 유한 관측 관계가 전체 미래 관계를 결정한다. □ [L1]

무한한 $\Sigma$를 localization해도 Noetherian성은 유지된다. 별도로 확인할 것은 **공통 pullback domain, observation algebra의 finite type 여부, 실수 guard, inverse norm margin**이다. 다음 예가 이를 분리한다.

\[
F(x)=\frac{x}{1-x},\qquad F^n(x)=\frac{x}{1-nx}.
\tag{38}
\]

$k[x,(1-nx)^{-1}:n\ge1]$은 Noetherian이며 $F^*$에 닫혀 있다. 유한 개의 rational generators로는 새로운 모든 denominator factor를 역원으로 만들 수 없으므로 finite type은 아니다. $1/n\to0$ 때문에 모든 iterate가 공통으로 정칙인 0 주변의 열린 실구간도 없다. 초기 관측이 $x$이면 relation horizon은 이미 0이다. 이 예는 rational-domain 조건을 분리하는 예이며 현재 VigilODE method로 지정한 것은 아니다.

### 7.2 모든 admissible $h$를 한 번의 row closure로 처리

고정된 유한 operator family $B_a\in\operatorname{End}_R(R^d)$, 초기 observation rows $C$에 대해

\[
\mathcal O_H=\sum_{|w|\le H}\operatorname{row}_R(CB_w)
\tag{39}
\]

는 Noetherian $R$에서 안정화한다. Monic annihilator

\[
m_B(\lambda)=\lambda^m+a_1\lambda^{m-1}+\cdots+a_m,
\quad m_B(B)=0
\]

에 대해 $a_0=1$로 두고

\[
d_B(z)=\sum_{j=0}^{m}a_jz^j,
\qquad
P_B(z)=\sum_{r=0}^{m-1}z^r\sum_{j=0}^{r}a_jB^{r-j}
\tag{40}
\]

라 쓰면 coefficient cancellation과 annihilator로

\[
(I-zB)P_B(z)=d_B(z)I.
\tag{41}
\]

따라서 $z$가 central이고 $d_B(z)$가 unit인 모든 경우

\[
(I-zB)^{-1}=d_B(z)^{-1}P_B(z).
\tag{42}
\]

**귀결.** $\mathcal O_H$가 각 $B_a$에 닫히면 적절한 scalar extension 위에서 모든 허용 shift의 resolvent, 그 비가환 유한 곱과 선형결합에 닫힌다. Continuum의 $h$를 sampling할 필요가 없다. Cayley–Hamilton은 (40)의 annihilator를 공급한다. [L2]

Field 위에서 initial row rank가 $r>0$이면 최대 $d-r$번의 strict dimension increase 뒤에 닫힌다. DVR에서는 rank가 같아도 module이 다를 수 있으므로 이 dimension 판정을 그대로 쓰지 않는다. D10의 torsion/precision 정보를 보존한다.

$Z=\bigcap_w\ker(CB_w)$, $Q:V\to V/Z$라 하면

\[
QB_a=\bar B_aQ,\quad C=\bar C Q,
\quad
Q(I-zB_a)^{-1}=(I-z\bar B_a)^{-1}Q.
\tag{43}
\]

Field 위에서 마지막 식은 $Z$에 대한 block triangularity와 invertibility, 또는 (42)로 증명된다. 따라서 **고정된 family와 외부에서 주어진 admissible mode/shift word**에 대해 정확한 quotient가 된다. 각 mode에서 nonzero admissible shift 하나 이상과 그 unrestricted words를 허용하면, resolvent-invariant unobservable subspace와 $B_a$-invariant subspace도 같다. 역방향은 $T=(I-zB)^{-1}$, 유한차원 $T Z\subset Z\Rightarrow TZ=Z$, $B=(I-T^{-1})/z$로 증명한다. 제한된 controller language의 최소 realization에는 별도의 reachable-context 분석이 필요하다.

$M$이 가역이면 $B=M^{-1}L$로 normalized action에 이 정리를 적용할 수 있다. Unnormalized solve는 오른쪽의 $M^{-1}$, input과 residual ports까지 포함해야 한다. Family 자체가 매 상태에서 달라지는 경우에는 그 family의 공통 closure를 새로 입증해야 한다.

### 7.3 Adaptive shift와 formal precision의 추가 조건

$z=z(\xi)$가 full state에 의존할 때 $z=\bar z\circ q$로 factor하고 operator mode도 같은 quotient에서 결정되어야 같은 shift로 (43)을 사용할 수 있다. Physical $y=1$이 같아도 $h=1,2$인 $y'=-y$의 rational step은 각각 $1/2,1/3$이다. 현재 $h$가 같더라도 PI history가 다르면 다음 $h$가 달라질 수 있다.

Formal ring $R=k[[\epsilon]]$에서 denominator가 unit이면 reduction $R\to R/(\epsilon^n)$과 resolvent가 양립한다. Positive valuation denominator를 역원으로 만들면 precision을 잃을 수 있다. $D=\epsilon$의 $u=b/\epsilon$는 한 차수 손실의 정확한 예다. D10의 finite $B$-word module에 대한 Smith/Tor 정보는 그 선언된 module에 적용하며, 특정 제한된 shift language의 minimal module과 자동 동일시하지 않는다. Formal $\epsilon$은 floating roundoff나 실제 tolerance와 다른 변수다.

또한 formal jet equality만으로 analytic remainder를 알 수 없다. 예를 들어

\[
\frac1{1-h}-\sum_{j=0}^{p}h^j=\frac{h^{p+1}}{1-h}
\tag{44}
\]

에는 $1-h$의 실제 margin이 필요하다. `polynomial_resolvent.rs`가 유지하는 $q(1)$, relation-defect 및 original-space residual 조건을 보존할 이유가 여기에 있다. [P12]

## 8. 비선형 관측, 적응 분기와 물리 event의 연결

### 8.1 비선형 관측 대수의 closure와 수치 한 스텝의 connection

$q:V\to\bar V$와 두 ODE가 $Dq(y)f(y)=\bar f(q(y))$를 만족하고 해의 유일성이 적용되면 exact flow는 $q\phi_h=\bar\phi_hq$를 만족한다. 두 numerical maps의 defect는

\[
\chi_h(y)=q(\Psi_h(y))-\bar\Psi_h(q(y)).
\tag{45}
\]

각 map의 local flow error가 $\tau,\bar\tau$, 연결 선분의 $q$-Lipschitz bound가 $L_q$라면

\[
\|\chi_h(y)\|\le L_q\tau+\bar\tau.
\tag{46}
\]

증명은 중간에 $q\phi_h(y)=\bar\phi_hq(y)$를 넣는 두 항 분해다. Uniform $O(h^{p+1})$ 주장은 두 local constants가 관심 있는 stiffness family에서 uniform일 때 얻는다.

정확한 구별 예로 $y'=\lambda y$, $q(y)=y^2$, $z'=2\lambda z$를 택한다. $k[y^2]$는 Lie derivation에 닫히고 exact flow는 quotient된다. 그러나 Rosenbrock–Euler에서는

\[
\chi_h(y)
=\frac{y^2}{(1-h\lambda)^2}-\frac{y^2}{1-2h\lambda}
=-\frac{y^2(h\lambda)^2}{(1-h\lambda)^2(1-2h\lambda)}.
\tag{47}
\]

$y=1,h\lambda=-1$이면 $-1/12$이다. 따라서 nonlinear algebra reduction을 실제 같은-tableau stepping에 옮길 때 (45)를 별도로 검사하거나 오차 port로 넣는다. Affine stage transport의 긍정 결과 및 B-series의 affine-equivariance 정리는 이와 다른 정확한 적용 범위를 갖는다. [L5]

C2 diffeomorphism에서는

\[
D\bar f(q(y))=Dq\,Df\,(Dq)^{-1}
+D^2q[f,(Dq)^{-1}(\cdot)]
\tag{48}
\]

이다. Frozen Jacobian을 similarity로만 옮기면 두 번째 항이 빠질 수 있다. $q(y)=y^2$, $y>0$, $f=1$에서는 이 curvature term으로 $D\bar f=1/y$가 생긴다. $y=1,h=1/4$의 Rosenbrock–Euler chart defect는 정확히 $-5/48$이다.

### 8.2 Algorithmic trace의 실제 상태

필요한 full state의 후보는

\[
\xi=(t,y,h,\mathrm{controller\ history},\mathrm{reuse/Krylov},
\mathrm{output\ cursor},\mathrm{model\ epoch},\mathrm{route\ state})
\tag{49}
\]

다. 선언한 cost/diagnostic이 관측되거나 다음 guard에 영향을 주면 그 정보도 포함한다. 이는 미래 dependency의 목록이며 모든 구현 byte를 강제로 보존한다는 뜻은 아니다.

현재 소스는 rejection에서 physical $(t,y)$와 Krylov snapshot을 복구하면서 controller, proposed $h$, counters와 diagnostics를 바꾼다. 따라서 rejected attempt도 full-state transition이다. `switching.rs`의 epoch, step ratio, reference age, dimension, normalized displacement, cooldown·reentry 상태도 trace contract의 입력이다. [P1,P3,P6]

D8의 factor theorem을 다음처럼 사용한다. Reachable states에서 관측 $O$, guard의 enabledness와 priority/tie policy, 각 transition $F_a$가

\[
O=\bar Oq,\qquad
\operatorname{guard}=\overline{\operatorname{guard}}q,
\qquad qF_a=\bar F_aq
\tag{50}
\]

를 만족하면 초기 state의 대응에서 모든 유한 attempt word와 선언한 output이 보존된다. 증명은 첫 guard와 transition square에서 시작하는 귀납이다. Approximate transport는 각 continuous guard의 margin과 state-error bound를 함께 유지하는 동안 적용한다. Discrete epoch·dimension·identity 검사는 정확히 유지한다.

Guard equality를 독립적으로 보존해야 하는 최소 예는 $q(x)=x^2$, guard $x>0$이다. $1,-1$은 같은 observation과 서로 다른 branch를 갖는다. Equality ideal은 관련 없는 ordered predicate를 자동 보존하지 않는다. 같은 accept/reject label도 $h$의 동일성을 보장하지 않으므로, §4에서 공통 grid를 조건으로 삼거나 (49)를 사용해야 한다.

### 8.3 모델에 실제 event가 있을 때의 추가 계약

ODE 자체의 guard $g(t,x)=0$, reset $R(t,x)$, pre/post fields $f^-,f^+$를 다루는 경우, 고립된 transversal event에 대해

\[
d_{\rm ev}=g_t+g_x f^-\ne0,
\qquad
\Xi=R_x+
\frac{(f^+-R_xf^--R_t)g_x}{d_{\rm ev}}
\tag{51}
\]

가 standard saltation matrix다. $\delta\tau=-g_x\delta x^-/d_{\rm ev}$로 event-time 변화를 구하고, perturbed event로 이동하여 reset한 뒤 nominal comparison time으로 되돌리면

\[
\delta x^+=R_x\delta x^-+(R_xf^-+R_t-f^+)\delta\tau
=\Xi\delta x^-
\]

를 얻는다. Dual은 $\psi^- =\Xi^T\psi^+$로 옮긴다. [L6]

Quantitative first-order contract에는 C2 regularity, nearby trajectories가 같은 고립 event를 통과하는 조건, finite event count와 $|d_{\rm ev}|\ge\nu_{\rm ev}>0$, quadratic remainder bound를 넣는다. $x'=a>0$에서 $x=0$을 지나 $x'=b>0$로 바뀌고 reset이 identity이면 $\Xi=b/a$다. 실제 endpoint $x(T)=b(T+x_0/a)$를 미분해 확인할 수 있다. 이 식은 물리 event adapter를 설계할 때의 조건부 전달식이다. 현재 읽은 algorithmic accept/reject나 sampled switch에 이 식을 자동 적용하지 않는다.

### 8.4 원래 FRG의 region과 witness가 맡는 역할

여기서 region은 $(t,y,h,L,M,H,\mathrm{epoch},\mathrm{history})$ 중 선언한 데이터에서 denominator margin, derivative enclosure, metric 및 guard 조건이 함께 유효한 부분집합이다. Region은 서로 겹칠 수 있고, 그 위의 residual·gain witness는 작은 region으로 restriction된다. Connection은 실제 $P,U,q$와 식 (35), (45)의 defect로 구현되는 수학적 사상이다.

동일한 physical observable을 표현하는 두 local enclosure는 overlap에서 양립해야 한다. 양쪽 witness가 실제로 유효하면 그 intersection도 유효하고, 공집합이면 모델 identity·평가·전제 중 적어도 하나가 불일치한다. Local witness의 존재만으로 전역 state나 bound를 붙이지 않고, overlap의 동일 관측 및 transition compatibility를 확인한다. 이 구체적 witness 계약이 original FRG의 overlapping diagram을 VigilODE에 연결하며, 새 topos나 locale runtime을 구현의 전제조건으로 만들지 않는다.

## 9. VigilODE 프로젝트 전달 계약

### 9.1 우선순위와 실제 소비자

| 순서 | 실제 코드의 소비자/공급자 | 이번에 전달할 수학적 결과 | 다음 구현에서 확보할 증거 |
|---|---|---|---|
| **1** | `sequential.rs` → `finish_step`; `integrate.rs::sequential_matrix_free_adaptive_inner` | V1/V2: main·embedded·dense 오염 및 stage adjoint | 동일 attempt의 true residual, current target/epoch/metric, 순차 derivative enclosure, 출력 row |
| **1** | `norms.rs`, `adaptive.rs`, `switching.rs` | 식 (16), (49)–(50): 실제 metric의 guard margin과 trace | positive/zero scale 분기, all selected predicates, rejection history, clipping과 priority |
| **2** | dense output + `nonnormal_observers.rs` | V4: full-slab residual과 error tube의 합성 | reconstruction derivative, state-tube Jacobian, metric path·jump, 실제 2×2 provider 적용성 |
| **2** | `residual_first.rs`, `invariant_module.rs`, `residual_gain.rs` | V5: projected/represented solve에서 physical readout까지 | 부호 변환, 같은 iterate/epoch, $(I-VW)b$, 별도 state/equation maps, original-space residual |
| **2** | `polynomial_resolvent.rs` | V6: rational domain과 all-shift closure | 공통 operator family, annihilator/defect, denominator 및 inverse-gain witness |
| **3** | `laguerre_adjoint.rs`, `transform_bound.rs` | V2/V3의 signed defect 합성 | recurrence·coefficient·truncation·summation의 구분과 각 output port |
| 조건부 확장 | 모델/좌표 adapter, 물리 event adapter | 식 (45)–(51) | 정확한 map과 readout, curvature·event-time remainder, transversality |

표의 순서는 수학적 dependency와 실제 읽은 consumer로 결정했다. 모든 module을 동시에 활성화하는 계획이 아니다. 우선 첫 행의 작은 통합으로 단계별 $\eta_i$와 출력별 $B_m,B_e$를 연결하면, 현재 inner-tolerance heuristic과 endpoint contamination 사이의 구체적인 공백을 채울 수 있다.

### 9.2 최소 입력·출력 명세

아래 항목은 새 Rust API가 이미 존재한다는 주장이 아니라 **구현에 전달하는 의미 명세**다. 기계가 읽을 수 있는 같은 내용은 `VIGILODE_FRG_CONTRACTS.json`에 있다.

| 계약 | 필수 입력 | 출력 및 상태 |
|---|---|---|
| Attempt context | source revision, operator/model/metric identity, $t,y,h>0,M,L$, K-tableau identity, callback domain | 동일 target을 가리키는 attempt record |
| Stage enclosure | true residual enclosure, inverse-gain witness, earlier radii, derivative-domain enclosure | $a_i,R_i,Q_i$, 혹은 정확한 missing witness |
| Output certificate | 실제 output row, stage bounds 또는 signed stage adjoint, Hessian/Jacobian error, dual residual | central value와 radius, 또는 conservative forward bound |
| Guard certificate | endpoint/embedded enclosure, scale semantics, all selected guard predicates, priority | 확정된 branch 또는 threshold overlap |
| Connection | state map $P$, equation map $U$, target pencil, $E_M,E_L$, residuals, physical readout | 식 (35)–(36)의 exact expression/enclosure |
| Global goal | fixed grid 또는 full-state admitted trace, reference map의 의미, initial enclosure, propagation/tube, $\tau$ 또는 whole-slab residual | goal 중심값·반경과 적용 interval/trace |
| Evidence status | 각 leaf의 verified/estimated/unavailable 상태와 범위 | 모든 필요한 leaf가 충족될 때 해당 수학적 bound를 보증 |

Estimated witness에서 계산된 값도 유용한 diagnostic으로 남긴다. 그것을 Verified로 바꾸려면 해당 leaf의 의미론적 근거가 필요하다. Snapshot hash는 operator identity를 결합하지만, derivative tube나 inverse-gain 부등식을 증명하지 않는다.

### 9.3 최소 구현 검증 사례와 실패 판정

1. **정확한 선형 문제:** main·embedded 각각의 stage transfer를 direct block solve와 대조한다. $L\ne J$와 noncommuting blocks를 포함한다. 성공 기준은 선언한 norm·부호·output row의 일치다.
2. **비선형 3-stage fixture:** §10의 rational fixture에서 V1 radius와 V2의 중심값+remainder를 확인한다. Mean Jacobian을 frozen $L$로 대체하는 구현은 이 fixture로 구별한다.
3. **Inexact dual:** 임의 perturbation을 adjoint에 넣고 $s^{\rm st}$ 항을 포함했을 때 enclosure가 유지되는지 확인한다.
4. **Metric과 guard:** positive scale variation, zero-scale exact constraint, threshold overlap을 구별한다. Main bound 없이 embedded vector만으로 guard를 확정하는 경로는 거부한다.
5. **Mass connection:** singular $M$이지만 regular pencil인 예, 서로 다른 $P,U$, readout mismatch를 검사한다. Pencil singularity는 domain failure로 반환한다.
6. **Adaptive attempt:** rejection 뒤 physical state가 같아도 history가 달라지는 fixture를 사용한다. 같은 guard label과 같은 $h$를 구별하고, 선택한 observables에 rejected work를 포함하면 그 비용도 유지한다.
7. **Global budget:** exact-method comparison과 exact-ODE comparison의 목표를 구별한다. $\tau$ 또는 reconstruction residual이 없으면 ODE error certification을 완료로 표시하지 않는다.

이 항목은 후속 코드 작업의 acceptance target이다. 이번 연구에서 실제 Rust 테스트가 통과했다는 증거로 사용하지 않는다.

### 9.4 정확도와 비용을 연결하는 이론적 예산

고정된 current witnesses가 residual port $i$에 nonnegative goal/guard gain $\omega_i^{(q)}$를 주면, 허용 residual $\eta_i$는

\[
\sum_i\omega_i^{(q)}\eta_i\le B_q
\quad(q=\mathrm{main,embedded,goal,\ldots})
\tag{52}
\]

를 만족하도록 배분할 수 있다. 비선형에서는 gains·radii가 $\eta$에 의존할 수 있으므로 후보 예산으로 새 enclosure를 구성하고 그 same candidate의 부등식을 확인한다. D8의 고정-gain convex 배분식은 그 고정 조건 아래 재사용한다.

비용 비교는 동일 physical goal·오차 기준에서 RHS/JVP, setup/reuse, inner iterations, rejection, enclosure·adjoint·transport 비용을 모두 포함한다. 이론상 상계가 작아졌다는 사실만으로 비용 개선을 결론내리지 않는다. 첫 구현은 값싼 forward stage bound가 충분한 경우와 goal adjoint를 계산할 가치가 있는 경우를 구별하도록 설계하는 것이 합리적이다.

## 10. 판별 예제, 검산과 근거 상태

이번 계산은 Python 3.12.14, SymPy 1.14.0에서 exact rational 또는 symbolic arithmetic으로 수행했다. 세 script의 **167개 assertion**이 통과했다. 여기에는 matrix entry별 검사가 포함되므로 167개 독립 정리나 실험으로 해석하지 않는다.

| 실행 | assertion 수 | 실제 검사한 내용 |
|---|---:|---|
| `work/global_defects_exact.py` | 22 | 비선형 stage tube, main/embedded adjoint, inexact dual residual, nonlinear 3-step goal, embedded/LTE 분리 |
| `work/algebra_connection_checks.py` | 114 | annihilator/resolvent, 비가환 mode quotient, singular-mass connection, computed residual/readout 부호, rational iterates $1\le n\le8$, guard/history |
| `VIGILODE_FRG_exact_checks.py` | 31 | nonlinear observation/coordinate defect, formal remainder $1\le p\le6$, continuous dual/jump, moving metric, event derivative, typed mass example |

첫 번째와 세 번째는 Mathbox v2 runner의 completed manifest와 기록 검사를 갖는다. 두 번째는 native constructor가 기록한 실제 command/exit 및 exact JSON을 보존했다. Wolfram Language로 nonlinear connection 두 식, 두 rational example, continuous goal $1/3$, event derivative $b/a$를 별도 계산해 같은 결과를 얻었다. 실행 입력과 출력은 `evidence/wolfram/`에 보존한다. 최초 CAS 호출의 free-symbol diagnostic과 그 선언을 정리한 후속 결과도 구별해 기록했다.

### 중요한 판별값

- $y'=\lambda y, q(y)=y^2$의 같은-tableau connection은 $y=1,h\lambda=-1$에서 **$-1/12$**다.
- $y'=1, q(y)=y^2, y=1,h=1/4$의 nonlinear chart connection은 **$-5/48$**다.
- $y'=y^2, y(0)=1, U=1, T=1/4, \psi=1$에서 실제 goal error는 **$1/3$**, residual 중심값은 **$1/4$**, nonlinear·dual correction은 **$1/12$**다.
- $y'=t(1-t)$, $h=1$의 Heun/Euler pair에서는 embedded difference가 **0**, 실제 flow-minus-main defect가 **$1/6$**이다. 이 예는 해당 pair에 관한 것으로, RODAS5P에 대한 동일한 반례로 확대하지 않는다.
- $B_K=\left(\begin{smallmatrix}-1&K\\0&-1\end{smallmatrix}\right)$에는 $\det(I-B_K)=4$이지만 inverse off-diagonal은 $K/4$다. Denominator nonzero와 uniform norm gain은 별도다.

일반 명제의 근거는 본문의 증명이다. 유한 exact 계산은 위 식과 사례의 검산이며, 현재 solver의 floating arithmetic·실행 정확성 또는 수렴률을 검증하지 않는다.

### 독립 검토에서 반영한 수정

Fresh-context proof review 한 번으로 stage induction, local/global/continuous adjoint의 부호, localization, all-shift closure, mass-pencil 및 tube 적용 조건을 검토했다. 원래 stage note가 norm 상계에 $h$를 쓰면서 forward-step 부호를 다시 명시하지 않은 부분을 발견하여 **$h>0$**를 본문과 수정된 note에 명시했다. Scalar majorant는 RHS로 정의하거나 그 상계로 택하도록 명료화했고, formal-precision 결론은 선택한 $B$-word module의 범위로 한정했다. Raw review packet과 verdict, 수정 대응은 `work/proof_review.md`, `evidence/REVIEW_RESOLUTION.md`에 보존한다. 이 검토는 proof-assistant certificate와 다른 근거다.

## 11. 단일 R1–R10 루프의 완료 내용

| 단계 | 실제 수행과 산출물 |
|---|---|
| **R1 연구 위치·계약** | VigilODE만 대상으로 기존 D8/D10을 확장하고, 이론·exact checks·전달 문서로 완료 범위를 고정. `WORK_SCOPE.md` |
| **R2 근거·재사용** | D8/D10 원문 및 current refs, 15개 source snapshots, 원 논문과 Stacks의 필요한 정리 읽기. Source/문헌 대응 보존 |
| **R3 주장·전제 정렬** | K-stage, target residual sign, $h>0$, state/equation norm, reference map, identity/domain/guard의 조건 분리 |
| **R4 표현 탐색** | local residual-to-goal, discrete/continuous global error, rational quotient와 mass connection의 세 경로를 구성하고 판별 예제 선택 |
| **R5 구성적 유도** | V1–V6 및 nonlinear coordinate/event 연결의 증명·반례·bound를 실제 유도 |
| **R6 독립 검증** | Native constructor와 source mapper의 자료를 통합하고 fresh-context proof review 한 번 수행. Forward-step 전제 수정 반영 |
| **R7 판별 계산** | 세 exact scripts의 167 assertions 및 Wolfram 교차 계산. Solver simulation은 이 단계의 산출물에 포함되지 않음 |
| **R8 결과 판정** | 명시 조건 아래 정리 채택. Counterexample의 범위 확정. Publication novelty나 새 strong no-go 주장은 채택하지 않음 |
| **R9 정식 결과·연결** | 본 전달서, machine-readable 계약, 실제 소비자/공급자 대응 및 후속 implementation acceptance targets 작성 |
| **R10 종료·보존** | Source·증명·검산·review·재현 명령·manifest를 한 묶음으로 보존. 이번 한 루프를 종료 |

다음 프로젝트 작업의 구체적 시작점은 **선정한 문제군에서 current inverse gain과 stage derivative enclosure를 공급하여 V1/V2를 `finish_step` 및 adaptive-inner consumer에 연결하는 것**이다. Generic callback 전체에 대한 enclosure, 임의차원의 certified slab provider, 일반 singular DAE 확장과 실제 equal-accuracy cost 측정은 그 후속 작업의 명시된 의무다. 이 문서가 그 구현이나 실험의 완료를 대신하지 않는다.

## 12. 출처와 재사용 identity

### 선행 연구 원문

| 문서 | SHA-256 | 이번에 사용한 결과 |
|---|---|---|
| D8 `FRG_DAD_D8_vigilode_structural_analysis_20261130.md` | `c7fa7827d8b2e3c89562cec6ec02dbbc161d28852314f3f1194320e097d68515` | K-stage residual, W-tree/guard, resolvent 및 metric 계약 |
| D10 `FRG_DAD_D10_integrated_formulation_20261130.md` | `a5147fc7108b54140fabef61d8d0a3cc8d0e9f1187422395acbdc5610fc3653a` | T2 finite-module precision, T4 typed defect composition |
| `D10_FINAL_CLOSEOUT.md` | `27d0041af0413ffc0bc819bf8f2be4c9f75f4774948c9f45625e97cfdeb4937d` | F1 relation stabilization, F2–F5 finite generation와 precision의 구별 |

해당 원문은 `inputs/`에 보존한다. 모든 과거 노드를 재검증한 것이 아니라 필요한 전제를 재사용했다.

### 문헌: exact implication과 사용 범위

- **[L1]** [The Stacks Project, Lemma 10.31.1, tag 00FN](https://stacks.math.columbia.edu/tag/00FN). 2026-11-30 HTML 확인. Polynomial extension과 임의 localization의 Noetherian성에 사용. Relation stabilization과 finite observation-algebra generation을 동일시하지 않는다.
- **[L2]** [The Stacks Project, Section 10.16, Lemma 10.16.1, tag 05G6](https://stacks.math.columbia.edu/tag/05G6). 2026-11-30 HTML 확인. Commutative ring 위 Cayley–Hamilton에서 annihilator를 얻는 데 사용. 식 (40)–(43)은 본문에서 직접 전개했다.
- **[L3]** Yang Cao, Linda Petzold, *A Posteriori Error Estimation and Global Error Control for Ordinary Differential Equations by the Adjoint Method*, SIAM J. Sci. Comput.26(2),359–374(2004), DOI10.1137/S1064827503420969. [저자 제공 원문](https://people.cs.vt.edu/~ycao/publication/siam_42096.pdf), §2.1 Eqs.(4)–(7) 확인. Adjoint residual representation의 선행 결과이며, 본문의 residual sign·명시적 나머지는 직접 유도한다. 논문의 probabilistic estimate는 사용하지 않는다.
- **[L4]** Hendrik Ranocha, Jan Giesselmann, *Stability of step size control based on a posteriori error estimates*, [arXiv:2307.12677v3](https://arxiv.org/html/2307.12677v3), §2.1 Lemma2.1 및 controller formulation 확인. Reconstruction residual과 stability estimate의 연결에 사용. Explicit RK controller의 특정 안정성 판정을 VigilODE의 모든 controller로 확대하지 않는다.
- **[L5]** Robert I. McLachlan, Klas Modin, Hans Munthe-Kaas, Olivier Verdier, *B-series methods are exactly the affine equivariant methods*, [arXiv:1409.1019v2](https://arxiv.org/html/1409.1019v2), Definitions2.1–2.3 및 Theorem2.4 확인. 모든 차원의 smooth formal integrator-map sequence에 관한 affine-equivariance 결과다. Nonlinear chart나 full adaptive driver에 대한 정리로 사용하지 않는다.
- **[L6]** Nathan J. Kong, J. Joe Payne, James Zhu, Aaron M. Johnson, *Saltation Matrices: The Essential Tool for Linearizing Hybrid Dynamical Systems*, [arXiv:2306.06862v1](https://arxiv.org/html/2306.06862v1), §III-A/B Definition2, Eq.(2), transversality 조건 확인. 출판 정보는 Proceedings of the IEEE112,585–608(2024), DOI10.1109/JPROC.2024.3440211. 본문 식 대조의 기준 버전은 v1 HTML이다.

Exa는 affine-equivariance 원전, Parallel은 adjoint/residual 문헌, SciSpace는 hybrid/event 관련 연구의 탐색에 사용했다. 채택한 외부 정리는 위 primary source의 실제 본문과 비교했다. SciSpace discovery record는 theorem-level verification으로 승격하지 않았다. 전 분야의 novelty search를 수행한 것은 아니며, 이번 기여는 선행 도구와 현재 VigilODE의 명시적 합성이다.

### Pinned 프로젝트 소스

모든 아래 링크의 commit은 `933922495045796c99c530b0f1f1efd8fec83ed0`이다.

- **[P1]** [integrate.rs](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-integrators/src/integrate.rs): adaptive-inner consumer, rejection/rollback 및 driver predicates.
- **[P2]** [sequential.rs](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-integrators/src/sequential.rs): 실제 K-stage와 output assembly.
- **[P3]** [adaptive.rs](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-integrators/src/adaptive.rs): controller history와 clipping 처리.
- **[P4]** [norms.rs](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-core/src/norms.rs): endpoint/iteration norm 및 zero-scale 의미.
- **[P5]** [residual_gain.rs](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-core/src/residual_gain.rs): target/metric/epoch identity, small dense witness, correction transport.
- **[P6]** [switching.rs](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/vigilode-coupled/src/switching.rs): guarded protocol와 route memory.
- **[P7]** [residual_first.rs](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/vigilode-coupled/src/residual_first.rs): projected residual 부호와 iterate/epoch 결합.
- **[P8]** [nonnormal_observers.rs](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-core/src/nonnormal_observers.rs): moving metric, sampled diagnostic, 2×2 validated slab.
- **[P9]** [laguerre_adjoint.rs](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-core/src/laguerre_adjoint.rs): signed recurrence error와 다른 error component의 구분.
- **[P10]** [transform_bound.rs](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-core/src/transform_bound.rs): declared operator class의 coefficient-error bound.
- **[P11]** [invariant_module.rs](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-core/src/invariant_module.rs): image-invariant trial chart와 original-space residual.
- **[P12]** [polynomial_resolvent.rs](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-integrators/src/polynomial_resolvent.rs): polynomial relation, denominator margin, conditional inverse bound.
- **[P13]** [g4_s5b0_inner_tolerance.rs](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-integrators/src/g4_s5b0_inner_tolerance.rs): 기존 per-stage WRMS heuristic의 명시된 범위.
- **[P14]** [DYNAMICS.md](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/research/dynamics_symbolic_validation_20261028/theory/DYNAMICS.md): 기존 logarithmic-norm 및 symbolic execution 이론.
