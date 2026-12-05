# FRG_HoTT–VigilODE 연구 종합: 관측을 보존하는 계산, 연속 오차 증명서, 대수적 변이

2026-12-06, Asia/Seoul. 이번 회차는 현재 VigilODE를 대상으로 한 R1–R10 이론 연구와, 사용자의 추가 지시에 따른 교차분야 발산 변이를 다룬다. 기본 열 가지 방향에 비평탄 관측/Tor 분기 하나를 더했다. 핵심 성과는 실제 현재 계수와 native C2 출력에 결합된 정리·반례·정확 계산이다. 세계 최초의 정리, 일반적인 5차 수렴성, 현재 구현의 속도 향상을 확정한 결과는 아니다.

## 1. 기준 자료와 현재 판정

현재 VigilODE의 기준은 branch `research/vigilode-full-release-gate-20261205`, commit `472004029d72fbf2b9d6fd2f0ff73c1b5ec2ea7a`다. 실제 checkout은 `/home/cosmosapjw/vigilode`이며, 조사 중 같은 commit을 유지한 채 경로가 이동한 사실을 기록했다. 이전 경로의 receipt를 덮어쓰지 않았다. 선택한 원본60개 파일은 Git blob·byte count·SHA-256을 대조했다.

기존 FRG의 최신 확인 기반은 stage44 archive와 이후 분리된 Quartz 응용 자료다. 최신 integrated classification과 structured-identity 보고서는 이전 weighted-witness 노트의 중간 H04 PARTIAL 상태를 뒤집는 후속 결과를 기록한다. 그때 수행한 Agda 검증은 이전 연구의 근거로 유지했으며, 이번 수치해석 정리들이 새로 Agda에서 확인되었다고 해석하지 않았다.

현재 source의 실제 full-release 결과는 **FAIL_NOT_QUALIFIED**다. 원래 목표 G0, 즉 같은 외부 오차에서 실제 전체 계산비용을 줄이는 조건을 유지했다. 주요 기준은 explicit Jacobian/Newton을 사용하지 않는 주 fast path, common-W median critical depth≤8, 관측 global order≥4.8, median wall speedup≥1.15, accepted steps≤보호 기준의1.2배, protected fallback≤0.10 등이다. 이번 작은 native 실험은 출력 재구성 검증이며 이 qualification 실험을 대신하지 않는다.

기존 source에는 이미 generic continuous tube, scalar affine Bernstein certificate, scalar/2D polynomial residual, C2/C3의 정정된 분석이 있었다. 이 부분은 선행 성과로 재사용했다. 새 구성의 핵심은 **성분별 다항식 비교계와 실제 C2 quintic packet을 연결하고, 미래 소비자·adaptive scale·비용·특수화에서 잃는 정보를 함께 명시한 것**이다.

## 2. 열 가지 변이와 추가 분기의 결과

| 방향 | 실제로 구성·확인한 내용 | 남은 경계 |
|---|---|---|
| M01 affine descent | RK stage·main·embedded·dense 관측의 가환성, Rosenbrock shifted operator 호환성 | 비선형 관측에는 같은 방법의 가환성이 일반적으로 실패 |
| M02 계수의 대수기하 | 동일 안정성 다항식을 갖는 실제 RK 계수곡선과 비선형 차수 조건의 교차 | 현재 Rosenbrock/W 전체 order ideal 최적화는 미수행 |
| M03 미래 소비자 압축 | prefix 행공간의 최소 선형 realization, 온라인 갱신식, replay-aware rank | 낮은 완료-record rank가 현재 fallback 저장량을 줄이지는 않음 |
| M04 잔차 전달 | block triangular transfer, 실제 secant 식, tangent cancellation 뒤의 이차항 | 필요한 비선형 derivative bound는 모델별 의무 |
| M05 연속 오차 | Bernstein–Metzler 다항식 barrier와 실제 C2 두 사례의 구간 전체 증명서 | 일반 Rust certifier나 전체 query 시간의 f64 bound는 아님 |
| M06 적응 결정 | 움직이는 WRMS 분모까지 포함한 accept/reject/undecided 상계 | Boolean 일치로 controller history·다음 h를 동일시할 수 없음 |
| M07 min-plus | 들어오는 오차 반지름을 포함하는 유한 certificate 경로의 최적화 | 실제 catalogue 구성·검사 비용을 추가해야 함 |
| M08 max-plus와 tropical | 실제 의존성 DAG의 depth, valuation·상쇄·ideal 조건의 구별 | min/max-plus 표기만으로 비선형 ODE가 선형화되지 않음 |
| M09 coding/정보 | 현재 readout과 residual-transfer의 서로 다른 kernel·spark·syndrome | native 오류교정기나 Shannon 최적성 주장이 아님 |
| M10 type/HoTT | model/time/path/error-bound에 의존하는 certificate 의미론, 정량적 합성 | 새로운 formal typechecking이나 univalence 주장은 없음 |
| M11 비평탄 특수화 | 실제 readout의 torsion cokernel·Tor·jet 길이·복원 조건수 | 이 추가 분기는 독립 R6 검토 대상 밖의 derived/finite-checked 결과 |

