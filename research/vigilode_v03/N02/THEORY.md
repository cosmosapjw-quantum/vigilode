# V03-N02 — 고정 attempt의 target residual과 witness 의미

## 1. 목표·범위·컨벤션

기준 commit은 35650deae0fa6bcfcfec65e3931214e5dcbb5e98이며, 고정된
VIGILODE-V03-FRG-20261130 계획의 N02만 수행한다. N01의 representation bridge와
callback work contract를 선행 근거로 사용한다. 이 문서는 stage 선형계의
목표 식·실제 사용 식·잔차·인증 근거를 연결한다. 전체 ODE/DAE 해의 전역오차,
방법 차수, adaptive 분기 보존과 동일오차 속도 향상은 이 노드의 결과가 아니다.

한 attempt에서 t, y, h>0, 후보 stage 벡터 khat_j, abscissa와 K-stage tableau를
고정한다. M:X→E, L:X→E/time, f∈E/time, f_t∈E/time²,
khat∈X를 사용한다. 따라서 D=M−hγL:X→E와 r∈E,
보정 d∈X다. K는 state increment이므로 output에 별도 h를 곱하지 않는다.
main, embedded difference와 dense readout의 row identity는 구별한다.

정의:
\[
D^{(a)}=M^{(a)}-h\gamma L^{(a)},\qquad
b_i^{(a)}
=h f_i^{(a)}+h^2g_i f_t^{(a)}
+h\sum_{j<i}\Gamma_{ij}L^{(a)}\widehat k_j,
\quad a\in\{t,u\}.
\]
여기서 t는 target, u는 used다. 모든 함수값은 같은 stage argument에서
평가되어야 한다. 서로 다른 t,y,h,tableau,stage vector를 사용하는 경우는
아래의 간단한 discrepancy 식의 가정 밖이며 context mismatch로 거부한다.

이 문서의 Γ는 sequential 경로의 effective coefficient다: j<i에서는 저장된
Gamma_ij, j=i에서는 scalar gamma, j>i에서는 0을 사용한다. 원래 LU로
생성된 raw Gamma/alpha의 tiny upper/diagonal leakage를 정확히 0이라고
가정하지 않는다. 실제 sequential 소비 의미는
crates/rodas5p-integrators/src/stage_target.rs의 StageTarget::sequential과
일치시킨다. Raw full-block 행렬의 전체 entry를 쓰는 별도 경로와 혼동하지 않는다.

표준 Rosenbrock mass-form과 K-increment convention은 Steinebach의
식 (1),(4),(5)와 대응한다. 아래 target-used identity와 구체 norm transport는
이 노드에서 직접 유도한다.

## 2. 직접 유도: target-minus-used

잔차의 부호를
\[
r_i^{(a)}=b_i^{(a)}-D^{(a)}\widehat k_i
\]
로 고정하고 δq=q_target−q_used로 정의한다. 직접 빼면
\[
r_i^{(t)}-r_i^{(u)}
=(b_i^{(t)}-b_i^{(u)})-(D^{(t)}-D^{(u)})\widehat k_i.
\]
두 차이를 전개하면
\[
\delta b_i=h\delta f_i+h^2g_i\delta f_t
+h\sum_{j<i}\Gamma_{ij}\delta L\widehat k_j,\qquad
\delta D=\delta M-h\gamma\delta L.
\]
따라서 Γ_ii=γ를 사용하여
\[
\boxed{
r_i^{(t)}
=r_i^{(u)}
+h\delta f_i+h^2g_i\delta f_t
+h\sum_{j\le i}\Gamma_{ij}\delta L\widehat k_j
-\delta M\widehat k_i.}
\]

대각 δL 항은 좌변 pencil 차이에서 나오며, off-diagonal RHS에 포함되어 있지
않다. mass 항의 부호는 −다. 각 항의 단위는 E다. 이 identity는 단순한
벡터 차감식이므로 M이나 D의 가역성을 요구하지 않는다.

구현의 소유 port는 model, time derivative, off-diagonal operator,
diagonal operator, mass의 다섯 개로 분리한다. 같은 caller-owned token에서 같은 stage의
주입은 한 번만 허용한다. Caller는 (run,attempt,stage,target)마다 owner
하나를 유지할 책임이 있다. Token 재생성을 막는 global registry나 clone된
diagnostic의 중복 사용을 전역 차단한다고 주장하지 않는다. 반환된 context,
stage와 port identity를 후속 consumer가 보존하며, 변환된 target residual에
이 항들을 다시 더하지 않는다. 추가 callback과 operator action이 있다면 실제 호출 지점에서 계수한다.

## 3. 부호와 정규화

