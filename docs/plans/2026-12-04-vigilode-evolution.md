# VigilODE 비용·정확성 및 공진화 연구 Implementation Plan

> **For agentic workers:** Use the host's available task-by-task implementation workflow. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** 현재 비용·정확성 두 경로를 실제 개선하고, 기존 수학 자산을 소비하는 새로운 mixed 알고리즘의 발산·정제·공진화 연구를 유한하고 재개 가능한 실행 단위로 만든다.

**Architecture:** 기존 native solver와 MathHarness-VigilODE의 수학·계측 권한을 유지한다. 새 `tools/vigilode_evolution/`는 모듈·recipe·실행 계약을 묶고 실제 관측을 기존 evidence API에 넘기는 얇은 프로젝트 실행 계층이다. 후보 생성, native 실행, 과학적 판정, solver 채택은 서로 다른 사건이다.

**Tech Stack:** Rust, Python 3 표준 라이브러리, 기존 MathHarness-VigilODE 0.3.0+rdi, native finite runners, Git. 새로운 외부 의존성 설치는 필요하지 않다.

## Global Constraints

- 이번 실행 단위 P0는 비용과 정확성 각각의 R1–R10 후 C1–C10이다. 후속 W1–W6는 설계·준비 상태이며 이 응답에서 장기 실험을 실행한 것으로 표시하지 않는다.
- 원 RDI의 frozen DAG/정본/원자료와 G0는 보존한다. Z1의 실질 종료 결과와 역사적 EXECUTION_STATE의 READY 표기 차이는 새 계보 문서에 기록하며 과거 상태 파일을 덮어쓰지 않는다.
- G0: 원 비교군·cohort에서 observed global order≥4.8, same-error wall speedup≥1.15, accepted-step ratio≤1.2, depth≤8, fallback≤0.1, explicit Jacobian builds=0, Newton iterations=0. 서로 다른 좁은 연구 scope의 성과를 이 결합 gate와 바꾸지 않는다.
- Stage increment K의 단위는 상태, RHS는 상태/시간, raw native W는 역시간이다. identity mass ODE가 기본이다. DAE·sphere·observable-only extension은 별도 계약과 오차 metric을 갖는다.
- 제안 12개/wave, 실제 구현 최대 3개/wave, 최대 6 waves. native 120 s/8 GiB/10,000 attempts, 빌드 합계≤4 jobs, 시간 측정 수치 스레드1. 개별 wave wall budget은 7,200 s이며 자원 소진은 미해결/검열 상태로 보존한다. 새 executor는 이 cap을 실제 실행에 적용해야 한다; 준비 CLI 자체는 native solver를 실행하지 않는다.
- 세 target 1e-4/1e-6/1e-8, 요청 시각 relative-L2, 독립 reference disagreement proxy. 두 팔 E+d≤target, d≤target/100, min(E-d)>0, max(E+d)/min(E-d)≤1.25인 pair만 strict matched comparison이다. 선택은 오차만 사용한다.
- fresh/reuse, setup 포함/제외, endpoint/requested/retained, derivative permission, interior control을 섞지 않는다. 3 warmups, 15 alternating paired blocks, bootstrap10,000(seed20261204). callback·allocator 계측은 plain 시간과 별도다.
- 변화 없는 재시도는 최대1회. 실제 새 진단을 반영하는 수정은 동일 단위에서 한다. 한 번의 독립 심사 후 구체 결함만 수정한다.
- 연구 branch의 정상 commit/push/원격 readback/백업은 허용된 작업이다. production default·공식 release의 변경은 별도 owner 결정이다.

---

## Task 1: P0의 두 실제 native 경로

**Files:** 비용은 `crates/vigilode/src/imex_spatial.rs`, 정확성은 `rodas5p_fast.rs`, `rodas5p_fast_dense.rs`, `vigilode/solve.rs`, `routing_a2.rs`, `api_policy.rs` 및 관련 통계/테스트. 정확한 소유·source map은 `research/vigilode_evolution/20261204/{cost,accuracy}/`에 있다.

