# VigilODE v0.3 FRG 계획 — 한 차례 독립 검토

검토일: 2026-11-30 Asia/Seoul. 역할: read-only reviewer. 검토 범위는 계획의 의미·DAG·계약·소연구 단계·수용기준이다. Solver 구현/실행, 새 정리 전면 재증명, remote mutation, 재귀 검토는 수행하지 않았다.

**판정:** 수학적 채택 범위와 고정 DAG는 계획으로서 일관적이다. 아래 세 문서 불일치의 최소 교정을 요청한다. 교정 후 parent의 해당 문자열·생성 view·구조 validator 확인으로 닫을 수 있으며, 두 번째 독립 검토나 새 gate를 요구하지 않는다. 이번 검토는 v0.3의 runtime/scientific PASS를 뜻하지 않는다.

## 검토 입력

- `plan_repo/SSOT.md`, `plan_repo/AGENTS.md`
- `docs/ssot/vigilode-v0.3-frg-20261130/DAG.json`
- 같은 디렉터리 `RESEARCH_PLAN_KO.md`, `COMMON_CONTRACTS.md`, `INTERFACES.md`, `VALIDATION_PROTOCOL.md`
- `DEVELOPMENT_PLAN_KO.md`와 `nodes/*.md`의 대응 sections. 세부 280개 R/C action은 machine source인 DAG.json에서 읽었다. 전체 생성 view의 byte synchronization 검사는 parent validator의 책임으로 남긴다.
- 비교 근거: 첨부 FRG semantic contracts, 선행 본문·문헌 검토, physmath `CODING_LOOP.md`의 C1–C10 목적.

독립 구조 점검 시 DAG SHA-256: `69fd09d64d014057340c779ffa0fb3a57066aafa3b750ca7bf65a8b69debd644`. Parent가 검토 도중 수정하는 working artifact이므로 이 값은 검토 snapshot identity이고 최종 게시 identity가 아니다.

## 최소 교정 필요 항목

### F1 — N12 failure branch에 원시험의 temporal-error 오귀속이 남아 있음

- **대상:** DAG.json `V03-N12.failure_modes[0]`; 생성된 `nodes/V03-N12.md` 실패분류 표 및 DEVELOPMENT_PLAN의 대응 항목.
- **관측:** 조건이 “공간 error가 temporal error floor와 섞여…”이고 대응이 “동일 grid에서 tighter temporal control/reference…”로 되어 있다.
- **영향:** 같은 노드 입력·R/C sketch·VALIDATION_PROTOCOL은 C1을 static Helmholtz CG, C2/C7을 spatial operator/RHS truncation으로 정확히 고정한다. 또한 `temporal_control_comparisons_per_grid_max=0`이다. 남은 branch는 원래 실패를 판별하지 못하는 실행을 지시하며 이 고정 범위와 충돌한다.
- **최소 교정:** 원시험에 대해서는 static CG residual/reference/roundoff가 discretization error와 섞이는 상황 및 그 분리로 조건·대응을 바꾼다. 향후 PDE trajectory의 temporal/spatial 분해는 이미 명시된 별도 범위에 남긴다. `SpatialCase.time_control`도 원시험에서는 not-applicable임을 표시하거나 `static_reference_control`로 정렬하면 된다.
- **닫기:** 해당 machine source를 고치고 생성 view를 재생성하여 동일 temporal-error 지시가 남지 않았는지만 targeted search한다. 새 수치 실행은 필요 없다.

### F2 — N13/N14 coding sketch의 단계 목적이 일부 바뀜

- **대상:** N13 C3–C5, N14 C3–C5 및 C8. N01 C4도 schema 작성만 있고 실행순서·자원 배치를 명시하지 않는다.
- **관측:** N13 C3은 calibration 실행, C4는 timing 수집이다. N14 C3은 archive 생성, C4는 verification, C5는 build/tests, C8은 publication이다. 반면 적용한 C1–C10의 C3은 수치/알고리즘 설계, C4는 실행 DAG·자원, C5는 구현, C6은 구현 검증, C8은 수치·비용·재현성, C9은 독립 검토다.
- **영향:** 사용자가 요청한 노드별 이론/코딩 10단계 sketch의 단계 의미가 일관되지 않는다. 특히 N14에서는 publication이 독립 검토 앞에 와서 구체적 candidate의 검토 후 게시한다는 목적도 흐려진다.
- **최소 교정:** 기존 작업만 재배치한다. N13 C3에서 matching/reference/measurement 알고리즘을 설계하고, C4에서 고정 calibration·warmup·paired run DAG와 limits를 등록하며, C5에서 runner/receipt를 구현한다. 실제 numerical execution은 C6–C8에 둔다. N14 C3에서 deterministic packaging/verification 설계, C4에서 build·negative·readback 순서와 자원, C5에서 packager/candidate 구현, C6–C8에서 integrity/offline/scientific-claim alignment·재현성을 다루고 C9 review 이후 C10에 승인된 publication 또는 ready/HOLD 인계를 둔다.
- **닫기:** 10개 stage ID와 NOT_RUN 상태를 유지하면서 action 목적·artifact를 같은 node 안에서 정렬한다. 새 node나 추가 review는 필요 없다.

