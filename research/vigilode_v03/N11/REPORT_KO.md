# N11 실제 inner forcing 및 warm attempt 결과

판정: **completed / qualified_limited; baseline retained; frozen performance candidate 없음.**

초기 SSOT N11의 12문제 × 3 tolerance × 3 정책 = 108개 전부 실행했다. 동일 T=1, h0=1e-3, atol=rtol*1e-3, 기존 controller, endpoint max-norm/goal, protected sequential matrix-free baseline을 사용했다. 별도의 bounded pilot adaptive loop이며 production facade 변경은 아니다.

## 수학 및 기존 모듈의 실제 소비

stage radius a_i <= kappa_i(eta_i+sum_{j<i} beta_ij a_j). w_i^q=kappa_i(c_i^q+sum_{j>i} beta_ji w_j^q); sum_i w_i^q eta_i<=B_q. 양의 A_i,p_i에 대해 C=sum A_i eta_i^(-p_i)+b_i, box constraints와 선형 budget의 convex 고정-gain 문제는 내부 KKT eta_i=(p_i A_i/sum_q lambda_q w_i^q)^(1/(p_i+1)). Zero weight는 upper cap, infeasible floor는 fallback; 실제 runtime cost fitting 없이 KKT optimizer 승격하지 않는다. 실행은 N05 uniform half-cap proposal, main 0.05 rtol h / embedded 0.05 atol; unit infinity residual을 안전한 L2 absolute target(rtol=0)으로 사용, 64 eps ||rhs||2보다 작으면 refusal. actual true residual 재검증 및 N04 same-candidate guard; nonlinear gain은 같은 실제 candidate에서 재계산. 이 local contamination budget은 global LTE/goal 보장이 아니다.

초기 실행에서 n>1의 기존 shifted witness에 induced infinity gain이 없음을 확인했다. 기존 correction 결과를 부당하게 승격하지 않고 additive opt-in을 구현했다. 2x2 interval inverse의 weighted row sum, isolated scalar/block reciprocal/row sum, 기존 scaled Euclidean lognorm 양의 denominator d에서 sqrt(n)/d를 이용한다. 기본 N03 경로와 기존 witness status는 그대로 유지한다. N05 forward/signed budget, N04 guard, directed arithmetic 및 기존 GMRES-into(ReuseConfirmed)와 workspace를 실제 호출한다. KKT 예제 exact optimum 9+4sqrt(2) vs control cost 18은 독립 Fraction/CAS로 확인했고 runtime optimizer는 아님.

## 실행 결과

| 정책 | 완료 | 선택 attempt | accepted/rejected | JVP | RHS | linear solves | iterations | 진단 elapsed 합 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Native |36|1062|1048/14|71504|9427|9560|37028|0.127102241 s|
| Forward/guard |36|1062|1048/14|65718|8958|8904|38805|0.354403011 s|
| Optional signed |36|1062|1048/14|65718|8958|8904|38805|0.342936056 s|

각 optional policy: 501 candidate executions 중 397 certified forward, 104 discarded, 665 native fallback (560 missing vector nonlinear model, 94 roundoff floor, 10 budget, 1 tube). Selected attempts는 discarded 작업을 숨기지 않으며 실제 JVP/RHS counters에 포함했다. P10-P12는 baseline endpoint/work 동일. signed dual 호출 0; 이 pilot에서 signed 성공/효과를 입증하지 않았다. 최초 pilot에서 certified 51, 수정 후 397. 각 policy 26/36 JVP 감소이나 supported P01-P09 27개 중 진단 time winner 0. 비용 ledger: 909 enclosures, 7271 witness calls, 452978 reported witness flops, 840254 bound ops, 806 norm-transport calls, 50848 budget edges. 계산량 proxy와 elapsed 비용은 다른 단위. 출력/trace logging 포함 단회 순차 진단; N13 paired timing 아님.

독립 Fraction oracle: exp(-1) alternating Taylor 40/41, 256-bit dyadic outward repeated squaring; affine/nonnormal exact finite series/nonlinear analytic denominator 사용. Represented coefficients와 intended rational protocol 따로 비교. Rational reference interval max width 4.7828973234278474e-49, intended/represented difference <=1.480230160770424e-17 (display binary64 interval은 더 넓을 수 있음). 108/108 error upper <= requested rtol; max E/rtol 약 .035964. 72/72 same-tolerance pairs error-ratio 0.8-1.25 및 E<=rtol diagnostic. N13 achieved-error calibration/30 paired repetitions/CI는 실행하지 않음. 794 admitted receipt inequality/guard/status/count checks, 독립 analytic endpoint oracle; 매 stage 원자료로 독립 residual 재산출한 것은 아님.

## Allocation 및 failure

100회/경로: raw success/reject 각 alloc/realloc/dealloc 0/0/0; full Certified success/reject 각 1000/0/1000 (57600 bytes); native Off 76200/0/76200 (2671800 bytes); retryable/fatal 각각 2500/0/2500; missing-model fallback 97100/1100/97100. Setup 54 alloc/5476 bytes, 초기 retained Krylov 600 bytes, scalar warm 1744 bytes. Positive allocator control 1 alloc/1 dealloc. Complete A3 zero-allocation 실패; setup/teardown, caller-owned scope, return serialization 별도. Coefficient clone 제거로 initial full allocation 3300/100 ->1000/100. Actual LS workspace growth 27/policy; no general zero-resize claim. Raw stage kernel 재사용 가능성만 보존, complete witness/target setup, fallback 및 callback-error allocation 해결되지 않음. Preflight dimension/capacity refusal 시험; arbitrary alias/trace capacities 및 모든 worker/facade 미검증.

## 결론 및 제한

- 기존 protected native 기본 경로 유지. 연구 모듈만 opt-in, production facade/feature 활성화 없음. N11-A3 NOT_MET, A2/A4/A7 limited; A1/A5 scoped; A6 historical preservation.
- 현 cost model에서 전체 진단 시간이 2.788/2.698배 증가. 실제 G0 same-error speedup 및 95% CI 통과가 아니다. 108 완료와 794 certified receipts는 다른 주장이다. Frozen candidate 없음; N13 baseline-retained handoff. 원래 G0 및 C1/C2/C7 공간 실패 유지.
- Native reviewer/subagent unavailable. 직접 diff 검토와 독립 exact arithmetic, regression 검증. Primary red-before-green test history 없음; initial actual missing-gain fallback 기록 및 수정 후 재실행 보존. Wolfram context timeout 뒤 직접 exact evaluation 성공. Audit 첫 실행 allocation-path cardinality assertion 7 대신 실제 8 수정, 원 stderr/script 보존; solver 데이터 변경 없음.
- Retryable/fatal injected RHS는 실제 native 반환 오류와 단일 callback charge 검증, production adaptive recovery/partial-prefix trace 미실행. Arbitrary model/epoch/provider, full vector nonlinear, global trajectory guarantee 미지원.
- N12만 다음 ready node로 안내. Original spatial ladder 판정 보존; 변경 dependency가 있을 때 original tests/threshold 그대로 영향 검사. N13/N14 자동 실행하지 않는다.

원자료: attempt01, attempt02, core01, EXACT_RESULTS.json, RUNTIME_ORACLE.json, PILOT_RESULTS.json, ALLOCATION_RESULTS.json, POLICY_DECISION.json.