**Interfaces:** 비용은 명시적으로 선언한 periodic scalar CSC의 전체 계수를 검사하는 `SeparableImexLinear::from_checked_sparse_periodic_diffusion`; 정확성은 기존 PreparedSparse facade의 실제 WFiltered 실행과 오류 후 cache 반환이다.

- [x] 비용 R1–R10: 불필요한 sparse LU factorization 경로를 조사하고 exact represented operator를 보존하는 Fourier resolvent를 유도한다. 일반 LU cache가 이미 존재하는지 먼저 확인한다.
- [x] 정확성 R1–R10: quartic derivative, W scaling, WRMS, 수락/거절 및 cache 소유권을 유도하고 finite counterexample을 계산한다.
- [x] C1–C6: 의미 있는 RED와 source snapshot을 남긴 후 최소 native 변경; false declaration, solver failure, unsupported request, partial result, rollback을 테스트한다.
- [x] C7–C8: 원 CSC 잔차·LU 비교·mass mode·dense manufactured solution·현재 오차에서의 paired cost를 실행한다.
- [x] C9–C10: 단일 독립 검토, 기록된 결함 수정, 구현·원자료·binary 보존 후 게시/원격 검증한다.

이 체크리스트의 실제 완료 여부는 최종 `RESULT.json`과 실행 로그가 결정한다. 아래 후속 연구 체크리스트는 실행 완료 표시가 아니다.

## Task 2: 모든 수학 자산의 소비 계약

**Files:** `inventory/SOURCE_CATALOG.json`, `design/MODULE_CONSUMER_ABLATION_MAP.md`, `design/MODULE_SOURCE_PINS.json`.

**Interfaces:** 전수 현재 tracked Rust source 목록 → 수학적 역할/조건 → 실제 consumer → 관측량 → 비교할 ablation. 정적 symbol reference는 실행 증거와 별도다.

- [ ] 각 제안에 실제 사용 모듈과 입력/출력 단위, 연산자/좌표/경계/질량/도함수 권한을 붙인다.
- [ ] 현재 전수 목록과 26개 의미 그룹을 읽고 후보 scope의 모든 관련 그룹을 검토한다. 선택되지 않은 모듈은 비호환/미측정/해당 없음의 이유를 기록한다.
- [ ] `consumer_call`과 실제 native output을 지목한다. import, export, source hash, 단독 함수 테스트만으로 통합 solver 소비를 주장하지 않는다.
- [ ] 같은 목표 방정식·오차·출력·permission에서 모듈-on/off를 비교한다. 정확성이 달라지면 같은 nominal tolerance의 단순 시간비를 사용하지 않는다.

범위는 stage algebra, low-depth/Peer, Krylov, structured factors, resolvent transport, quotient, phi, source ownership, dual/inner budget, continuous error, charts/Lawson/modal, collective packets, nonlinear continuation, RETRO, Fourier–Volterra, events, DAE, MoL, separable space, spatial adjoint, composite policies, transactions, hybrid 및 계측 기반을 포함한다. 모든 모듈을 한 스텝 안에 억지로 호출하는 것이 목표는 아니다. 호환되는 수학적 기능을 실제 소비하며, 사용하지 않는 기능도 검토 대상에서 누락하지 않는 것이 목표다.

## Task 3: 발산 mutation과 정제

**Files:** 루트 `EVOLUTION_SSOT.json`의 9개 grammar와 6개 wave; `tools/vigilode_evolution/evolution.py`; `research/vigilode_evolution/wave01/`의 실제 준비 packet.

**Interfaces:** pinned seed + internal parameter axes → 고유 recipe/parent/mutation → `PROPOSED_UNBUILT` → R1–R10 수학적 채택 → 최대3개 C1–C10 native 구현. 제안 생성은 solver 실행이 아니다.

### 공통 계산 형식

