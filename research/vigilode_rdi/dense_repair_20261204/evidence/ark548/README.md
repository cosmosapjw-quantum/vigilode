# ARK548 quartic dense observer: 구현·수렴·실패 보존

- 날짜: 2026-12-04 (Asia/Seoul)
- 기준 commit: `a5851be45950459db82a86d5e3c225573a2e3aed`
- 구현: `crates/vigilode/examples/imex_adversarial_bench/peers.rs`
- 실제 실행한 계약 검사: `crates/vigilode/tests/imex_peer_dense_contracts.rs`
- 최종 상태: **10 tests passed, 0 failed**. 기존 main/embedded tableau, endpoint controller, 기본 cubic observer는 유지한다. 새 observer는 명시적인 opt-in이다.

## 1. 적용한 수학과 적용 범위

시간 구간 `[t_n,t_n+h]`에서 `theta=(t-t_n)/h`이며, `H3`는 기존 endpoint 값과 실제 full RHS slope를 사용하는 cubic Hermite 보간이다. 추가 slope는 `c=2/3`에서 cubic state를 넣어 평가한다.

```text
q(theta) = theta^2 (1-theta)^2
F_probe = L(t_n+c h) H3(c) + N(t_n+c h,H3(c))
delta = [h F_probe - H3'(c)] / q'(c)
q'(2/3) = -4/27
H3'(2/3) = [4(y_{n+1}-y_n) - h F_n]/3
H4(theta) = H3(theta) + delta q(theta)
```

여기서 prime은 `d/dtheta`이다. `F`는 state/time 단위, `h F`, `H3'`, `delta`는 state 단위다. `q(0)=q(1)=q'(0)=q'(1)=0`이므로 endpoint 값과 endpoint slope는 보정에 의해 바뀌지 않는다. RK stage의 `h K_I`와 `K_E` 단위 및 tableau 계수는 수정하지 않았다.

**Derived:** 충분히 매끄럽고 Jacobian이 `h`에 대해 균일하게 유계인 문제에서 exact-endpoint cubic의 내부 오차는 `O(h^4)`다. Probe에서 생기는 RHS perturbation은 `O(h^4)`이고 `h`가 곱해지므로 quartic 보정의 state perturbation은 `O(h^5)`다. Quartic 보간 자체의 interpolation defect도 `O(h^5)`다. 따라서 endpoint global error가 `O(h^5)`인 경우, 고정 구간의 요청 시점 최대오차가 `O(h^5)`를 유지할 수 있다. **이는 polynomial degree 4, interpolation defect exponent 5, observed uniform global convergence 5를 구분하는 주장이다.** 5차 polynomial 또는 stiffness-uniform 5차 보증이 아니다.

