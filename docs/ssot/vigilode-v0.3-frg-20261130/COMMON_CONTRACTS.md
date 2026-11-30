# 공통 계약과 유한 실행 규약

이 문서는 V03-N01–N14 모두에 적용된다. 노드의 세부 범위가 더 좁으면 그 범위를 따른다. 현재 사용자 지시와 실제 호스트 권한이 최상위다. 사용자 고정 정확도·물리 가정은 암묵적으로 바꾸지 않는다.

## 1. 권위와 단일 원천

`SSOT.json`은 활성 계획 경로·버전·branch를 가리킨다. 이 디렉터리의 `DAG.json`은 노드 집합, dependencies, node contracts, R/C sketches, planned state의 기계 원천이다. `RESEARCH_PLAN_KO.md`와 이 파일은 scientific objective와 공통 의미를 규정한다. `DEVELOPMENT_PLAN_KO.md`, `nodes/*.md`, `DAG.mmd`는 DAG.json에서 생성한 view다. 서로 어긋나면 validator가 실패하며 동일 계획 revision에서 동기화한다. 실행 결과는 각 노드의 별도 record에 추가하고 계획 단계 문장을 실행 로그로 바꾸지 않는다.

기존 `research/LEDGER.jsonl`, root `DAG.json`, switcher-v2 task state를 새 계획처럼 재작성하지 않는다. 새 V03 work의 discovery pointer만 root SSOT/AGENTS/CLAUDE/README에 명시한다. Legacy switcher-v2 작업을 실제 수행할 때는 그 task gate와 ledger 절차가 그대로 적용된다. 이 분기는 현재 사용자의 새 SSOT 지정 요청에 따른 scientific planning routing이며 접근권한 변경이 아니다.

## 2. Identity와 evidence

| 항목 | 필수 내용 |
|---|---|
| Source | repository, commit/tree, relevant path/blob, dirty diff 또는 clean 상태 |
| Target | model/operator/epoch, state/equation space, units, actual method/tableau, readout, metric |
| Witness | inequality/identity, domain, provider, arithmetic semantics, input identity, evidence location |
| Run | command, cwd, toolchain/dependencies, parameters/seed, start/end, exit, stdout/stderr, result identity |
| Interpretation | 어느 claim이 established/derived/exact-checked/numerically-checked/implementation-verified/estimated/unresolved/blocked인지 |

Bytes가 같다는 사실은 source reuse에 사용한다. Numerical identity와 scientific equivalence는 실제 residual·state·observable·오차 기준으로 판정한다. 해시나 JSON schema가 derivative bound, inverse gain, 수렴성, 속도를 증명하지 않는다.

Runtime leaf는 `Verified`, `Estimated`, `Unavailable` 중 하나이며 전체 result의 실행 상태와 별개다. `Verified` 구성에는 동일 target/domain에 결합된 모든 필요한 leaf와 적합한 arithmetic enclosure가 있어야 한다. 일부 leaf가 Estimated이면 최종 bound도 Estimated다. Unavailable이면 해당 인증 출력은 없고 원인 code와 선택적 diagnostic만 반환한다. F64 point computation을 단순 enum 변환으로 Verified로 만들지 않는다.

## 3. 고정 수학 convention

- Forward attempt는 유한하고 representable한 \(h>0\). Zero-duration solve는 별도의 endpoint protocol이며 stage division을 수행하지 않는다.
- \(D=M-h\gamma L\), \(r_i=\mathrm{rhs}_i-D\widehat k_i\), \(d_i=k_i-\widehat k_i\). K는 state units, readout 추가 h 없음, btilde는 이미 차분된 row.
- 일반 mass form에서 state map P와 equation map U는 다르다. \(E_D=UD-\bar DP\). 첨부 root fixture의 반대 부호 convention은 manifest에 표시한 translation으로 읽는다.
- Continuous reconstruction은 \(r=F(t,U)-\dot U\), \(j=U^- -U^+\). Moving metric은 Hdot와 실제 metric jump를 포함한다.
- 물리 성분의 reference scales로 norm과 units를 먼저 정한다. ODE 전역 이론은 ODE field에 적용한다. Singular M/regular pencil의 stage identity와 DAE flow claim을 구별한다.
- Local embedded estimator, main solve contamination, time discretization error, spatial truncation error, physical/model error는 각각 다른 port다.