\[
y'=f_E(t,y)+f_R(t,y)+Ly,\qquad
X_i^q=y_n+\sum_{r,j}\alpha_{ij}^{qr}K_j^r.
\]

명시 노드는 \(K_i^E=h f_E(t_i,X_i^E)\)이고 linearly implicit 노드는

\[
(I-h\gamma_q W_q)K_i^q
=h f_q(t_i,X_i^q)+hW_q\sum'_{r,j}\Gamma_{ij}^{qr}K_j^r
\]

이다. ARK의 RHS 안에 현재 단계 미지수가 들어가는 implicit operation은 ROS correction node와 구별한다. 원 H1의 raw-U 변환 \(U=\Gamma K\), \(\alpha=A_U\Gamma\), \(b^T=b_{code}^T\Gamma\), dense rows \(H\Gamma\)를 재사용한다. DOPRI의 derivative buffer에는 h를 한 번만 곱한다.

최종 상태, embedded 추정 및 dense 출력은 각각
\(y_{n+1}=y_n+\sum_q(b^q)^TK^q\),
\(e_{emb}=\sum_q(b^q-\hat b^q)^TK^q\),
\(p(\theta)=y_n+\sum_q d^q(\theta)^TK^q\)로 별도 정의한다. 안정화/shifted solve/inner residual policy를 바꾸면 같은 계산식인지 먼저 증명한다.

세 종류의 독립 알고리즘을 이름만 묶거나 scalar stability function을 맞추는 것은 실제 mixed method의 차수 증명이 아니다. 일반 GARK RK 부분족에서부터

\[
(b^q)^T1=1,\quad
(b^q)^Tc^{q,r}=1/2,\quad
(b^q)^TA^{q,r}c^{r,s}=1/6,\quad
(b^q)^T(c^{q,r}\odot c^{q,s})=1/3
\]

의 colored coupling을 확인해야 한다. 이는 각각 order1,2,3의 필요 조건 예시이며 ROS/ROW의 전체 조건이나 order5 증명이 아니다. ROS exact-J와 독립 W, 시간 열, 비가환 색, main/embedded/dense 각각의 전체 조건은 W1 R5의 실제 작업이다.

### 발산할 9개 실제 수학 문법

| Grammar | 내부적으로 바꾸는 대상 | 먼저 해결할 의무 |
|---|---|---|
| TRI_GARK5 | DOPRI/ROS/ARK typed stage와 cross-color coupling | full nonlinear/clock/W order5, causal graph와 깊이 |
| RESIDUAL_LIFT | predictor, 원 stage residual correction 횟수/relaxation | 유한 sweep에서 원 목표와 오차의 관계 |
| SHIFTED_STRUCTURE | checked Fourier/band + low-rank Schur resolvent | 원 연산자 일치, 작은 Schur 비특이성, true residual |
| KRYLOV_TRANSPORT | physical image, 재활용 차원, 갱신/inner budget | 정확한 L/W identity, orthogonalization·refresh 비용 |
| DENSE_DEFECT | probe 위치·가중·필터·다항식·저장 | endpoint와 dense 분리, defect 표본과 bound 구별 |
| PHI_SOURCE | Leja/Taylor/Laguerre와 stage source interpolation | action/source/nonnormal/roundoff 오차 분해 |
| CAUSAL_CHART | affine/oscillatory chart, temporal slab/window | 변환식·inverse bound·원 causal residual |
| SOURCE_SPATIAL | Cartesian1D/2D/3D·sphere source/stage 결합 | 공간차수·pole·경계·보존과 시간차수 분리 |
| GOAL_CONSTRAINT | physical observable, adjoint budget, invariant/DAE | 실제 goal, transpose/replay 총비용, 질량/index/IC |

축은 내부 연산을 바꾸는 제안이며, 새 계수·연산 조합이 유효하다는 보장이 아니다. 정제는 필요한 order/stability 조건을 풀고 실패 후보를 보존하면서 진행한다. 단순 random coefficient perturbation을 새로운 고차 solver 성과로 세지 않는다.

