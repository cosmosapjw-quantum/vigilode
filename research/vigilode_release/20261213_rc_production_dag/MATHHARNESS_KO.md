# MathHarness 개발 탐색 지침

기준은 이 브랜치에 동봉된 tools/mathharness_vigilode와 상위 연구의 [모듈 소비·제거 실험 지도](../../vigilode_evolution/20261204/design/MODULE_CONSUMER_ABLATION_MAP.md), [G0](../20261205/ORIGINAL_G0_SCOPE_LOCK_KO.md)다. 이 문서는 M00–M40의 실행 사양이다. 과거 태그와 임계는 역사 기록으로 유지한다. 데이터는 공개 개발 문제와 별도 제조해로 한정한다.

## 공간의 세 층

1. 소스 9개 crate, Rust 398개는 raw/sources.jsonl.gz의 path·git_blob·sha256으로 시작한다. M00에서 public entry → 실제 호출 경로 → 소스 파일 → M01..26 → 수학적 전제 → 실제 활성 카운터 → 제거 대조 → 실패 ID를 양방향 조인한다. 파일이 여러 역할이면 전부 기록한다. 이름이 비슷해도 소비자 연결 전에는 실행 실적 0이다. 소스가 바뀌면 새 목록과 diff를 만들고 이전 ID를 덮어쓰지 않는다.
2. 7개 문법의 유한 seed×axis를 generate.grammars로 생성한다. 새 버전은 모든 원시 recipe에 native, type_reject, unbound, failure, pending 중 하나를 지정한다. G2·RDI 및 serial은 별도 스트림이다. 원본 grammar, active projection과 실제 job ID를 별도로 보존한다. 컴파일되지 않은 후보와 실패 후보를 구분한다. 같은 출력만으로 비용이나 수학적 동치를 단정하지 않는다.
3. space.py는 필수 공통 기능 6개에 상황별 요구와 선택 모듈의 멱집합을 더한다. 11개 상황 7,296건과 누락된 쌍 19개를 전부 생성했다. 325/325는 질문의 포괄률이다. missing_bridge는 해당 쌍의 소비자를 만들거나 양립 불가의 구체적 반례를 제공해야 한다. 더 높은 차수 상호작용은 상황별 멱집합 안에서만 전수다. 26개 무제약 멱집합 또는 모든 연속 계수의 전역 최적화 주장은 금지한다.

```bash
D=research/vigilode_release/20261213_rc_production_dag
export PYTHONPATH="$PWD/tools/mathharness_vigilode" PYTHONDONTWRITEBYTECODE=1
python3 -B "$D/space.py"
OUT=$(mktemp -d "$HOME/vigilode-preserved/math-search.XXXXXXXX")
python3 -B "$D/generate.py" "$OUT/run"
for j in {0..15}; do
  python3 -B "$D/space.py" --shards 16 --index "$j" --emit > "$OUT/module-$j.jsonl"
done
python3 -B - "$OUT" <<'PY'
from pathlib import Path
import json,sys
files=sorted(Path(sys.argv[1]).glob('module-*.jsonl'))
keys=[json.loads(row)['id'] for f in files for row in f.read_bytes().splitlines()]
if len(files)!=16 or len(set(keys))!=len(keys) or len(keys)!=7315:raise ValueError('incomplete')
PY
```

## M10–M23의 실행 연결

각 mask에 대해 먼저 문제형, 상태·시간 단위, M의 rank와 index, f_E/f_I 분할 소유권, Jacobian/JVP/VJP 접근 권한, 경계 및 물리 norm, 목표량과 출력 시계, 이벤트 처리, 오차계약, 허용 backend를 고정한다. 각 소비자에 적합한 모든 grammar 또는 합성 규칙을 스트림으로 조인하고 호환되는 축의 곱을 전부 큐에 쓴다. 정책만 있는 후보는 독립 수치 알고리즘으로 세지 않는다. 부모 recipe와 source, 문제, comparator, feature, build, platform, 출력·예산, 동시성, 반복 번호를 canonical JSON 해시로 고정한다. recipe_id만으로 결과를 재사용하지 않는다.

