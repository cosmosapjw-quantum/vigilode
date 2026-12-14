# 수학적 결합 탐색 지침

M41–M46의 신규 개발 계약이다. [기존 지침](../20261213_rc_production_dag/MATHHARNESS_KO.md), [수학 모듈 지도](../../vigilode_evolution/20261204/design/MODULE_CONSUMER_ABLATION_MAP.md), [G0](../20261205/ORIGINAL_G0_SCOPE_LOCK_KO.md)를 함께 적용한다. 기존 개발 관측은 아이디어를 만드는 데 사용했다. 후속 규칙은 해당 관측에 대한 독립 확인으로 쓸 수 없다.

## 1. 유한 공간을 빠짐없이 다루는 방법

catalog.py가 기존 MathHarness의 recipe_id, canonical, identity와 두 역사 자료의 ID를 재구성한다. 7,315개 중 NATIVE_TESTED 103, TYPE_REJECTED 518, UNBOUND 6,694는 과거 분류다. 새 조합의 성공이나 탈락을 상속하지 않는다. 열거는 아래 두 방향으로 한다.

- typed는 11개 문제군과 missing_bridge를 포함한 7,315개 mask에 정렬된 원시 recipe 2,823개를 교차한다. 20,650,245개 질문이다.
- powerset은 공통 M01·02·09·23·25·26을 유지하고 나머지 20개 모듈의 모든 부분집합에 같은 recipe들을 교차한다. 2,960,130,048개 질문이다. 전체 26개를 함께 켠 mask도 있다. 공통 기능의 제거는 계측·레퍼런스를 유지한 별도 ablation에서 다룬다. 이 공간에는 아직 문제 정의가 없다. 호환 context를 할당한 뒤 실행 ID를 만든다.
- 원시 recipe는 G1 24, G3 96, A1 12, A2 16, ROS-IMEX 2, FrgCurrentW 2592, FrgImexPencilTx 81이다. 두 공간은 겹치고 이들은 한 번에 한 grammar를 배정한다. 고차 교차 grammar·G2·RDI·새 알고리즘은 아래 확장 단계에서 별도로 열거한다. 두 질문 수를 더해 고유 solver 수로 보고하지 않는다.

저장소 루트에서 실행한다. 파일 출력은 저장소 밖으로 보낸다.

```bash
D=research/vigilode_release/20261214_production_continuation
python3 -B "$D/catalog.py"
python3 -B "$D/catalog.py" --stream typed --shards 256 --shard 0 --cursor 0 --limit 32
python3 -B "$D/catalog.py" --stream powerset --shards 4096 --shard 0 --cursor 0 --limit 32
```

전역 번호 i = shard + shards × (cursor + 페이지 내 순번)다. cursor는 샤드 안에서 이미 결산한 수다. 1~65536건씩 생성한다. 번호를 2823으로 나눈 몫이 mask, 나머지가 recipe다. base와 catalog_digest 및 shard 수를 재개 파일에서 고정한다. 라이브러리 함수 catalog.catalog(), size(), indices(), at()을 장기 worker 안에서 사용해 매 페이지 재로딩을 피한다. 작업 순서는 아래와 같다.

1. 32행 스키마 검사, 256행 pilot 후 메모리·wall time·압축률로 필요한 자원을 계산한다. 수십억 건 JSONL을 한꺼번에 쓰지 않는다. 클래스별 규칙 증명과 정수 범위·bitmap으로 나타내고, 거부 경계 양쪽을 직접 대조한다. 남은 자원이 부족하면 마지막 완결 구간을 봉인한다.
2. 각 문제가 제공하는 M, J/VJP/JVP, 차원·단위, 시간항, 경계, chart, 지지집합, 관측량, reset, backend 및 원좌표 오차를 type signature로 만든다. 소비자 없는 경우는 UNBOUND다. TYPE_REJECTED는 증명 또는 최소 반례가 필요하다. 비활성 축은 의미와 비용 모두 동치일 때만 축소한다.
3. 문제군별로 가능한 모든 grammar 부분집합을 생성한다. 각 부분집합에서 각 grammar의 원시 축 곱을 lazy product로 조인한다. 동일 이름의 파라미터는 소비자별로 namespace를 구별한다. 같은 stage slot의 상충된 두 방법은 배타 옵션으로 처리하거나 명시적인 순차·가산·공유 그래프를 추가한다. 조인 조건으로 탈락한 범위도 계수한다. 독립 계산한 product cardinality, 교차 영역의 중복과 coverage bitmap을 검증한다.
4. semantic_id에는 문제·stage DAG·활성 파라미터·consumer와 출력 계약을 넣는다. job에는 semantic_id, source 및 dependency/feature/build digest, 비교군, seed, tolerance, CPU, profile, 반복 번호를 추가한다. 질문 ID와 실제 작업 ID를 구분하고 다대다 관계를 남긴다.
5. expected = type_rejected + proven_equivalent + unbound + numerical_failure + execution_failure + success + pending. 각 질문에는 상호 배타적인 최종 상태를 하나만 준다. 유효하고 동치로 축소되지 않은 조합에 전수 native smoke를 수행한다. 실행 불가능하면 missing manifest와 예상 비용을 내고 표본 범위에서만 결론낸다. 탐색 예산과 정확성 증명은 별개다.

