# Dense extension 독립 수학·원전·검증 검토

- 검토일: 2026-12-04 (Asia/Seoul).
- 불변 baseline: `a5851be45950459db82a86d5e3c225573a2e3aed`.
- 범위: RODAS5P/DOPRI5/ARK dense 식과 새 ARK548 quartic 후보의 수학적 타당성, 독립 계수 검산, 검증 판별 기준. 이 문서는 benchmark 순위를 재산출하거나 solver adoption을 바꾸지 않는다.
- 산출물: `exact_dense_review.py`, `EXACT_CHECKS.json`. 스크립트는 immutable `git show`로 입력을 읽고 표준 라이브러리만 사용한다. 이 실행은 native Rust kernel 실행과 구분된다.
- 구현에서 채택한 collocation은 **c=2/3**. 초기 검토 요청의 c=1/3도 JSON에 별도로 남겨 부호·상수 차이를 명시했다.

## 1. 결론과 근거 상태

**derived / exact-algebra-checked:** cubic Hermite에 한 번의 full RHS 평가로 구하는 bubble correction을 더하면, 매끄러운 해와 bounded state Jacobian에 대해 local interpolation error가 O(h^4)에서 O(h^5)로 올라간다. c=2/3 식은 SUNDIALS 7.2.1의 quartic Hermite 공식과 다섯 basis coefficient가 유리수 다항식으로 정확히 같다. 새 수치해석 정리나 기존 stage-only 제약의 반례로 포장할 이유가 없다.

**derived limitation:** 이 결과는 stiff parameter에 대한 uniform bound가 아니다. Prothero–Robinson의 quartic exact solution에서는 endpoint 자료가 정확해도 새 보정의 오차가 `(lambda*h)*h^4*q(theta)/3`다. 고정 lambda에서는 h^5이나 고정 z=lambda*h에서는 h^4이며, cubic 대비 오차 크기가 |z|/3배일 수 있다. 따라서 기본 경로 전면 교체, stiff-uniform fifth-order 주장, 독립 dense tolerance 보장은 이 검토로 지지되지 않는다.

**independent coefficient model checked:** RODAS5P 원래 quartic은 비자율 다항식 및 자율 비선형 IVP에서 기대한 local fifth-power convergence를 보인다. DOPRI5의 rational coefficient 조건도 정확하게 성립한다. 큰 dense/endpoint ratio만으로 현재 RODAS/DOPRI 구현 결함을 주장할 수 없다.

**native implementation verification:** 이 문서의 coefficient probes는 Rust 실행이 아니다. 새 함수의 실패 처리·counter·accepted-history·storage 계약은 담당 구현자가 실행한 native tests와 연결해 판정해야 한다. 아래 acceptance criteria는 그 판정을 위한 것이다.

## 2. baseline의 실제 식과 주장

### RODAS5P

`crates/rodas5p-integrators/src/rodas5p_fast_dense.rs:377–410`는

\[
P(\theta)=(1-\theta)y_0+\theta\{y_1+(1-\theta)[d_0+\theta(d_1+\theta d_2)]\}
\]

를 평가한다. 이는 **degree 4**이다. 389행의 `third-degree` 주석은 실제 식과 원전의 quartic 설명에 맞지 않는 문서 오류다. 실제 식을 cubic으로 판정하면 안 된다.

같은 파일 23–27행은 fast raw transformed stages u=Gamma K에 H를 적용하는 것과 sequential K에 D=H Gamma를 적용하는 관계를 설명한다. `crates/rodas5p-core/src/coefficients.rs:189–197`와 `dense_output_v2.rs:1158–1189`도 이를 따른다. K는 이미 state increment 단위이므로 dense 평가에 h를 추가하면 잘못이다.

정본 입력 `fixtures/rodas5p_coefficients_snapshot.json` SHA-256은 `211255f6125b648c6955833c3da537d9c031ec78168b2918563c29fa88c8bce6`. upstream author commit `000230a3e53a445a22c090aff9148430367a0a74`, file `src/tableaus/rosenbrock_tableaus.jl`; parity commit `0542c1019a8a3be6ea77fb5363d057d8c2cade9e`, file `lib/OrdinaryDiffEqRosenbrock/src/rosenbrock_tableaus.jl`. Snapshot은 original exact rationals가 아닌 공식 decimal literals라는 provenance를 가진다. 70-digit 재계산으로 반올림 계수를 원래 exact coefficient로 바꿨다고 주장하지 않는다.