|모듈|결합 및 반증 의무|
|---|---|
|M01·02·03|raw-U, K, ARK 및 시간항·embedded·dense를 분리한다. 저심도·Peer·batched·parallel 변형은 의존 DAG의 실제 순차 깊이와 총 stage, rejected attempt를 모두 센다. 초기화와 마지막 출력도 포함한다.|
|M04·05·06|GMRES/LGMRES/GCRODR·shared basis, sparse/banded/bordered·Schur, shared shift·resolvent를 current W에 연결한다. reset·새 h·shift·restart·rank drop·피벗·비정규장을 넣고 정확한 원 시스템 잔차로 검사한다.|
|M07·08|quotient/conditioned polynomial, Taylor/Leja/Laguerre/phi를 같은 연산자에만 연결한다. 불변부분공간 누출, 반복 고유값, 스케일링, complex pair, spectral enclosure 실패와 setup을 센다.|
|M09·10·11|원 source M,J와 계수로 residual을 재계산한다. dual·stage enclosure·연속 reconstruction의 항을 개별 제거하고 부호 상쇄, 오차 전파, 재시도·재구성 비용을 검산한다.|
|M12·13|Lawson·chart·modal·collective·packet은 가역성과 reconstruction 오차를 확인한다. chart singularity, 잘못된 rank, nonautonomous 변환 도함수 누락을 주입한다. model 전용 성과는 별도 표다.|
|M14·15·16|coupled continuation·homotopy, RETRO Green/CRT/jet, Fourier–Volterra 예측을 같은 물리 RHS의 실제 비선형 residual과 대조한다. 가지 전환·alias·Newton 실패를 포함한다. Fast 금지 연산은 G0 밖에 둔다.|
|M17·18|event bracket과 reset 순서, DAE 일관 초기값·대수 제약을 좌우 극한에서 검사한다. M 역행렬을 가정하는 변형을 특이 질량에 적용하지 않는다. 무힌트 0행·시간항·상쇄·재시작 실패도 보존한다.|
|M19·20·21|경계·극고리·비균질 격자와 separable 근사, adjoint 및 checkpoint/replay를 결합한다. 제조해, 가중 NSD, 보존, 전치 내적, 관측량과 gradient를 독립 검사한다. r2가 r1 실패를 없애지 않는다.|
|M22·23·24|정책 route, automata, transaction·prefix, native hybrid는 실제 public API에서 전환·롤백·fallback·재시작을 추적한다. 실패한 상태가 다음 시도에 새면 즉시 기각한다.|
|M25·26|독립 기준해, 외부 solver adapter, 동일오차 비교, allocator·pin·검증기 자체를 대조군에 동일 적용한다. 실패 시간·설정·저장량·불일치와 미지원도 분모에 남긴다.|

## 수학적 관문