## 3. 핵심 정리 I: 미래에 필요한 정보를 남기는 최소 선형 표현

완료된 raw stage 벡터를 \(U=(U_0,\ldots,U_7)\)라 하고, 현재 main·embedded·dense 계수 관측을

\[
C=\begin{bmatrix}b\\e_7\\H_0\\H_1\\H_2\end{bmatrix}
\]

로 묶는다. 완료된 기록에 대해서는 \(CU=CU'\)와 \(U-U'\in\ker C\)가 동치다. 그러나 계산 중간에는 이후 RHS의 입력, coupling, replay, norm·decision 입력이 추가로 필요하다.

시점 k 이후에 요구할 모든 primitive 선형결합의 행공간 basis를 \(M_k\)라 두면

\[
Z_k=(M_k\otimes I_n)U_{<k}
\]

만으로 그 선형 입력들을 재구성할 수 있다. 따라서 비선형 RHS 자체가 선형일 필요가 없다. 비선형 함수에 전달하는 입력을 정확히 보존하는 방식이다. 다음 cut의 행들이 이전 행공간에 제한되므로

\[
Z_{k+1}=(T_k\otimes I_n)Z_k+(v_k\otimes I_n)U_k
\]

라는 온라인 갱신식이 생긴다. 모든 prefix 값에 대해 지정한 primitive interface를 보존하는 선형 encoding 중에서는 \(\operatorname{rank}M_k\)가 최소다. 특정 reachable stage manifold나 최종 출력만의 숨은 상쇄까지 최적화했다는 뜻은 아니다.

현재 binary64 계수를 정확한 유리수로 해석한 결과는 다음과 같다.

| 대상 | 정확한 결과 |
|---|---|
| 완료 readout C | rank5, nullity3 |
| forward-only prefix rank | 0,1,2,3,4,5,6,5,5 |
| suffix replay가 가능한 prefix rank | 0,1,2,3,4,5,6,7,8 |

따라서 완료된 기록의8→5 표현은 가능하지만, 현재 C3의 `worst_stage..7` 재실행을 보존한 채 바로 적용할 수는 없다. 행직교정규 basis를 택하면 저장·결합 갱신의 Euclidean operator norm을1 이하로 만들 수 있다는 해석적 bound도 도출했다. 실제 floating-point basis의 span 잔차·roundoff·변환 비용은 별도로 남는다.

이 구분은 고전적 observability와 맞닿아 있다. 현재 출력만 보이지 않는 방향과 모든 미래 출력에서 보이지 않는 방향은 다르다. 이번 결과는 이 원리를 실제 stage program과 replay 소비자에 적용한 것이다.

## 4. 핵심 정리 II: 관측 kernel과 잔차 주입 kernel은 다르다

고정 affine stage program에서 \(R_i=W_i^{-1}\), \(K_{ij}=R_iB_{ij}\), \(D=\operatorname{diag}(R_i)\)로 놓으면 K가 strictly lower triangular이므로

\[
\delta U=(I-K)^{-1}D\,\Delta r,
\qquad
\delta O=C(I-K)^{-1}D\,\Delta r.
\]

