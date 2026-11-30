# VigilODE V03-N01 — 실제 코드와 FRG 의미 접합

작성일: 2026-11-30 Asia/Seoul. 기준 commit: `6e4d94d1d5d004fb4707bcf715997e7305cf3a3b`.

## 판정과 근거

N01의 과학적 판정은 **qualified_limited**다. 실제 소스에서 K/raw-U stage, main·embedded·dense readout, residual의 부호·정규화를 연결했고, 7개 exact fixture 계열의 70개 assertion과 실제 Rust의 7개 test function이 통과했다. 현재 publication 상태는 [NODE_CLOSEOUT.json](NODE_CLOSEOUT.json), 단계별 실행 상태는 [EXECUTION_RECORD.json](EXECUTION_RECORD.json), 원격 readback은 완료 시 생성되는 `PUBLICATION_RECEIPT.json`을 따른다. 연구 결과와 게시 완료를 같은 상태로 취급하지 않는다.

이번 노드가 구현한 것은 검산 스크립트, native characterization 테스트, 제한된 실행 runner와 실행 기록이다. 새 FRG production API, 수렴 차수, 성능 향상 또는 새로운 general-mass raw-U 지원은 이번 결과에 포함되지 않는다. 원래 14개 DAG 노드와 280개 계획 단계는 고정한 채 실제 실행 상태를 별도 record로 관리한다.

## 1. 출발점과 source 접합

FRG 첨부의 source commit `933922495045796c99c530b0f1f1efd8fec83ed0`, RC2 commit `efcad405a62f8cdd6b4ca8afb84e2f3ea296cf76`, 현재 실행 기준 commit을 file/blob/SHA-256으로 연결했다. 기존 핵심 13개 파일의 byte identity를 재사용하고, facade에서 실제 호출되는 `solve`, `fd`, native problem wrapper, raw-U·dense driver, facade `switching`을 따라 의미 의무를 보충했다. 전체 inventory는 **37개 항목: runtime source 28개와 fixture·test·build support 9개**다. 추가 facade 파일의 FRG 시점 source를 조회하지 않은 경우에는 `not_retrieved`로 남겼다. [SOURCE_BRIDGE.json](SOURCE_BRIDGE.json)

초기 runtime source 상한20을 넘어선 이유는 실제 caller→callee 경로에 초기 목록이 빠뜨린 9개 파일이 있었기 때문이다. N01의 허용된 동일 노드 입력 교정으로 상한30, 실제28을 기록했다. 새 연구 노드를 만들지 않았다. 같은 파일 bytes는 그 파일에 한정된 기존 검토를 재사용하는 근거이며, 전체 facade의 의미나 callback trace가 같다는 증거로 확대하지 않았다.

## 2. K와 raw-U의 실제 관계

같은 attempt의 \(h>0,t,y,M,L,f,f_t\), tableau와 callback domain을 고정한다. \(M\)은 attempt 동안 일정하며, \(L\)은 동결한 선형 연산자다. 좌표 대수에는 \(L=f_y\)가 필요하지 않지만, 두 native 경로를 비교할 때는 각각 얻은 \(L\)과 callback 함수가 같은 의미를 가져야 한다. 유일한 stage 해를 비교하려면 \(D=M-h\gamma L\)이 가역이어야 한다.

Raw tableau의 strict-lower 행렬을 \(A,C\)라고 하면

\[
B=\gamma^{-1}I-C,\qquad \Gamma=B^{-1},\qquad
U=\Gamma K,\qquad \alpha=A\Gamma,\qquad d=\Gamma\mathbf1.
\]

**좌표 변환에는 추가 \(h\)가 없다.** 두 stage 모두 상태 단위를 갖는다. Sequential K 식은

\[
(M-h\gamma L)K_i=h f_i+hL\sum_{j<i}\Gamma_{ij}K_j+h^2d_i f_t.
\]

