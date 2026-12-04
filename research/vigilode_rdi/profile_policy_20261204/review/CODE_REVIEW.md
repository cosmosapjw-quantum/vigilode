# 실제 API·profile 구현 단일 검토

작성일: 2026-12-04 (Asia/Seoul). 기준 commit은 `7479a6bad6d955fb45771c63af064d355b43da1d`, 작업은 `VIGILODE-PROFILE-POLICY-003`이다. 사전 계약·문헌 검토는 같은 디렉터리의 `CONTRACT_REVIEW.md`에 보존되어 있다.

## 결론과 검토 범위

**동결된 API·consumer·계측·runner의 이번 변경 범위에서 미해결 차단 결함은 없다.** 실제 source path, 지원 계약의 거절, 새로운 실행 receipt, 검증 로그와 최종 대표 raw 한 개를 읽었다. Runner의 실패 행 집계 결함 한 건을 순수 Python 입력으로 재현하고 root가 수정한 경로와 회귀 테스트를 확인했다.

이 판정은 구현·계측 계약에 대한 단일 review의 종료다. 새 paired campaign의 수치 결과나 경제성 판정은 포함하지 않는다. Campaign은 root가 별도로 실행·해석한다. 기존 G0, solver release, production 기본값을 승격하지 않는다. 추가 reviewer, historical campaign, native run 또는 build를 이 검토에서 실행하지 않았다.

검토 파일은 `api_policy.rs`, 관련 실제 tests와 module export, `rdi_profile.rs`, `rdi_profile_alloc.rs`, 공유 consumer/models/instrumentation, `profile_campaign.py`, 해당 validator 및 bounded launcher다. 중간 변경의 최소 수정 확인은 같은 검토의 resolution이며 두 번째 광범위 검토가 아니다.

## 1. 실제 실행과 권한

새 `execute_*` 다섯 family가 기존 native/public API를 실제 호출하는 것을 확인했다. Case ID, reference error, timing 결과를 runtime solver 선택에 넣지 않는다. Family는 호출자가 명시한다.

| Family | 확인한 실행 및 계약 |
|---|---|
| DOPRI5 | `Dopri5::solve`, `solve_dense_observed`, `solve_observed`를 output 종류별 실제 호출. Supplied derivatives를 사용하지 않는 RHS-only authority. RetainedContinuous는 지원하지 않는다고 거절 |
| IMEX ARK43 | Explicitly supplied split/operator/workspace로 기존 endpoint, clipped, sampled-dense, retained-dense 함수를 호출. RetainedDense는 endpoint-only schedule이며 requested samples와 보간/retention을 혼동하지 않음 |
| RODAS facade | `Rodas5p::capabilities`와 기존 facade 호출. Requested-only를 full history 후 discard로 흉내 내지 않고 미지원으로 거절. Dense resource ceiling 및 matrix-free permission 검사 |
| PreparedSparse | Caller-owned cache만 사용. Explicit Off만 허용하고 unsupported output/control을 cache take 전에 거절. Cache가 이전에 사용됐거나 pattern이 일치한다고 새 wrapper가 인증하지 않음 |
| Sequential RODAS | 기존 lowered problem을 사용하고 native Direct sequential dense APIs를 실제 호출. Requested-only는 partial API, retained는 segments API. WFiltered/Enforce를 실제 DenseErrorControl에 연결하고 EveryStep sampling을 사용 |

`Options::interior_error`와 ApiRequest가 다르면 거절한다. Typed output request가 legacy dense_output flag를 결정하는 설계는 공개되어 있으며 input/executed flag가 함께 기록된다. 따라서 두 flag가 다르다는 이유만으로 silent downgrade라고 분류하지 않는다. Interior control은 이와 달리 일치·적격성 검사를 통과해야 한다.

Bare JVP는 sequential dense column assembly 권한으로 바뀌지 않는다. ProvidedOnly의 비자율 문제에서 time derivative가 없으면 FD로 넘어가지 않고 거절한다. IMEX declared split은 full-Jacobian permission과 구분된다.

## 2. PreparedSparse baseline finding의 범위 내 해결

사전 독립 검토에서 확인한 기존 lower driver는 `FastInteriorControl::Off`로 고정되어 있었고, facade stats는 요청 Options를 그대로 기록했다. 새 policy는 이 기존 kernel을 바꾸지 않고 **Off-only** admission으로 실제 지원 계약을 보장한다.

`api_policy/test-001.log`에서 10 tests PASS를 읽었다. PreparedSparse의 WFiltered/Enforce 및 RequestedSamples refusal 뒤 callback count가 0이고, 같은 cache로 이어지는 적법한 Off retained solve가 성공한다. 성공 receipt/native route와 실제 `stats.options.interior_error=Off`도 테스트한다.

