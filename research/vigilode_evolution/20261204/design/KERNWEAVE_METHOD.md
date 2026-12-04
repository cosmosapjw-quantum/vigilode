# Kernweave에서 VigilODE로 가져올 공진화 방법

작성일: 2026-12-04 Asia/Seoul. 근거 상태: **source-inspected / preserved evidence inspected**. Kernweave 실험을 새로 실행하거나 파일을 변경하지 않았다. 실행 확장은 제안이며, 구현·실행 상태는 현재 VigilODE 작업의 별도 검증 결과를 따른다.

## 1. 실제 참조 대상과 상호 계보

참조한 대상은 사용자 장치의 `/home/cosmosapjw/kernweave_research74_20261204`이다. 이 디렉터리, 원래 `/home/cosmosapjw/kernweave`, `kernweave_experiment_current`는 Git 저장소가 아니다. Git commit을 부여하지 않고 파일 SHA256과 부모 archive identity로 구분했다. `SOURCE_PINS.json`은 직접 읽은 문서·구현·실행 결과의 identity다. R74는 `EXPLORATORY_NOT_ACTIVE`이며, 활성 실험본 경로는 `kernweave_experiment_current -> kernweave_pilot1_20261202/release`였다. 디렉터리 숫자로 활성 상태를 판단하지 않았다.

R74 보고서 6절은 VigilODE commit `94c312194419326d312cfcfcc109f1b2056c17ae`의 `tools/mathharness_vigilode/README.md`를 읽고 exact screen → 실제 trial, 같은 context 관측, censor/holdout 보상 제외, upstream pinning을 이식했다고 명시한다. 현재 VigilODE baseline `a890b8c9f7f68765897f9856f6bcdceb74cb943e`에도 이 project-local 확장과 `Coevolution protocol`이 존재한다. 이번 계보는 **VigilODE 관측 계약 → Kernweave 실제 적용과 실패 관측 → VigilODE 새 문제에 맞춘 환류**다. Kernweave UCT/MAP-Elites 구조를 복제해 새 기반을 만들 필요가 없다.

## 2. 근거가 있는 작동 방식

| 관찰한 방식 | 직접 근거 | VigilODE 적용 |
|---|---|---|
| 원 목적·baseline 고정, 새 후보는 opt-in | `README_R74.md`, `REPORT_R74_KO.md` | 원 G0·release authority·defaults와 새 탐색 공간 분리 |
| 완전한 상태·관측량에 따라 동치 정의 | `THEORY_R74.md`, `research/trace74.py` | stage/main/embedded/dense/current operator/residual/controller/rollback 구분 |
| 유도에서 mutation 구성 | defect identity→epsilon cover; full-state/cost lemma→trace rewrite | order/stability/target-error 식에서 계수·stage graph·factor/recycle·dense mutation 구성 |
| 비용 관측과 결함 witness 분리 | `harness/learning69.py`, `mutation69.py`, `Adapter74` | constructive ledger와 fault-injection ledger의 별도 reward |
| context·quality·unit이 같은 실제 관측만 선택 | `Adapter74.live_context/ingest` | source/binary/recipe/model/norm/output/권한/control/cache/host가 같은 strict same-error pair |
| 불완전 결과 보존 | BOUNDED/EXECUTION_ERROR reward=null | timeout/OOM/unsupported/no-reference/unmatched를 유형별 보존 |
| witness 중복 보상 억제 | 두 trace mutation이 같은 full-word 반례 | source patch 수와 독립적 과학 반례 수 구분 |
| 학습 선택 후 새 확인 입력 | `training/selection.json`, `confirmation_lock.json` | 확인 결과로 같은 wave를 재튜닝하지 않음 |
| 전체 실행 비용 계량 | seed/search/checker/fallback 포함 work | setup/reject/retry/output/residual/cache prime/certificate 비용 포함 |
| 하네스 교정에도 역사 보존 | R74-C9-01 ledger hash 의미 차이 | evaluator version 변경, 이전 event 의미 보존 |
| 채택을 보류할 수 있음 | training 개선 후 fresh 합계 회귀 | 제안·훈련 선택·확인·최종 채택 분리 |

R74 비용 reward는 같은 exact optimum을 갖는 15개 graph의 선언된 work proxy에만 부여됐다. 일반 adapter의 점수는 `clip(log2(before)-log2(after),0,1)`이다. 탐색 효용이며 정리의 참 확률이나 성능 유의확률이 아니다. UCT·ProposalBandit·MAP-Elites는 실제 호출됐지만 필수 후보 6개를 모두 실행했으므로 **적응은 제안 순서**에만 작용했다. snapshot은 `actual_budgeted_choice=false`를 명시한다.