이에 대응하는 일반 mass의 raw-U 식은

\[
\left(\frac{M}{h\gamma}-L\right)U_i
=f_i+\frac{M}{h}\sum_{j<i}C_{ij}U_j+h d_i f_t.
\]

일반 mass 식은 직접 유도하고 비가환 \(M,L\)의 유리수 fixture로 확인했다. 현재 native raw-U 경로의 지원은 \(M=I\)에 한정되며, 새 native 테스트도 비단위 mass 입력을 거부하는 기존 동작을 확인했다. 유도식과 지원 선언을 구별한다. [REPRESENTATION_BRIDGE.md](REPRESENTATION_BRIDGE.md)

| 실제 경로 | stage operator | 같은 후보 stage의 RHS−LHS residual |
|---|---|---|
| Sequential K | \(D=M-h\gamma L\) | \(r_K\) |
| Dense/band/client raw-U | \(G=I/(h\gamma)-L\) | \(r_K=h r_{U,G}\) |
| Matrix-free raw-U | \(D=I-h\gamma L\) | \(r_K=r_{U,D}/\gamma\) |

이는 같은 stage 후보, target과 tableau를 전제로 한 식이다. 서로 독립적으로 계산된 inexact stage를 비교하면 좌표·solve discrepancy가 추가로 필요하다. \([M]=E/X,[L]=E/(tX),[f]=E/t\)로 두면 \(K,U\)는 \(X\), \(r_K,r_{U,D}\)는 \(E\), \(r_{U,G}\)는 \(E/t\)이므로 정규화의 차원이 일치한다.

Main·이미 차분된 embedded row·dense row는 각각

\[
b_K=\Gamma^Tb_U,\qquad \widetilde b_K^T=e_s^T\Gamma,
\qquad D_{\rm dense}=H\Gamma
\]

로 연결된다. `btilde`를 다시 main row에서 빼서 error row를 만드는 것은 잘못이다. 상태 readout에 \(h\)를 추가하는 것도 잘못이며 explicit negative fixture가 이를 검출한다. 실제 dense 곡선은 일반적으로 \(\theta\)의 4차식이고, 물리 시간 미분에만 표현된 endpoint 간격 \(\Delta=t_{new}-t_{old}\)의 역수가 한 번 들어간다. Native 검증은 dense **값**을 다루었으며 native derivative enclosure를 새로 실행한 것은 아니다. [READOUT_MAP.json](READOUT_MAP.json)

F64 loader는 \(\Gamma\)의 역행렬과 readout 행들을 수치적으로 계산한다. 실제 triangular stage 사용법과 full floating matrix 사이에는 coefficient/assembly defect가 존재할 수 있다. 따라서 exact rational identity, \(10^{-12}\) scale 비교, rigorous enclosure를 구분했다. 후속 witness는 \(\Delta_B,\Delta_A,\Delta_b,\Delta_e,\Delta_H\)와 실제 평가 반올림 의미를 기록해야 한다.

## 3. Residual과 target defect

`vigilode-coupled/residual_first.rs`의 projected residual은 **LHS−RHS**다. FRG physical residual의 **RHS−LHS**와 부호가 반대이며, projection 밖의 성분도 별도다. \(W=\mathrm{diag}(2,3),Q=e_1,b=(2,3)^T,x=Qz\)에서 \(z=1\)이면 projected residual은 0이지만 full residual은 \((0,3)^T\)다. 부호만 고친다고 full-space witness가 생기지 않는다.

고정된 stage 후보에 대해 target−used 차이는

\[
r_i^{target}-r_i^{used}
=h\delta f_i-\delta M\widehat K_i
+h\delta L\sum_{j\le i}\Gamma_{ij}\widehat K_j
+h^2d_i\delta f_t.
\]