여기서 \(\Delta r\)는 두 계산의 signed residual 차이다. 두 계산 모두 inexact이면 절대 residual 하나를 대신 넣을 수 없다. 비선형 문제에서는 두 stage 상태를 연결하는 실제 secant Jacobian을 쓰면 같은 형태가 정확하다. 한 궤적의 tangent Jacobian만 쓰면 일반적으로 이차 remainder가 남는다.

현재 C의 spark는5다. 크기1–4의 모든162개 열 부분집합을 검사하고5열 의존 witness를 확인했다. 반면 \(f=-y,h=1/10\)의 실제 전달행렬 \(S=C(I-K)^{-1}D\)는 spark6이며, 크기1–5의 모든218개 부분집합과6열 의존 witness로 확인했다.

이로부터 각각의 고정 exact syndrome에 대해 최대2-stage sparse perturbation의 식별 유일성이 나온다. 하지만 C의 kernel vector를 잔차로 주입했을 때 S에서는 보이는 실제 유리수 witness도 얻었다. 따라서 완료 기록의 압축과 계산 중 오차 허용은 서로 다른 문제다. 이 결과는 현재 source의 오류교정 기능이 구현되었다는 뜻이 아니다.

## 5. 핵심 정리 III: 실제 다항식 경로에서 구간 전체의 참해를 감싸기

\(t=t_0+h\theta\), \(0\leq\theta\leq1\), \(h>0\)이고 native data로 재구성한 경로가 \(p(\theta)\)일 때,

\[
D(\theta)=h^{-1}p'(\theta)-f(t_0+h\theta,p(\theta))
\]

를 정의한다. 기하학적으로 D는 계산된 곡선의 접벡터가 ODE의 벡터장을 따르지 못하는 정도다. Polynomial degree5라는 사실 자체는 ODE 정확도5차를 뜻하지 않는다.

box K 전체에서

\[
\partial_i f_i\leq M_{ii},\qquad
|\partial_j f_i|\leq M_{ij}\quad(i\ne j)
\]

를 만족하는 Metzler 비교행렬 M을 잡는다. Off-diagonal은 비음수지만 diagonal은 음수일 수 있다. 이 부호가 감쇠를 보존한다. 성분별 반지름 \(\rho\geq0\)가

\[
h^{-1}\rho'-M\rho\pm D\geq0
\]

를 두 부호 모두에 대해 만족하고, 초기 오차를 덮으며, \(p\pm\rho\)가 K 내부에 머무르면

\[
|y(t_0+h\theta)-p(\theta)|\leq\rho(\theta)
\]

가 구간 전체에서 성립한다. 증명은 실제 오차의 성분별 Dini 미분부등식과 양의 비교계를 사용한다. Nonnormal coupling을 버리지 않으므로 음의 고유값만으로 정당화하는 잘못된 감쇠 주장과도 구분된다.

다항식은 먼저 계수 수준에서 합성·미분·상쇄한 뒤 Bernstein basis로 바꾼다. 계수들이 비음수이면 전체 구간 부등식이 보장된다. 부호가 맞지 않는 계수가 있다는 것만으로 부등식이 거짓이라고 결론 내리지는 않는다. 고정 p,K,M,차수,subdivision 아래 rho 계수를 찾는 문제는 선형 제약으로 표현할 수 있다. 이번 두 사례는 LP solver 대신 nilpotent 비교행렬의 명시적 다항식 공식을 사용했다.

### 실제 C2 데이터에 대한 결과

독립적인 작업용 source export에 진단 accessor만 추가해 실제 accepted-commit 지점의 private 계수와 보정 벡터를 포착했다. 출력 sample을 fitting하여 다항식을 추정하지 않았다. 특히 source가 계산한 binary64 `s4_half`를 그대로 유리수로 해석했으며, 별도로 반올림된 다른 계수로 그 값을 다시 계산하지 않았다.

두 문제는 사전에 고정했다.

\[
y'=-2y+\tfrac12y^2,\quad y(0)=\tfrac14,\quad h=\tfrac1{32},
\]

