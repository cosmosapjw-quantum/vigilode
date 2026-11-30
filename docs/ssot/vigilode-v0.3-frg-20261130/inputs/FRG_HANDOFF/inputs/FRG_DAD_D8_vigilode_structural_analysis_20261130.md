# FRG–DAD D8 — VigilODE의 구조 보존, 단계 잔차 전달, 적응 제어

2026-11-30, Asia/Seoul. 선행 노드: D7 및 D7-P. 이번 단위는 D8의 이론 정식화와 정확한 유한 계산이다.

## 0. 결과와 근거 상태

이번 노드에서 완성한 연결은 **연산자·단계 표현 → 선언한 입력과 출력의 보존 → 단계 의존성을 통한 잔차 전달 → 오차 가중치의 운반 → 적응 분기의 보존**이다. 현재 읽을 수 있는 VigilODE 연구 브랜치에서 실제 소비자를 선택했고, 그 소스가 명시한 내부 잔차 휴리스틱과 endpoint error 사이의 공백을 계산 가능한 정리로 연결했다.

핵심 산출물은 (i) 실제 mass-form Rosenbrock 단계에 맞는 비가환 block-triangular 잔차 전달식, (ii) main/embedded/dense 출력별 오차 예산과 조건부 최적 잔차 배분, (iii) W-colored-tree closure 및 실제 단계 축약 충분조건, (iv) weak stage order의 입력-출력 관측 해석, (v) metric/guard를 포함한 적응 알고리즘의 정확·근사 quotient, (vi) stiff order reduction을 보여주는 닫힌식이다.

문헌의 W-trees, WSO, 내부 안정성, 잔차 추정, adaptive control을 재사용한다. 이 보고서의 증명과 계산은 현재 FRG–DAD/VigilODE 연결을 직접 구성한 것이며, 새 이론의 우선권을 주장하지 않는다. 이론 정리와 정확 예제는 **derived / exact checked**이고, 소스 대응은 **source-inspected**이다. Rust 구현의 실행 정확성, solver 수렴률 측정, 실제 비용 감소, 사용자의 현재 로컬 checkout은 이번 결과의 근거에 포함되지 않는다.

## 1. 기준 입력과 실제 소스

D7-P 보고서 `FRG_DAD_D7P_algebraic_realization_20261130.md`를 다시 읽고 bytes를 확인했다: SHA-256 `f9e52f53299408d4a03de597d59efcf8290ce1b9469bbe7f16f639486c2cf4a4`, 24,266 bytes. D7 보고서는 `8ef2515f875616866dcd6590fd4c5aaf466b1fc4a5cd2f70844997dddaedd841`, 24,380 bytes이다. 기존 D1–D6은 D7/D7-P의 명시된 의존 결과로 재사용하며, 그 노드 전체를 이번에 재검증했다고 주장하지 않는다.

GitHub에서 별도로 확인한 두 기준은 다음과 같다.

| 역할 | ref / commit |
|---|---|
| 공개 default branch 기준 | `main`: `8d0c79184e09efb5bdadc24a6315c60a71a44264` |
| 이번 고급 모듈 적용의 기준 | `research/switcher-v2-20261103`: `933922495045796c99c530b0f1f1efd8fec83ed0` |

두 버전을 혼합하지 않는다. 아래 고급 구현에 관한 내용은 두 번째 commit에 관한 것이다. 29개 관련 소스 snapshot의 실제 bytes와 반환된 Git blob identity를 대조했고, 개별 SHA-256과 경로를 재현 묶음의 `d8_sources/SOURCE_MANIFEST.json`에 보존했다.

가장 직접적인 소비자는 `crates/rodas5p-integrators/src/integrate.rs::sequential_matrix_free_adaptive_inner`와 `sequential.rs::sequential_matrix_free_step_with_inner_forcing_and_residual_accounting`이다. `g4_s5b0_inner_tolerance.rs`는

\[
\tau_{\mathrm{limit}}=\frac{0.1}{\|b\|_1}\min(1,\mathrm{err})^{6/5}
\tag{1.1}
\]

를 per-stage WRMS residual heuristic으로 명시한다. 이는 endpoint-error bound가 아니라는 소스의 구분은 타당하다. `residual_gain.rs`는 현재 연산자·shift·model epoch·frozen metric에 결합된 선형계 correction을 제공한다. 읽은 sequential/adaptive 경로에서 이 witness와 다단계 출력 전파가 직접 합성되어 있지는 않았다. 이 두 결과를 합성하는 것이 D8의 구체적인 적용 대상이다. [C1–C4]

## 2. 실제 단계식, 변수, 단위

상수 mass matrix \(M\), 단계 동안 고정된 선형 연산자 \(L\), 시간 간격 \(h>0\)를 둔다. source의 정확한 K-stage 좌표는

\[
D=M-h\gamma L,\qquad
Y_i=y+\sum_{j<i}\alpha_{ij}k_j,
\]
\[
Dk_i=h f(t+c_i h,Y_i)
 +hL\sum_{j<i}\Gamma_{ij}k_j+h^2g_i f_{t,0}.
\tag{2.1}
\]

여기서 \(g_i=\sum_j\Gamma_{ij}\), \(\Gamma_{ii}=\gamma\)이다. \(L\)은 실제로 제공된 frozen Jacobian/JVP 연산자다. 별도의 일치 가정 없이는 \(L=D_yf(t,y)\)라고 놓지 않는다. 소스는 explicit Jacobian 또는 JVP를 받아서 사용하지만 callback의 수학적 정확성이나 선형성을 자동 증명하지 않는다.

출력은

\[
y_+=y+\sum_i b_i k_i,\qquad
e_{\mathrm{emb}}=\sum_i\widetilde b_i k_i.
\tag{2.2}
\]

이 보고서에서 \(\widetilde b\)는 **이미 difference/error row**이다. 별도 embedded solution weight는 \(\widehat b\)라 쓰고, 해당 pair에서는 \(\widetilde b=b-\widehat b\)이다. Continuous extension의 계수도 runtime K 좌표의 `dense_d`를 쓴다. 이 좌표에서는 다시 \(h\)를 곱하지 않는다. [C2,C5]

정규화된 ODE에서는 \([k_i]=[y]\), \([L]=\mathrm{time}^{-1}\), \([f]=[y]/\mathrm{time}\), \([f_t]=[y]/\mathrm{time}^2\)이다. 질량·좌표 단위를 가진 일반 \(M\)에서는 \([Dk_i]=[M][y]\), \([L]=[M]/\mathrm{time}\), \([f]=[M][y]/\mathrm{time}\)이며 잔차의 단위도 \([M][y]\)다. 같은 수치 norm을 쓰려면 state와 equation-space의 scale을 구별해야 한다.

실제 단계 정리는 모든 \(D\)가 가역이고 필요한 \(f\)가 정의되면 성립한다. \(M\)이 singular이어도 이 유한 단계식의 항등식은 유효하지만, 그것만으로 DAE의 consistent initial data, index, constraint preservation, convergence가 해결되지는 않는다.

## 3. 중심 정리: 단계 잔차를 모든 출력으로 전달하기

한 attempt의 \(t,y,h,L,M\)과 coefficient arrays를 고정한다. \(k\)는 (2.1)의 정확한 단계, \(\widehat k\)는 계산된 단계다. 잔차와 오차의 부호를

\[
r_i=\operatorname{rhs}_i(\widehat k_{<i})-D\widehat k_i,
\qquad d_i=k_i-\widehat k_i
\tag{3.1}
\]

로 정한다. 실제 적용에서 \(r_i\)는 선언한 target operator와 RHS에 대한 true residual 또는 그 상계여야 한다.

### 정리 3.1 — 비선형 단계의 정확한 block identity

두 단계점 사이의 선분에서 \(f\)가 \(C^1\)이라고 하자. 다음 평균 Jacobian을 둔다.

\[
\mathcal J_i=\int_0^1D_yf\bigl(t+c_i h,
 \widehat Y_i+\theta(Y_i-\widehat Y_i)\bigr)\,d\theta,
\]
\[
H_{ij}=h(\alpha_{ij}\mathcal J_i+\Gamma_{ij}L),\quad j<i.
\tag{3.2}
\]

그러면

\[
Dd_i=r_i+\sum_{j<i}H_{ij}d_j.
\tag{3.3}
\]

\(\mathcal D=\operatorname{diag}(D,\ldots,D)\), \(\mathcal K_{ij}=D^{-1}H_{ij}\) for \(j<i\), 나머지는 0으로 두면

\[
\boxed{
d=(I-\mathcal K)^{-1}\mathcal D^{-1}r
 =\left(\sum_{m=0}^{s-1}\mathcal K^m\right)\mathcal D^{-1}r.}
\tag{3.4}
\]

선언한 출력 행렬 \(C\)에 대해

\[
\boxed{\Delta o=(C\otimes I)
 \left(\sum_{m=0}^{s-1}\mathcal K^m\right)\mathcal D^{-1}r.}
\tag{3.5}
\]

**증명.** 두 단계식을 빼면 \(Dd_i=r_i+h[f(t_i,Y_i)-f(t_i,\widehat Y_i)]+hL\sum_{j<i}\Gamma_{ij}d_j\)이다. 선분 적분과 \(Y_i-\widehat Y_i=\sum_{j<i}\alpha_{ij}d_j\)를 대입하면 (3.3)이 된다. \(\mathcal K\)는 strictly lower block triangular이므로 물리 연산자 block들이 서로 가환하지 않아도 \(\mathcal K^s=0\)이다. 따라서 유한 geometric sum이 정확한 역행렬이다. 마지막으로 출력의 선형 결합을 취한다. □

선형 \(f(t,y)=Jy+g(t)\)에서는 \(\mathcal J_i=J\)여서 전달행렬을 직접 구성할 수 있다. 비선형에서는 평균 Jacobian이 미지수다. (3.5)는 정확한 항등식이지만, frozen \(L\)만 대입한 수치값이 곧 엄밀한 상계는 아니다. 유효한 enclosure, Lipschitz bound, 또는 명시적인 nonlinear remainder가 필요하다.

\(C\)에는 main row \(b^T\), error row \(\widetilde b^T\), 실제 사용하는 dense-output rows를 모두 넣는다. 이 방식에서 residual은 하나의 무형식적 숫자가 아니라 **어느 단계에 주입되고 어느 출력에서 읽히는지 지정된 입력**이 된다.

### 계산 가능한 전방 상계와 후방 가중치

단계별 state norm과 equation norm을 명시하고

\[
\|D^{-1}v\|_i\le \kappa_i\|v\|_{r,i},\qquad
\|H_{ij}u\|_{r,i}\le \beta_{ij}\|u\|_j,
\quad \|r_i\|_{r,i}\le\eta_i
\]

라고 하자. 그러면

\[
a_i=\kappa_i\left(\eta_i+\sum_{j<i}\beta_{ij}a_j\right)
\tag{3.6}
\]

