# 정확성 경로 실행 보고서

기준 commit은 `a890b8c9f7f68765897f9856f6bcdceb74cb943e`이다. R1–R10의 계산 가능한 계약을 먼저 고정하고 독립 수식 검토를 거친 다음, 실제 실패를 재현한 C1–C10 수정·검증을 실행했다. 이 단위의 결론은 **PreparedSparse의 요청된 WFiltered interior control을 실제 native 경로에서 시행하고, 오류 후 cache 재사용을 보존했으며, 지원하지 않는 Enforce 및 separable dense control은 명시적으로 거부한다**는 것이다. 기존 Off의 반환 trajectory와 work/route는 제한된 old/new binary witness에서 bit 단위로 일치했다.

이 결론은 정확성/API 결함 수정이다. 새 tableau, 보편적인 dense/global error bound, 기존 G0 통과, solver 기본값 변경, 또는 속도 우위를 의미하지 않는다. 새 제어는 실제로 더 많은 RHS·선형 solve·accepted step을 사용한다.

## 1. 발견된 결함과 선택한 수학

기준 코드에서는 직접 `PreparedSparseCache::solve`에 `WFilteredEnforce`를 지정해도 내부의 client dense entry가 `FastInteriorControl::Off`인 sink를 생성했다. Stats.options에는 요청값이 남아 있어 실행 의미와 기록이 불일치했다. protected API wrapper는 non-Off 요청을 사전에 거부했으나 legacy 직접 호출은 이 문제를 노출했다. 별도로 cache는 client를 take한 뒤 오류가 나면 복구하지 못했다.

identity-mass ODE에서 기존 quartic extension을 그대로 사용한다. transformed stage 좌표 $U=\Gamma K$, dense 행 $d_r=\sum_j H_{rj}U_j$에 대해


$$
p(\theta)=(1-\theta)y_n+\theta[y_{n+1}+(1-\theta)(d_0+\theta(d_1+\theta d_2))],
\quad \theta=(t-t_n)/h.

$$

endpoint 항등식은 $p(0)=y_n$, $p(1)=y_{n+1}$이고,

$$
p'_t(1/2)=\frac{y_{n+1}-y_n+(d_1+d_2)/4}{h}.

$$
$d_m=p'_t(1/2)-f(t_n+h/2,p(1/2))$, $e=p-y$로 정의하면 $e'=Je+d+O(e^2)$이다. 부호는 이 error 정의에 의존한다.

기존 지표는

$$
E=(I-h\gamma J_0)^{-1}(h/2)d_m.

$$
client는 $W=(I-h\gamma J_0)/(h\gamma)$를 factor한다. 따라서 $Wq=(h/2)d_m$를 풀고 **$E=q/(h\gamma)$**로 환산한다. $q$는 state×time, $E$는 state 단위이며 환산을 생략하면 차원과 크기가 모두 틀린다. norm은 기존 $s_i=atol_i+rtol\max(|y_{n,i}|,|y_{n+1,i}|)$와 weighted RMS를 유지한다. 영 scale은 error도 영이면 0, 아니면 infinity이다.

accept/reject와 다음 h 제안 모두 기존 endpoint embedded norm과 interior norm의 max를 받는다. embedded estimate가 수락한 각 attempt에서 RHS 한 번과 현재 factor의 backsolve 한 번을 추가한다. driver가 linear_solves를 한 번 기록하고 client가 direct/iterative solve work를 기록하여 이중 계측을 막는다. midpoint 측정을 위한 새 Jacobian/factorization은 없다.

이는 **filtered midpoint defect indicator**다. midpoint에서만 defect가 작다고 dense polynomial 전체나 누적 global error가 작다는 정리는 없다. 가령 임의 quartic $p(\theta)=\theta^2(1-\theta)^2$, $f=0$은 endpoint와 midpoint defect가 영이지만 midpoint state error가 $1/16$이다. 이는 native RODAS step이 생성한 다항식이라는 주장은 아니며, 그보다 강한 일반 추론만 배제한다.