projected source가 lhs-minus-rhs 부호를 사용하면 물리 residual로 전달할 때
부호를 반전한다. source가 \(\widetilde D=D/(h\gamma)\) 및
\(\widetilde b=b/(h\gamma)\)로 정규화되어 있으면
\[
\widetilde r_{\rm lhs}=\widetilde D\widehat k-\widetilde b
=-r/(h\gamma),\qquad r=-h\gamma\widetilde r_{\rm lhs}.
\]
이때 hγ≠0, 사용한 좌표의 일치, lift/map이 필요한지 여부가 별도 전제다.
Raw-U와 K 사이의 일반 변환은 N01 계약을 따른다. projected subspace residual을
좌표/차원만 같다는 이유로 full-space residual로 취급하지 않는다.

## 4. state와 equation norm은 별도다

현재 shift에서 D가 가역일 때만, 고정 RHS에 대한 선형계의 정확한 해
\(k_*=D^{-1}b\)에 대해
\[
d=k_*-\widehat k=D^{-1}r
\]
를 사용할 수 있다. 이는 앞 stage를 고정한 현재 선형계의 보정이다.
실제 exact stage history와 approximate history 사이의 전파 오차는 N03에서
별도로 다룬다.

양의 component scale을 갖는 diagonal matrices S_X,S_E를 사용하면
\[
\|d\|_{X,\infty}:=\|S_X^{-1}d\|_\infty,\quad
\|r\|_{E,\infty}:=\|S_E^{-1}r\|_\infty,
\]
\[
\|d\|_{X,\infty}\le
\underbrace{\|S_X^{-1}D^{-1}S_E\|_\infty}_{\kappa_{E\to X,\infty}}
\,\|r\|_{E,\infty}.
\]
같은 n에 대한 WRMS/WRMS 조합이면 1/√n이 상쇄되어 κ는 대응하는 matrix
2-norm이다. infinity bound를 2-norm 또는 임의 WRMS bound라고 재명명하지 않는다.
영/음/비유한 scale은 양의 frozen metric 계약 밖이다.

기존 core witness의 gain은 그 witness에 결합된 metric과 norm에서만 유효하다.
S_X≠S_E인 경우 동일 metric gain을 그대로 가져올 수 없다. 별도의 올바른
outward-rounded transport 또는 별도 provider가 없으면 필요한 κ leaf를
Unavailable로 남긴다. 기존 VerifiedCorrection의 원래 state-metric bound는
그 원래 의미 안에서 유지할 수 있다.

Frozen metric transport에는
\[
\|x\|_{S_{\rm new},p}\le
\max_j(s_{{\rm old},j}/s_{{\rm new},j})\|x\|_{S_{\rm old},p}
\]
를 쓴다. float 구현의 인증에는 ratio/product rounding enclosure가 추가로 필요하다.

일반적인 regular matrix pencil, 즉 det(M−zL)가 항등적으로 0이 아니란 조건은
특정 z=hγ에서 D의 가역성을 보장하지 않는다. witness는 현재 shift의
가역성과 적용 영역을 실제로 확인해야 한다.

## 5. general mass와 represented target 선택

기존 LinearTargetId::shifted는 I−hγJ를 의미한다. M≠I인 stage pencil은
LinearTargetId::represented로 주어진 D를 명시하거나, M^{-1}에 의한
정규화와 residual/norm transport의 별도 증명을 제공해야 한다.

이번 선택은 represented target이다. 이유는 실제 fixture의 M이 singular인
반면 현재 D는 가역이어서 M^{-1} 정규화가 정의되지 않기 때문이다.
이 선택은 작은 명시적 witness provider의 의미를 보존한다. strict matrix-free
solver에 explicit matrix나 factorization을 몰래 도입하는 경로는 만들지 않는다.
일반 singular DAE flow의 well-posedness나 index 지원은 이 stage identity에서
따라오지 않는다.

## 6. 유리수 판별 fixture

synthetic coefficient fixture:
h=1/4, γ=1/2, g_i=3/4, Γ_i0=−2/3.
이는 대수식 판별을 위한 숫자이며 하나의 완전한 일관된 Rosenbrock method나
그 차수를 정의하지 않는다. 실제 native test는 source tableau를 사용한다.

\[
M_t=\begin{pmatrix}2&1/3\\0&0\end{pmatrix},\quad
M_u=\begin{pmatrix}3/2&1/5\\0&1/6\end{pmatrix},\quad
L_t=\begin{pmatrix}-3&1/2\\1/4&-2\end{pmatrix},\quad
L_u=\begin{pmatrix}-5/2&1/3\\1/5&-3/2\end{pmatrix}.
\]
\[
\widehat k_0=(1/3,-2/5)^T,\quad
\widehat k_i=(2/7,3/11)^T,
\]
\(f_t^{\rm stage}=(7/5,-4/3)^T,\ f_u^{\rm stage}=(5/4,-6/5)^T\),
그리고 time derivative vector는 각각 (2/3,1/2)^T, (3/5,−1/4)^T다.

