# Dense repair 독립 code review

검토 대상 baseline은 `a5851be45950459db82a86d5e3c225573a2e3aed`다. 소스 수정과 native tests는 구현 담당 A/B가 수행했고, 이 검토자는 실제 diff, 최종 source bytes, 테스트 source 및 보존된 raw log를 직접 읽었다. 동일 tests를 다시 실행하지 않았다. 수학·계수 검산은 별도의 `THEORY_REVIEW_KO.md` 및 `EXACT_CHECKS.json`에 있으며 native kernel 검증과 구분한다.

## 판정

승인된 opt-in scope의 최종 A/B diff에 남아 있는 correctness blocker는 발견하지 않았다. 한 개의 신규 final-output overflow 결함을 발견해 A에게 전달했고, whole-interval preflight와 공개 API 회귀 테스트로 해결을 확인했다. 이 판정은 새 기본 solver 채택, 일반 stiffness-uniform accuracy, 전체 benchmark 순위 또는 모든 입력에 대한 완전한 검증을 뜻하지 않는다.

| 최종 검토 입력 | SHA-256 |
|---|---|
| `crates/vigilode/examples/imex_adversarial_bench/peers.rs` | `e4b7a4f6d47c178d1a597f41ea36768846bfab91b6adcecf42347969de3f9a39` |
| `crates/vigilode/tests/imex_peer_dense_contracts.rs` | `c17675829b05d99e8fb93a6baa0c3a5d7e71ef3832aee043d554d18d150eca6f` |
| `crates/rodas5p-integrators/src/imex_rosenbrock.rs` | `14f50ee0e7bf9338a41b191ec384360e7813070edce321429939d39d88e73a95` |
| `crates/rodas5p-integrators/tests/imex_dense_sampling_contracts.rs` | `3b368f5cb7b13339d3c41d37f02e881243cbc73e0b3ffea66e4ad96d3de037f8` |

## 1. 발견·정정·해결: final quartic arithmetic overflow

### 초기 의심의 정정

첫 검토에서 `h=1, y0=y1=1.6e308, f0=0, f1=−1.5e308`로 cubic probe H3(2/3)가 Inf가 되는 경우를 지적했다. 그러나 기존 `ImexSplitProblem::eval_nonlinear_into`는 `imex_rosenbrock.rs:867–870`에서 **input state finite를 이미 검사**하므로, 이 입력은 nonlinear callback이 상태를 무시하더라도 기존 구현에서 거절된다. 이 예시를 신규 success-leak 결함으로 세는 초기 판단은 철회했다. A의 명시적 probe-state check는 이를 linear callback 이전에 더 일찍 거절하는 보완이며, 이미 검출하던 오류를 새로 해결했다고 계산하지 않는다.

### 실제 신규 결함

최종 requested output의 finite 검사가 없다는 점은 별개의 실제 결함이었다. 다음은 모두 유한한 자료다.

\[
h=1,\quad y_0=y_1=1.75\times10^{308},\quad f_0=f_1=0,
\quad f_a=-2.6\times10^{307}.
\]

H3(2/3)=1.75e308, delta=−27/4*h*fa=1.755e308이므로 correction 준비는 유한하다. θ=0.1의 출력도 유한하지만,

\[
H_4(1/2)=1.75\times10^{308}+\frac{1.755\times10^{308}}{16}
=1.8596875\times10^{308}
\]

은 binary64에서 overflow한다. 수정 전 emitter는 최종 row를 검사하지 않는 `()` 함수였으며 accepted counter를 증가시킨 뒤 출력 배열에 순차적으로 썼다. 따라서 앞선 유한 query를 부분적으로 기록하고 뒤의 Inf도 성공 출력처럼 반환할 수 있었다.

### 최종 resolution

- `eval_quartic_hermite_into`(411–426행)를 preflight와 실제 emission이 공유한다. 보정 계산의 floating arithmetic 차이로 검사를 우회하지 않는다.
- `validate_quartic_schedule_interval`(764–800행)이 해당 accepted candidate interval에서 도래한 **모든 requested row**를 기존 dimension-sized scratch에 계산하고 finite를 확인한다. Endpoint는 accepted state를 그대로 복사하는 동일 분기다.
- adaptive 경로 930–943행 및 fixed 경로의 대응 분기는 correction 준비와 전체 preflight가 끝난 뒤에만 accepted counter를 증가시키고 emitter를 호출한다.
- 이 preflight는 RHS evaluation이나 heap allocation을 더하지 않는다. 출력 계산은 O(nq) 한 pass가 추가되므로 wall-time 측정에는 그 비용을 포함해야 한다.