### DOPRI5

`dopri5_dense.rs:1–8`은 Shampine quartic 및 local O(h^5)를 이미 올바르게 명시한다. 21–59행의 P를 사용해 `y0+h sum_j k_j sum_{r=1}^4 P[j,r] theta^r`를 만든다. k_j는 derivative 단위이므로 h가 필요하다. 144–145행은 accepted endpoint를 복사한다. 169–185행은 왼쪽·오른쪽 endpoint 근방을 나누어 평가하여 represented-clock cancellation을 줄인다.

기존 `dopri5_dense_contracts.rs:53–135`는 time-only RHS degree≤3, 즉 solution degree≤4 재현; solution t^5의 interior ratio 32; y'=y^2 nonlinear local convergence를 검사한다. 이 세 가지는 서로 다른 결함을 판별하는 의미 있는 검증이다.

### ARK436 및 ARK548 benchmark peer

`imex_rosenbrock.rs:1033–1098`의 ARK436 native dense는 coefficient d1,d2,d3를 적용한 cubic이다. `h_ki + h*ke`로 implicit/explicit increment 단위를 맞춘다. `ImexDenseSegments`(1355–1483행)는 accepted states와 세 coefficient block을 전 step에 저장한다. 이는 m accepted steps에서 약 4mn state-sized scalars를 보유하는 경로다. requested-only streaming은 동일 continuous curve를 유지하면서 이 저장량을 줄이는 별개 변경이다.

`crates/vigilode/examples/imex_adversarial_bench/peers.rs:373–390`은 endpoint 값·full RHS를 쓰는 cubic Hermite다. 604–636행의 endpoint RHS는 `L(t)y + N(t,y)`이며 742–754행에서 output을 내보낸 뒤 accepted state를 회전시킨다. ARK548 main endpoint method의 fifth order가 이 cubic을 자동으로 fifth-power local interpolation으로 만들지는 않는다.

| 경로 | 다항식 차수 | 정확한 시작점에서 local interior error | main method 가정하의 fixed-problem output error |
|---|---:|---:|---:|
| RODAS5P 현재 extension | 4 | O(h^5) | 통상 O(H^5), 추가 안정성·매끄러움 가정 필요 |
| DOPRI5 현재 extension | 4 | O(h^5) | 통상 O(H^5), 비강성 안정 구간 |
| ARK436 cubic continuous extension | 3 | O(h^4) | main order4이면 O(H^4) |
| ARK548 기존 cubic Hermite | 3 | O(h^4) | endpoint order5여도 O(H^4) 항이 지배 가능 |
| ARK548 후보 quartic Hermite | 4 | O(h^5), bounded J | endpoint global5이면 O(H^5), stiff-uniform 아님 |

이 표의 ‘order-4 continuous extension’과 ‘global output fifth-power’는 모순이 아니다. local approximation의 정의와 accumulated endpoint error를 구분해야 한다. 출력용 보간값을 다음 step의 상태로 되먹이지 않는다는 전제가 필수다.

## 3. 새 quartic의 직접 유도

ODE를 y'=f(t,y), h=t1−t0>0, theta=(t−t0)/h로 두고 상태 단위를 [Y], 시간 단위를 [T]라 한다. hf와 모든 interpolation coefficients의 단위는 [Y]다. mass matrix가 있다면 먼저 실제 physical time derivative를 구하는 계약이 필요하며, 여기서는 identity mass matrix를 전제한다.

끝점 자료 `(y0,hf0,y1,hf1)`의 cubic Hermite를 H3라 두자.

\[
H_3=(2\theta^3-3\theta^2+1)y_0
 +(\theta^3-2\theta^2+\theta)hf_0
 +(-2\theta^3+3\theta^2)y_1
 +(\theta^3-\theta^2)hf_1.
\]