20개 R/C stage 기록은 artifact와 계약/설정 변화를 나타낸다. 일부 기록은 산출물 완성 뒤 등록됐다. **20회의 온라인 성능 학습이나 20개 새 solver가 아니다.** 실제 비용 event는 6개, witness event는 15개다. trace 유해 변이 2개는 동일한 과학 반례 1개를 공유한다.

## 3. 이식할 실패 사례

Training에서 `cover4`는 work 89,449→78,160, 12.6206% 감소로 선택됐다. 새 confirmation의 matched-exact 7개는 3,708,345→3,709,162, +817, **0.0220314% 증가**했다. 한 사례의 91.9281% 개선으로 전체 채택을 주장하지 않고 baseline을 유지했다. 품질 구간이 다른 `cross8` 개선은 같은 품질 비교에서 분리했다.

`cross8` read requests 감소도 모든 profile의 시간 개선이 아니었다. p0 commit는 1544→1499, p1은 2171→2114지만 p2는 1997→2010으로 회귀했다. VigilODE에서도 Krylov iteration 감소가 wall time 감소를 보장하지 않고, output memory 감소가 factorization 비용을 해결하지 않는다. source-level work, allocation volume, peak live memory, wall time은 다른 단위다.

Endpoint가 같은 두 trace의 전체 비용은 114와 115였다. 비용 무시 동치와 SSA-only mutation이 같은 반례를 만들었다. VigilODE의 endpoint-only 검사는 embedded error·dense output·reject history의 결함을 놓칠 수 있다. 실제 H1은 scalar/main-only projection이 놓친 4개 perturbation을 noncommuting stages + embedded + dense 관측으로 검출했다. 이것은 새 solver 4개의 개발이 아니다.

## 4. VigilODE용 두 하네스

### 연구 루프 하네스

과학적 질문·source model·physical norm/output, R1–R10 유도, C1–C10 구현/실험, exact/interval 검사 범위, native trajectory 범위, 원 G0, finite budget, source/input identity를 하나의 연구 단위로 묶는다. 산출물에는 소비 가능한 수학 API, 실제 native consumer, ablation, negative control, baseline과 다음 계산이 있어야 한다. stage 완료 JSON이 증명·계산·실험을 대신하지 않는다.

### Mutation 루프 하네스

Typed genotype에서 유한한 후보를 만들고 같은 정확도에서 비교한다.

`G = (S, C, O, L, E, D, B)`

- S: source 분해, exact-J/independent-W/fixed-L, identity/mass matrix, 도함수 권한.
- C: stage graph·rational 계수·gamma·raw-U/canonical-K 변환.
- O: main/embedded/dense readout과 각각의 order/stability 의무.
- L: structured factor/Krylov/recycle/current residual.
- E: 오차 예산·내부 제어·controller·reject/rollback.
- D: 상태·입력·output/cache 저장 정책, cold/warm 경계.
- B: 실제 target/error/work 관측과 finite 자원 예산.

이 분류는 별도의 거대한 generic type system을 강제하지 않는다. 현재 Rust API·StageIR·MathHarness recipe/context와 연결된 manifest로 시작하고 실제 다른 동작이 필요한 경계만 구현한다.

### 양방향 연결

연구 하네스는 유도한 제약·함수·witness를 mutation recipe/check로 보낸다. Mutation 하네스는 actual observation·실패 분류·비용분해·blind spot을 반환한다. 이 반환이 다음 R1의 질문이나 R5의 보조정리를 바꾼다. 하네스 코드/판정 의미를 변경하면 evaluator version과 focused regression을 만든다. 결과에 맞춰 G0·holdout·오차 정의를 느슨하게 바꾸는 것은 공진화가 아니다.

## 5. 기존 API를 쓰는 최소 확장

현재 명령은 `mutate`, `screen`, `mutate-tableau`, `match`, `evaluate`, `record`, `choose`, `pareto`, `opportunity`, `rdi-audit`다. `record`는 evidence bytes를 검사해 lock 아래 append한다. `choose`는 context-matched train만 사용하며 native solver를 실행하지 않는다. `RECORD_SCHEMA.json`의 형태와 `evidence.py`의 의미 검사를 구분한다.

권고 확장은 네 가지다.