### F3 — N13의 temporal-order 근거 출처를 고정해야 함

- **대상:** N13 C7, N13-A6 및 VALIDATION_PROTOCOL의 고정 matrix와 G0 mapping.
- **관측:** C7은 order도 산출한다고 쓰지만 현재 numerical matrix는 12개 ODE × 3개 adaptive tolerance와 7개 tolerance calibration이다. 이것만으로 method의 fixed-step temporal order ≥4.8을 추정하는 절차는 정해지지 않는다.
- **영향:** adaptive tolerance–error slope를 시간적분 차수로 잘못 해석할 여지가 있다. Original G0 판정을 보존한다는 다른 문장과 source가 연결되어야 한다.
- **최소 교정:** 원 temporal-order evidence를 relevant source identity가 유지되는 동안 재사용하고, method/stage graph/관련 연산이 달라질 때 기존 original order test만 targeted 실행한다고 명시한다. 해당 근거가 없으면 `NOT_REQUALIFIED/NOT_MEASURED`를 유지한다. 이 계획에 새 order campaign을 추가할 필요는 없다.
- **닫기:** N13 order 필드의 source/meaning을 문서에서 지정하고 tolerance slope를 method order로 사용하지 않는다고 한 번 명시한다.

## 확인된 계약 일관성

| 확인 영역 | 결과와 범위 |
|---|---|
| 유한 topology | 정확히14nodes,34edges. Acyclic이며 모든 node가 root N01에서 reachable이고 final N14에 합류한다. |
| 데이터 포트 | 47개 output port가 유일하다. 모든 `required_inputs`의 producer와 port가 존재하며 depends_on에 포함된다. |
| FRG coverage | 9개 handoff contract 모두 N02–N10에 owner가 지정된다. |
| R/C inventory | 모든 node에 R1–R10, C1–C10이 있다. 280개 stage 전부 NOT_RUN이다. F2는 개수의 문제가 아니라 일부 action 목적의 문제다. |
| Optional 경로 | N11의 최소 데이터는 N03/N04이며 N05/N07/N08/N09/N10은 decision edges로 연결된다. Optional failure가 MVP 전체 PASS를 강요하지 않는다. N08의 valid forward substitute 및 N06 identity transition이 명시돼 있다. |
| Global accounting | DiscreteMap이 주경로이고 ContinuousReconstruction은 별도 complete route다. Reference enum과 unique defect owner를 명시하여 exact-stage/ODE 혼동과 이중계상을 막는다. |
| Stage/guard 수학 | K-stage state units, no-extra-h, already-differenced embedded row, target residual sign, tube-wide derivative, endpoint-dependent scale, positive/zero-scale 분리, full selected predicates/history가 유지된다. |
| Typed connection | P:state와 U:equation을 구별하고 computed-vector identity의 부호·readout defect가 맞다. Singular mass와 regular pencil이 ODE/DAE flow 인증으로 승격되지 않는다. |
| Algebra/event 범위 | Finite fixed family, field versus DVR, unit denominator versus analytic inverse gain, formal versus IEEE, nonlinear finite-step defect, physical-event 횡단성을 구별한다. |
| Pilot 문제 | 12개 무차원 autonomous identity-mass ODE의 식·초기값·[0,1]·analytic solution이 구체적이다. Affine/nonnormal/nonlinear 구분이 적절하고 nonlinear true-solution invariant rectangle과 numerical stage tube를 분리한다. |
| 자원/비교 | 유한 dimensions/fixtures/attempts/subdivision/candidate limits가 있고 실행 전 RUN의 literal limits를 요구한다. Matched achieved-error, reference uncertainty, failed/unmatched 분모, external-anchor 분리, all-worker allocation 경계가 명시돼 있다. |
| 역사적 기준 | RC2 exact identity·원 C1/C2/C7 실패값·원 threshold1.9·every-adjacent rule·G0 HOLD가 보존된다. Fine-grid 성공을 원시험의 소급 PASS로 바꾸지 않는다. |
| Evidence 상태 | Source hash·exact fixture·schema check를 새 Rust runtime PASS로 승격하지 않는다. Verified/Estimated/Unavailable가 domain/arithmetic과 결합되고 default Off·missing certificate 상태를 구별한다. |
| SSOT 적용 | 활성 next-version planning branch와 root pointer 범위가 명시돼 있다. 기존 ledger/root DAG/switcher-v2와 RC2를 보존하며 main merge/새 solver release를 이번 권한으로 시행하지 않는다. |

구조 확인 결과는 `FINAL_REVIEW_STRUCTURAL.json`에 남겼다. 이 확인은 실행 데이터 없이 판정 가능한 계획 구조만 대상으로 한다.

## 검토 종료

F1–F3는 각 기존 node 문장의 국소 교정으로 처리 가능하다. 계획에 새로운 연구 목적·노드·대규모 실험·감사 회차를 추가할 근거는 발견하지 않았다. Parent가 위 교정과 생성 view 동기화, 구조 validator를 확인하면 이 한 차례 검토를 닫는다. Solver/runtime 지원에 대한 결론은 미래 node 실행의 실제 근거로 판정한다.