수식 유도는 THEORY_ACCURACY.md, 유리수·스칼라 운반 검산은 MATH_CHECK.json, 독립 parent Wolfram 검산은 상위 SYMBOLIC_CHECK.json에 있다. Steinebach (2023), §3 식 (3.4)–(3.6) 및 §4는 quartic extension과 endpoint/dense 평가 구별의 문헌 근거다. 위 W 운반은 repository 식을 직접 유도한 결과다. DOI: https://doi.org/10.1007/s10543-023-00967-x

## 2. 실제 변경

| 변경 면 | 실행 의미 |
|---|---|
| native auxiliary solve | 기존 factor를 사용하며 driver/client counter 소유권을 구분 |
| 새 explicit-control client entry | WFiltered를 실제 실행하고 extra solve 계약을 opt-in으로 명시 |
| 기존 low-level client entry | 명시적인 Off forwarding을 유지 |
| PreparedSparse preflight/recovering helper | validation 전 client take 방지, 정상 반환 및 오류 반환 후 symbolic client 복구 |
| facade dispatch와 work record | WFiltered route 및 actual interior RHS/backsolve/rejection/segment를 기록; 기존 Off record shape 유지 |
| api_policy | retained-continuous PreparedSparse WFiltered를 허용; endpoint Off 제약, unsupported Enforce 거부 유지 |
| C9 separable guard | 지원 없는 private separable dense 경로의 non-Off를 typed refusal 처리 |

generic StageClient의 기존 호출은 allow_dense=false다. allow_dense=true로 generic client internal에 진입하는 호출은 PreparedSparse recovering helper뿐인 것을 실제 호출지로 확인했다. 별도의 private separable 경로는 legacy Off entry를 직접 사용했으므로 C9에서 `SeparableDenseInteriorControl` guard를 추가했다. FrgImexPencilTx 전체를 차단하지 않는다.

C9 공개 witness의 조건은 exact declared contrast=1, q scale=0, 2D periodic grid, separable stages가 있는 FrgImexPencilTx이다. 이 조건에서는 사전 probe가 없으므로 WF/Enforce refusal 이전 callback은 정확히 0이다. 다른 descriptor의 route-selection probe까지 모두 callback0이라는 주장은 하지 않는다. 같은 witness의 Off는 SeparableVerifiedPaired를 선택하고 $y(t)=e^{-t/2}$ dense 값을 확인했다.

## 3. 실패 보존과 검증 결과

| 기록 | 실제 결과 | 분류 |
|---|---|---|
| RED.json / RED.log | baseline 3/3 assertion 실패 | 유효한 solver/API 결함 재현 |
| GREEN_001 | library compile 후 새 테스트의 Option에 is_err를 사용해 compile 실패 | 테스트 구현 오류 |
| GREEN_002 | 40/40 통과 | 첫 구현 검증 |
| C9_RED / GREEN_003의 새 witness | 1D periodic_box fixture 거부; 기존 40 case는 통과 | fixture setup 오류; semantic RED로 세지 않음 |
| C9_RED_002 | guard만 제외한 동일 코드에서 WF가 조용히 실행되어 assertion 실패 | 유효한 separable semantic RED |
| C9_GREEN_001 | corrected 2D fixture와 guard 복원 후 13/13 통과 | 최종 focused GREEN |
| off_parity/COMPARISON.json | 세 가지 nested timer가 비교 대상에 남아 mismatch | 비교기 field-selection 오류 |
| off_parity/COMPARISON_CORRECTED.json | timer 제외 후 bit/work/route 일치 | 첫 parity 검증 |
| off_parity_final | 최종 source 재빌드 후 bit/work/route 일치 | 최종 parity 검증 |

최종 production source에서 GREEN_003의 다른 네 test binary 28 case와 C9_GREEN_001의 13 case가 통과했다. 따라서 **41개의 고유 계약 case가 모두 통과**했다. 이는 한 실행에서 41/41인 것처럼 소급해 쓴 수가 아니다. GREEN_003의 유일한 실패는 이후 고친 test fixture였고, 그 실행과 C9_GREEN 사이 production source는 동일하다. 각 실행의 input/source/binary hash와 원본 로그를 보존했다.