가 \(\|d_i\|_i\)의 상계다. \(\ell_i^{(o)}\)가 해당 stage norm에서 목표 출력 norm으로 가는 출력 가중치의 상계라면

\[
B_o=\sum_i\ell_i^{(o)}a_i
     =\sum_j\omega_j^{(o)}\eta_j.
\tag{3.7}
\]

이를 직접 전개하는 대신, 뒤에서 앞으로

\[
q_j^{(o)}=\ell_j^{(o)}+
 \sum_{i>j}q_i^{(o)}\kappa_i\beta_{ij},
\qquad \omega_j^{(o)}=q_j^{(o)}\kappa_j
\tag{3.8}
\]

를 계산하면 된다. 같은 norm에서 scalar output weights만 쓰면 \(\ell_i=|b_i|\)다. Metric이 다르면 transport factor가 \(\ell_i,\beta_{ij}\)에 들어간다. 식 (3.6)과 (3.8)은 동일한 유한 삼각 전파의 전방·후방 표현이다.

이미 얻은 개별 `VerifiedCorrection`이 \(\|D^{-1}r_i\|_i\le\varepsilon_i\)를 제공한다면 \(a_i=\varepsilon_i+\kappa_i\sum\beta_{ij}a_j\)를 쓸 수 있다. 개별 correction은 **계산된 이전 단계로 구성한 RHS**에 대한 것이므로 downstream term은 여전히 필요하다.

선형 문제에서 한 scalar goal \(\ell^*\sum b_i d_i\)에 대해서는 전체 stage block matrix \(\mathcal B=\mathcal D(I-\mathcal K)\)의 adjoint equation

\[
\mathcal B^*\psi=b\otimes\ell
\]

을 풀면 \(\ell^*\Delta y=\psi^*r\)가 정확하다. 이는 해당 goal을 실제로 평가할 이유가 있을 때 쓰는 대안 계산형이며, 모든 consumer에 adjoint를 의무화하지 않는다.

### 결함의 위치와 단위

여기서 \(\delta\)를 target quantity minus used quantity로 정의하자. RHS 평가 오차 \(\delta f_i\)는 \(h\delta f_i\), partial-time derivative 오차는 \(h^2g_i\delta f_t\), frozen operator 변경 \(\delta L\)은 전체 \(h\sum_{j\le i}\Gamma_{ij}\delta L\,\widehat k_j\), mass 변경은 \(-\delta M\widehat k_i\)의 equation forcing으로 나타난다. 이 부호로 computed-system residual에 더하면 target residual이 되어 (3.4)에 함께 넣을 수 있다. 선형계 잔차, 모델/선형화 결함, 시간미분 근사, 부동소수점 누적 오차는 같은 현상이 아니며 각각의 크기와 근거를 기록한다.

## 4. 정확 반례와 잔차 배분의 구성

### 4.1 외부 안정함수와 대각 inverse gain만으로는 부족하다

\[
\alpha=\begin{pmatrix}0&0&0\\0&0&0\\K&-K&0\end{pmatrix},
\quad\Gamma=I_3,\quad b^T=(0,0,1),\quad K>0.
\tag{4.1}
\]

잔차가 없으면 \(k_1=k_2\), 따라서 세 번째 RHS도 첫 번째와 같아진다. 모든 비선형 \(f\)와 공통 frozen \(L\)에 대해 이 방법은 정확히 한 단계 Rosenbrock–Euler로 축약된다.

하지만 \(f(y)=\lambda y\), \(L=\lambda\), \(z=h\lambda\), \(W=1-z\)에서 식 (3.1)의 잔차를 허용하면

\[
y_+-\widehat y_+
=\frac{zK}{W^2}r_1-\frac{zK}{W^2}r_2+\frac1W r_3.
\tag{4.2}
\]

\(z=-1\)이면

\[
R(-1)=\frac12,\quad \|b\|_1=1,\quad |W^{-1}|=\frac12,
\]
\[
y_+-\widehat y_+=-\frac K4r_1+\frac K4r_2+\frac12r_3.
\tag{4.3}
\]

즉, nominal nonlinear step의 정확한 축약조차 독립 residual ports의 축약을 보장하지 않는다. 식 (3.8)이 내놓는 scalar 최악 출력 gain은 \(K/4,K/4,1/2\)이다. 이는 소스의 \(\|b\|_1\) 기반 휴리스틱을 endpoint bound로 바꾸려면 stage coupling을 포함해야 함을 보여주는 정확 예제다. 이 예는 일반적인 불가능성 정리가 아니다.

### 4.2 조건부로 최적인 잔차 예산

양의 출력 가중치 \(\omega_i\)가 주어지고 \(\sum_i\omega_i\eta_i\le B\)를 요구한다고 하자. 반복풀이의 비용을 실제 측정 이전의 가정으로

\[
\mathcal W(\eta)=\sum_i a_i\log\frac{r_i^{(0)}}{\eta_i},
\quad a_i>0,
\tag{4.4}
\]

로 모델링하면, 내부해는

\[
\boxed{\eta_i^*=\frac{a_i B}{\omega_i\sum_j a_j}.}
\tag{4.5}
\]

**증명.** \(-a_i\log\eta_i\)는 엄밀히 볼록하다. Lagrangian 미분은 \(-a_i/\eta_i+\lambda\omega_i=0\)이고, 비용이 각 \(\eta_i\)에 대해 감소하므로 budget은 등호다. 따라서 \(\lambda=(\sum a_i)/B\)이고 (4.5)를 얻는다. □

Main/embedded 두 예산이면 내부 KKT 식은

\[
\eta_i^*=\frac{a_i}
 {\lambda_m\omega_i^{(m)}+\lambda_e\omega_i^{(e)}}.
\tag{4.6}
\]

상·하한이 있으면 그 active constraints를 포함한다. \(\omega_i=0\)인 단계는 해당 출력 budget이 제한하지 않으므로 별도 channel 또는 상한을 사용한다. Roundoff floor가 최소 잔차를 강제하면 최소 가능한 budget \(\sum\omega_i\eta_i^{\rm floor}\)부터 검사할 수 있다.

이는 현재 solver의 최적 parameter를 알아냈다는 뜻이 아니다. **출력 gain과 비용 모델이 주어졌을 때** 균등 배분보다 합리적인 배분식을 도출한 것이다. 실제 소비자에서 \(a_i\), setup/reuse cost, rejected work, bound 계산 비용을 확인해야 G0의 동일 목표 오차당 비용 개선을 판단할 수 있다.

고정 tolerance, regular nonstiff regime에서 embedded error가 \(O(h^5)\)이고 전달 gain이 균일 유계이면 소스의 \(\mathrm{err}^{6/5}\)는 \(O(h^6)\) solve contamination과 양립한다. Gain이 \(O(h^{-r})\)라면 같은 잔차 크기는 \(O(h^{6-r})\)로 전달될 수 있다. 따라서 지수만으로 stiff-uniform 5차를 주장하지 않는다.

## 5. W-colored trees: 필요한 정확한 대수

자율계, identity mass, frozen \(L\), characteristic-zero coefficients에서

\[
k=hF(y+\alpha k)+h\Gamma Lk
\]

를 formal series로 전개한다. Black node는 \(f\)의 미분, white unary node는 \(L\)을 뜻한다. [L1]

\[
\phi(\bullet)=e,\qquad
\phi(\circ[t])=\Gamma\phi(t),\qquad
\phi(\bullet[t_1,\ldots,t_m])
=\prod_j^{\odot}\alpha\phi(t_j).
\tag{5.1}
\]

따라서 실제 coefficient reachable space는

\[
V_0=\operatorname{span}\{e\},\qquad
V_{n+1}=\operatorname{span}
 \left(V_n,\Gamma V_n,\operatorname{alg}(\alpha V_n)\right),
\quad R_W=\bigcup_nV_n.
\tag{5.2}
\]

여기서 \(\operatorname{alg}\)는 unit을 포함하는 Hadamard algebra closure다. 각 유한 차원 단계의 basis를 써서 이 closure를 계산할 수 있고, 차원이 더 커지지 않으면 모든 생성연산에 닫혀 있으므로 종료한다. 전체 \(R_W\) 자체가 Hadamard algebra일 필요는 없다.

One-hole contexts의 선형 작용은 \(\Gamma\)와

\[
\operatorname{diag}(q)\alpha,
\qquad q\in\operatorname{alg}(\alpha R_W)
\tag{5.3}
\]

로 생성된다. 출력 행렬 \(C\)에서 시작해 이 map들을 오른쪽으로 곱하는 finite row closure를 구하고, 그 공통 kernel을 \(N_W\subset R_W\)라 하면 tree-context Hankel rank는 \(\dim(R_W/N_W)\)다. 증명은 reachable column과 future-context row의 factorization 및 분리성이다. 이 quotient는 추상 multilinear term realization을 주지만, 같은 차원의 ordinary Rosenbrock/W tableau로 다시 표현된다는 일반 정리는 여기서 도출되지 않는다.

실제 단계식의 보존을 보장하는 계산 가능한 **충분조건**은 block-indicator \(P\)에 대해

\[
\alpha P=P\bar\alpha,\quad
\Gamma P=P\bar\Gamma,\quad
c=P\bar c,\quad g=P\bar g,\quad U=P\bar U,
\quad\bar C=CP.
\tag{5.4}
\]

\(U\)는 선언한 input/residual port의 stage injection이다. \(P\)는 stage를 복제하므로 componentwise \(f\)와 가환한다. (5.4)를 reduced stage 식에 대입하고 triangular solve의 유일성을 쓰면 \(k=P\bar k\)와 모든 출력의 동등성을 얻는다. \(c,g\)는 비자율계의 서로 다른 시간·시간미분 입력을 보존한다. 같은 stage 시각은 이 조건의 일부일 뿐이다.

Exact-J order와 arbitrary-L W-order 역시 다르다. 예를 들어 한 단계 \(\alpha=0,\Gamma=1/2,b=1\)은 \(L=J\)일 때 2차이지만 \(L=0\)이면 Euler다. 부록 A에는 비가환 \(J,L\)에 대한 4차까지의 전개, 13개 4차 항, W-order 조건과 3→2 실제 축약 예를 포함했다.

## 6. 실제 RODAS5P fixture에서 얻은 판정

Fixture의 SHA-256은 `211255f6125b648c6955833c3da537d9c031ec78168b2918563c29fa88c8bce6`이다. 소스가 사용하는 raw 문자열에서 runtime coordinates로 가는 식은

\[
\Gamma=(\gamma^{-1}I-C_{\rm raw})^{-1},\quad
\alpha=A_{\rm raw}\Gamma,\quad\beta=\alpha+\Gamma,
\]
\[
b^T=b_{\rm code}^T\Gamma,\quad
\widetilde b^T=e_8^T\Gamma,\quad
D_{\rm dense}=H\Gamma.
\tag{6.1}
\]

소스는 이를 binary floating arithmetic으로 계산한다. 이번 exact 실험은 **각 십진 문자열을 정확한 유리수로 올린 별도 모델**이다. 알 수 없는 원래 이상적 계수를 복원하거나 Rust bit-level 실행을 재현한 것이 아니다.