## 4. 데이터 포트와 의존성

각 node의 `outputs[].port`는 전역에서 유일한 이름이다. Dependency에는 두 종류가 있다.

1. `required_inputs`: producer node/port, 소비에 필요한 의미·evidence 조건. 조건이 없으면 그 capability는 실행·채택할 수 없다.
2. `decision_dependencies`: 성공 여부와 무관하게 읽어야 하는 결과 결정. Optional capability가 미해결이면 fallback/미채택 결정을 합류시킨다.

고정 source mapping이나 scope decision 자체는 Verified numerical port가 아니다. 데이터 포트는 consumer가 요구하는 evidence를 별도로 검사한다. 일반 dependency graph의 reachable/completed만으로 인증을 전파하지 않는다.

전역 경로는 `DiscreteMap` 또는 `ContinuousReconstruction` 하나를 run마다 선택한다. 두 독립 결과의 비교는 허용한다. 각 `defect_id`는 `(run_id, attempt_or_slab, port, target_id)`에 결합되고 injection owner 하나를 갖는다. 이미 reconstruction residual에 들어간 stage error를 다시 더하지 않는다. Whole-slab coverage를 샘플 개수로 대체하지 않는다.

## 5. Runtime 동작 계약

| 상황 | 요구 동작 |
|---|---|
| 모든 leaf와 domain 충족 | 요청한 output만 계산하고 witness·work receipt 반환 |
| witness 부족/Estimated | 명시적 상태와 missing leaf 반환; certified 요청은 실패 폐쇄 |
| guard threshold overlap | 정해진 refine budget 내 재계산 또는 conservative 기존 route; branch-certified=false |
| zero scale | 기존 exact-zero/nonzero/NaN 규칙 유지; 양의 metric 공식의 범위와 분리 |
| retryable failure/rejection | accepted physical prefix와 declared reusable state를 복구, 시도된 비용은 보존 |
| fatal callback/budget exhaustion | partial result, actual stop reason, 실제 callback/attempt work 반환 |
| optional route 경제성 미달 | 해당 route off; 이미 검증된 최소 경로 유지 |
| stale epoch/target/metric | cache/witness reuse 거부; 선언한 refresh 또는 unavailable |

Native solver의 기존 derivative 권한과 replay-safe 조건을 따른다. FRG가 derivative/Hessian을 요구한다는 이유로 사용자 권한을 넓히지 않는다. Strict matrix-free route에서는 explicit Jacobian/direct factorization을 몰래 도입하지 않는다. Dense n≤8 witness는 명시적으로 허용된 별도 provider 또는 oracle이다.

기존 stage graph·order·causal depth를 수정하는 후보는 별도 후보 identity와 원래 order/stability 검증을 갖는다. 이번 고정 DAG의 N11은 최대 사전 지정 후보 정책만 평가하며 새 method discovery tree를 자동 생성하지 않는다.

## 6. 유한성, 실행 상태와 종료

Node ID 집합은 정확히 `V03-N01`–`V03-N14`다. Topology 변경·node 증설은 이 버전에서 하지 않는다. R/C step, fixture, repair, benchmark row, reviewer는 node가 아니다.

`execution_state`: planned, ready, running, completed, blocked.

`outcome`: achieved, qualified_limited, refuted_within_scope, inconclusive, not_selected, 또는 아직 null.

`scientific_status`: claim별 근거 상태. `completed + inconclusive`는 유한 작업의 종료이며 theorem refutation이나 capability Verified를 뜻하지 않는다. `blocked`인 작업은 외부 의존성을 보존하고 그 상태를 final support decision에 전달한다. 그 node를 achieved로 바꾸지 않는다.