검증 범위에는 native direct/policy 일치, scalar와 uniform-vector atol의 bit 일치, 영 scale component, empty span, malformed input과 unsupported 요청 뒤 같은 cache 재사용, client를 take한 뒤 발생한 driver error 뒤 재사용, fatal midpoint callback/partial prefix, max_steps partial, auxiliary solve 실패의 계측·retry·Jacobian reuse, 실제 interior rejection, exact/reference dense 비교, 기존 Robertson/HIRES/Brusselator Off 회귀가 포함된다.

build는 offline measurement profile과 cargo -j2를 사용했다. compile cap 600초, native cap 120초·주소 공간 8GiB, numerical threads=1이다. 한정된 기존 contract test를 사용했으며 비용 lane의 timed campaign 동안 accuracy build/native 실행을 중단했다.

## 4. C8 수치 결과

manufactured Prothero–Robinson 문제는

$$
y'=-10^5(y-\sin t)+\cos t+\mu(y-\sin t)^2,\qquad y(0)=0,

$$
이며 정확해는 $\sin t$다. JVP와 partial-time derivative를 명시했다. 아래 표는 (mu=0), $t\in[0,2]$, $h_0=10^{-3}$, $atol=0.01rtol$, 201개 고정 관측점의 Solution::at 결과다. normalized dense error 분모는 $atol+rtol|\sin t|$이고 controller 내부의 endpoint scale과 구분한다.

| rtol | mode | max absolute dense | max normalized dense | absolute final error | accepted / attempted | RHS = linear solves | factorizations |
|---:|---|---:|---:|---:|---:|---:|---:|
| 1e-4 | Off | 7.4572396e-4 | 7.656437 | 1.1404975e-7 | 6 / 6 | 48 | 6 |
| 1e-4 | WFiltered | 3.7551603e-5 | 0.373267 | 1.1405628e-9 | 8 / 8 | 72 | 8 |
| 1e-6 | Off | 3.2412292e-4 | 321.049319 | 1.2498375e-9 | 7 / 7 | 56 | 7 |
| 1e-6 | WFiltered | 3.4394211e-7 | 0.349528 | 1.6411983e-11 | 15 / 15 | 135 | 15 |
| 1e-8 | Off | 2.0919857e-6 | 208.632555 | 8.3132701e-10 | 11 / 11 | 88 | 11 |
| 1e-8 | WFiltered | 3.3211888e-9 | 0.351233 | 2.4491520e-13 | 39 / 39 | 351 | 39 |

모든 WFiltered sample은 RHS1+backsolve1을 추가했고 factor는 sample 때문에 추가되지 않았다. 더 엄격한 mesh로 인해 **전체 factor 수는 늘었다**. 이 표는 nominal tolerance를 고정한 정확성 비교이며 matched-error speed 비교가 아니다. Off의 작은 endpoint error가 dense error를 대표하지 않는다는 것이 수치적으로 드러난다.

(mu=10^5,h_0=0.1,rtol=10^{-6})에서는 24 attempts 중22 accepted, **2 interior rejections**를 확인했다. interior RHS/backsolve/sample 각각24, max recorded indicator0.8566759851, dense absolute error3.7289191e-7, normalized error1.0095864, final error6.0379923e-11이다. controller 지표≤1이 관측 error≤1을 보장하지 않는다는 점도 이 수치가 보여준다.

비강성 $y'=5t^4,y(0)=0$ 한 step의 (	heta=0.37) dense error는 $h=0.4,0.2,0.1$에서 [2.7048106e-5,8.4525332e-7,2.6414166e-8]이고 두 log2 비율은5.0이다. 이는 quartic extension의 **해당 단일-step local error scaling**이지 보편적인 global fifth order 증명은 아니다.