독립적으로 조립한 결과:
\[
D_t=\begin{pmatrix}19/8&13/48\\-1/32&1/4\end{pmatrix},\quad
\det M_t=0,\quad \det D_t=925/1536,
\]
\[
r_t=(-2109/12320,-229021/443520)^T,
\quad r_u=(-13151/221760,-454411/887040)^T,
\]
\[
r_t-r_u=(-24811/221760,-3631/887040)^T.
\]
대각 δL 항을 빼먹은 mutant의 mismatch는 (−15/1232,−47/3080)^T이고,
mass 부호를 뒤집은 mutant의 mismatch는 (−138/385,1/11)^T다.
S_X=diag(2,3), S_E=diag(5,7)에 대해
\[
\kappa_{E\to X,\infty}=8592/925,\quad
D_t^{-1}r_t=(37567/233100,-62434/30525)^T.
\]

exact_checks.py는 Python Fraction으로 직접 residual subtraction, signed
normalization, inverse solve, norm transport, assembly-semantic separation
20개 assertion을 확인한다. same-target x−x=0 항목은 sanity check이며
실제 same-target adapter test를 대신하지 않는다.
Wolfram exact evaluation과 독립 reviewer의 symbolic entry expansion 및
D^{-1}b−khat 계산도 같은 결과를 얻었다.

## 7. arithmetic·assembly·증거 상태

정확한 represented matrix에 대한 certified residual/correction과, 모델의
의도된 exact operator에 대한 residual/correction은 같은 명제가 아니다.
예를 들어 exact A=1+2^{-54}가 binary64로 1에 반올림되면 represented
equation Ahat*x=1의 x=1 residual은 0이지만 intended equation의 residual은
−2^{-54}다. Bytes/epoch/digest는 provenance를 연결할 뿐 이 차이를 없애지 않는다.

조립 불확실성, RHS 평가 불확실성, residual 산술오차와 gain provider의 domain을
구별한다. Computed residual이 rho이고 rho−r=e_r이면
r=rho−e_r이며, enclosure에는 e_r의 bound도 필요하다.
이번 point-f64 discrepancy 계산은 Estimated다. Generic callback target과
declared small matrix의 대응을 증명할 leaf가 없으면 NativeTargetUnbound 등의
precise Unavailable을 반환한다.

N02는 기존 GainEvidence를 실제 현재 RHS/candidate pair에 대해 계산하여 사용한다.
source/model/epoch/metric/tableau뿐 아니라 assembly uncertainty와 declared
structure까지 같은지 확인한다. 원래 Exact target에서 만든 witness를
EntrywiseAbs/Undeclared 조건으로 옮겨 같은 인증이라고 표시하지 않는다.
negative/NaN/infinite bound는 허용하지 않으며 overflow를 finite success로 clamp하지 않는다.

## 8. 다음 기존 노드가 받는 것

N03는 N02의 attempt_context, target_stage_residual, witness_status port와 실제
Rust evidence를 읽는다. Certified stage enclosure에는 actual target domain에서
Verified residual/gain 및 적합한 derivative/tube leaf가 모두 필요하다.
Estimated native observation은 diagnostic 입력만 된다.
단계 전파의 β_ij, Q_i tube, main/embedded/dense contamination의 개별 bound는
N03의 작업이며 이번 N02에서 미리 완료했다고 표시하지 않는다.

## 참고 문헌과 근거 상태

- G. Steinebach, Rosenbrock methods within OrdinaryDiffEq.jl, 식 (1),(4),(5).
  https://raw.githubusercontent.com/JuliaCon/proceedings-papers/jcon.00171/jcon.00171/10.21105.jcon.00171.pdf
  원문 mass-form와 K-stage 정의를 확인. 공개 landing page는 review-pending이므로
  심사 완료 출판물이라고 주장하지 않는다.
- J. Demmel et al., Error Bounds from Extra Precise Iterative Refinement,
  LAPACK Working Note165, 2005-02-08, §§2,2.2,7.
  https://www.netlib.org/lapack/lawnspdf/lawn165.pdf
  computed residual과 solve/update rounding 분리 및 scaled-norm 전제의 배경.
  원문 residual 부호는 Ax−b로 이 프로젝트와 반대다.
- LAPACK Users' Guide, Further Details: Error Bounds for Linear Equation Solving.
  https://netlib.org/lapack/lug/node81.html
  b−Ax residual, componentwise backward error, FERR norm이 추정량이라는 구분.
  문헌의 practical estimator를 프로젝트의 Verified로 자동 승격하지 않는다.

이 문서의 target-used와 norm 식: derived.
Fraction/Wolfram fixture: exact-checked on listed rational inputs.
Native implementation/negative tests: 실제 runtime 기록과 REVIEW에서 따로 판정한다.