## 2. 소비자 연결 순서

실제 src에서 symbol과 호출 경로를 찾고 계측 빌드에 호출 및 실패 카운터를 붙인다. 원래의 398개 Rust 파일 목록과 현재 diff를 함께 보존한다. 과거 자료의 단일 사유 건수는 개발 우선순위를 정하는 참고치다. 연결만으로 실제 성공하는 수를 예측하지 않는다.

|우선|소비자와 모듈|최소 실험·기각|
|---|---|---|
|1|M01,02,03,04,09. RODAS5P matrix-free, DOPRI5, ARK43, ROW/Peer와 Krylov|U1의 비활성 270건을 소스별로 분해. U11 단일 사유 24건은 startup·restart·실제 stage 깊이까지 연결. 원 W 잔차와 작업량 재계산|
|2|M18,05,14. mass/index-1, sparse/bordered Schur 및 continuation|U4 192건에서 identity mass 가정 제거 가능성 검토. M 역행렬 없이 pencil과 일관 초기화 사용. E3·제약 drift·극단 행 scaling·비자율 f_t·피벗 교환|
|3|M17,24,22,23. event/reset, hybrid companion, route와 transaction|U2의 M24/M17 112건. reset 직전·직후, fallback 실패 비용, stale factor, dense 중앙점, rejected trajectory 유출을 검증|
|4|M10,11,21. stage dual, enclosure, adjoint|U7 84건, U6 80건, U10 56건. dual 부호·전치 내적, checkpoint/replay, 연속 reconstruction 오차와 실제 goal/W 비용을 대조|
|5|M06,07,08. shared shift·resolvent, quotient, exponential/phi|U5 50건, U8 26건. repeated eigenvalue, Jordan, nonnormality, shift 이동·복소 켤레, 비정규 transient, basis leakage와 enclosure 실패 포함|
|6|M12,13,19,20. chart/Lawson, collective packet, Cartesian·구면과 분리가능 solver|U3 32건, U9 12건. 원상태 복원, moving chart 도함수, 질량·보존·가중 NSD·비균질 경계·극고리, 1/2/3D 이동 대조|
|7|M14,15,16. coupled homotopy·RETRO Green/CRT/jet·Fourier–Volterra|U12 4건과 missing bridges. 시간창·비선형 가지·모드 절단·alias·실제 RHS 결손 확인. Newton을 쓰면 G0 fast에서 분리|
|공통|M25,26. 외부 adapter와 수치 인프라|독립 기준해, 요청 출력 시계, cold/warm, 할당 및 verifier 음성 대조. 계측 0을 0비용의 증명으로 사용하지 않는다|

각 연결 후 다중 blocker를 다시 세고, 단독 실험이 약해도 새로운 결합을 열 수 있는 후보를 조기에 제거하지 않는다.

## 3. 내부 mutation과 수학적 필터