모든 numerical computation은 node resource envelope의 dimensions, cases, iterations/subdivisions, precision, memory/work/attempt caps 중 관련 상한을 실행 전에 고정한다. 명시된 상한이 없는 새 계산은 그 node의 고정 목적·후보 집합 안에서 RUN.json에 유한 상한을 선언한 후 시작한다. 한도를 넘으면 `ResourceExhausted`와 현재 결과를 반환한다. 자원 한도는 과학적 불가능성의 근거가 아니다.

동일 실패 입력·명령의 변경 없는 재시도는 최초 실행 뒤 진단 재시도 한 번까지다. 새 진단에 따른 실질적 수정은 같은 node의 bounded repair episode에 속하고 영향받은 검증만 수행한다. 한 objective당 주 검증 한 차례와 필요시 fresh independent review 한 차례를 배정하며 reviewer recursion은 하지 않는다. 이미 해결한 지적을 새 gate로 재발행하지 않는다.

새 아이디어는 기존 record의 `deferred_ideas`에 텍스트로 보존하고 자동 node ID·의존성·실행 권한을 주지 않는다. 재개는 같은 node의 미완료 의무를 이어가거나 사용자가 명시한 새 SSOT revision으로 한다. 사용자가 노드 전체를 요청하면 그 node 하나를 완결하고 반환한다. R/C 특정 단계만 요청하면 그 단계만 수행한다.

## 7. 실패 분류와 최소 복구

| 분류 | 관측 근거 | 최소 조치 |
|---|---|---|
| theory | 명시한 가정 아래 반례/잘못된 부호·양화 | affected claim 한정·교정, 나머지 결과 보존 |
| numerical | 정확한 모델에서 수렴·stability·enclosure/rounding 실패 | 격자/precision/잔차/조건수 분리, 원 기준 보존 |
| implementation | contract와 실제 코드/계수/분기/receipt 불일치 | 재현 fixture와 최소 수정, 영향 회귀 |
| environment | compiler/dependency/hardware/runtime 실패 | 환경과 명령 기록, 동일 scientific target 유지 |
| access_policy | 실제 host authorization/approval 거부 | 차단 행위·이유 기록; 우회하지 않음 |
| input_dependency | target/derivative/reference witness 없음 | missing port와 재개 조건 기록 |

역사적으로 차단된 별도 accuracy campaign은 이 계획을 근거로 재실행하지 않는다. 새로운 실제 실행에도 해당 환경 권한을 적용한다. 원래 threshold를 바꾸어 통과시키거나 ignored test로 돌려 결과를 녹색으로 만들지 않는다.

## 8. 공통 종료 산출물과 백업

각 실행 node는 하나의 `research/vigilode_v03/Nxx/` record 묶음을 만든다: 핵심 식/계약과 결과를 담은 REPORT, raw result 및 command manifest, artifact identities, 실제 evidence 기반 disposition, 다음 기존 node의 입력. 20개의 빈 단계 파일을 생성하지 않는다. `stage.artifact`는 논리 산출물의 이름이며, 각각 별도 파일을 만들라는 요구가 아니다. 내용이 연결되면 같은 REPORT의 section이나 동일 results JSON의 key에 합치고 정확한 위치를 기록한다. R/C 실행은 같은 record의 stage entries에 기록한다.

Checkpoint에는 objective, base commit, completed work, inputs/assumptions, real validation, blocker, exact next action을 둔다. Git commit·push와 원격 commit readback을 확인한다. `BACKUP NOW` 요청은 추가 연구보다 우선한다. 기존 raw failures·source archive·release bytes는 보존한다.

N14는 supported capability matrix, original failures, qualified comparisons, offline candidate 또는 no-release decision으로 닫힌다. 향후 publication은 실제 사용자 권한이 있을 때만 수행한다. 현재 요청은 이 계획·새 SSOT·원 연구 입력을 업로드하는 권한이며 새 solver release 발행은 수행하지 않는다.