- $M y'=f_E+f_I$에서 원래 stage 식의 단위를 유지한다. 예를 들어 $W=M/(h\gamma)-J$라면 증가량 형식의 $Wk=b$와 $h\gamma W$ 형식 사이에서 우변과 residual scaling을 같이 변환한다. 방법별 $\gamma$, $c_i$, $f_t$, predictor와 coupling의 정확한 정의를 먼저 기록한다. $M=I$, $J=0$, 한 분할 0, 순방향·역방향, 상수해, stiff limit, split 재표현을 검산한다.
- 동일 stage의 additive RK에서는 $c^q=A^q\mathbf1$이고 2차에 $(b^p)^T c^q=1/2$가 모든 색 조합에 필요하다. 일반 GARK에서는 $c^{p,q}=A^{p,q}\mathbf1$로 교체한다. ROS/W 항에는 별도 Jacobian 노드가 필요하다. 주해·내장·dense의 유색 트리와 잘못된 J에 대한 조건을 목표 차수까지 계산하고 비가환 행렬 및 비선형 제조해로 검증한다. 스칼라 주해 일치만으로 승격하지 않는다. [Sandu & Günther](https://arxiv.org/abs/1310.5573) 참조.
- RDI에서 출발할 때 순차 합성, 서로 다른 family 사이 stage 공유, additive 분할, 기존 알고리즘 선택기를 각각 구분한다. 순차 합성은 양의 유리수 분할 $\sum a_i=1$로 시작하고 시간 좌표를 누적한다. 혼합 순서 전체와 동종 controls를 비교한다. 새 stage 그래프는 차수 제약의 영공간에서 탐색한 뒤 계수 반올림 후 조건 결손과 내부증폭을 재측정한다. 안정성 함수 $R(z_E,z_I)$, 강경직 감쇠, 비정규 transient와 dense 내부를 따로 평가한다.
- 선형 stage $W_i k_i=b_i(k_{<i})$에서 $r_i=b_i-W_i\tilde k_i$를 원 좌표로 다시 구한다. 동일 고정 $W_i$와 미분가능한 우변에서 참값−계산값은 1차로 $W_i\delta k_i=r_i+\sum_{j<i} B_{ij}\delta k_j$이다. $B_{ij}=\partial b_i/\partial k_j$다. $W$도 변하면 $-(\delta W_i)\tilde k_i$ 항을 포함한다. 전체 블록 선형화 $L$에 $L^T z=\nabla_k g$를 풀어 $\sum_i z_i^T r_i$와 실제 목표 오차를 비교한다. 나머지항과 resolvent bound 없이 이를 증명서로 쓰지 않는다. 성분별 분모 $|b|+|W||k|$의 0·subnormal·overflow와 대수 제약도 별도 보존한다.
- G1 restart와 exact_exit를 G3/FrgCurrentW에 연결한 이번 결과를 확장한다. G3의 나머지 84개, G1 전체 정책, A1·A2, ROS-IMEX, FrgImexPencilTx 81개는 각각 소비자를 구현·검증하거나 불가 근거를 남긴다. W·pencil, transpose와 전처리기의 의미가 달라지면 별도 후보 ID를 부여한다. 같은 method의 projection off, degree 1, PC off, restart reset, exact exit off와 현재 default, 보호 기준을 고정한다.

## M30–M40 선택과 하네스의 공진화

1. 모든 유한 질문에 대해 expected manifest를 먼저 쓴다. 제약으로 탈락하면 최소 반례나 타입 증명을 남긴다. 나머지는 입력 동일성을 확인한 native smoke → 정상·경계·강경직·비정규·진동 → 정확도·출력·안전 → 비용 순서로 실행한다. 원시 수 = 기각 + 미연결 + 성공 + 수치 실패 + 실행 실패 + 미실행을 보존한다. 미실행이나 미분류가 남으면 전수 최적이라고 표현하지 않는다. timeout은 사전 설정하고 마지막 완료 ID에서 재개한다.
2. 탐색 분할에서만 search.select를 호출한다. 소예산 6에서는 DDD/RRR/AAA를 고정하고 혼합 최선 대표 및 다양성 순으로 채운다. 부족한 예산을 선언하고 순위는 실행 순서에만 사용한다. 새 분할·기준해·solver에서 이 규칙의 regret와 탈락율을 별도로 반증한다. 동일 사례를 보고 다시 선정한 결과는 개발 근거다.
3. k개 모듈을 묶어 통과시키려면 동일 입력에서 부모, 단독, 각 제거, 합성, 필요한 저차 조합을 함께 실행한다. 양의 비용 C에서 두 모듈 상호작용은 $\log(C_{AB}C_0/(C_A C_B))$로 보고한다. 계측 카운터가 0이면 그 모듈 성과를 주장하지 않는다. 연산 감소를 시간 감소로 환산하지 않는다.
4. error, peak, constraint, 실패율을 먼저 제한한다. match_curves로 같은 오차에 실측된 쌍만 결합하고 미매칭·실패는 유지한다. 최악 구간, paired block 분포, 재현성, 초기화·JVP·PC·메모리·dense·event·interop·저장량별 Pareto를 제시한다. 기준해 불확실성과 CPU drift를 포함한다. G0에서는 원 정본의 개별 요건과 집계 규칙을 그대로 사용한다.
5. solver mutation과 평가기 변경을 다른 commit으로 관리한다. 기존·신규 평가기 × 보호·변형 solver 네 셀을 교차 재생한다. 거짓 양성/음성, calibration, 예측 이득과 실측 이득, 대조군 누락, ID 충돌·변조를 점검한다. 과거 반례를 회귀로 추가하고 평가기 개선만으로 오른 점수는 solver 이득에서 제외한다. 선택기·오라클·분모 변경은 새 세대로 기록한다. 확인 데이터로 mutation, threshold, prior를 학습하지 않는다.
6. 각 노드에서 재현·독립 반증·수정 ≤3회 후 검토를 요청한다. 미달 시 원인별 후속 가설과 불확실성을 보고하고 HOLD한다. M40을 통과해도 전체 DAG와 별도 승인 전에는 production 채택 권한이 없다.