일반 RODAS facade의 WFiltered 경로는 별도 실제 test에서 direct facade와 trajectory/work가 일치하고 interior RHS/backsolve가 각각 **11회**였음을 로그로 확인했다. 따라서 모든 dense route가 Off인 것처럼 취급하지 않는다.

A의 최소 후속 수정은 nonband SparseJvp lowering의 typed refusal다. 원래도 native Direct validation이 callback 전에 거절했으며 자동 assembly가 실행되는 문제가 아니었다. 최종 `api_policy.rs`는 lowering 뒤 `!ode.has_explicit_jacobian()`을 `SequentialNeedsExplicitJacobian`으로 드러낸다. `api_policy/test-002.log`에서 추가 test 1 PASS, 기존 10 filtered를 확인했다. 이를 최종 source에서 11개 전체를 다시 실행했다고 표기하지 않는다. 새 test는 Off/WFiltered 양쪽에서 RHS/JVP callback 0을 확인한다.

## 3. 출력·실패·cache 의미

- Unsupported retention을 내부적으로 더 큰 저장 경로로 대체하지 않는다. Ordinary facade와 PreparedSparse의 requested-only는 명시 미지원이며, native sampling을 제공하는 DOPRI/IMEX/sequential에서만 제공한다.
- StepLandings는 실제 clipping이고 RequestedSamples는 interpolation이다. Receipt의 output/observer 및 clipping 표시가 호출 경로와 맞는다. Retained IMEX는 endpoint-only schedule을 넘긴다.
- Unsuccessful native result는 ApiRun 안에 그대로 남는다. Native partial state/work 및 typed error를 성공으로 바꾸지 않는다. A의 attempt-budget test는 DOPRI/sequential/facade의 미완료 상태와 보존 상태·work를 확인한다.
- Typed interpolation/Core error가 원래 partial result를 반환하지 않는 API에서는 wrapper가 존재하지 않는 prefix를 만들지 않는다.
- PreparedSparse의 pattern identity는 caller obligation이다. Wrapper는 private cache identity를 검사하지 못하므로 `CallerProvided`만 기록한다.
- Profile의 reuse는 같은 Model/Context 안의 workspace/backend 또는 PreparedSparseCache를 prime와 second call에 전달한다. 성공 prime 뒤에만 두 번째 호출을 실행한다. PreparedSparse는 symbolic storage를 유지하고 numeric state를 reset하며, IMEX direct/spectral은 actual prepare_shifted 동작을 보존한다. Krylov cross-call reuse는 profile에서 지원하지 않는다.
- Prime output은 second call 중에도 보존된다. 최종 metadata가 이 메모리·lifecycle 조건을 명시한다. 이는 아무 이전 output도 없는 따뜻한 호출과 동일한 메모리 조건이라는 뜻이 아니다.

## 4. 실제 계측 경로

Plain binary에는 CountingAllocator 전역 선언이 없다. Callback wrappers는 `mode=callbacks`일 때만 context에 설치된다. Allocation entry만 별도 global allocator를 설치하며, 해당 binary는 allocation mode만 허용한다.

Caller setup, integration API, post-output timer를 더해 측정한 solver_call_seconds를 구성한다. Model construction, metadata, numerical validation, JSON serialization, process launch와 stdout는 제외 범위로 명시한다. Retained history의 요청 시각 평가·폐기는 post-output phase에 포함된다. API 내부 initialization은 integration API에 남는다.

IMEX callback profile은 explicit F, top-level L apply, prepare_shifted, solve_shifted의 최상위 호출 경계를 잰다. TimedLinear의 inner solve 내부 Krylov matvec/orthogonalization을 별도 시간으로 다시 더하지 않는다. 일반 facade 내부 factor/solve phase가 외부에서 관측되지 않으면 잔여 시간에 남긴다. Callback timer 합과 integration timer의 차이는 driver/observer/instrumentation residual이며 정확한 세부 phase attribution이라고 주장하지 않는다.

Allocation 기록은 Rust GlobalAlloc의 calls/requested volume이다. Realloc old/new bytes를 구별하고 foreign allocation, peak live bytes를 null로 남긴다. Retained payload/capacity나 RSS를 누적 allocation과 혼동하지 않는다. Plain/callback modes의 allocation_profile과 각 phase allocation은 null이다.

최종 consumer f5ef3f9c…의 마지막 변경은 큰 json! 구문을 먼저 생성한 reuse_receipt Value로 분리한 컴파일 수리, 그리고 retained backend 설명을 실제 K1/reset/historical/SparseDirect별로 정정한 metadata 변경이다. Owner의 build003 실패 기록은 보존되었고 final build004가 사용된다. Callback reset 및 동일 Context의 순서는 그대로다.