- M y′ = f_E + f_I에서 raw-U, K, 공통 shift 및 f_t 계수의 변환표를 우선 작성한다. 순차 합성은 양의 rational fractions, 합 1, 누적 시계로 시작한다. D/R/A의 길이 1~4 모든 순서와 분모 3·4·6·8의 모든 양의 분할을 순회하고 같은 유리수는 중복 제거한다. 동종 control을 동일 분할로 실행한다. 상수해, 역방향, 한 split=0, 비가환 선형계와 nonlinear split을 포함한다.
- 새 tableau는 G2의 기존 186개와 RDI blind spot을 첫 회귀로 둔다. search.mutate, mutate_tableau, exact.screen의 제한은 예산 표본으로 기록한다. stage edge 추가·삭제, 자유계수 영공간 이동, 공통 W 묶음과 Krylov 재시작·basis reuse를 별도 mutation 축으로 만든다. 범위·seed·delta와 계수 precision을 세대 시작 전에 동결한다.
- 공통-stage additive RK의 2차 조건은 모든 p,q에 대해 (bᵖ)ᵀAᑫ1=1/2이다. GARK의 교차 블록과 ROS/W의 Jacobian 노드는 별도 유도한다. 단독 조건 1/2이나 교차항 1과 1/4인 두 방법의 합성 오용 사례를 거부한다. 목표 차수까지 주해·embedded·dense·시간항의 유색 트리, 반올림 결손, 내부 증폭, R(zE,zI)와 stiff limit을 평가한다. scalar match만으로 승격하지 않는다.
- 선형 stage residual r=b−W x̂의 실제 영향은 W⁻¹r이다. 여러 stage의 오차 전달은 전체 선형화 L δk=r, Lᵀz=∇g에 따른 zᵀr, 비선형 나머지항을 구분한다. factor 재사용 시 원 좌표에서 확인한다. 현장 scale과 비유한 상태, singular mass·algebraic row까지 포함한다. 국소 대각 pivot만으로 WRMS 상한을 주장하지 않는다.

## 4. 선별 및 공진화

- 탐색 분할은 방법과 문제군 모두 층화한다. serial 6석 중 DDD/RRR/AAA를 유지한다. 보호 JF, frg_default, poly1, poly1_no_pc, 002a8c19, G3, low-depth, 실제 composite를 동일 환경에서 비교한다. 제안 순위는 scheduling에만 사용하고 실패·미실행에 reward를 주지 않는다.
- 원형, 각각의 단독, 각 모듈 제거, 결합, 최선 기존 방법을 동일오차로 비교한다. 비용 교호작용 log(C_AB C_0/(C_A C_B))를 추정한다. profiler와 타이밍 빌드를 구별하고 JVP, PC, setup, allocation, cold/warm, memory peak, retry·fallback, event/dense/저장, 전체 wall을 별도 기록한다. 같은 error에서 겹치지 않는 점은 미매칭으로 보존한다.
- 같은 데이터와 build에서 구 평가기/신 평가기 × 보호 solver/변형 solver를 교차한다. 선택 누락·regret·오답 승인·예측 보정 오류와 평가기만 바꿔 오른 점수를 분리한다. 이전 실패를 영구 회귀로 편입하고 새로운 세대의 판정기와 변형기를 별도 commit에 둔다. 같은 panel에서 바꾼 규칙은 다른 개발 패널로 검증한다.
- 1차 필터는 정확성·안전성이다. 다음은 원 G0의 명시 J=0, Newton=0, median common-W depth≤8, fallback≤0.10, 관측 차수≥4.8, 동일오차 중앙 속도≥1.15, accepted steps≤1.20이다. P95≤6은 선호 목표다. M41에서 G5의 classical/stiff 차수, G7의 집계·점별 최대·초과 분율을 병기하고 확인 전 집계 정의를 동결한다. 정의 미정은 UNRESOLVED다. 강한 단일법과 portfolio를 실제 API에서 재대결시킨다. 정확도 동률에서 Pareto와 최악 구간을 보고, 사전 규칙 없는 동률이면 공동 후보로 남긴다.

## 5. Native 증거 인터페이스

advisor.py --native /absolute/path/jobs.jsonl 은 구조 검사만 수행한다. 각 줄의 job은 실제 작업의 64자리 SHA-256이고 source와 build_source는 같은 Git commit 40자리다. consumer는 실제 symbol, active_calls는 양의 정수, final_status는 NATIVE_TESTED, outcome은 SUCCESS 또는 NUMERICAL_FAILURE 또는 EXECUTION_FAILURE다. binary, raw, ablation, counters는 서로 다른 SHA-256이며 같은 디렉터리의 <digest>.blob으로 확인한다. 실행 전 실패는 별도 실패표에 남긴다. 활성 카운터의 의미와 수식, 독립 정확성은 reviewer가 원자료로 검증한다.

수학적 출발점은 [GARK](https://arxiv.org/abs/1310.5573), [Rosenbrock–Krylov](https://arxiv.org/abs/1305.5481), [LAPACK 오차 경계](https://netlib.org/lapack/lug/node81.html)다. 논문에서 다룬 가정이 다른 local solver의 증명으로 자동 이전되지 않는다.