1. **Finite wave manifest/preflight**: grammar/recipe/module/consumer/evaluator, parent recipe, source hash, model domain, 의무, axes, native command spec 또는 unimplemented 상태를 연결한다. candidate/native/time caps를 명시한다.
2. **실제 paired run→기존 record**: 고정 runner interface로 binary를 실행한다. metadata 속 임의 shell을 실행하지 않는다. 입력 전후 hash, exit/status, full clock, same-error criterion, paired times와 phase work를 기록한다. null을 0으로 바꾸지 않는다.
3. **Witness ledger**: source/binary/input/observer/context-bound expected/observed와 중복을 기록한다. equivalent control·수치 결함·구현 오류·환경 오류를 분리한다. fault mutant 실패는 constructive 성능 보상이 아니다.
4. **Evaluator-change receipt**: concrete defect→old evaluator의 red witness→new evaluator green+정상 control→영향받는 후보 replay를 보존한다. 같은 panel의 old/new evaluator 대조로 후보 변화와 측정기 변화의 효과를 분리한다.

Upstream proof kernel을 바꾸거나 프로젝트 밖 MathHarness를 재배포할 필요가 없다. descriptor 추가만으로 package version을 올리지 않고 executable decision semantics가 바뀔 때 실제 검증과 함께 version을 변경한다.

## 6. 유한 발산·수렴 wave

초기 장기 wave 권고: **최대 12 constructive recipe, native 구현 최대 4개, confirmation finalist 최대 2개**. 이것은 이미 실행한 횟수가 아니며 현재 coordinator가 채택한 finite contract가 우선한다. 모든 수학 모듈을 inventory에 연결하되 전제가 호환되는 조합만 실행한다.

- 발산: 계수/nullspace, stage DAG/선형계, source-declared transform, readout/dense-budget을 별도 family로 탐색.
- Cheap screen: exact represented algebra, 경계조건, noncommutation, main/embedded/dense 분리. 통과가 native admission은 아니다.
- 정제: 열린 order/stability/error 의무를 해결한 후보만 native 구현. 원 G0 4.8차 기준을 기존 order4 ARK screen으로 대체하지 않음.
- 코딩: 실제 consumer와 module on/off 또는 원 algebra 복귀 ablation.
- 확인: 선택·계수·rtol 목록을 고정한 뒤 새 confirmation. Historical corpus는 회귀 진단이며 새 training reward가 아니다.
- 종료: cap, 동일 실패 재시도 한도, 후보 부재, 새 정보 없는 반복, 검증된 채택/보류 중 하나로 종료. 무한 새 wave를 자동 시작하지 않음.

## 7. 수학적 이식 경계

H1의 DOPRI5/RODAS5P/ARK43 StageIR 등가는 각 원 방법의 표현 통일이다. 새 mixed method의 일반 nonlinear/nonautonomous order 증명이 아니다. Fixed-L ARK와 arbitrary Rosenbrock-W는 다른 의무다. Independent-W, mass/DAE, source-owned closure, symmetric phi-action의 증거는 domain을 넘어 자동 이동하지 않는다.

Adjoint/dual은 특정 physical goal에서 절약되는 primal 비용이 dual setup/transpose/replay/certificate 비용보다 큰 경우에만 채택한다. 더 날카로운 bound나 작은 inner tolerance만으로 총비용 개선을 주장하지 않는다. Full trajectory error와 특정 goal error는 다른 context다.

이 조사는 설계 근거와 구현 연결점을 확인했다. 새 장기 wave의 성능, 선택 정책의 우월성, 모든 수학 모듈의 활성 소비, 신규 solver 채택은 별도의 실행 결과가 필요하다.

## 8. 기존 Python API의 실제 판정 의미

CLI와 evidence.py/search.py/exact.py/rdi.py의 현재 소스를 읽었다. 기존 context는 scope/case/target/reference/host/profile/threads/output/baseline_id/metric의 정확히 10개 키만 허용한다. 새 operator·권한·interior·cache 계약은 별도 manifest의 hash를 기존 scope/implementation identity에 묶고 adapter가 검사하거나, 명시적 새 schema version으로 확장한다. 기존 record에 임의 key를 추가하지 않는다. choose는 prior와 context별 observed median을 coverage에 따라 섞는 heuristic이며 UCT가 아니다. evaluate의 paired median/min/max는 confidence interval이 아니다. rdi-audit의 native verifier subprocess는 실제 실행이므로 별도 budget과 명시적 binary binding이 필요하다.

IMEX passes_order4_l_stable은 tolerance screen이다. full complex half-plane A-stability 증명도 일반 nonlinear Rosenbrock-W order5 증명도 아니다. 계산된 implicit_solve_depth와 supplied critical_depth를 별도로 대조해야 한다. Exact infinite-limit existence와 tolerance-screened constant를 혼동하지 않는다.