\[
\begin{aligned}
y_0'&=-2y_0+\tfrac12y_0^2+12y_1,\\
y_1'&=-3y_1+2y_2,\\
y_2'&=-5y_2,
\end{aligned}
\quad y(0)=(\tfrac14,\tfrac18,\tfrac1{16}),\quad h=\tfrac1{128}.
\]

두 사례 모두 rtol=10^-6, atol=10^-8의 실제 represented 입력을 사용했다. Native 실행은 첫 시도에서 각1accepted step,0rejection,2sweeps,1quintic lift를 기록했다. Source-grouped 재계산은17개 시간의 총68개 component 값과 bit-identical이었다.

| 검증량 | 스칼라 | 3차원 |
|---|---:|---:|
| 참해–represented p의 구간 전체 component 상계 | <1.921×10^-10 | <(4.944,6.215,8.024)×10^-12 |
| 고정 native endpoint scale의 RMS 상계 | <7.388×10^-4 | <7.002×10^-5 |
| exact p와 반환값의 최대 관찰 차이 | 3.680×10^-17 정도 | 5.402×10^-17 정도 |
| D의 component별 degree | 10 | 10,5,5 |

상계는 고정밀 reference solution에 대한 경험적 오차가 아니라 유리수 부등식으로 검증한 값이다. 표의 상계는 exact 값보다 위로 반올림했다. 실제 반환 f64 값에는 각 sample의 exact evaluation discrepancy를 더해 별도 bound를 얻었다. 그 부분의 범위는 포착한17개 query 시간이다.

고정-scale RMS 상계와 native embedded WRMS는 다른 양이다. 전자의 상계가 후자의 추정값보다 크다는 사실만으로 embedded estimator가 실제 오차를 과소평가했다고 결론 낼 수는 없다. 한 step의 검증을 전체 장시간 적분이나 stiff generic qualification으로 확장하지도 않았다.

## 6. 대수기하와 tropical 경로에서 얻은 결정적인 반례

실제3-stage explicit RK family를

\[
a_{21}=\tfrac12,\quad a_{31}=1-t,\quad a_{32}=t,
\qquad b=(w,1-2w,w),\quad3tw=1
\]

로 두면 전 곡선에서

\[
R(z)=1+z+\tfrac12z^2+\tfrac16z^3
\]

다. 그러나 비선형 branching 조건은

\[
b^\top(c\odot c)=\tfrac14+\frac1{6t}=\tfrac13
\]