대각 \(\delta L\) 항과 \(-\delta M\) 항을 모두 보존했다. 서로 다른 state map \(P\)와 equation map \(\mathcal U\)의 connection은 유리수 fixture에서 \(-16/105\), 추가 physical readout은 \(1/105\)로 일치했다. 한 항에서만 \(\mathcal U\)를 \(P\)로 바꾸면 \(4/115\)의 오류가 난다. 모든 port를 일관되게 재정의하며 \(P=\mathcal U\)를 택하는 것 자체를 금지하는 주장은 하지 않는다. [TARGET_DEFECT_MAP.md](TARGET_DEFECT_MAP.md), [BRIDGE_COUNTEREXAMPLES.json](BRIDGE_COUNTEREXAMPLES.json)

## 4. Callback과 작업 기록

동일 affine 문제에서 K와 raw-U의 물리 출력은 허용 오차 안에서 일치했지만 setup 호출 순서는 각각 `f0 → ft → Jacobian`, `Jacobian → f0 → ft`였다. 두 \(h\) 모두 RHS 호출은 각각8회였고, Jacobian matvec은 K에서15회, raw-U에서0회였다. Raw-U 대수가 K의 coupling matvec을 없애므로 이는 표현 변환과 양립하는 차이다. Stateful callback이나 호출 번호에 따른 failure는 두 경로에 그대로 대입할 수 없다.

| 기록 | 보존할 의미 |
|---|---|
| native RHS/JVP/Jacobian counter | shape 검사를 지난 연산 시도; guard 때문에 사용자 callback 진입과 달라질 수 있음 |
| `ft_calls` | autonomous zero-return도 포함; 실제 사용자 partial_t 진입 수와 다름 |
| batch vector work | 예약한 벡터 수를 선계상할 수 있음; 완료 entry 수와 다름 |
| compressed `jvp_vectors` | 실제 진입한 색상 callback 수를 포함; `colors × builds`로 대체할 수 없음 |
| private guard units | Ok/Recoverable의 사적 budget 비용; complete public receipt로 사용할 수 없음 |
| switching accepted work | 폐기한 probe의 내부 acceptance도 포함; committed trajectory step 수와 다름 |
| switching segments | disposition order; 실제 실행 시간순을 의미하지 않음 |

Fatal 이후 callback 재진입 금지, accepted prefix 보존, 실패·rejection 비용의 비롤백을 선택한 기존 테스트로 확인했다. Recoverable RHS 이후 성공 fixture에서는 **RHS44회, attempts6, accepted5, rejected1**이 기록됐다. Compressed JVP fixture에서는 두 번째 entry에서 Recoverable, 다섯 번째에서 Fatal을 내고 실제 계수5를 확인했다.

전체 aggregate `Stats`에서 모든 per-attempt/per-kind 성공 entry/exit를 복원할 수는 없다. N02는 실제 존재하는 native receipt 또는 counter delta만 사용하고, 없는 정보는 reason을 가진 `Unavailable`로 남겨야 한다. Batch interruption, private guard 비용, switching 순서 등은 source inspection 근거이며 이번 fresh runtime coverage로 확대하지 않았다. [CALLBACK_WORK_CONTRACT.json](CALLBACK_WORK_CONTRACT.json), [CALLBACK_ACCOUNTING_RESULTS.json](CALLBACK_ACCOUNTING_RESULTS.json)

## 5. 실행과 실패 보존

| 검증 | 실제 결과 | 적용 범위 |
|---|---|---|
| Python/SymPy exact 검산 | 7계열, 70 assertions PASS | 명시된 유리수·exact-decimal fixture |
| 새 Rust characterization | 3 test functions PASS | actual tableau, 두 affine step, recoverable callback |
| 기존 테스트 선택 실행 | 4 test functions PASS | fatal/prefix, compressed JVP, incomplete RHS, sparse Jacobian |
| 입력 identity | before/after 동일 | 새 test, oracle, coefficient snapshot, Cargo lock/toolchain, runner와 선택 테스트 |