`imex_peer_dense_contracts.rs:488–550`의 `quartic_requested_overflow_is_atomic_for_fixed_and_adaptive_entry_points`는 1-stage zero-weight tableau를 써서 main endpoint를 고정하고 위 finite-correction overflow를 **실제 공개 fixed/adaptive API**에서 재현한다. 반환은 `success=false`, accepted_steps=0, attempts=1이다. 초기 row를 제외한 출력은 sentinel 그대로여서 첫 번째 유한 query도 잘못 commit하지 않는다.

## 2. A: error-buffer lifetime, main history, work

`attempt_step`는 embedded error vector를 `err_buf`에 쓴 다음 scalar norm을 반환한다. Caller는 scalar `error`를 보관한 뒤 quartic preparation을 실행하므로, 그 뒤 `err_buf`를 correction으로 재사용하는 것은 lifetime 상 안전하다. 다음 attempt는 embedded branch에서 buffer를 0으로 채우고 다시 계산한다. 비embedded fixed-step에서는 그 buffer가 main formula에 사용되지 않는다.

재사용되는 `y_stage`, `ki_tmp`, `rhs_u`도 다음 step의 stage 루프에서 다시 계산된다. Accepted `y_trial`, endpoint RHS cache, tableau, endpoint estimator 및 controller의 error scalar를 correction으로 덮어쓰지 않는다. Extra full RHS는 `linear.apply_l + problem.eval_nonlinear_into`를 통해 기존 counter를 통과한다. Endpoint-only schedule에서는 추가 probe를 하지 않는다.

최종 native log는 10/10 pass를 보여 준다. 여기에는 polynomial reproduction, one probe serving multiple requests, fifth-power fixed-step output, observer/grid에 독립적인 accepted history, endpoint-only zero-probe cost, callback failure prefix, zero heap allocation, finite-output overflow atomicity, exact-endpoint 및 actual-ARK stiff counterexamples가 포함된다. Stiff tracking에서 새 quartic이 더 나빠질 수 있는 결과도 성공 기준에서 삭제하지 않고 보존했다.

직접 읽은 raw log:
`/home/cosmosapjw/vigilode-preserved/20261204-dense-repair/ark548-unit-003.log`
SHA-256 `fcbe112d0348e0a4b5b5cef9521d5b4218c40722240fce77bbdff2ae2b831c26`.

기존 benchmark peer의 raw `times: &[f64]` 입력 계약 전체를 이번 변경에서 재설계한 것은 아니다. 정확히 정렬되고 유한한 요청 schedule을 전제로 하는 기존 사용 범위를 확장했다고 주장하지 않는다. 기본 cubic observer의 산술과 기본 선택은 그대로다.

## 3. B: requested-only sampling acceptance와 실패 범위

`ImexDenseSamples::prepare`는 main counter 증가·time/state 갱신 전에 수행된다. `prepared_end`를 시작 시 committed `next_index`로 초기화하고, 모든 due row의 검사가 성공해야 마지막에 새 end를 설정한다. 미리 할당된 미공개 state row를 쓸 수는 있으나 visible time prefix와 next_index는 변하지 않는다.

Driver는 main accepted state를 갱신하고 기존 `collector.accept`가 성공한 다음 `sampler.commit()`으로 requested prefix를 공개한다. Rejected attempt는 sampler에 도달하지 않는다. 최대 attempt 수나 fatal callback으로 **unsuccessful result**를 반환할 때 `finish()`는 committed next_index까지 states를 truncate하므로 마지막 accepted requested prefix만 노출한다.

다만 interpolation preparation 자체의 `CoreResult::Err`는 outer API에서 `?`로 전파되며 partial result를 함께 반환하지 않는다. 따라서 ‘어떤 실패에서도 prefix가 반환된다’고 설명해서는 안 된다. 계약은 다음처럼 구분된다.

- 정상 result의 `success=false`: committed requested prefix 반환.
- interpolation의 typed `Err`: 결과 객체 자체를 반환하지 않음; 실패 interval의 partial row도 공개하지 않음.