PreparedSparse WFiltered와 기존 native general-dense reference는 PR의 세 tolerance에서 관측 grid 차이가2e-11 이하이며 accepted step/solve count도 같았다. auxiliary solve 실패 witness에서는153 solve call,17 attempts,1 rejection,16 successful samples,17 interior RHS와17 backsolve charges를 확인했다. 실패한 solve도 정확히 한 번 계측되며 retry에서 Jacobian을 재사용했다.

## 5. Off 보존

최종 바이너리와 기준 worktree의 기존 native binary에 같은 명령을 실행했다.

```text
rdi_profile run H01 rodas-prepared-full 1e-8 12 plain fresh
```

410개의 f64 값(반환 state와 requested/actual output clocks 포함)과137개의 기타 scalar 값이 정확히 일치했다. work, accepted/attempted/rejected, API receipt, storage, route, status도 같다. host/process/toolchain/serialization 메타데이터와 명시된 timer만 비교에서 제외했다. baseline binary는 기존 Rust1.99.0, 새 build는 Rust1.94.1이므로 이 결과를 timing 우위로 해석하지 않는다.

old binary SHA256:
`0026a130a470894389d0f4053d39fbddb26ce86dd2d7a31c8491c9fe31642e3f`

final new binary SHA256:
`b84155565efbc7e95cb29b62e5d6e763e06a71756d32add64585441dfd39494b`

이것은 H01 한 사례의 historical parity다. low-level old Off wrapper와 explicit Off entry의 별도 current-source bit parity 및 기존 Off 회귀가 이를 보완한다. 모든 문제와 환경에서 bitwise equality를 증명한 것은 아니다.

## 6. 남은 제한과 다음 연구 입력

- midpoint defect는 sampled local indicator다. nonnormality, time-varying/nonlinear stiffness, carried global error, boundary layer, unsampled extrema를 포괄하는 bound는 없다.
- PreparedSparse dense Enforce는 지원하지 않아 사전에 typed refusal한다. separable dense는 Off만 지원한다. 이를 새로 지원하려면 각각 별도 derivation·client accounting·failure contract가 필요하다.
- prepared cache의 sparsity pattern 의미적 identity는 caller 전제다. dimension과 일부 route 조건의 validation은 이를 완전 검증하지 않는다.
- cache 보존은 정상 return/Result error 경로의 계약이다. panic unwind/abort/process termination에서 재사용을 보장하지 않는다.
- public by-value solve_prepared_sparse의 기존 Result signature는 Err에서 client를 반환하지 않는다. 재사용 보장은 내부 recovering helper를 사용하는 PreparedSparseCache에 적용된다.
- 이 단위는 identity mass의 허용된 sparse JVP 경로다. mass matrix, generalized DAE, arbitrary StageClient의 추가 solve 허용을 자동 확장하지 않았다.
- frozen RDI 계획, authority, tableau와 solver 기본값을 바꾸지 않았다. original G0 및 외부 solver matched-error 승리 여부는 이 수정만으로 재판정하지 않는다.

## 7. 재실행과 보존

최종 코드를 다시 확인하려면, 새 evidence directory 이름을 정해 다음 bounded runner를 사용한다.

```bash
python3 research/vigilode_evolution/20261204/accuracy/run_accuracy_checks.py --run-name LOCAL_REPLAY_001
```

같은 이름은 덮어쓰지 않는다. 기존 C9_RED history script는 guard를 일시 제거했던 개발 절차의 보존물이며 routine 검증 entry가 아니다. 정상 재현은 최종 소스의 위 runner를 사용한다. historical old/new parity는 old worktree가 존재할 때만 그대로 실행 가능하며, 삭제 이후에는 보존한 native JSON과 binary hash가 그 실행의 증거다.

R1–R10의 명시적 유도·판단은 THEORY_ACCURACY.md, C1–C10 실제 결과와 반례는 본 보고서/RESULT.json, 최종 source identity는 FINAL_SOURCE_MAP.json, 원본 failure/success와 binary receipt는 각 하위 directory에 있다. child는 commit/push를 하지 않았다. parent가 통합 backup·게시·원격 확인을 담당한다.