### 후속 이론 연구 R1–R10

| 단계 | 실제 산출물과 종료 기준 |
|---|---|
| R1 | 한 wave의 계산 가능한 질문, identity/permissions/output/metric, 두 경로 목표와 finite budget 고정 |
| R2 | 원 논문 식 위치, 현재 모듈/과거 실패의 적용 조건 대조; source reuse map |
| R3 | exact-J/ROW/fixed-L/nonlinear-G/time/mass 조건 충돌 교정, 새 가정 표시 |
| R4 | 12개 이내의 구체 stage/선형계/dense 식과 대조 가설; parent/변이 축 기록 |
| R5 | colored trees/clock, residual-to-output, 안정성·비정규성·보존·복잡도 실제 유도 |
| R6 | 독립적으로 부호·단위·비가환/시간 의존/경계/특이/zero-partition 반례 확인 |
| R7 | 정확 유리수·구간·작은 행렬/제조해 계산; 실패를 수학/수치/구현/환경으로 분류 |
| R8 | 증거별 scoped 판정, 최대3개 구현 후보 선택; 선택되지 않은 후보도 분모 보존 |
| R9 | typed operations와 실제 consumer/ablation, main·embedded·dense·inner budget 계약 |
| R10 | 유도·미해결 lemma·source/recipe freeze, 실행 명령과 예상 native witness로 C 단계 인계 |

### 후속 코딩 연구 C1–C10

| 단계 | 실제 산출물과 종료 기준 |
|---|---|
| C1 | baseline와 target/error/permission/output/cost 계약 및 관측 가능한 RED |
| C2 | 수식→source 함수→data→runtime 호출 map; 코드 identity 확인 |
| C3 | 이산화/선형/보간/roundoff 오차와 setup/solve/observer 비용 모델 |
| C4 | 후보별 격리 worktree, 최대3개 구현 병렬화, cap·thread·seed·checkpoint 고정 |
| C5 | 선택한 recipe를 실제 소비하는 opt-in 경로 구현; stub·tag 전환으로 완료 금지 |
| C6 | build 및 실제 회귀/오류/rollback/cache/memory 검증; 부정 대조가 실패를 탐지해야 함 |
| C7 | IC/BC·원 RHS/JVP·보존·극한·독립 reference 확인; 시간/공간/goal 오차 분리 |
| C8 | train에서 error-only calibration→parameter freeze→paired plain cost; 모듈 ablation·fresh holdout·외부 solver는 구분 |
| C9 | 단일 독립 코드·수치·계측 검토, 실제 지적만 수정하고 관련 부분 재검증 |
| C10 | scoped 채택/기각/미해결 결정, backup+정상 push+exact remote readback, 재개 packet과 다음 wave 판정 |

원 G0가 목표인 후보에 order4 ARK의 성공이나 order5 단일 step slope를 대입하지 않는다. 우월 후보가 없으면 가장 강한 기존 비교군을 유지하는 것이 완결된 연구 결과다.

## Task 4: 두 하네스의 공진화

**Files:** `design/KERNWEAVE_METHOD.md`, `tools/vigilode_evolution/evolution.py`, `performance.jsonl`, `witnesses.jsonl`, `harness_changes.jsonl`.

**Interfaces:** 연구 하네스는 무엇을 유효한 증거로 판정하는지 관리하고, mutation 하네스는 어떤 수학적 후보를 다음에 실제 실행할지 제안한다. 기존 MathHarness의 `choose/record/evaluate/mutate`를 재사용한다. 이것은 UCT라고 부르지 않는 contextual heuristic이다.

Kernweave R74는 오히려 VigilODE MathHarness의 exact-screen→actual-trial/context/censor/holdout 규칙을 먼저 수입했다. 이번에는 그 프로젝트의 훈련 개선이 fresh confirmation에서 사라진 경험과 관측 집계 규율을 되가져온다. R74의 구조나 하드웨어 프로그램을 복사하지 않는다. 상세 수치·정확한 source identity는 해당 방법 문서에 있다.