Private atomicity unit test는 동일 interval의 앞 row는 유한하고 마지막 row는 NaN인 경우를 만들어 `next_index`, `prepared_end`, output prefix가 바뀌지 않는지 직접 확인한다.

## 4. B: physical clock·Horner bit parity

새 sampler의 `OutputSchedule`은 nonempty/finite/strictly-increasing이고 span endpoints는 `==`로 정확히 일치해야 한다. Query membership은 physical time을 먼저 비교한다. Exact accepted endpoint는 y_new copy, interior는 full store와 같은 theta normalization 및 Horner 식이다.

핵심은 direct stage-by-stage dense summation을 재사용하지 않고 **full-store와 동일한 `eval_dense_coeffs_into`를 호출한 뒤 동일 Horner evaluation**을 한다는 점이다. 서로 algebraically equal한 두 summation order가 roundoff로 달라질 수 있음을 구현이 구분한다.

Native tests는 deterministic direct, Krylov reset, Krylov transport 세 backend에서 requested state bits, 전체 attempt time/shift trace, accepted/rejected/attempt counters 및 WorkCounters가 일치함을 검사했다. 이 증거를 모든 backend·모든 비결정적 실행의 byte identity 보장으로 확장하지 않는다.

## 5. B: memory 통계의 의미와 실행 증거

새 storage는 requested q rows를 한 번 할당하며 accepted-step history를 누적하지 않는다. Three coefficient blocks는 3n scalars, 반환되는 requested values는 O(qn)이다. 기존 full storage는 m accepted steps의 state와 3 coefficient blocks를 보유해 O(mn)이다.

통계의 범위는 구현 주석과 일치한다. `retained_payload_bytes`는 committed initialized f64 payload, `observation_capacity_bytes`는 unsuccessful prefix truncate **이전**의 요청 buffers capacity, `row_metadata_capacity_bytes`는 Vec row metadata, `coefficient_scratch_capacity_bytes`는 반환 전에 해제되는 임시 coefficient blocks다. Process RSS, allocator headers, shared solver workspace, 별도 endpoint collector는 포함하지 않는다.

실행 자료에서 n=8,q=12를 고정하고 accepted steps를 64→512로 늘리면 full-store capacity는 17,184→137,472 bytes로 8배 증가한다. Sampled observation capacity864, metadata288, coefficient scratch192 bytes는 그대로다. Sampled API allocation calls는42→42이고, full store는39→54다. 짧은 solve에서 sampled allocation **횟수**가 더 적다는 일반 주장은 성립하지 않는다.

직접 읽은 보존 자료의 root:
`research/vigilode_rdi/dense_repair_20261204/storage/`

| 자료 | 관측 결과 | raw log SHA-256 |
|---|---|---|
| `after/run.log`, `after/RUN.json` | 새 integration tests7/7, exit0 | `d9cf07791696898a572ffd12576ca5178abb1ca16f6346a6a3743e5bb8da9849` |
| `after/atomicity.log`, `after/ATOMICITY_RUN.json` | atomicity unit1/1, exit0 | `3b405f14b4ed678a0fcf0aaebf19067dcf9c737464f52e265a3ca8a9850a184a` |
| `existing_dense_contracts/run.log`, `RUN.json` | existing dense15/15 및 DOPRI11/11, exit0 | `c6447f1b542f10bf2044e5e8cfdd8cf67ad894f93f5f29943deeb19968a675ce` |

새 tests는 single-thread로 실행됐고 log에 recorded address-space limit8GiB가 있다. Existing contract run의233 source inputs는 run 전후 불변으로 기록됐다. 이 review는 로그를 직접 확인했으며 별도 재실행으로 증거를 중복하지 않았다.

## 6. 검토를 닫는 범위

A의 final-output overflow finding은 위 source와 실제 회귀 테스트로 **resolved**다. 초기 probe-Inf 제보의 과잉 판단도 정정했다. B의 new storage path에는 이 diff review에서 blocker를 발견하지 않았으며 accuracy improvement와 storage improvement를 혼동하지 않는다. Root의 실제 corpus96-cell 검증은 별도 결과로 평가해야 한다. 이 문서에는 아직 나오지 않은 corpus 성공·속도·정확도 수치를 포함하지 않는다.