시간 \(c\)로 시작하는 stage partition은

\[
\{1\},\{2\},\{3\},\{4\},\{5\},\{6,7,8\}
\]

이며, \(\alpha,\Gamma\) block-sum refinement 한 번 뒤 모두 singleton이 된다. 마지막 block으로 가는 \(\alpha\)의 row 6,7,8 합은

\[
0,\qquad\gamma,\qquad2\gamma+\gamma^2(C_{\rm raw})_{7,6}.
\tag{6.2}
\]

입력 계수는 \(0.21<\gamma<0.22\), \(-29<(C_{\rm raw})_{7,6}<-28\)이므로 각각 0, 양수, 음수다. 이 분리는 작은 roundoff cancellation에 기대지 않는다. 따라서 동일한 \(c=1\)만으로 마지막 세 단계를 합치는 block-copy 축약은 성립하지 않는다.

동일한 유리수 모델의 \((\beta,e,C_{\rm out})\) chain realization은 rank 8이다. \(p=1000003\)에서 모든 분모가 가역임을 확인하고, \(\mathbb Q\)의 coefficient transformation과 독립 finite-field transformation이 일치함을 검사했다. Reachability, observability, Hankel의 8×8 minor determinant는 각각 `835645`, `27117`, `117485` mod p다. 따라서 이 모델의 rational rank 8은 정확히 증명된다.

그러나 \(\beta_{2,1}=\gamma(3+\gamma(C_{\rm raw})_{2,1})\)는 약 \(6.18\times10^{-17}\)의 작은 비영값이다. 이 사실은 rank 결과를 이상적 RODAS5P tableau의 최소 단계 수나 수치적 rank로 해석하면 안 되는 이유다. 현재 결론은 **즉시 사용할 수 있는 단순 block merge가 확인되지 않았고, literal lift의 chain rank는 8**이라는 범위다. 8-stage 병렬화의 가능성·불가능성이나 속도는 여기서 판정하지 않는다.

## 7. Weak stage order를 관측 이론으로 연결하기

Ordinary RK에서 \(c=Ae\)라 두고

\[
\tau^{(k)}=Ac^{\odot(k-1)}-\frac1k c^{\odot k},
\]
\[
K_q=\operatorname{span}\{A^j\tau^{(k)}:0\le j<s,1\le k\le q\},
\quad N_C=\bigcap_{j=0}^{s-1}\ker(CA^j).
\tag{7.1}
\]

그러면

\[
\boxed{C(I-zA)^{-1}\tau^{(k)}\equiv0\ (k\le q)
\iff K_q\subseteq N_C.}
\tag{7.2}
\]

**증명.** \(z=0\) 근방에서 resolvent를 전개하면 모든 \(CA^j\tau^{(k)}=0\)이 필요하다. Cayley–Hamilton 때문에 처음 \(s\)개의 power만 검사하면 모든 power에 확장된다. 그러면 근방의 수렴 series가 0이고, rational identity이므로 정의된 모든 resolvent 점에서 0이다. □

\(C=b^T\)이면 이 조건은 기존 WSO이다. Biswas–Ketcheson–Seibold–Shirokoff의 Definition 1.1, Eq.(4), Lemma 3.4에서 invariant-space 구조를 확인했다. [L2] D7-P와의 연결은 **초기 입력 \(e\)뿐 아니라 stage defect \(\tau^{(k)}\)를 입력으로 선택하는 것**이다. Adaptive method에서는 \(b\)와 \(\widetilde b\)를 함께 관측한다. 이 조건은 선형 stiff-defect cancellation이며, nonlinear all-tree quotient에 필요한 ideal 조건과 같지 않다.

정확 예는

\[
A=\begin{pmatrix}1/4&-1/4\\1/4&3/4\end{pmatrix},
\quad b^T=(1/2,1/2),\quad\widehat b^T=(1,0),
\quad\widetilde b^T=b^T-\widehat b^T=(-1/2,1/2).
\]

\(\tau^{(2)}=(-1/4,1/4)^T\), \(A\tau^{(2)}=\tau^{(2)}/2\)이고

\[
zb^T(I-zA)^{-1}\tau^{(2)}=0,\qquad
z\widetilde b^T(I-zA)^{-1}\tau^{(2)}=-\frac{z}{2(z-2)}\ne0.
\tag{7.3}
\]

Main method는 2차, embedded solution은 1차이며, main의 WSO는 2다. 한편

\[
b^T(\tau^{(2)}\odot\tau^{(2)})=\frac1{16}\ne0
\]

이므로 invisible direction은 Hadamard ideal이 아니다. Scalar stability는 midpoint의 \((1+z/2)/(1-z/2)\)와 같지만 nonlinear tree rank는 2다. 이것으로 main stiff cancellation, nonlinear reduction, embedded preservation을 하나의 점수로 합칠 수 없음을 구체적으로 알 수 있다.

## 8. 해석적 실현과 stiff-uniform 오차

닫힌 연산자 \(T:D(T)\subset X\to X\), \(S:D(S)\subset Y\to Y\), bounded \(W:X\to Y\)에 대해 \(WD(T)\subset D(S)\), \(E=WT-SW\)가 graph-bounded라고 하자. \(R_T(a)=(I-aT)^{-1}\), \(R_S(a)=(I-aS)^{-1}\)가 존재하면

\[
\boxed{WR_T(a)-R_S(a)W=aR_S(a)ER_T(a).}
\tag{8.1}
\]

이는 \((I-aS)W=W(I-aT)+aE\)에 두 resolvent를 곱한 것이다. \(R_T(a)X\subset D(T)\)를 통해 모든 곱의 정의역이 명시된다. Powers와 proper rational functions에는 telescoping과 partial fractions를 적용한다. \(E=0\)이면 같은 pole domain에서 rational method가 정확하게 intertwine한다.

\(E\)가 graph-bounded일 뿐이면 \(TR_T(a)=(R_T(a)-I)/a\) 때문에 전체 \(X\)-operator norm에서 \(O(h)\)가 자동으로 나오지 않는다. 균일한 입력 graph regularity 또는 더 강한 defect norm이 필요하다. 물리 graph norm에는 \(\|x\|+t_*\|Tx\|\)처럼 reference time을 넣는다.

### A-stability와 classical order가 충분하지 않은 정확 예

2-stage Gauss RK는 classical order 4이고

\[
R_G(z)=\frac{z^2+6z+12}{z^2-6z+12}
\]

는 A-stable이다. 무차원 구간 \([0,1]\)에서

\[
y'=\lambda(y-t^3)+3t^2,\quad y(0)=0,
\quad h=1/N,\quad\lambda=-N^3
\]

를 택하면 정확해는 \(t^3\)인데, 수치해 minus 정확해는

\[
\boxed{e_N=-\frac{1-R_G(-N^2)^N}{72N}
       =-\frac1{6N^2}+O(N^{-3}).}
\tag{8.2}
\]

증명은 Gauss의 cubic stage defect \(h^3(-\sqrt3/36,\sqrt3/36)^T\), 정확 quadrature, finite geometric sum을 사용한다. 부록 B에 전체 유도를 넣었다. 정확한 stage solve를 \(N=1,\ldots,8\)에서 \(\mathbb Q(\sqrt3)\)로 계산해 닫힌식과 일치시켰다. 이 계산은 floating error-rate fitting이 아니다.

이는 알려진 stiff order-reduction 현상의 직접 구성이다. 고정 \(\lambda\)에서의 4차 수렴과 모순되지 않는다. \(\lambda\)와 \(h\)가 함께 변하는 family의 균일성 문제다. 물리 단위는 \(h=t_*/N\), \(\lambda=-N^3/t_*\), \(y=Y_*(t/t_*)^3\)로 복원된다.

반대로 PR family \(y'=\lambda(y-\phi)+\phi'\)에서 quadrature order \(p\), WSO \(q\ge p\), \(\phi\in C^{p+1}\), 모든 허용 \(z\)에 대한 \(|R(z)|\le1\)와 \(\|zb^T(I-zA)^{-1}\|\le B\)를 가정하면 Taylor remainder와 (7.2)로

\[
|e_N|\le |e_0|+C T h_{\max}^{p}
\tag{8.3}
\]

를 얻는다. \(C\)는 그 domain의 \(\lambda\)와 독립이다. 이 긍정 정리의 범위는 명시한 PR family다. Nonlinear PDE나 singular-mass DAE에 자동 확장하지 않는다.

Fixed accepted grid에서 일반 recurrence \(e_{n+1}=S_ne_n+d_n\)의 해는

\[
e_N=\Phi_{N,0}e_0+\sum_{n=0}^{N-1}\Phi_{N,n+1}d_n.
\tag{8.4}
\]

균일한 physical-time stability bound와 \(d_n=O(h_n^{p+1})\)가 함께 있어야 전역 \(p\)차를 얻는다. 이 grid-wise 정리와 두 adaptive run이 같은 grid를 고르는 정리는 별도다.

## 9. 적응 알고리즘의 quotient와 guard 보존

정확한 vector-field quotient \(Qf(x)=g(Qx)\)와 \(QL=\bar LQ\)는 triangular Rosenbrock stage에서 \(Qk_i=\bar k_i\)를 준다. Mass가 있으면 \(QM=\bar M Q\)도 필요하다. 증명은 각 stage equation에 \(Q\)를 적용하고 가역성과 induction을 쓰는 것이다. Affine-relatedness/B-series 자연성에 관한 기존 문헌과 일치하는 방향이며, 여기서는 필요한 단계식을 직접 증명한다. [L3]

그러나 이 state quotient만으로 controller를 quotient할 수는 없다. 실제 controller의 상태에는 previous accepted error와 step ratio, last rejected trial, last accepted step, pending rejection 등이 들어간다. Output clipping과 Krylov rollback도 미래 attempt에 영향을 준다. [C6]

### 정리 9.1 — deterministic guarded algorithm의 factor 조건

전체 algorithm state를 \(\xi\), mode/guard label을 \(a\), transition을 \(F_a\), 관측을 \(O\), quotient를 \(q\)라 하자. 모든 reachable state에서

\[
O=\bar Oq,\qquad
\operatorname{guard}(\xi)=\overline{\operatorname{guard}}(q\xi),
\qquad qF_a=\bar F_a q
\tag{9.1}
\]

가 성립하고 초기 state가 대응하면, 모든 유한 attempt word, accept/reject, 선언한 outputs가 보존된다.

**증명.** 초기 관측과 guard가 같으므로 첫 label이 같다. Transition square가 가환하므로 다음 상태도 대응한다. Induction을 반복한다. □

이 구조는 finite control modes에 continuous history가 붙은 transducer일 수 있다. Finite mode labels만으로 물리 상태공간의 유한 Markov partition이 생기는 것은 아니다. 이는 D2의 witness-language 관점을 실제 solver 제어에 적용할 정확한 범위다.