## 5. 최종 대표 raw 확인

다음 최종 raw **한 개**를 읽고 frozen V2 reference로 physical error를 독립 재계산했다.

`profiling/checks_001/raw/H01__ark43-sampled__12__callbacks__reuse__1e-8.json`

- SHA-256: `eb9355a07f86c19f21450adc2e9ecd18c713753dc81facb9a4b97cfea4fa94b0`.
- H01, n=32, q=12, rtol=1e-8; 29 accepted, 0 rejected.
- Actual prime/second states, clocks, work가 일치한다. 재계산 E는 **5.837311960557916e-8**이다. Nominal rtol=1e-8이 measured global error<=1e-8을 의미하지 않는 실제 예다.
- Callback counts: explicit RHS 174, top-level L apply 29, prepare 29, solve 145. 여기서 solve 145를 Krylov iteration 수로 바꾸어 쓰지 않는다.
- Exclusive callbacks 0.000113438 s + residual 0.000077661 s = integration API 0.000191099 s. 이 수치는 계측 폐합 확인이며 성능 순위가 아니다.
- Monotonic prime finish 0.000285577 s < measured start 0.000286769 s; timestamps의 기준과 prime output retention이 명시돼 있다.
- Allocation profile 및 cold_lifecycle_seconds는 null이다.

`profiling/checks_001/RESULT.json`도 읽었다. 295 checks 중 295 passed/0 failed, native_invocations=53, rows=48이고 scope는 semantic/instrumentation/reuse/fixture/allocation checks다. 이 검토자가 53개 native 실행을 재실행하거나 48개 raw를 모두 독립 재계산했다는 뜻은 아니다. Root는 별도로 48개 성공 행을 independent validator로 확인했다고 전달했다.

그 결과 파일의 SHA-256은 `e530fb75fc40923f8e36ce603337f21d0ebf41beb5cbcb74b6092a9c187803e3`다.

## 6. 발견한 runner 결함과 resolution

### R-001: 실패 행이 final summary를 중단함 — 해결

**관측·재현:** 최초 runner c1246239…의 summarize_pairs는 block의 두 row가 있는지만 확인하고 `state_clock_sha256_binary64`와 work를 직접 읽었다. Parse/validator failure fallback에는 digest/work가 없으므로, 같은 block의 두 failed rows를 넣으면 `KeyError('state_clock_sha256_binary64')`가 발생했다. Raw/RUNS는 남더라도 최종 findings가 생성되지 않는 결함이다. Native 실행 없이 실제 함수를 순수 Python synthetic rows로 호출하여 재현했다.

**최소 수리:** Root가 block parity 계산 전에 모든 row의 valid, digest 존재, work dictionary 여부를 확인하도록 변경했다. 실패 block은 parity=false/timing_admitted=false로 남는다. 실패를 제거하거나 성공으로 재분류하지 않는다.

**확인:** 수정 runner SHA-256 `4300181ca53638ef776d92c46385ee7d8fd3155ab801edb5f88a22e1f82f7651`의 guard를 읽고 `VALIDATOR_TEST_002.log`의 실제 **9/9 PASS**를 확인했다. Failed-parser regression이 포함된다.

- `VALIDATOR_TEST_002.json` SHA-256: `65174161eb1a299a7a3d8de070d3e560b432744afbbb10f5a1b6cf9a8edec0c0`.
- `VALIDATOR_TEST_002.log` SHA-256: `2db7da07d11af853c538139c0cf5197c9edf468af51cccc515ec3954b25a4dcd`.

### R-002: 개별 process cap과 unit deadline 구분 — launcher에서 해결

Runner의 120 s individual cap만으로는 unit 7200 s 계약을 보장하지 못한다는 점을 root에 전달했다. 최종 launcher는 필수 `--unit-deadline-utc`와 `min(1800, remaining_unit_seconds-900)`을 사용하며 남은 budget이 없으면 launch를 거절한다. Mathbox supervisor에 그 timeout을 전달한다. 이 unit의 고정 deadline은 root가 기록한 2026-12-04T04:41:29Z다. 미래 재현은 별도의 승인된 unit deadline을 명시해야 한다.

## 7. Protocol와 최종 해석 경계

실제 iterator를 실행 없이 계산하여 다음을 확인했다.

- Primary 17 pairs × 18 blocks × 2 legs = **612** native launches.
- Unique primary configurations 34 × callback/allocation 2 = **68**.
- Diagnostic configurations 14 × (plain 3 + audits 2) = **70**.
- 합계 **750 native rows**, 별도 model fixture **4**.