| 관측된 실패/기회 | 연구 하네스의 변화 | mutation 하네스의 변화 | 확인해야 할 사건 |
|---|---|---|---|
| 낮은 iteration이나 alloc count가 실제 시간 개선을 예측하지 못함 | exclusive full-cost와 same-error contract 보강 | 실제 병목에 해당하는 내부 연산 축 우선 | 동일 context native pair에서 실제 선택/누락이 바뀌는가 |
| endpoint oracle이 dense/색/clock 오류를 놓침 | 비가환·시간 의존·dense witness 추가 | 서로 다른 output/clock 유전자를 분리 | old checker red, new checker green, 정상 control 보존 |
| false structured declaration/오래된 cache identity | source·operator·permission receipt 강화 | 구조 능력으로 후보 admission | 원 연산자 잔차·false declaration refusal |
| 유해 mutation 여러 개가 같은 반례를 공유 | witness dedup, 독립 반례 수 분리 | 이미 알려진 결함 재탐색의 예산 감소 | source/assertion/case 동일 witness 중복 거부 |
| train 이득이 fresh/heldout에서 사라짐 | 확인 cohort·parameters freeze | 후보의 승격 보류, 이후 연구 질문으로만 보존 | holdout reward update=0, baseline 유지 |

변경 절차는 하나다. 실제 non-holdout witness를 기록하고, 제안한 하네스 변경의 before/after source를 보존한다. 동일 input의 fault와 정상 control 모두에서 before/after output bytes를 얻고, 판정 규칙의 회귀를 확인한다. 영향받은 후보에만 재평가를 실행한다. 새 하네스 버전의 결과는 과거 evaluator 버전의 보상에 덮어쓰지 않는다.

`change`는 보존된 input/source/output identity와 제출된 결과의 일관성을 검증한다. 해시만으로 임의 producer의 실행 진실성이나 수학을 증명하지 않는다. `ADOPTABLE_SCOPED`도 code/review checkpoint의 일부이며 자동 solver release가 아니다. 정상 입력까지 전부 거부하는 checker는 채택할 수 없다.

Performance ledger는 오차가 맞는 실제 train 관측만 선택에 반영한다. Diagnostic/historical/holdout/censored/unsupported는 숫자 0의 보상이 아니다. Witness ledger는 구현·수학·계측·환경 실패를 보존한다. 이 두 ledger를 합쳐 온라인 학습 횟수를 부풀리지 않는다. 모든 후보를 필수 실행한 경우 `actual_budgeted_choice=false`다.

## 실행 및 인계

현재 source pin을 검사하는 명령:

```bash
python3 tools/vigilode_evolution/evolution.py preflight EVOLUTION_SSOT.json
python3 -B -m unittest discover -s tools/vigilode_evolution -p 'test_*.py' -v
```

첫 wave packet은 이미 준비한다. 기존 디렉터리를 덮어쓰지 않는다. 다음 명시적으로 선택한 wave의 예:

```bash
python3 tools/vigilode_evolution/evolution.py prepare EVOLUTION_SSOT.json --wave 2 --out research/vigilode_evolution/wave02
```

이 명령은 R/C task packet과 내부 파라미터 제안을 생성한다. 실제 연구는 local coding agent가 packet의 R1부터 수행한다. 기존 upstream exact proof authority의 외부 배포본이 없는 호스트에서는 독립 proof import만 unavailable로 기록하고, 가능한 자체 유도/native 연구를 계속한다.

**Unresolved product decisions:** production default/공식 release는 이번 범위에서 결정하지 않는다. 실제 알고리즘 우열, W1 order5 해의 존재, 조합별 정당한 소비와 비용 이득은 후속 연구의 산출물이다. 이들은 설정을 만들기 위해 사용자에게 다시 물어야 할 선택지가 아니다.