첫 Rust compile은 새 테스트가 RHS와 partial_t를 2인자 value-return closure로 작성해 `E0593`으로 실패했다. 실제 API의 `(t,y,out) -> CoreResult<()>`에 맞춰 테스트만 수정했고, 첫 실패의 source·stdout·stderr·manifest를 `evidence/attempt01_compile/`에 보존했다. 두 번째 실행은 다섯 명령 모두 exit0, 총7 passed/0 failed였다. 원래 solver source는 변경하지 않았다. [BRIDGE_TEST_RESULTS.json](BRIDGE_TEST_RESULTS.json), [RUNTIME_VALIDATION.json](RUNTIME_VALIDATION.json)

Wolfram 보조 계산의 첫 요청은 empty Sum의 scalar0에 대한 matrix product가 미평가되어 완료 근거로 채택하지 않았다. 첫 stage의 0-vector를 명시한 수정 요청에서 exact zero/True를 얻었다. 재현 가능한 주요 exact 근거는 저장한 Python 스크립트와 70개 결과다. Exa·Parallel·SciSpace는 원 논문과 upstream row correction 확인에 제한해 사용했다. 현재 coefficient snapshot은 upstream이 수정한 main/embedded row 형태를 이미 갖고 있었으므로 coefficient 변경은 하지 않았다. [LITERATURE_CHECK.json](LITERATURE_CHECK.json)

## 6. 유지되는 한계

기존 spatial failures는 C1 **1.7849483342823311**, C2 **1.489466984922203**, C7 **1.3328077123911466**, 기준1.9의 `FAIL_PRESERVED`다. C1은 static Helmholtz CG, C2/C7은 spatial operator RHS truncation 검증이며 이번 표현 접합이 이 실패를 해소하지 않는다. General production은 `HOLD`, 기존 G0는 `NOT_REQUALIFIED`다. 기존 RC2 semi-discrete endpoint 지원 범위와 release asset을 유지한다. [DELTA_VALIDATION.json](DELTA_VALIDATION.json)

## 7. 다음 단계 — V03-N02

다음 실행 대상은 기존 **V03-N02: Attempt·witness·true-target residual 계약**이다. N01의 4개 output port를 소비해 불변 `AttemptContext`와 typed residual/witness 경계를 additive opt-in으로 구현한다. 첫 consumer는 기존 K-stage inner-forcing/residual-accounting seam이다. 새 runtime API는 아직 `PROPOSED_NOT_IMPLEMENTED` 상태다. [SEMANTIC_SCOPE.json](SEMANTIC_SCOPE.json)

N02에서 먼저 고정할 입력은 source/epoch·stage/tableau identity, K/raw-U 좌표, \(D/G\) 정규화, residual 부호, state/equation metric, effective floating coefficients, target-used defect ownership, 실제 work receipt의 가용성이다. 기존 `GainEvidence`를 재사용하되 값이 유한하다는 이유만으로 verified 상태로 승격하지 않는다. Missing bound/domain/epoch는 구체적인 unavailable reason으로 남긴다.

N02의 판별 검증은 same-target exact residual, \(\delta M\)·대각 \(\delta L\) 항, wrong sign·stale epoch·operator·metric·tableau, 음수/nonfinite bound, identity-mass와 general-mass regular pencil의 구별이다. 원래 상한인 차원8, operator context4, fixture16, thread1, 메모리512MiB, fixture당30초, pilot CPU300초 안에서 시작한다. 선택된 다음 노드는 N02이며 이번 N01 실행에서 N02 구현을 진행하지 않는다.

N12도 N01 이후 dependency상 ready일 수 있으나 N02보다 먼저 실행하도록 우선순위를 바꾸지 않았다. frozen DAG는 그대로 두고 실행 overlay만 다음 포인터를 관리한다. 재현 명령은 [REPRODUCE.md](REPRODUCE.md)를 따른다.