첫 3 blocks와 뒤 15 timing blocks가 구별되고, 같은 block 안의 leg order를 번갈아 배치한다. Callback/allocation modes는 primary timing 뒤에 실행되며 plain ratio에 넣지 않는다. 각 반복의 stdout/stderr를 gzip과 원본 byte hash로 보존한다.

Independent validator는 physical clock, initial state, shape/finite/completion, work/counts, phase 합, mode/receipt를 확인하고 reference error를 직접 계산한다. Strict error gate는 실제 각 반복 오차 envelope와 reference proxy를 사용한다. Bootstrap은 same output/lifecycle strata 안에서 수행하며 case 목록과 coverage를 함께 남긴다. 이러한 형식이 shared host의 timing 권위를 자동으로 높이지는 않는다.

이번 consumer는 **모든 profile arm에서 InteriorError::Off**를 명시한다. 따라서 일반 facade의 **default WFiltered 실행 비용을 측정한 결과가 아니다.** WFiltered가 실행된다는 API unit test와 Off-only profile의 wall-time 결과를 섞지 않는다.

Fresh는 fresh caller/backend construction을 뜻하며 process cold 측정은 아니다. Reuse는 기록된 prime 뒤 같은 객체의 두 번째 호출이다. Setup amortization, retained prime output, native numeric reset 여부를 receipt와 함께 해석한다. 서로 다른 lifecycle 또는 q2/q12를 한 동일오차 순위로 합치지 않는다.

현재 raw error와 metadata가 유효하다는 것, strict target을 달성했다는 것, paired timing에서 차이가 있다는 것, 원래 G0를 달성했다는 것은 각각 별개의 판정이다. 원래 SSOT 문턱은 `CONTRACT_REVIEW.md`대로 유지한다.

## 8. 동결 identity

아래는 최종 freeze 때 읽은 소스 hash다. Native binary hash는 root/B build004 freeze receipt로 전달받은 값이며 이 검토는 paired timing 중 binary 재해시나 빌드를 수행하지 않았다.

| Artifact | SHA-256 |
|---|---|
| crates/vigilode/src/api_policy.rs | 16ac5e2b19467e3d173d37a4cf37a3b84cc88eb36c008e035c2c03b75a2aedf2 |
| crates/vigilode/tests/api_policy_contracts.rs | 64372404549b726e56c74e72ab5d35c2dd4e356d216d03aebdc83085c7a9b5b1 |
| crates/vigilode/src/lib.rs | 6bc4f022ff8fbb58095aca20dda34e6f593bd978d01fa51f0978b7b776b5b6c2 |
| crates/vigilode/examples/rdi_profile.rs | 6bc10dbe03ef75d2db5613dc710f87e96054ab26d2bda6a8e5b0da1e1a7ecfe8 |
| crates/vigilode/examples/rdi_profile_alloc.rs | 277069e8b15c6a8b36df3bd986d9604777bd907b6f9cb8290c85afd53246a85b |
| crates/vigilode/examples/rdi_profile/consumer.rs | f5ef3f9c559507309d3a8885ed73cc09b7b388c1a0dc0e2421c0ca366d3b8672 |
| crates/vigilode/examples/rdi_profile/instrumentation.rs | 01ec3494659a90ca0394865cec068361a5d6e25ec3687abb039b9f8412c520ae |
| crates/vigilode/examples/rdi_profile/models.rs | 8bb14a19270ee9b0cb0215d596d0486727c893201972b8d31a5d5a200ea1c699 |
| profile_campaign.py | 4300181ca53638ef776d92c46385ee7d8fd3155ab801edb5f88a22e1f82f7651 |
| launch_campaign.py | 01796dcc54b81ecda54820f511a53e9e3777c1b0373169e9a514b51c3eb4bc46 |
| test_profile_validator.py | 3d0d39aa5a057b983c2b0beca99d02e1f2d7b6f773c161edfbe586cb5fd9bad9 |
| target/measurement/examples/rdi_profile (build004) | 0026a130a470894389d0f4053d39fbddb26ce86dd2d7a31c8491c9fe31642e3f |
| target/measurement/examples/rdi_profile_alloc (build004) | 5026fea78a5a68fc19d7144ca2b8d9b0a06baddf4ba9a24f7294a28667b8696a |

Runner/launcher/validator의 짧은 경로는 `research/vigilode_rdi/profile_policy_20261204/`를 기준으로 한다. 이 문서와 사전 CONTRACT_REVIEW.md 외의 파일은 reviewer가 수정하지 않았다.