### 정확한 state quotient라도 accept/reject가 달라지는 예

\(y'=-y\), \(z'=-100z\), \(Q(y,z)=y\), Heun main/Euler embedded, \(h=1/100\), absolute tolerance \(1/10\), relative tolerance 0으로 둔다. 초기 \((1,z_0)\)에서

\[
y_+=\frac{19801}{20000},\qquad
e_{\mathrm{emb}}=(1/20000,z_0/2),
\]
\[
\varepsilon^2=\frac1{8000000}+\frac{25}{2}z_0^2.
\tag{9.2}
\]

\(z_0=0\)과 \(z_0=1\)의 reduced physical output은 같지만 full WRMS는 각각 accept와 reject를 낸다. 관측 quotient가 어떤 error norm을 보존하는지 명시해야 하는 구체적 이유다.

### Positive WRMS metric의 이동과 분기 여유

\(S=\operatorname{diag}(s_a)>0\), \(\|v\|_S=\|S^{-1}v\|_2/\sqrt d\)라 하자. \(\widetilde e=e+\delta e\), \(\rho=\|\delta e\|_S\),

\[
\max_a\frac{|\widetilde s_a-s_a|}{s_a}\le\kappa<1
\]

이면

\[
\boxed{|\|\widetilde e\|_{\widetilde S}-\|e\|_S|
\le \frac{\rho+\kappa\|e\|_S}{1-\kappa}.}
\tag{9.3}
\]

**증명.** \(\|\widetilde S^{-1}S\|\le(1-\kappa)^{-1}\), \(\|\widetilde S^{-1}S-I\|\le\kappa/(1-\kappa)\)를 이용해 두 normalized vectors의 차이를 triangle inequality로 평가한다. □

실제 scale \(s_a=\mathrm{atol}_a+\mathrm{rtol}\max(|y_a|,|y_{+,a}|)\)에는

\[
|\delta s_a|\le\mathrm{rtol}\max(|\delta y_a|,|\delta y_{+,a}|)
\]

를 쓸 수 있다. 따라서 main-output bound도 estimator metric의 불확실성에 영향을 준다. \(\varepsilon<1\)이고 (9.3)의 우변이 \(1-\varepsilon\)보다 작으면 accept guard가 보존된다. \(\varepsilon>1\)에도 같은 거리 조건으로 reject guard가 보존된다. Threshold 위에서는 작은 오차만으로도 분기가 바뀔 수 있다.

같은 accept/reject가 step size까지 같다는 뜻은 아니다. Unclipped PI 법칙 \(h_+=h\,\theta\,\varepsilon^{-\alpha}\varepsilon_{\rm prev}^{\beta}\)에서는

\[
|\delta\log h_+|\le |\delta\log h|
 +|\alpha|\frac{|\delta\varepsilon|}{\min(\varepsilon,\widetilde\varepsilon)}
 +|\beta|\frac{|\delta\varepsilon_{\rm prev}|}
 {\min(\varepsilon_{\rm prev},\widetilde\varepsilon_{\rm prev})}
\tag{9.4}
\]

이며 양의 denominator와 같은 smooth branch가 필요하다. 다중 guard에서는 각 guard의 Lipschitz bound와 경계까지의 거리를 같은 방식으로 추적한다. 따라서 근사 transport는 유한한 기간의 guard-margin statement이지 무조건적 symbolic conjugacy가 아니다. Adaptive control을 별도 dynamical system으로 다루는 관점은 기존 이론이다. [L4,L5]

현재 endpoint `step_error_wrms`는 scale 0에서 error도 정확히 0이면 contribution 0, 그렇지 않으면 infinity로 처리한다. 반면 iteration norm과 `FrozenMetric`은 양의 scale을 요구한다. Zero-scale coordinate는 (9.3)의 범위 밖이며, 정확한 좌표 제약으로 별도 취급한다. [C3,C4]

## 10. 기존 구조 모듈에서 단계 출력까지의 연결

| 기존 제공자 | 현재 수학적 객체 | D8에서 합성하는 대상 |
|---|---|---|
| `invariant_module.rs` | invariant image \(BV\approx VH\), reduced resolvent | RHS의 range defect와 원래 residual을 (3.4)에 입력 |
| `polynomial_resolvent.rs` | polynomial relation \(q(B)\)와 resolvent candidate | full-space relation/denominator의 근거를 유지하고 norm을 운반 |
| `complex_shift_jet.rs` | complex poles·weights와 원래 잔차 enclosure | 각 pole의 gain 및 합산 cancellation/상계를 출력별로 보존 |
| `trace_quotient.rs` | all-complex multiplicity-weighted polynomial aggregate field | 이 aggregate가 목표일 때의 field defect를 시간 전파식에 입력 |
| `residual_gain.rs` | 한 현재 선형계의 correction witness | later-stage 의존성과 main/embedded/dense 행을 함께 합성 |

구체적으로 invariant-image candidate

\[
z=(I-\sigma H)^{-1}Wb,\qquad \widehat x=Vz,
\quad E=BV-VH
\]

의 full-space residual은 정확히

\[
\boxed{b-(I-\sigma B)\widehat x
=(I-VW)b+\sigma E z.}
\tag{10.1}
\]

따라서 \(WV=I\), \(BV=VH\)만으로 arbitrary RHS의 정확한 해를 얻는 것은 아니다. \((I-VW)b\)가 남는다. 또한 invariant-image 관계를 left quotient 관계 \(WB=HW\)로 바꿔 쓰지 않는다. 이 residual을 현재 operator inverse gain으로 바꾸고 (3.4)에 넣으면 structural solver와 실제 출력의 연결이 완성된다. [C7]

`residual_gain.rs`의 현재 구현은 \(n\le8\), dense 2×2 interval inverse, 선언된 isolated small blocks, 일부 shifted dense의 signed logarithmic norm bound를 지원한다. Shifted API의 target은 \(I-h\gamma J\)이며 일반 \(M-h\gamma J\)를 자동 포괄하지 않는다. Assembly uncertainty가 선언되지 않으면 estimate로 남는다. 이 구분을 D8에서도 그대로 보존한다. 큰 matrix-free 계에서 필요한 coupling/gain enclosure의 효율적 생성은 구체적인 후속 구현 과제다.

기존 `DYNAMICS.md`에도 signed-lognorm defect transport와 metric transition이 있다. D8는 이를 다시 새 이론으로 선언하지 않고, 단계별 잔차·다중 출력·controller의 연결에서 재사용한다.

## 11. 정확 검산, 검토, 실패 기록

일반 명제의 근거는 위 증명이다. 다음 계산은 명시한 유한 입력에서 indexing, 부호, 비가환 순서, 반례를 검사한다.

| 실행 | 실제 범위 | 결과 |
|---|---|---|
| Parent exact suite | rectangular resolvent, nonlinear state projection, invariant-image residual, 2×2 비가환 block 64개 sign corner, residual family, WSO, adaptive split, moving metric, KKT | 88 records 통과 |
| Rosenbrock suite | W closure 예, 3→2 stage reduction, nonlinear independent ports, 4차 13항과 직접 cubic-field expansion 대조 | 18 records 통과 |
| Analytic suite | resolvent powers, WSO, mass-form goal identity, nonnormal gain, Gauss 4차 조건, PR 실제 stage solve N=1,…,8 | 36 records 통과 |
| Fixture campaign | Q와 F_1000003 변환 대조, denominator units, partition refinement, reachability/observability/Hankel minor | 명시한 finite calculation 통과 |
| Wolfram 독립 CAS | 3-stage residual transfer, WSO main/secondary, Hadamard obstruction | SymPy와 일치 |

합계 142개 symbolic assertion records와 별도 fixture campaign이다. 서로 독립인 보편 정리 142개라는 뜻이 아니다. Python 3.12.14 / SymPy 1.14.0, fixture는 표준 라이브러리 exact Fraction 및 finite-field arithmetic을 사용했다. 일반 ODE의 floating-point 적분, Rust build, production test, 성능 측정은 수행하지 않았다.

검산 도중 parent의 첫 symbolic check는 같은 rational expression의 서로 다른 표기 형태를 Python의 구조적 equality로 비교해 실패했다. Simplify 기반 수학적 equality로 고쳐 해당 suite를 재실행했고, 마지막 결과가 위 88개다. Rosenbrock worker의 첫 통합 실행에서는 Hankel 변수와 Hessian 함수의 이름 충돌을 수정했다. 둘 다 구현/표현 오류이며 이론 반례나 수치 발산으로 분류하지 않았다.

Native agents는 Rosenbrock 구성, analytic bridge, 실제 source mapping을 각각 수행했다. Parent는 반환된 유도와 source snapshots를 읽고, notation을 통합하고, critical residual/WSO 식을 별도 exact script와 Wolfram으로 확인했다. 검토자의 동의 자체를 증명으로 취급하지 않는다. 재현 명령, 입력 bytes/hash, 원시 JSON 결과는 묶음에 들어 있다.

## 12. 노드 판정과 다음 연결

D8의 선택된 이론 단위는 완료했다. R1은 현재 source/goal 고정, R2–R3은 기존 결과·primary literature·실제 stage 좌표의 대응, R4–R5는 tree/defect/controller의 구성과 증명, R6–R7은 분담 검토와 exact 계산, R8은 조건별 판정, R9는 consumer용 계산식, R10은 이 보고서와 재현 묶음으로 종료한다.

| 결과 | 상태 | 남은 적용 의무 |
|---|---|---|
| Triangular residual→multiple-output transfer | derived, exact checked | 실제 nonlinear segment/gain의 저비용 enclosure |
| W-tree closure와 block-copy sufficient reduction | derived, exact checked | 일반 최소 W realization의 tableau 표현은 미해결 |
| Main/multioutput WSO 해석 | established framework + derived extension | 실제 ROW family의 decorated defect 조건에 맞춰 적용 |
| 현재 fixture의 partition/rank | exact checked in declared lift | 이상적 coefficient identity와 numerical conditioning은 별도 |
| Controller factor와 metric/guard margin | derived, exact checked examples | 실제 모든 control/cache/clip branch를 구현에서 결합 |
| Stiff-uniform 수렴 | 명시한 PR family에서 derived | 일반 nonlinear PDE, singular-mass DAE theorem은 별도 |
| 실제 비용 개선 | unresolved, not measured | 동일 목표 오차의 전체 work 비교 |

선택할 다음 이론 노드는 **D9: Kernweave의 algorithm-adaptive hardware에 연결되는 typed schedule·입출력 관측·오차 예산의 공동 설계**다. 입력으로 넘길 것은 막연한 stage rank가 아니라 \((\text{operation grammar},U,C,\omega,\text{metric},\text{guard/history})\)이다. Hardware mapping은 같은 수학적 endpoint뿐 아니라 estimator와 residual injection이 달라지는 효과를 예산에 포함해야 한다. D9나 repository 구현은 이번 노드에서 실행하지 않았다.

## 문헌 및 소스

### Primary literature