q(theta)=theta^2(1−theta)^2라 두면 q(0)=q(1)=q'(0)=q'(1)=0이다. 따라서 H4=H3+delta q는 endpoint 값과 endpoint derivative를 유지한다. prime은 이 절 전체에서 **theta 미분**이며 physical derivative와 혼용하면 안 된다.

\[
\delta=\frac{h f(t_0+ch,H_3(c))-\partial_\theta H_3(c)}{q'(c)}.
\]

c=1/2에서는 q'=0이라 식을 사용할 수 없다. 구현 c=2/3에서는 q(c)=4/81, q'(c)=−4/27이고

\[
\delta=9(y_1-y_0)-\frac94 h f_0-\frac{27}4 h f(t_0+2h/3,H_3(2/3)).
\]

exact endpoint data와 y∈C^5에 대해 Taylor/Hermite remainder를 균일하게 전개하면

\[
H_3(\theta)-y(t_0+\theta h)
 =-\frac{h^4y^{(4)}(t_0)}{24}q(\theta)+O(h^5),
\]

이며 theta derivative의 remainder도 O(h^5)다. f가 해당 tube에서 bounded state Jacobian J를 가지면

\[
h[f(t,H_3)-f(t,y)]=hJ(H_3-y)+O(h\|H_3-y\|^2)=O(h^5).
\]

따라서 delta=`h^4*y^(4)(t0)/24 + O(h^5)`이고 leading quartic Hermite error를 소거한다. 이 논증은 scalar/vector, autonomous/nonautonomous 경우를 모두 포함한다. time-only polynomial exactness만으로 일반 nonlinear order를 주장하는 것보다 강한 근거다.

Numerical endpoints가 exact local flow와 O(h^6) 차이나며 endpoint RHS를 실제 그 endpoint에서 평가한다면, H3와 delta의 perturbation은 bounded J에서 O(h^6) 이하이므로 local O(h^5) 결론이 유지된다. 더 일반적으로 endpoint global error가 O(H^5), H=max accepted step이며 interpolation data가 안정적으로 전달된다면 전체 출력 error는 O(H^5)+O(h^5)=O(H^5)다. bubble correction은 endpoint에서 0이고 main state로 되먹이지 않으므로 interpolation local error를 모든 step에 더해 O(H^4)로 낮추는 계산은 적절하지 않다.

이 논증은 inaccurate linear solves, discontinuities, nonsmooth RHS, unbounded J, controller 변경까지 자동으로 보장하지 않는다.

## 4. 정확한 재현과 stiff counterexample

Time-only y'=m t^(m−1), y(t0)=t0^m에 대해 exact endpoints를 사용하면 m=0,…,4는 두 c 모두 완전히 재현된다. m=5에서는

\[
H_4-y=-h^5q(\theta)(\theta-1/3),\qquad c=2/3,
\]

이고 c=1/3이면 마지막 factor는 `(theta−2/3)`이다. 그러므로 특정 한 query가 이 영점에 놓이면 잘못된 superconvergence 판정을 할 수 있다. θ∈{0.2,0.37,0.73}의 최대 오차를 사용하는 이유다.

Prothero–Robinson manufactured problem

\[
y'=\lambda[y-\phi(t)]+\phi'(t),\quad \phi(t)=t^4,\quad y(t_0)=\phi(t_0)
\]

에서 exact endpoint data를 넣으면 모든 t0에 대해 정확히

\[
H_3-\phi=-h^4q(\theta),\qquad
H_4-\phi=-\lambda h^5\frac{q(c)}{q'(c)}q(\theta).
\]

c=2/3에서는 `+lambda*h^5*q/3`, c=1/3에서는 음의 부호다. 이차 미분 이상의 추정이나 asymptotic expansion을 이용하지 않는 polynomial identity다. |H4−phi|/|H3−phi|=|lambda*h|/3이므로 z=lambda*h가 크면 보정이 악화할 수 있다. fixed lambda와 h→0에서 local order5라는 사실과 stiff uniform accuracy가 없다는 사실은 동시에 성립한다. 문서의 opt-in 및 nonstiff 제한에 이 반례를 보존하는 것이 맞다.

## 5. 실행한 독립 검산

`exact_dense_review.py`는 8GiB address-space 제한, CPU100초 및 process120초 watchdog 아래 exit0으로 종료했다. 실제 실행은 수 초 이내였고 Rust build/native benchmark를 수행하지 않았다. 필요한 입력 파일 SHA-256은 JSON에 기록했다. RODAS에서는 official binary64 literals를 70-digit Decimal로 읽고 Gamma/alpha/D를 새로 계산했으므로 native floating association까지 검증했다는 뜻은 아니다.

- DOPRI rational P: sum(P_i)=B_i, endpoint slope k1/k7, time polynomial solution degree1–4의 moment residual이 **exact zero**.
- 새 quartic: m=0–4 exact reproduction, 두 c의 PR identity, endpoint 값·slope bubble invariants가 **exact zero residual**.
- SUNDIALS v7.2.1 coefficient equivalence: tau=theta−1로 바꾼 다섯 coefficient polynomial이 **exactly equal**.
- 자율 nonlinear y'=y^2, exact endpoints, h=0.2,…,0.0125: cubic의 마지막 halving slope 4.0435; quartic(c2/3)은 5.0585. 이는 exact rational calculation 후 오차를 표시한 결과다.
- RODAS snapshot y=t^5, h=0.1,…,0.0125: interior halving slopes 5.00000001, 5.00000020, 5.00000311. Endpoint error는 4.17e−17에서 3.30e−18로 coefficient floor에 있고 endpoint slopes를 formal order로 해석하면 안 된다.
- RODAS snapshot y'=y^2: interior slopes 5.2005, 5.0978, 5.0483; endpoint slopes 6.4935, 6.2498, 6.1262. 각각 local dense O(h^5), main O(h^6)에 접근한다.
- ARK436 pinned dense bits: h=1,t0=0에서 solution degree1–3 재현 오차≤5.96e−16, degree4는 max0.07047166. cubic의 의도된 한계이며 storage 변경의 오류로 해석하면 안 된다.

Wolfram evaluator도 c=1/3의 polynomial 및 PR identities를 반환했다. 그 호출에는 undefined-global-symbol 경고가 있었으므로 해당 출력만을 PASS로 사용하지 않았다. 저장된 stdlib exact arithmetic은 경고 없이 양쪽 c와 SUNDIALS equivalence를 독립 검산한다.

## 6. Native acceptance와 판정상의 주의점

1. **정확도:** time-only polynomial m≤4 및 m=5 one-step slope; 별도 nonlinear autonomous problem; nonautonomous와 augmented-clock 문제를 나누어 검사한다. 고정 t0≠0, 여러 interior theta, roundoff에 도달하기 전 연속된 h를 쓴다. 원래 RODAS test `dense_output_v2_contracts.rs:118`의 slope>3.8은 O(h^4) 회귀도 통과시킬 수 있으므로 새 분리 검증에서는 expected fifth-power를 직접 판별해야 한다.
2. **stiffness:** PR fixed-lambda refinement와 fixed-z experiment는 다른 결론으로 표기한다. native result가 counterexample와 같은 경향을 보이는 것은 이 후보의 한계이지 coefficient bug의 증거가 아니다.
3. **endpoint/main history:** endpoint 출력은 accepted value copy, accepted/rejected sequence와 endpoint bits는 동일, extra dense call은 main stages·embedded error·controller state에 되먹이지 않아야 한다. 순수 deterministic RHS라는 기본 ODE 계약을 전제한다. 계산량은 추가 full RHS 및 linear apply를 별도로 집계한다.
4. **failure atomicity:** 추가 RHS가 Err/nonfinite를 내거나 budget이 소진되면 해당 interval의 부분 출력이 성공 결과로 섞이지 않아야 한다. 마지막 committed prefix와 primary main-state status의 의미가 명확해야 한다.
5. **requested-only storage:** O(qn) 출력 및 O(n) scratch라는 주장은 q=requested output 수, n=dimension으로 정의한다. accepted steps m을 늘려도 raw stage/endpoint/coefficient history가 누적되지 않는지 확인한다. 기존 저장 경로와 동일 query에서 같은 continuous curve를 평가해야 하며, floating contraction 순서 변경에 따른 정상 roundoff와 stage algebra 변경을 구분한다.
6. **ratio 해석:** endpoint에서 leading term이 소거되거나 polynomial exactness가 있으면 interior/endpoint error ratio는 무한히 커질 수 있다. 각 오차의 절대 크기, h convergence, reference floor, requested physical times를 먼저 검토한다. 높은 ratio는 진단 신호이고 독립 실패 gate가 아니다.

## 7. 원전과 정확 버전

1. G. Steinebach, *Construction of Rosenbrock–Wanner method Rodas5P and numerical benchmarks within the Julia Differential Equations package*, BIT Numerical Mathematics 63, article27 (2023), DOI10.1007/s10543-023-00967-x. [공식 원전](https://link.springer.com/article/10.1007/s10543-023-00967-x). §3 equations(3.4)–(3.6)는 quartic/order4 continuous formula를, §4 dense-output polynomial test는 해당 차수를 확인한다. 이 논문의 endpoint PR 개선을 임의 dense formula의 stiff-uniform 보장으로 확장하지 않는다.
2. SciPy **v1.17.0** [RK45 공식 문서](https://docs.scipy.org/doc/scipy-1.17.0/reference/generated/scipy.integrate.RK45.html), [tagged source](https://github.com/scipy/scipy/blob/v1.17.0/scipy/integrate/_ivp/rk.py). Dormand–Prince5(4)와 Shampine quartic을 명시한다. L. F. Shampine(1986), *Some Practical Runge–Kutta Formulas*, Math.Comp.46,135–150, DOI10.1090/S0025-5718-1986-0815836-3는 공식 문서가 인용한 원 논문이다. AMS PDF 원문은 이번 fetch에서 접근되지 않아 식의 직접 대조는 tagged implementation 및 exact coefficient conditions에 근거했다.
3. C. A. Kennedy, M. H. Carpenter, NASA/TM-2001-211038 (July2001), *Additive Runge-Kutta Schemes for Convection-Diffusion-Reaction Equations*. [NASA PDF](https://ntrs.nasa.gov/api/citations/20010075154/downloads/20010075154.pdf). §6 Eq.(59) 직전의 ARK548 dense paragraph는 제시된 stage-form construction의 fourth-order 제약과 third-order formula를 설명한다. 새 full-RHS data를 사용하는 Hermite postprocessor의 불가능성으로 일반화하지 않는다. §8.5는 one-step dense refinement와 local error를 구분한다. PDF page number는 이번 추출에서 안정적으로 확인되지 않아 기재하지 않았다.
4. SUNDIALS **v7.2.1**, [§2.2.2.1 Hermite interpolation module](https://sundials.readthedocs.io/en/v7.2.1/arkode/Mathematics_link.html#hermite-interpolation-module). quartic formula는 끝점 기준 tau∈[-1,0]와 t_n−h/3에서의 추가 full RHS를 쓴다. §2.2.2.2는 큰 Lipschitz constant의 stiff problems를 위한 Lagrange module을 구분한다. 이번 exact comparison은 tau=theta−1의 좌표 변환까지 포함한다.

자료 접근: Exa 검색으로 Steinebach 원전 발견 후 공식 원문을 직접 읽음; Parallel extract로 NASA PDF 관련 단락 확보; SciPy/SUNDIALS exact-version docs는 직접 열어 확인. 초기에 함께 호출한 Exa Agent/SciSpace search 결과는 출력 초과로 회수하지 못했으므로 여기의 증거로 사용하지 않았다. 이 한계를 별도 문헌 성공으로 계산하지 않는다.

## 8. 재현

```sh
python3 research/vigilode_rdi/dense_repair_20261204/theory_review/exact_dense_review.py --repo . --rev a5851be45950459db82a86d5e3c225573a2e3aed --out research/vigilode_rdi/dense_repair_20261204/theory_review/EXACT_CHECKS.json
```

필요 의존성은 Python3 표준 라이브러리와 git뿐이다. 입력은 baseline에서 고정해 읽으므로 같은 worktree의 병렬 구현 변경이 coefficient-model 결과를 바꾸지 않는다. `all_assertions_passed=true`는 이 스크립트 안의 명시된 exact/algebraic assertions가 성공했다는 의미다.