이 구성은 [SUNDIALS ARKODE의 Hermite interpolant 설명](https://sundials.readthedocs.io/en/v7.2.1/arkode/Mathematics_link.html)의 quartic 방식과 같은 `c=2/3` 추가 full RHS 구성을 사용한다. 같은 문서는 Lipschitz 상수가 큰 경우 Hermite 보간의 한계도 설명한다. [Kennedy–Carpenter 원 보고서](https://ntrs.nasa.gov/api/citations/20010075154/downloads/20010075154.pdf), §6의 ARK5(4)8L[2]SA dense 구성은 해당 stage-only fourth-order dense formula의 제약을 기술한다. 이 구현은 그 stage-only 계수를 임의로 만들지 않고 추가 RHS를 명시적으로 지불한다.

## 2. 실제 API와 구현 계약

`ArkDenseOutputMode::{CubicHermite, QuarticHermite}`를 추가했다. 기존 `integrate_adaptive_into`와 `integrate_fixed_steps_into`는 그대로 cubic wrapper다. 새 함수는 기존 인수 마지막에 observer enum 하나를 추가한다.

```rust
workspace.integrate_adaptive_into_with_dense_output(
    tableau, problem, linear, t_span, y0, adaptive,
    times, out_states, ArkDenseOutputMode::QuarticHermite,
)
```

`integrate_fixed_steps_into_with_dense_output`도 같은 방식이다. 추가 RHS는 **accepted endpoint attempt 중 실제 interior 요청이 존재하는 구간마다 한 번** 수행된다. 한 구간에 여러 query가 있어도 correction을 재사용한다. Endpoint만 요청한 구간에는 probe를 수행하지 않는다. 요청 시점은 내부 step을 자르거나 endpoint controller의 error norm에 들어가지 않는다.

Endpoint norm이 scalar로 계산된 뒤 수명이 끝난 `err_buf`를 correction 저장에 사용한다. `y_stage`, `ki_tmp`, `rhs_u`도 이미 존재하는 scratch를 재사용한다. 다음 attempt는 해당 stage scratch와 embedded buffer를 원래 경로로 다시 채운다. Endpoint state/RHS cache 및 shifted solve의 `u_stage`는 probe에서 덮어쓰지 않는다.

다음 함수와 계수는 baseline과 byte identity를 확인했다: `attempt_step`, `eval_start_rhs`, `advance_end_rhs`, `rotate_accepted`, 기존 `eval_hermite_into`, ARK548 tableau. 기존 observer arithmetic과 main/embedded acceptance는 그대로다.

## 3. Native 수렴 결과

실제 ARK548로 `y'=5t^4`, `y(0)=0`, `L=0`, `0<=t<=1`를 적분했다. 정확해는 `y=t^5`다. 각 고정 step의 midpoint와 최종 endpoint를 요청했다. 비교 오차는 절대 최대오차이며, endpoint 오차는 모든 경우 `5e-14` 미만이었다.

| steps | h | 기존 cubic 최대오차 | opt-in quartic 최대오차 |
|---:|---:|---:|---:|
| 16 | 1/16 | 4.61935997042584e-6 | 9.93410786964688e-9 |
| 32 | 1/32 | 2.933666101156973e-7 | 3.10440870926465e-10 |
| 64 | 1/64 | 1.8480932117981297e-8 | 9.701350833779543e-12 |

관측 slope `log2(E_h/E_{h/2})`는 cubic **3.97691639, 3.98859525**, quartic **5.00000000, 4.99998905**다. 독립적으로 유도한 midpoint remainder `h^5/96`와 quartic 오차도 상대 0.5% 이내로 일치한다. `y=t^4`에 대한 별도 1-step 검사는 quartic 결과의 roundoff 수준 정확성, endpoint bit identity, query 수와 무관한 probe 1회를 확인했다.

이 결과는 명시한 smooth polynomial 문제의 실제 uniform-output convergence 증거다. 임의 stiff/nonlinear 문제에 대한 보증으로 일반화하지 않는다.

## 4. 비용과 비간섭 검증

- 구간마다 interior query가 있을 때 기존 cubic에 비해 nonlinear RHS 호출/evaluation **+1**, 실제 `L` application **+1**이다. 이들은 기존 `WorkCounters`에 청구된다. Shifted solve/prepare 수에는 추가가 없다.
- Endpoint-only 요청에서는 추가 work **0**, 전체 counters와 state가 동일했다.
- Smooth nonlinear split 문제에서 dense grid, sparse grid, endpoint-only grid를 비교했다. 거절 trial을 포함한 **모든 attempted `(t,shift)` sequence**, accepted/rejected/attempt count 및 최종 endpoint bit가 동일했다. 명시적 cubic 옵션은 기존 wrapper와 출력/counters가 같았다.
- Workspace, callback, requested output storage를 미리 준비한 뒤 32-step/129-query quartic 적분을 계측했다. **해당 성공 integration scope의 heap allocation count는 0**이다. Setup이나 오류 메시지 생성의 allocation까지 0이라고 주장하지 않는다.
- Correction probe는 `O(N)` vector arithmetic을 추가한다. 최종 overflow atomicity를 위해 모든 due output row를 같은 evaluator로 **scratch preflight**한 후 실제 출력한다. 이는 추가 **`O(N Q)` vector pass**이며 RHS나 shifted solve를 추가하지 않는다. Endpoint-only 구간은 이 quartic preflight도 생략된다. 이 산술 비용은 실제 solver timer에 포함된다.

## 5. Stiff tracking 반례: 옵션의 한계

정확한 endpoint 값과 slope를 주더라도 `y'=lambda(y-t^4)+4t^3`에서 cubic은 `H3-y=-h^4 q(theta)`이고 새 보정은 다음 오차를 갖는다.

```text
H4-y = (lambda*h) h^4 q(theta)/3.
```

따라서 `z=lambda*h`를 고정한 stiff scaling에서는 `h^4`가 남으며, `|z|>3`이면 quartic 오차가 cubic보다 크다. `z=-100`인 exact-endpoint witness는 모든 시험 h에서 오차비 `100/3`을 재현했다. 이 결과는 endpoint solver 오차와 독립인 interpolation 한계다.

실제 ARK548 전체 step으로도 같은 manufactured tracking 문제를 `lambda=-100`, `h=1/16`, 16 steps에 실행했다.

| 측정값 | 결과 |
|---|---:|
| cubic strict-interior 최대오차 | 1.633660930549e-2 |
| quartic strict-interior 최대오차 | 9.051887682879e-2 |
| 동일한 endpoint 절대오차 | 1.552844182783e-2 |
| quartic/cubic interior 오차비 | 약 5.54 |

이 실제 witness에서는 endpoint 오차도 크다. 따라서 전체 오차를 전부 dense 탓으로 돌리지 않는다. 두 observer는 endpoint bit와 shifted solve history가 같고, 추가 probe만 정확히 16회 청구된다. **이 옵션은 stiff 안정성·정확도의 보편적 개선으로 채택할 근거가 없으며 기본값으로 활성화하지 않았다.**

## 6. 독립 검토에서 발견한 overflow와 수정

초기 검토의 `H3(c)=Inf` 사례는 기존 `ImexSplitProblem::eval_nonlinear_into` input-finite 검사에도 걸린다. 이를 기존 성공 경로의 구멍으로 보고하지 않는다. 최종 구현은 `L` callback 호출 전 probe state를 검사하여 invalid state가 callback에 전달되는 것도 차단한다.

실제 누락은 **finite probe/correction이 finite requested row를 보장하지 않는다는 점**이었다. 재현값은 `h=1, y0=y1=1.75e308, f0=f1=0, F_probe=-2.6e307`이다. `H3(c)`와 `delta=1.755e308`은 finite이고 `theta=0.1`도 finite이지만 `theta=0.5` 출력은 overflow한다.

최종 구현은 probe state, full RHS sum, correction을 검사하며, 모든 due row를 scratch에서 먼저 검증한 뒤 accepted counter와 output prefix를 commit한다. Preflight와 emission은 같은 `eval_quartic_hermite_into`를 사용한다. Fixed/adaptive 두 public API에서 해당 overflow가 실제 실패로 반환되고 초기 시점 외 모든 output sentinel이 유지됨을 확인했다. 이 guard 검사는 1-stage zero-update endpoint fixture를 사용하며 실제 RK accuracy 주장에는 사용하지 않는다.

Probe callback failure도 success로 바꾸거나 cubic으로 숨겨 fallback하지 않는다. 실패 구간 이전 completed prefix만 유지한다. 해당 endpoint attempt의 본래 local-error 판정을 허위로 변경하지 않고 `quartic dense output failed`로 분류한다.

## 7. 실행·보존 이력

모든 native command는 wall timeout 120초, address-space cap 8 GiB, build jobs 2로 실행했다. Timing 관련 thread 변수와 Rust test thread 수는 1이다. 다른 병렬 담당자와 합계 build jobs 4 상한을 유지했다. 전체 benchmark campaign을 실행하지 않았다.

| 실행 | 결과 | 의미 |
|---|---|---|
| `ark548-unit-001.log` | exit 124, 120.06초 | cold dependency/native build timeout. 테스트 미실행. 컴파일 진행 로그 보존 |
| `ark548-unit-002.log` | exit 0, 51.03초; cargo build 50.97초 | 1회 증분 재개, pre-review 8/8 tests PASS |
| `ark548-unit-003.log` | exit 0, 0.85초; cargo build 0.74초 | 실제 overflow 수정 뒤 최종 10/10 tests PASS |

002의 8-test PASS는 나중에 발견한 emitted-output overflow까지 검증했다는 의미가 아니다. 최종 근거는 003이다. 001에서는 dependency compilation 동안 test fixture를 완성했으며 실행 가능한 test artifact 자체는 완료되지 않았다. 따라서 001의 미실행 테스트에 정확한 run-source 인증을 부여하지 않는다.

최종 source hashes:

```text
peers.rs: e4b7a4f6d47c178d1a597f41ea36768846bfab91b6adcecf42347969de3f9a39
imex_peer_dense_contracts.rs: c17675829b05d99e8fb93a6baa0c3a5d7e71ef3832aee043d554d18d150eca6f
```

`SOURCE_CHAIN.json`은 base/pre-review/final identity와 실행 상태를 연결한다. `source_snapshots/`에는 base peers, pre-review peers/tests, final peers/tests를 보존했다. Pre-review tests snapshot은 최종 소스에서 guard 추가와 이름 수정을 역변환한 후 **실행 전 기록된 SHA와 byte identity를 확인**하여 복원했다. Pre-review peers는 당시 읽어 보존한 원문이다. `MANIFEST.sha256`은 이 디렉터리 산출물의 byte identity를 기록한다.

## 결론

**Implementation-verified / numerically checked:** ARK548의 기본 solver 결정과 endpoint를 보존하면서 smooth bounded-J 문제의 요청 시점 정확도를 개선하는 opt-in quartic observer를 구현했고, allocation/work/history/실패 atomicity 계약을 실제 검사했다. **Derived / numerically checked limitation:** stiff tracking에서는 오히려 내부 출력 오차를 증폭할 수 있다. 따라서 추가 실제 corpus 결과도 observer의 선택 가능한 적용 범위를 평가하는 근거로 사용하며 보편적 solver 채택이나 기본값 변경으로 승격하지 않는다.