- [L1] P. Tranquilli and A. Sandu, *Rosenbrock–Krylov Methods for Large Systems of Differential Equations*, SIAM J. Sci. Comput. 36 (2014), A1313–A1338, DOI [10.1137/130923336](https://doi.org/10.1137/130923336). [Primary manuscript](https://arxiv.org/pdf/1305.5481), Eq.(1.2), §3, Fig.3.1, Lemma3.1–3.2 inspected. W trees and Krylov-specific recoloring are distinguished.
- [L2] A. Biswas, D. Ketcheson, B. Seibold, D. Shirokoff, *Algebraic Structure of the Weak Stage Order Conditions for Runge–Kutta Methods*, SIAM J. Numer. Anal. 62 (2024), 48–72, DOI [10.1137/22M1483943](https://doi.org/10.1137/22M1483943). [arXiv:2204.03603v2](https://arxiv.org/pdf/2204.03603), Definition1.1, Eq.(4), §2.2, §3.1, Lemma3.4 inspected. WSO is known theory; broad nonlinear convergence is not imported.
- [L3] R. I. McLachlan, K. Modin, H. Munthe-Kaas, O. Verdier, *B-series methods are exactly the affine equivariant methods*, Numer. Math. 133 (2016), 599–622, DOI [10.1007/s00211-015-0753-2](https://doi.org/10.1007/s00211-015-0753-2). [arXiv:1409.1019v2](https://arxiv.org/abs/1409.1019). Abstract/full-text excerpts inspected; §9 uses an independent direct stage proof rather than importing the full characterization theorem.
- [L4] G. Söderlind, *Digital filters in adaptive time-stepping*, ACM TOMS 29 (2003), 1–26, DOI [10.1145/641876.641877](https://doi.org/10.1145/641876.641877); [author institutional report on control specification (2005)](https://portal.research.lu.se/en/publications/a-specification-of-a-control-system-for-adaptive-time-stepping/). Abstract-level antecedents for control-state viewpoint.
- [L5] H. Ranocha and J. Giesselmann, *Stability of step size control based on a posteriori error estimates* (2024), DOI [10.1007/s44207-024-00001-0](https://doi.org/10.1007/s44207-024-00001-0), [primary article](https://link.springer.com/article/10.1007/s44207-024-00001-0), §2 Eqs.(4–6), §3 Eqs.(15–21) inspected. Controller history and estimator dependence are established antecedents; our specific quotient/metric examples are directly derived.
- [L6] P. Tranquilli, R. Glandon, A. Sandu, *Adaptive Krylov-Type Time Integration Methods*, [arXiv:1910.02514](https://arxiv.org/abs/1910.02514). Abstract inspected: stage residual control and stage-RHS subspace enrichment already occur in the literature. No theorem imported solely from that abstract.
- [L7] M. A. Botchev, V. Grimm, M. Hochbruck, *Residual, Restarting, and Richardson Iteration for the Matrix Exponential*, SIAM J. Sci. Comput. 35 (2013), A1376–A1397, DOI [10.1137/110820191](https://doi.org/10.1137/110820191), [author manuscript](https://na.math.kit.edu/download/papers/BotchevGrimmHochbruck-2013.pdf). Analytic worker inspected §1 Eqs.(1.4–1.6), §2 Eq.(2.1), Lemma2.1; residual-as-forcing antecedent.

### Pinned project sources

All following links use research commit `933922495045796c99c530b0f1f1efd8fec83ed0`.

- [C1] [inner tolerance](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-integrators/src/g4_s5b0_inner_tolerance.rs): heuristic scope and error exponent.
- [C2] [sequential stages](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-integrators/src/sequential.rs) and [adaptive consumer](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-integrators/src/integrate.rs).
- [C3] [current residual gain](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-core/src/residual_gain.rs).
- [C4] [norm semantics](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-core/src/norms.rs) and [problem/callback semantics](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-integrators/src/problem.rs).
- [C5] [coefficient transformation](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-core/src/coefficients.rs) and [fixture](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/fixtures/rodas5p_coefficients_snapshot.json).
- [C6] [adaptive history](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-integrators/src/adaptive.rs) and [coupled switching](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/vigilode-coupled/src/switching.rs).
- [C7] [invariant module](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-core/src/invariant_module.rs), [polynomial resolvent](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-integrators/src/polynomial_resolvent.rs), [complex shift](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-core/src/complex_shift_jet.rs), [trace quotient](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/vigilode-coupled/src/trace_quotient.rs).


## 부록 A — W-tree 계산의 상세 전개

아래는 독립 구성의 계산 본문이다. 이 부록의 A는 본문의 α이며, 각 식에서 정의한 국소 기호를 사용한다.

## 2. The correct decorated-tree algebra

Use rooted trees with black nodes for derivatives of f and white unary nodes for L. All leaves are black. For a tree t let F(t) be its elementary differential and φ(t)∈k^s its stage coefficient. Over characteristic zero,

\[
\phi(\bullet)=e,\qquad
\phi(\circ[t])=\Gamma\phi(t),\qquad
\phi(\bullet[t_1,\ldots,t_m])=
 (A\phi(t_1))\odot\cdots\odot(A\phi(t_m)).
\tag{3}
\]

The series is k=Σ_t h^{|t|} φ(t) F(t)/σ(t), with the usual symmetry factor at repeated black branches and σ(white(t))=σ(t). This follows by substituting the Taylor expansion of f in (1) and comparing homogeneous powers. A white node only has one child because L is linear and frozen during the step. It is generally wrong to replace Γ by A+Γ in (3) when L is an independent approximate Jacobian.

Let R=span{φ(t)}. Define alg(V) as the unital coordinatewise algebra generated by V⊂k^s. Then the exact finite closure is

\[
V_0=ke,\qquad V_{n+1}=\operatorname{span}\bigl(V_n,\Gamma V_n,\operatorname{alg}(A V_n)\bigr),
\qquad R=V_\infty.
\tag{4}
\]

Proof: every product of elements of AV_n is a linear combination of black-root tree evaluations; ΓV_n adds white roots. Conversely (3) belongs to the fixed point by structural induction. Both inclusions hold, and equality of consecutive spaces is a fixed point. There are at most s−1 strict dimension increases. The inner algebra closure is also finite: start with span(e,AV_n) and repeatedly multiply basis vectors coordinatewise, stopping at unchanged dimension. No extrapolation from a finite tree-degree sweep is used.

**R need not itself be a coordinatewise algebra.** This matters for transporting D7-P. Put Q=alg(AR). One-hole contexts are generated, linearly, by Γ and maps diag(q)A with q∈Q: replacing one child of a black root produces A in the hole and products of the remaining A-children. Therefore

\[
N=\{x\in R:C\,T x=0\text{ for every composition }T\text{ of these context maps}\}
\tag{5}
\]

is obtained by finite row-space closure from C under Γ and diag(q)A for a basis q of Q, restricted to R. It is the largest context-invariant subspace in ker C. The tree-context Hankel matrix factors through R/N and has rank dim(R/N), since tree vectors span R and context rows separate the quotient. This is a minimal multilinear tree realization. **It does not automatically imply an ordinary Rosenbrock-W tableau with that many stages.** The ordinary-RK argument relying on a unital stage algebra and its coordinate ideals does not apply unchanged.

For comparing two prescribed W tableaux, take direct-sum A,Γ, initial e=(e1,e2), and signed output (C1,−C2). Run (4) in dimension s1+s2. C vanishes on the resulting basis iff all the prescribed colored-tree coefficients agree. This is an exact, finite equality certificate for the two formal series; it is not a finite-order certificate against an unrestricted exact flow.

### Explicit distinction between true tree closure and sufficient algebra closure

Take A=0, Γ=γI+c e1^T with c=(0,1,2)^T, and b=(1/3,1/3,1/3)^T. Since e1^Tc=0,

\[
R=\operatorname{span}(e,c),\quad \dim R=2,
\qquad \operatorname{alg}(R)=k^3.
\]

Only white chains survive. Their moments are μ0=1, μ1=γ+1, μ2=γ²+2γ, and the 2×2 Hankel determinant is −1. Nevertheless the unital algebra generated by e under Γ and arbitrary Hadamard multiplication is all of k^3, and every coordinate has nonzero b weight; its invisible coordinate ideal is zero. A sufficient coordinate-algebra reduction therefore gives dimension 3 while the actual decorated rank is 2.

Indeed the ordinary two-stage tableau Abar=0, Γbar=[[γ,0],[1,γ]], bbar=(0,1) produces the same step for every f and common L, wherever D=I−hγL is invertible:

\[
y^+=y+hD^{-1}f(y)+h^2D^{-2}L f(y).
\]

This explicit case refutes identifying the sufficient full coordinate-algebra rank with minimal W-stage number. It does not refute the usefulness of that sufficient reduction.

## 3. Explicit expansion through degree four

Write f=f(y), J=f'(y), H=f''(y), T=f'''(y), c=Ae, g=Γe. A coefficient vector times a physical vector means their tensor product in stage space. Then

\[
k=h\,e f+h^2\{cJf+gLf\}
+h^3\{AcJ^2f+AgJLf+\Gamma cLJf+\Gamma gL^2f+\tfrac12c^{\odot2}H(f,f)\}+h^4K_4+O(h^5),
\]

with

\[
\begin{aligned}
K_4={}&A^2cJ^3f+A^2gJ^2Lf+A\Gamma cJLJf+A\Gamma gJL^2f\\
&+\Gamma AcLJ^2f+\Gamma AgLJLf+\Gamma^2cL^2Jf+\Gamma^2gL^3f\\
&+\tfrac12 A(c^{\odot2})JH(f,f)+\tfrac12\Gamma(c^{\odot2})LH(f,f)\\
&+(c\odot Ac)H(f,Jf)+(c\odot Ag)H(f,Lf)+\tfrac16 c^{\odot3}T(f,f,f).
\end{aligned}
\tag{6}
\]

No J,L commutation is assumed. The exact flow coefficients are f; Jf/2; (J²f+H(f,f))/6; and [J³f+JH(f,f)+3H(f,Jf)+T(f,f,f)]/24. Hence arbitrary-L W order through three requires

\[
b^Te=1,\quad b^Tc=1/2,\quad b^Tg=0,
\quad b^TAc=1/6,\quad b^Tc^{\odot2}=1/3,
\quad b^TAg=b^T\Gamma c=b^T\Gamma g=0.
\]

At degree four the four pure conditions are b^TA²c=1/24, b^TA(c²)=1/12, b^T(c⊙Ac)=1/8 and b^Tc³=1/4. Every one of the remaining nine L-containing elementary differential coefficients in (6) is zero. These are universal colored-series conditions; accidental low-dimensional identities can lower the number of independent tests for a single vector field.

When L=J, use B=A+Γ and d=Be. The degree-three chain vector becomes B²e; degree-four vectors become B³e for J³f, B(c²)/2 for JH, c⊙ABe for H(f,Jf), and c³/6 for T. The corresponding exact-J conditions combine several W conditions. Thus an exact-J Rosenbrock method is not automatically a W method: the one-stage A=0, Γ=1/2,b=1 method has second order for L=J but becomes forward Euler when L=0. Its scalar exact-J stability function is (1+z/2)/(1−z/2).

## 4. A sufficient finite criterion preserving actual stage equations

Let P be an s×r block-indicator matrix (exactly one 1 per row). Suppose

\[
AP=P\bar A,\quad \Gamma P=P\bar\Gamma,\quad U=P\bar U,
\quad CP=\bar C,\quad Pe_r=e_s.
\tag{7}
\]

Then any solution of the r-stage system lifts as k=P kbar to a solution of the s-stage system: componentwise f commutes with copying blocks, and all linear terms intertwine by (7). Uniqueness of the original and reduced triangular solves gives exact equality of all declared outputs. Formal coefficients follow by substitution as a corollary. There is no convergence or floating-point assertion in this exact identity.

If Γ has common diagonal γ, ordering blocks by their first original index gives strictly lower triangular Abar and lower triangular Γbar with diagonal γ: at that first index, no earlier stage lies in its own block. Therefore the same resolvent I−hγL is used. After merging, stages with zero weights in every declared output may be deleted if no retained stage depends on them through either Abar or Γbar. Graph predecessor closure gives this sufficient deletion criterion.

A constructive sufficient search: generate the smallest unital coordinatewise algebra containing e and all columns of U, invariant under A and Γ. It is a partition algebra, so choose its block indicator P. The invisible A,Γ-invariant coordinate ideal in the joint kernel of C can be removed. This search preserves actual equations but may not be minimal, as §2 shows.

For (2), add

\[
c=P\bar c,\quad d=P\bar d.
\]

The proof then holds for constant M and common frozen J0, whenever all full/reduced pencils M−hγJ0 are invertible. This is an exact stage-index identity even if M is singular; it carries no DAE consistency or order theorem. With M invertible one may reduce to an ODE by premultiplying by M^{-1}, but all physical operators and residual norms must be transformed as well.

If L is selected by an algorithm L(t,y,h,cache), two stage-equivalent implementations use the same L only when that selector and its cache state agree. For a state-space coordinate change y'=Qy, the operator must transform as L'=QLQ^{-1}, with the corresponding transformed vector field. Matching an isolated frozen matrix does not establish an adaptive algorithm's equivariance.

### Exact illustrative 3-to-2 reduction

Use P=[[1,0],[1,0],[0,1]],

\[
A=\begin{pmatrix}0&0&0\\0&0&0\\1/2&1/2&0\end{pmatrix},\quad
\Gamma=\begin{pmatrix}1/4&0&0\\0&1/4&0\\-1/4&-1/4&1/4\end{pmatrix}.
\]

Then Abar=[[0,0],[1,0]], Γbar=[[1/4,0],[−1/2,1/4]]. Main weights (1/4,1/4,1/2) reduce to (1/2,1/2), and error weights (−1/4,−1/4,1/2) to (−1/2,1/2). Ports (u,u,v) reduce to (u,v). All identities (7), as well as the full nonlinear scalar stage equations with f(y)=y²+y+1, were checked exactly symbolically.

## 5. Residual channels and the operative transfer matrix

At a reference stage solution let J_i=f'(y+(Ak)_i) and D=diag(J_i). For fixed y,h,L, the derivative of the stage system is

\[
\mathcal M=I-hD(A\otimes I)-h(\Gamma\otimes L),
\qquad \delta k=\mathcal M^{-1}(U\otimes I)\delta\xi.
\tag{8}
\]

The output transfer is (C⊗I)Mcal^{-1}(U⊗I). For linear f=Jy this is exact with Mcal=I−h(A⊗J+Γ⊗L); J and L need not commute. For a perturbation δL, add h(Γ⊗δL)k to the right side of (8). This distinguishes an inaccurate solve from a changed frozen Jacobian.

Nominal stage merging is insufficient to retain arbitrary residual behavior. Parent-supplied example, independently recomputed:

\[
A=\begin{pmatrix}0&0&0\\0&0&0\\K&-K&0\end{pmatrix},\quad \Gamma=I_3,\quad b=(0,0,1)^T.
\]

With no residual, k1=k2, hence k3=k1 for any nonlinear f and common frozen L: this is exactly one-stage Rosenbrock-Euler. On scalar f(y)=λy,L=λ, put z=hλ, W=1−z. If r_i=RHS(computed previous stages)−W computed_k_i, then

\[
\delta y^+=-\frac{zK}{W^2}r_1+\frac{zK}{W^2}r_2-\frac1W r_3.
\tag{9}
\]

At z=−1, the external stability function is 1/2, ||b||_1=1, and |W^{-1}|=1/2, but the error is Kr1/4−Kr2/4−r3/2. Thus a budget based only on b or the diagonal-stage inverse misses the coupling amplification. This is an explicit local counterexample, not a universal impossibility statement about residual control.

Another exact nonlinear example: four explicit stages with A31=A42=1, b3=b4=1/2, f(x)=x²,y=0. The noise-free duplicate pairs merge. Residuals (ε,−ε,0,0) give k1=ε,k2=−ε,k3=k4=hε² and output hε²; averaging the first pair's residual to zero before a nonlinear evaluation gives zero. Port semantics therefore cannot be inferred from nominal coefficients. A stronger specialized reduction may still exist for some port patterns; (7) is sufficient, not necessary.


## 부록 B — domain 및 stiff error 증명의 상세

## 1. Exact rational transport with domains

Let T:D(T)⊂X→X and S:D(S)⊂Y→Y be closed operators on Banach spaces, W:X→Y bounded, W D(T)⊂D(S). Set E=WT−SW on D(T). Assume E is bounded for the graph norm of T. For a nonzero time-valued parameter a, assume I−aT and I−aS have bounded inverses R_T(a),R_S(a). Then

\[
 W R_T(a)-R_S(a)W=aR_S(a)E R_T(a).                 \tag{1}
\]

**Proof.** On D(T), (I−aS)W=W(I−aT)+aE. Apply to R_T(a)x∈D(T), and multiply by R_S(a). Graph boundedness makes E R_T(a):X→Y bounded. This proves an identity of bounded maps, with no implicit multiplication of an unbounded operator outside its domain.

For m≥1, telescoping gives

\[
 WR_T(a)^m-R_S(a)^mW
 =a\sum_{j=0}^{m-1}R_S(a)^{m-j}E R_T(a)^{j+1}.   \tag{2}
\]

Consequently, any proper rational function r(z), with no pole at zero, can be expanded in a constant and terms c_{lm}(1−α_l z)^{-m}. Provided all corresponding inverses exist for T,S, equations (1–2), with a=α_l h, give the exact defect of W r(hT)−r(hS)W. If E=0, all such rational propagators intertwine exactly. In particular the formal/algebraic relation passes to the implemented resolvent realization only on its actual invertibility domain; canceling poles in a scalar output does not validate a singular internal stage solve.

**Regularity warning with a concrete estimate.** If E:X→Y is bounded and the required resolvents are uniformly bounded, (1) is O(h) in operator norm. If E is only graph bounded, this does not follow on all of X: T R_T(a)=(R_T(a)−I)/a permits \|E R_T(a)\|=O(1/|a|), which cancels the prefactor a. For inputs uniformly bounded in D(T), the commuting resolvent preserves the graph bound and the O(h) estimate is restored under uniform resolvent bounds. Mesh-uniform statements must specify which state regularity and defect norms are uniform.

Physical units: T,S,E have inverse-time units (up to the state-space conversion W), h has time units, α_l is dimensionless. The physical graph norm is \|x\|+t_*\|Tx\|, with a declared time scale t_*.

## 4. Weak stage order is precisely stage-defect unobservability

Ordinary s-stage RK uses A,b,e,c=Ae. Define

\[
\tau^{(k)}=A c^{\odot(k-1)}-c^{\odot k}/k,\qquad
K_q=\operatorname{span}\{A^j\tau^{(k)}:0\le j<s,1\le k\le q\},
\]

and for a matrix C of all output rows,

\[
N_C=\bigcap_{j=0}^{s-1}\ker(CA^j).
\]

By Cayley–Hamilton, both K_q and N_C are A-invariant, and

\[
C(I-zA)^{-1}\tau^{(k)}\equiv0\quad(1\le k\le q)
\iff CA^j\tau^{(k)}=0\ (0\le j<s)
\iff K_q\subseteq N_C.                            \tag{8}
\]

**Proof.** Expansion near z=0 gives necessity. The first s coefficient conditions imply all powers by Cayley–Hamilton; the convergent local power series vanishes and hence the rational function vanishes on its resolvent domain. The invariant-subspace statement is the same condition rewritten.

With C=b^T this is standard weak stage order (WSO): Biswas–Ketcheson–Seibold–Shirokoff, Definition 1.1/Eq.(4), §3.1/Eqs.(12–13), Lemma 3.4. Their paper also develops minimal-polynomial theory. This is a particularly direct existing-theory realization of D7-P's observation quotient: the *input ports are the stage-order defects*, not only the initial e vector.

For adaptive integrators choose C with both b^T and the actual error row b̃^T, plus any genuine further stage-output channel. With b̃=b−b̂, this has the same row span as the pair b^T,b̂^T of main and alternate solution weights. Main-output WSO alone does not make its estimator blind to the same defect. Likewise, N_C is an invariant linear subspace; it need not be a Hadamard ideal. It therefore does not authorize nonlinear all-tree stage deletion. General noncommuting/stage-dependent Jacobian trees require the corresponding decorated-context closure, not this one-generator A criterion.

### Exact two-stage discriminator

Take

\[
A=\begin{pmatrix}1/4&-1/4\\1/4&3/4\end{pmatrix},\quad
b^T=(1/2,1/2),\quad \widehat b^T=(1,0),\quad c=(0,1)^T.
\]

This is a consistent order-two fully implicit RK scheme: b^Te=1, b^Tc=1/2. Its τ^(2)=(-1/4,1/4)^T is nonzero, Aτ^(2)=τ^(2)/2, and b^Tτ^(2)=0. Thus stage order is one, main-output WSO is two, and

\[
R(z)=\frac{1+z/2}{1-z/2},\quad
z b^T(I-zA)^{-1}\tau^{(2)}=0,\quad
z\widehat b^T(I-zA)^{-1}\tau^{(2)}=\frac{z}{2(z-2)}.
\]

Here b̂ is the consistent first-order alternate solution weight. The actual error-row convention is b̃=b−b̂=(-1/2,1/2), so its transfer is z b̃^T(I−zA)^{-1}τ^(2)=−z/[2(z−2)]. Its main output cancels this stiff defect while both its alternate solution and its error estimator detect it. The exact script's variable `bh` denotes b̂ and remains unchanged. Moreover

\[
b^T(\tau^{(2)}\odot\tau^{(2)})=1/16\ne0.
\]

Since e and c span the stage coordinate algebra, this proves that the invisible defect direction is not a Hadamard ideal. In fact the full nonlinear tree rank is two: the leaf/star, root-merge Hankel minor [[b e,b c],[b c,b c²]]=[[1,1/2],[1/2,1/2]] has determinant 1/4. Scalar stability nevertheless equals the one-stage midpoint rule. The midpoint bush coefficient b c²=1/4 differs from this scheme's 1/2. This single example separates three conditions: linear stiff-defect cancellation, nonlinear tree equivalence, and preservation of the embedded estimator. It is a constructed exact example, not an asserted new impossibility result.

## 5. Exact PR error formula and a positive uniform theorem

Consider the scalar Prothero–Robinson family

\[
y'=\lambda(y-\phi(t))+\phi'(t),\quad y(0)=\phi(0),\quad\Re\lambda\le0.
\]

The exact solution is φ(t). For RK on step h_n, z_n=λh_n, define numerical-minus-exact error e_n=y_n−φ(t_n), stage vector φ_c=(φ(t_n+c_i h_n))_i, and

\[
\eta_n=e\phi(t_n)+h_n A\phi'_c-\phi_c,\quad
\delta_n=\phi(t_n)+h_n b^T\phi'_c-\phi(t_n+h_n).
\]

Direct subtraction of the stage equations gives

\[
E_n=(I-z_n A)^{-1}(e e_n+\eta_n),\quad
e_{n+1}=R(z_n)e_n+z_n b^T(I-z_n A)^{-1}\eta_n+\delta_n.\tag{9}
\]

These signs follow the declared numerical-minus-exact convention and were checked against actual stage solves below. For analytic φ the formal Taylor representation is

\[
\eta_n=\sum_{k\ge1}\frac{h_n^k}{(k-1)!}\tau^{(k)}\phi^{(k)}(t_n).
\]

For finite C^{q+1} regularity use a Taylor remainder bound instead of asserting convergence of this series.

**Restricted positive theorem.** Assume classical quadrature order at least p, WSO q, bounded c_i, φ∈C^{r+1} on an interval containing all stage times, r=min(p,q), and uniform bounds |R(z)|≤1 and \|z b^T(I−zA)^{-1}\|≤B on the allowed z-domain. Then Taylor's formula and (8–9) give a per-step defect ≤C h_n^{r+1}, with C independent of λ in that domain. On any grid of total duration T,

\[
|e_N|\le |e_0|+C T h_{\max}^{r}.
\]

In particular WSO q≥p restores order-p stiffness-uniform convergence for this PR family under these stated stability/resolvent hypotheses. If additionally |R(z_n)|≤ρ<1 for every step, summing geometrically improves the accumulated defect to C h_max^{r+1}/(1−ρ). The latter condition excludes z→0 and describes a restricted strongly damped stiff regime. These statements are about this specified family, not a generic nonlinear PDE theorem.

## 6. Exact order-four to order-two stiff counterexample

Use two-stage Gauss RK:

\[
A_G=\begin{pmatrix}1/4&1/4-\sqrt3/6\\1/4+\sqrt3/6&1/4\end{pmatrix},\quad
b_G^T=(1/2,1/2),\quad c_G=(1/2-\sqrt3/6,1/2+\sqrt3/6)^T.
\]

It has classical order four (all eight order conditions through degree four checked), stage order two, and A-stable stability function

\[
R_G(z)=\frac{z^2+6z+12}{z^2-6z+12}.
\]

A-stability can also be checked directly: its poles 3±i√3 lie in the right half-plane, and |R_G(iω)|=1; the maximum modulus principle on the left half-plane, including the finite limit 1 at infinity, gives |R_G(z)|≤1 there.

Take dimensionless t∈[0,1], φ(t)=t³, h=1/N, λ=−N³. The stage defect is independent of the start time:

\[
\eta_n=h^3v,\quad v=3A_G c_G^{\odot2}-c_G^{\odot3}
      =(-\sqrt3/36,\sqrt3/36)^T,
\]

and δ_n=0 because Gauss quadrature integrates φ' exactly. Direct rational computation gives

\[
z b_G^T(I-zA_G)^{-1}v=-\frac{z^2}{6(z^2-6z+12)}.
\]

For z=−h^{-2}, write D=1+6h²+12h⁴. Then

\[
R_G(-h^{-2})=1-12h^2/D,\quad
e_{n+1}=R_G(-h^{-2})e_n-h^3/(6D).
\]

Starting e_0=0, the exact final error is

\[
\boxed{e_N=-\frac{1-R_G(-N^2)^N}{72N}}.           \tag{10}
\]

Since R_G(−N²)=1−12/N²+O(N^{-4}),

\[
e_N=-\frac1{6N^2}+O(N^{-3}).
\]

Therefore the supremum of the error over λ≤0 cannot be bounded by C h^4 with λ-independent C, although the scalar exact evolution is contractive and all derivatives of the solution φ(t)=t³ are bounded uniformly in λ. This is the known stiff-order-reduction mechanism exhibited in an exact closed-form family, not a new general no-go. The joint limit λ=−h^{-3} is intentional; it does not deny order four for each fixed λ as h→0. The forcing and vector-field derivatives depend on λ.

Units can be restored by θ=t/t_*, y=Y_* θ³, h=t_*/N, λ=−N³/t_*. Then (10) multiplies by Y_*, and the final physical time is t_*; every λh remains dimensionless.

## 7. Nonnormal amplification is a different failure mechanism

Let

\[
T_\kappa=\begin{pmatrix}-1&\kappa\\0&-1\end{pmatrix}
\]

in nondimensional time. All eigenvalues equal −1, while

\[
e^{tT_\kappa}=e^{-t}\begin{pmatrix}1&\kappa t\\0&1\end{pmatrix},\quad
(I-hT_\kappa)^{-1}
=\begin{pmatrix}(1+h)^{-1}&h\kappa(1+h)^{-2}\\0&(1+h)^{-1}\end{pmatrix}.
\]

At h=1, a unit second-coordinate stage equation residual produces the inverse action (κ/4,1/2)^T. Thus backward Euler's scalar A- and L-stability and even exact algebraic transport (take W=I, or a coordinate projection from a block-diagonal extension) do not bound the internal gain uniformly in κ. The exact dynamics itself has κ-dependent transient growth. This example should not be mistaken for the preceding order-reduction example, whose dynamics was scalar contractive.

One sufficient repair is a *uniform energy norm*: if S is maximal dissipative on a Hilbert space, then

\[
\|(I-hS)^{-1}\|\le1\quad(h>0).
\]

Indeed Re⟨(I−hS)x,x⟩≥\|x\|² and Cauchy–Schwarz give \|(I−hS)x\|≥\|x\|; maximality supplies surjectivity. Variable-step backward Euler products are consequently contractive, as are products and convex combinations of these resolvents. Across a mesh family, weighted norms must be uniformly equivalent to the target physical norm, e.g. cI≤P_η≤CI with c,C independent of the mesh. An ill-conditioned energy coordinate change can hide the same amplification. More general rational/stiff methods require their corresponding operator resolvent/functional-calculus bounds; scalar spectra alone are insufficient.

Uniform stability controls accumulation, while equations (8–10) show that stiff consistency and domain/regularity still determine order. These are separate obligations.


## 부록 C — fixture 계산과 민감성 기록

## Input identity and transformations

Pinned source: `cosmosapjw-quantum/vigilode`, commit `933922495045796c99c530b0f1f1efd8fec83ed0`, `fixtures/rodas5p_coefficients_snapshot.json`, Git blob `bc55da4d43549ffbcee3cb25e31be05658507742`, SHA-256 `211255f6125b648c6955833c3da537d9c031ec78168b2918563c29fa88c8bce6`. The fixture itself labels its literals as official ordinary decimal literals, not original exact rationals. The chosen rational lift is declared here separately.

The computation uses Python `fractions.Fraction` and independently forms matrices over F_p with p=1000003. Primality is checked by trial division. Every input and transformed denominator is a unit modulo p; gamma's numerator and denominator reduce to 175400 and 450000, respectively, and gamma mod p=351557. `d8_fixture_checks.json` records every distinct input denominator and its nonzero residue.

Runtime-coordinate transformations are interpreted exactly over Q:

\[
 \Gamma=(\gamma^{-1}I-C)^{-1},\quad \alpha=A\Gamma,
 \quad \beta=\alpha+\Gamma,
\]
\[
 b^T=b_{\rm code}^T\Gamma,\quad
 \widetilde b^T=e_8^T\Gamma,\quad D_{\rm dense}=H\Gamma.
\]

Both inverse identities are checked over Q. Specializing these Q transforms agrees entry by entry with independently constructed modular transforms.

## Stage partition

Seed the coordinatewise stage algebra by e and c, and close under alpha and Gamma. Initial equality classes of c (one-based) are

\[
 \{1\},\{2\},\{3\},\{4\},\{5\},\{6,7,8\}.
\]

One equitable-partition refinement splits the final block, giving all eight singletons. The exact rational and modular computations produce the same refinement history. The block-sum obstruction is simple: for B={6,7,8}, the alpha-row sums for rows 6,7,8 are

\[
 0,\qquad \gamma,\qquad 2\gamma+\gamma^2 C_{7,6}.
\]

Their residues mod p are `(0,351557,768150)`. Their distinctness over Q does not depend on a tiny cancellation: the source literals satisfy

\[
 0.21<\gamma<0.22,\qquad -29<C_{7,6}<-28,
\]

so the third sum is negative, the second positive, and the first zero. This is a robust obstruction to merging those c-equal stages by this particular block-constant algebra criterion. It is not a theorem excluding every equivalent integrator or alternative scheduling representation.

## Linear chain realization

For initial e, transition beta and stacked output

\[
 O_0=\begin{bmatrix}b^T\\\widetilde b^T\\D_{\rm dense}\end{bmatrix}
 \quad (5\times8),
\]

the modular ranks are:

| Object | Ranks |
|---|---|
| Reachability `[e,beta e,...,beta^k e]`, k=0,...,7 | 1,2,3,4,5,6,7,8 |
| Stacked observability `[O0;O0 beta;...;O0 beta^k]` | 5,8,8,8,8,8,8,8 |
| Each individual output row, with future powers 0,...,7 | 8 for principal, embedded difference, and each of three dense rows |
| 40×8 block Hankel | 8 |

An explicit full-rank certificate is recorded:

\[
 \det R_8=835645\pmod p,
\]
\[
 \det O_{\rm minor}=27117\pmod p,\qquad
 \det H_{\rm minor}=117485\pmod p.
\]

The observation minor uses all five rows at future power zero and the principal, embedded, first-dense rows at future power one. All eight past powers 0,...,7 are used. The program verifies `detH = detO*detR mod p`. These nonzero minors prove rank eight **over Q for this rational lift**, because reduction at a good prime cannot create a nonzero rational determinant from a zero one, and eight is the ambient upper bound.

## Sensitive coefficient and interpretation boundary

The exact rational lift has

\[
 \beta_{2,1}=\gamma(3+\gamma C_{2,1})
 =\frac{30877036673410110643805903584201}
 {500000000000000000000000000000000000000000000000}\ne0.
\]

This is about 6.18×10^-17; the exact fraction, not that decimal summary, establishes nonzero value. Thus the full-rank result is sensitive to treating rounded literals as exact. A nearby ideal coefficient relation could set this entry to zero, and the unknown ideal tableau's chain rank is not resolved by this experiment. Likewise algebraic rank is not a numerical rank/stability/conditioning result. The robust c-seeded partition obstruction above is a separate observation and does not rely on this small entry.


## 부록 D — 실제 source와 적용 범위의 상세 대응

## 3. Exact stage equation and output contract

Source: `crates/rodas5p-integrators/src/sequential.rs`, blob `1e5e94d7b02e6846bc425036981cb2169a7c0efb`.

`build_step_context` / matrix-free counterpart freeze the Jacobian action at the attempt's `(t,y)`; the shared shifted matrix is

\[
 D=M-h\gamma J_0.
\]

At lines 453–485, the sequential stage loop implements

\[
Y_i=y+\sum_{j<i}\alpha_{ij}k_j,\qquad
Dk_i=h f(t+c_i h,Y_i)
       +hJ_0\sum_{j<i}\Gamma_{ij}k_j
       +h^2 g_i f_t(t,y).
\]

Here `alpha`, `gamma_matrix`, `gamma_rows` are the runtime coefficient arrays; `g_i` denotes `gamma_rows[i]`. This is in K-stage coordinates, not directly the raw upstream A/C tableau. `coefficients.rs` explicitly transforms the arrays and continuous-extension coefficients. `StepResult::stages` are K, and dense output uses `dense_d` without another h factor. Any algebraic reduction must use these actual coordinates or a proven transformation.

At lines 824–855, `finish_step` uses

\[
 y_+=y+\sum_i b_i k_i,\qquad e_{\rm emb}=\sum_i\widetilde b_i k_i,
 \qquad s_a=\mathrm{atol}_a+\mathrm{rtol}\max(|y_a|,|y_{+,a}|).
\]

Acceptance is finite endpoint plus finite step-error WRMS at most one, unless an explicitly supplied acceptance override applies. The adaptive caller independently checks the accepted result and error threshold. Thus same principal stability function or same `b` output is insufficient for preserving the observable solver behavior.

The inner-forced implementation computes each stage's iteration scale from `(y,Y_i)`, not from `(y,y_+)` (lines 487–509). It refines all stages together because downstream right-hand sides depend on earlier stages (lines 750–820). At most two refinements follow the initial solve; all pass work is charged. `InnerForcingResolution::SelfConsistent` means every achieved stage residual satisfies the final pass's residual target or its roundoff floor, not a proved endpoint/global forward-error bound.

The mass matrix is a constant `Option<DenseMatrix>` in the inspected problem/context API and `ShiftedOperator` computes `Mx-hγJx`. Do not import an identity-mass residual-gain theorem into a general or singular-mass problem without a separate norm/domain/regularity argument. No DAE index theorem was inspected or proved here.

## 4. Callback and time-derivative assumptions

Source: `crates/rodas5p-integrators/src/problem.rs`, blob `eebdd1e077d5887ebc7b6b5b12b5215ef3c4e797`.

`linearize` and `linearize_matrix_free` (lines 941–1007) use a supplied explicit Jacobian or JVP. Strict matrix-free mode requires a supplied JVP, with owned frozen `(t,y)` state; absence is an input error. The interface cannot by itself prove that the callback equals the derivative or that a JVP is exactly linear. D8 should declare `L` as the actual frozen linear operator and separately quantify `L-D_yf` or callback error where needed.

`eval_partial_t` (lines 738–757) returns zero for a declared autonomous problem; otherwise it uses a supplied partial-t callback or a centered finite difference. The scratch version uses the same

\[
 \varepsilon=\sqrt{\epsilon_{\rm mach}}\max(|t|,1),\qquad
 [f(t+\varepsilon,y)-f(t-\varepsilon,y)]/(2\varepsilon)
\]

and accounts for the RHS calls (lines 818–847). This formula uses the code's time coordinate/scaling; a dimensionful theoretical formulation must supply a reference time scale. A theorem assuming exact `f_t` needs an extra injection `h² g_i δf_t` when applied to the fallback. Finite-difference quality is not established by source reading.

Time augmentation (lines 1039–1103) is explicitly identity-mass only and requires supplied JVP and partial-t callbacks; its augmented JVP is `(J_y v_y + f_t v_t,0)`. That is the supported bridge to an autonomous decorated-tree construction, with its stated callback assumptions.

## 5. Metrics, true residual gains and their precise scope

Sources: `norms.rs` blob `1e8b3c844d7ccbc7bbde221fa7379ee1d79a4aa5`; `residual_gain.rs` blob `437762568130f7f15b31845296e82408d7bfe076`.

The research branch distinguishes strict iteration WRMS from endpoint WRMS. `wrms` requires every scale strictly positive. `step_error_wrms` implements the endpoint zero-scale rule: a zero scale with exact zero error contributes zero; otherwise it yields infinity. A frozen invertible diagonal metric proof requires positive scales; zero scales must instead be handled as exact coordinate constraints. Main's older norm source differs, so the two source versions must not be silently merged.

`FrozenMetric` stores strictly positive scales s. Write S=diag(s), so the actual norm is `||S^{-1}v||_2 / sqrt(n)` and a scaled operator is `S^{-1} J S`.

`LinearTargetId::represented` and `::shifted` (residual_gain.rs lines 235–325) bind the exact binary matrix data or `(J,h,γ)`, frozen metric, model epoch, assembly uncertainty, and structural declaration. The shifted variant is **I−hγJ**, not M−hγJ for arbitrary M.

`ResidualGainWitness::new` (lines 654–752) is implemented only for n≤8. Available branches include dense 2×2 interval inverses; declared isolated small blocks after checking off-block coupling; and a signed logarithmic-norm bound for other dense shifted cases. In the latter, with

\[
 \mu_2(S^{-1}JS)\le \overline\mu,
 \quad h\ge0,\;\gamma\ge0,\quad d=1-h\gamma\overline\mu>0,
\]

the source encloses the residual correction by the corresponding inverse gain `1/d` (setup lines 1165–1261; certification lines 1743–1858). `AssemblyUncertainty::EntrywiseAbs` is enclosed; `Undeclared` gives an estimate, never the verified result.

`certify` (lines 787–862) checks operator identity/digest, metric digest, model epoch, shapes and finite data, and returns `GainEvidence::Verified`, `Estimated`, or `Unavailable`. A verified result encloses correction for **one linear system's stated right-hand side**. It does not by itself include the changes of downstream nonlinear stage right-hand sides or b/btilde combinations.

`VerifiedCorrection::transport_to` (lines 463–550) transports vector bounds with

\[
 \kappa=\max_a s_a^{\rm old}/s_a^{\rm new}.
\]

The operator gain additionally uses the reverse scale factor. It also recomputes componentwise interval scaling, taking the sharper valid bound. This is an existing concrete realization of D8's metric-connection step. It must be applied to the actual metric change; an h-independent hidden identification of stage and endpoint metrics is unjustified.

## 6. Controller and symbolic-history semantics

Source: `adaptive.rs`, blob `f94721da75de6cf6d2bae9171cb33a9f4328077d`.

`AdaptiveControllerState` (lines 286–307) contains previous accepted error, previous accepted step ratio, last rejected trial, last accepted step and pending rejection. `propose_factor` includes integral, PI, H211b and predictive behavior; PI has `safety * err^(-0.7/p) * previous^(0.4/p)` and H211b also uses the previous step ratio (lines 355–410). Subsequent proposal is not a function of the physical endpoint alone.

`next_step_after_attempt_impl` (lines 638–735) distinguishes rejection/failure, accepted output-clipped samples, and uninformative slivers. A small clipped sample preserves history and returns the requested h; informative clips update history and extrapolate the error by the represented step ratio. Therefore a semantics-preserving quotient must retain, factor through, or deliberately reinitialize these control variables with its own proven relation. Identical acceptance at one attempt need not preserve future word traces.

Source: `crates/vigilode-coupled/src/switching.rs`, blob `5215a4fbbb52ed88e23e0346789430ed0a0d665b`.

The existing `SwitchState` is a data-bearing transducer. `prepare` (283–356) checks model epoch, step ratio, accepted-reference age, state dimension and normalized state displacement. `skip` (358–360) is calibration/cooldown. `observe` (369 onward) maintains protected-work references and routing state, including exact snapshot buffer transfer. Phase labels alone are a finite abstraction of this larger state; they do not establish a Markov finite physical partition or approximate bisimulation of ODE trajectories.

`DYNAMICS.md` at this same commit already derives signed-logarithmic-norm defect transport and fixed-metric/metric-transition requirements, and carefully distinguishes the guarded transducer from a symbolic model of physical dynamics. D8 should reuse this prior theory, not present it as a new discovery.

## 7. Existing structural providers and admissibility maps

| Actual file | Git blob | What it supplies | D8 obligation |
|---|---|---|---|
| `crates/rodas5p-core/src/invariant_module.rs` | `a6ee97ce01b5ceac06d8dc79c3b9be5fadafd589` | Candidate `x=V(I−αH)^{-1}Wb`, enclosures of WV−I and BV−VH, projector amplification; final original-space residual certification under dissipativity; α≥0 | Keep RHS projection defect `(I−VW)b`; invariant-image relation is not a global quotient relation WB=HW; transmit accepted correction through all stage outputs |
| `crates/rodas5p-integrators/src/polynomial_resolvent.rs` | `b711a7f0a74c406e01b45930877dc9e98e3db52a` | Declared full-space q(B), `(I−B)p(B)=I−q(B)/q(1)`; denominator and relation-defect margins; original infinity residual before committing output | Norm witness is supplied, finite probes do not prove it; floating bound arithmetic is explicitly conditional, not outward certified; convert physical infinity norm to chosen stage/endpoint norm |
| `crates/rodas5p-core/src/complex_shift_jet.rs` | `378dea339960b86b6c6ff010b866acf2e96c1e70` | Dissipative real J, identity metric, h≥0, Re γ>0 gives inverse gain `|γ|/Re γ`; outward candidate residual and partial-fraction sum enclosure | Preserve every pole, weights and complex normalization; real-positive gain 1 is not the complex gain; aggregate with declared observation rows |
| `crates/vigilode-coupled/src/trace_quotient.rs` | `1bfed5b06093a041d1cf9d5b192cabe11b71ee2b` | Quartic all-complex multiplicity-weighted polynomial observables via Newton sums; candidate or interval field evaluation | This is an exact aggregate field target, not selected real root and not a stage resolvent; enclose field error then transport dynamically |

These modules were inspected as existing candidate providers. The present work did not find or validate a production execution path that combines every one of them. Code comments identify opt-in or research scope where applicable. A residual witness establishes a conditional local solve statement, not a performance improvement.