이므로 \(t=2,w=1/6\)에서만3차가 된다. \(t=1\)은 \(y'=y^2\)에서 \(h^3/12\) local defect를 남긴다. Python 유리수 계산과 Wolfram Gröbner 계산이 일치했다. 따라서 stability polynomial의 fiber 안을 움직이는 것만으로 비선형 order를 보존할 수 없다.

이 family에서는 \(a_{21}\ne0,a_{32}\ne0\)라서 세 stage의 causal chain도 남는다. Max-plus는 주어진 DAG의 critical path를 계산하지만 이 의존성을 자동으로 제거하지 않는다. Min-plus는 이미 유효한 local certificate들의 조합 비용을 계산한다. 두 의미는 서로 다르다.

진짜 tropical algebraic geometry에서는 valuation, initial ideal, real/positive lift, 상쇄를 확인해야 한다. 예를 들어 \(I=\langle x+y+1,x+2y+1\rangle\)의 두 generator만 tropicalize하면 가능한 점이 보이지만, \(y\in I\)이므로 torus 영점은 없다. 이번 작업은 현재 RODAS의 tropical basis를 계산했다고 주장하지 않는다.

반대로 확실한 결합은 가능하다. 고정 explicit RK architecture에 올바른 order equations, readout equations, 다항식 barrier의 Bernstein 부등식, 분모의 역원 변수, support 조건을 함께 넣으면 유한 semialgebraic feasibility 문제를 얻는다. Nonautonomous order에는 \(c=A\mathbf1\)과 time augmentation을 포함했다. 이 표현 정리는 유용한 후보 생성 계약이지만 효율적인 전역 optimizer나 Rosenbrock/W 차수조건 자체를 제공하지는 않는다.

## 7. 오차 반지름을 상태로 남기는 min-plus와 type 의미론

첫 구간에서 비용1의 증명서가 반지름2를, 비용3의 증명서가 반지름1/2를 남긴다고 하자. 다음 구간의 비용1 증명서는 입력 반지름≤1만 허용하고, 비용100 증명서는≤2까지 허용한다. 구간마다 가장 싼 것을 고르면 비용2처럼 보이지만 서로 연결되지 않는다. 실제 유효 최적 조합은 비용3+1=4이고, 첫 cheap 경로의 유효 총비용은101이다.

따라서 graph의 정점은 시간뿐 아니라 model·represented endpoint·들어오는 radius·필요한 controller state를 담아야 한다. 이 상태를 보존하면 Bellman의 min-plus 재귀가 유효한 유한 catalogue 안에서 최소 비용을 준다. Online 검사에서 실패한 시도나 catalogue 생성비용을 빼면 그 값은 실제 실행비용을 나타내지 않는다.

Type 관점에서는 \(\mathrm{Cert}(model,time,path,r_{in},r_{out})\)라는 의존 record로 조건을 정리했다. 다음 certificate에 넘길 반지름은 이전 출력 bound와 두 represented endpoint의 jump를 더해야 한다. 역가능한 basis 변환은 exact representation을 옮길 수 있지만, one-way enclosure는 동치나 identity type이 아니다.

정량적 오차쌍의 합성은

\[
(L_G,\epsilon_G)\circ(L_F,\epsilon_F)
=(L_GL_F,\epsilon_G+L_G\epsilon_F)
\]

이며 양쪽 parenthesization이 같은 식으로 전개된다. 고정 epsilon-close 관계는 일반적으로 추이적이지 않으므로 이를 HoTT의 identity와 동일시하지 않았다. 이번 type 설계는 수학적 의미론이며 새로운 proof-assistant 검증 결과는 아니다.

## 8. 최신 FRG와 직접 연결되는 추가 Tor/conditioning 정리

현재 rank5 readout C로부터

\[
A=\mathbb Q[\lambda],\qquad
F_m=\operatorname{diag}(1,1,1,1,\lambda^m)C
\]

를 만든다. 이것은 solver의 변경이 아니라 **관측 family의 degeneration**이다. 상수 유리수 column basis에서 \(F_m\)은 \([\operatorname{diag}(1,1,1,1,\lambda^m)\;0]\)가 되므로

\[
\ker_A F_m\simeq A^3,\qquad
\operatorname{coker}_A F_m\simeq A/(\lambda^m).
\]

Kernel module은 free/flat이고, 비평탄성은 torsion cokernel에 있다. \(B_\ell=A/(\lambda^\ell)\)로 base change하면

\[
\ker(F_m\otimes B_\ell)
\simeq B_\ell^3\oplus\operatorname{ann}_{B_\ell}(\lambda^m),
\]

추가 summand의 \(\mathbb Q\)-차원은 \(\min(m,\ell)\)이다. 이 summand가 \(\operatorname{Tor}_1^A(A/(\lambda^m),B_\ell)\)다. 모든 m은 같은 generic row space와 같은 ordinary special-fiber rank를 갖지만, thickened-fiber profile은 m을 구별한다.

현재 계수에서 한 번의5×5 exact solve로 \(Cv=e_5\)인 벡터를 구했다. 이 completed-record 방향은 main·embedded·앞의 두 dense row를 유지하지만

\[
\delta p_4(\theta)=\theta^3(1-\theta)w,
\qquad\sup_\theta\|\delta p_4\|=\frac{27}{256}\|w\|
\]

를 남긴다. 축소된 마지막 관측으로 원래 \(H_2U\)를 복원하는 증폭은 정확히 \(|\lambda|^{-m}\)이다. 이로써 rank만으로 보이지 않는 jet 구조가 실제 수치 조건수와 연결된다.

이 분기는 최신 FRG의 비평탄 관측과 정보손실 문제를 현재 수치 소비자에서 구체화한 것이다. PID/Tor 자체의 새 정리는 아니며, v가 두 admissible native stage trajectory의 차이라는 주장도 아니다. m=1,2,3과 ell=1,2,3,4의12개 monomial control을 확인했다. 기존 R6의 독립 검토가 끝난 뒤 추가한 분기라서 독립 검토 상태는 NOT_RUN으로 유지했다.

## 9. 현재 적용 후보와 연구적 의미

가장 직접적인 실행 후보는 모든 stage correction·replay가 끝난 뒤 세 dense row를 한 번 계산해 캐시하는 것이다. 성공 경로의 interior query 수를 m이라 하면 C3와 lifted C2에서 동일한 row 계산은 현재1+2m회이고, 적절한 캐시는1회로 줄일 수 있다. 각 row-set 형성은 현 source loop 기준24n개의 계수 곱과24n개의 누적을 수행한다. 이것은 source 수준 연산 수 계산이며 실제 walltime 이득은 아직 측정하지 않았다.

Prefix quotient를 바로 fallback 앞에 넣는 것보다 이 후보의 보존 조건이 명확하다. Stage generation을 묶고, 변경 때 invalidate하며, 원래 합산 순서와 midpoint/quintic/outward 소비자를 유지해야 한다. Setup·메모리·실패한 시도까지 포함하는 G0 비교가 다음 실제 성능 판정이다.

현재 결과의 연구적 의미는 고전 도구들을 나열하는 데 있지 않다. **차수·관측·미래 소비자·연속 오차·조건수·전체 비용을 하나의 구체적인 수치 프로그램에서 서로 혼동하지 않고 연결할 수 있게 된 것**에 있다. 다만 출판 수준의 novelty와 significance를 확보하려면 이 계약을 만족하는 비자명한 구성과 실질적인 비용/정확도 우위를 추가로 보여야 한다. 현재 패키지는 그 주장을 과장하지 않고 실제 증명·반례·native 증거를 제공한다.

## 10. 검증과 재현

다섯 주요 proof 문서는 독립 R6 검토 한 차례를 거쳤다. WRMS 분모 조건, 두 inexact 계산의 residual 차이, nonautonomous order convention, global growth 상수의 부호, max-plus source 초기화를 한 번의 수정으로 반영했다. 수정 전 해시와 후 해시를 모두 보존했다. 검토는 독립 작업 문맥에서의 수학 검토이며 proof assistant 검증은 아니다.

Exact 계산 세 종류와 native 실행은 별도 근거다. Source archive에는 계산 계약, 실행 명령, 입력·출력 해시, source patch, raw logs, 실패·제한 분류가 포함된다. `REPRODUCE.md`의 명령으로 기존 결과를 덮어쓰지 않고 정확 계산을 재현할 수 있다. 각 단계의 cumulative checkpoint는 과거 object와 manifest를 포함하므로 중복 ZIP을 정리한 뒤에도 이전 연구 상태를 복원할 수 있다.

### 핵심 원전

- McLachlan et al., *B-series methods are exactly the affine equivariant methods*, Numerische Mathematik133(2016), [arXiv1409.1019v2](https://arxiv.org/abs/1409.1019).
- Izgin, Ketcheson, Meister, *Order conditions for Runge–Kutta-like methods with solution-dependent coefficients*, CAMCoS20(2025), [arXiv2305.14297v3](https://arxiv.org/html/2305.14297v3).
- Ketcheson, Lóczi, Parsani, *Internal Error Propagation in Explicit Runge–Kutta Methods*, SIAM JNA52(2014), [저자 제공 출판본](https://www.davidketcheson.info/assets/papers/2014_internal_stability.pdf).
- Baccelli et al., *Synchronization and Linearity*, Wiley1992 / Web edition2001, [저자 제공 원문](https://www.rocq.inria.fr/metalau/cohen/documents/BCOQ-book.pdf).
- Speyer, Sturmfels, *The Tropical Grassmannian*, Advances in Geometry4(2004), [arXivmath/0304218v3](https://arxiv.org/abs/math/0304218).
- Kalman, *Mathematical Description of Linear Dynamical Systems*, JSIAM Series A1(1963), [DOI](https://doi.org/10.1137/0301010).

정확한 버전·정리 위치·가정·검색 범위는 literature의 두 source map에 있다. 최근 문헌과 기본 원전을 함께 사용했으며, 분야 전체의 최신 결과를 빠짐없이 조사했다는 주장은 하지 않는다.
