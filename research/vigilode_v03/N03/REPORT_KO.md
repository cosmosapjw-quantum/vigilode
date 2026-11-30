# V03-N03 연구 결과

## 판정

V03-N03은 **completed / qualified_limited**로 종료한다. True stage residual에서 순차 stage 반경과 main·embedded·dense contamination을 계산하는 하위 opt-in API를 구현했다. 현재 승인 범위는 선언한 autonomous affine 모델과 스칼라 quadratic 모델, exact represented binary64 입력, 같은 frozen weighted-infinity metric, 실제 shift에서 유효한 inverse-gain leaf다. 원본 유리수 예제와 binary64 예제를 구분해 계산했다.

이 결과는 동일 시작점과 동일 numerical method의 **exact same-row stage contamination**에 대한 것이다. 실제 반올림된 endpoint의 별도 출력 조립 오차, main LTE, 전역 궤적 오차, 일반 callback의 동일성, adaptive branch 보존과 성능 향상은 이 노드의 완료 주장에 포함되지 않는다. 다음 실행은 고정 DAG의 **V03-N04 — Endpoint-dependent WRMS와 full attempt guard**다.

소스 base는 231bfbb9d2c2ad00dc3ea7d53c30b568db4aab81이다. 게시 commit과 원격 readback은 PUBLICATION_RECEIPT.json, 실제 수용 기준은 NODE_CLOSEOUT.json, 모든 원자료 identity는 SOURCE_IDENTITIES.json 및 ARTIFACT_MANIFEST.json을 따른다. 최초 계획 view와 과거 근거는 수정하지 않았다.

## 1. 실제 유도한 명제

같은 \(t,y_0,h>0\), frozen \(L\), target \(D=M-h\gamma L\), tableau와 계산 stage \(\widehat k_i\)를 고정한다. \(r_i=\mathrm{rhs}_i(\widehat k)-D\widehat k_i\), \(d_i=k_i-\widehat k_i\)이며 \(k_i\)는 상태 증분 단위를 갖는다. True residual의 부호는 RHS−LHS다.

\[
Dd_i=r_i+\sum_{j<i}h(\alpha_{ij}\overline J_i+\Gamma_{ij}L)d_j,
\qquad
\overline J_i=\int_0^1 f_y(t_i,\widehat Y_i+
u(Y_i-\widehat Y_i))\,du .
\]

앞 stage에서 이미 얻은 \(a_j\)로

\[
R_i=\sum_{j<i}|\alpha_{ij}|a_j,\qquad
Q_i=\{z:\|z-\widehat Y_i\|_X\le R_i\}
\]

를 먼저 구성한다. \(Q_i\) 전체에서 미분 상계를 얻은 뒤

\[
\beta_{ij}\ge \sup_{z\in Q_i}
\|h(\alpha_{ij}f_y(t_i,z)+\Gamma_{ij}L)\|_{X\to E},
\qquad
a_i=\kappa\left(\eta_i+\sum_{j<i}\beta_{ij}a_j\right)
\]

를 계산한다. \(\eta_i\ge\|r_i\|_E\), \(\kappa\ge\|D^{-1}\|_{E\to X}\)이면 \(\|d_i\|_X\le a_i\)다. 현재 \(Q_i\)가 \(a_i\)를 사용하지 않으므로 순환 의존성이나 추가 contraction 조건이 필요 없다. \(D^{-1}\)와 coupling matrix들의 교환도 가정하지 않는다. 정리의 일반 두 공간 norm과 구현의 matched metric 지원 범위는 구별했다. 전체 전제·귀납 증명·단위·실제 코드 식은 [THEORY.md](THEORY.md)에 있다.

Affine \(f(y)=Jy+c\)에서는 \(\|h(\alpha J+\Gamma L)\|\)를 결합한 뒤 norm을 계산해 cancellation을 보존한다. 비교 대상 \(h(|\alpha|\|J\|+|\Gamma|\|L\|)\)도 유효하지만 더 넓다. Quadratic \(f(y)=ay^2+by+c\)는 tube 전체에서 \(2ay+b\)를 interval 평가한다. 비선형 모델의 computed-point Jacobian만으로 인증하는 경로는 제공하지 않는다.

입력으로 받은 \(\widehat k\)가 represented real일 때 \(\widehat Y_i\)의 **정확한 합**을 interval로 다시 구성하고 그 interval을 \(R_i\)만큼 확장한다. Rounded center만 쓰지 않는다. N02의 원래 current-input GainEvidence를 보존하고, 그 point RHS와 analytic RHS interval 사이 차이를 residual enclosure에 한 번 합성한다.

## 2. 세 readout의 의미

\[
B_C=\sum_i |C_i|a_i
\]

에서 main은 실제 \(b\), embedded는 이미 difference row인 실제 \(btilde\)다. 추가 \(h\)를 곱하거나 \(b-btilde\)로 다시 차분하지 않는다. Dense output은 현재 소스의

\[
C_i(\theta)=\theta b_i+\theta(1-\theta)
\{d_{0i}+\theta(d_{1i}+\theta d_{2i})\}
\]

를 사용한다. 선언한 closed interval \(\Theta\subseteq[0,1]\) 전체에서 \(C_i\)를 interval 평가한다. 다른 \(\theta\) domain으로의 사용은 오류를 반환한다. Point oracle 비교와 domain-wide interval 논증은 별개 근거다.

현재 세 output 모두 **같은 row로 정확하게 조립한 \(C(k-\widehat k)\)**의 상계다. Stored rounded endpoint나 dense evaluation에는 직접 조립 오차가 추가될 수 있으므로 N04가 실제 endpoint에 연결할 때 그 항의 owner와 enclosure를 별도로 확인해야 한다. 이를 embedded LTE나 exact ODE-flow error로 읽으면 안 된다.

## 3. 계산 결과와 의미

실제 8-stage binary64 tableau를 Rust에서 추출했다. 해당 arrays를 exact rational로 해석한 16×16 block system을 Python Fraction Gauss solve로 독립 계산했고, residual은 original stage formula에서 별도로 다시 구성했다. \(L\ne J\), 비가환 \(J,L\) 및 비가환 coupling blocks를 포함한다. 별도 검토자는 다른 2-state/3-stage 문제를 unequal norms로 6×6 exact solve했다.

다음 표의 값은 EXACT_RESULTS.json의 exact 값에서 반올림한 보고용 숫자다. Rigorous machine witness는 원본 rational/upper_f64와 실제 Rust interval 결과를 따른다.

| 경우 | \(\kappa\) | 실제 main contamination | Direct-block bound | Triangle bound |
|---|---:|---:|---:|---:|
| affine, \(h=1/2\) | 0.715789 | 0.139333 | 20.352459 | 96.064738 |
| affine, \(h=1/4\) | 0.715789 | 0.079250 | 3.678778 | 10.798544 |
| affine, \(h=1/8\) | 0.715789 | 0.041096 | 1.116761 | 2.227832 |
| conditioning, \(D=\operatorname{diag}(1,1)\) | 1 | 0.110514 | 7.945100 | 29.013942 |
| conditioning, \(D=\operatorname{diag}(1/16,1)\) | 16 | 4.995344 | 456521.783159 | 20734221.736148 |
| original rational quadratic | 0.5 | 0.0000903455 | 0.0041869784 | 0.0046796975 |

\(h=1/4\) affine 사례에서 direct block은 triangle 대비 약 2.94배 좁지만 실제 오차보다 약 46.4배 크다. \(\kappa=16\) 사례에서는 direct bound도 실제 오차보다 약 9.14만 배 크다. 따라서 **유효한 enclosure 확보**와 **실제 guard에 유용할 정도의 폭**을 구분한다. 이 결과로 효율성이나 acceptance 보존을 선언하지 않는다.

이 \(h\)-축은 represented \(D,L\)을 고정하여 \(M=D+h\gamma L\)가 함께 바뀌는 대수적 민감도 검사다. 하나의 고정 physical IVP에 대한 step refinement 또는 수렴차수 실험이 아니다. Candidate perturbation을 포함한 여덟 finite cases의 입력과 결과는 [EXACT_RESULTS.json](EXACT_RESULTS.json), 요약은 [RESULTS_SUMMARY.json](RESULTS_SUMMARY.json)에 있다.

첨부의 원래 rational quadratic 예제에서

\[
a_1=\frac1{360},
\quad
|\Delta y_{\rm main}|=\frac{367103311}{4063327027200},
\quad
|\Delta e_{\rm embedded}|=\frac{12801860431}{2708884684800}.
\]

Direct embedded bound는 약 0.0047496240, 실제 embedded contamination은 약 0.0047258787이다. 원본 rational 입력과 각각을 binary64로 반올림한 입력의 수학적 값은 다르며, Rust는 후자를 검사한다. 원본 \(a_1=1/360\)을 Rust float 값의 exact equality로 주장하지 않는다. Independent exact 계산과 Wolfram Language가 원본 분수를 재확인했다.

## 4. 실제 검증과 한 번의 수정

| 근거 | 실제 결과 | 주장 범위 |
|---|---|---|
| Parent exact Fraction oracle | 8 cases, 190 assertions, exit 0 | Actual tableau의 exact finite stage/readout 비교 |
| 독립 SymPy 계산 | 27 assertions, exit 0 | 다른 비가환 block 문제와 원본 nonlinear fixture, matrix-order mutant |
| Wolfram exact 계산 | 정상 결과 | 원본 rational stage·main·embedded 및 extra-h 반례 |
| 최종 N03 Rust | 14 passed, 0 failed, exit 0 | 최종 고정 소스의 positive/negative contracts |
| N02 회귀 | 14 passed, 0 failed, exit 0 | 이번 read-only getters/export 변경 이후 실행; 관련 소스가 같은 최종 단계에서 재사용 |
| 독립 R6/C9 | 한 번의 pass와 N03-R1 targeted closure | 수학 전제 및 실제 source/oracle mapping |

최종 N03 실행은 Rust/Cargo 1.94.1, build 51.258초, test suite 0.02061초였다. Build는 별도 600초·2 jobs 한도다. Runtime은 1 thread, address space 512 MiB, suite timeout 30초, CPU 300초 한도를 적용했다. 입력 hash는 실행 전후 일치했다. 시간은 이 작은 검증 suite의 기록이며 solver benchmark가 아니다. [최종 실행](implementation_evidence/attempt03_final/EXECUTION.json), [실제 stdout](implementation_evidence/attempt03_final/frg_stage_enclosure.stdout), [독립 검토](REVIEW.md)를 함께 읽는다.

**N03-R1은 실제로 재현한 구현 오류였다.** Core upward primitive가 finite nearest result를 검사한 뒤 next_up을 적용하면서 \(MAX+1\)을 Ok(infinity)로 반환할 수 있었다. Exact stage radii가 (1,1)이고 main row가 (MAX,1)인 유효한 2-stage fixture에서 성공한 output bound가 infinity임을 관측했다. 수정 전 focused test는 exit 101로 실패했다. N03의 scalar add/mul/div 결과와 최종 readout 합에 finite/nonnegative 검사를 넣어 ArithmeticOverflow로 반환하도록 고쳤다. Core 구현은 바꾸지 않았다. Red source·stdout·stderr·execution을 [attempt02_red](implementation_evidence/attempt02_red/)에 보존했고, 수정 후 추가된 제14 테스트가 통과했다. 기존 13 tests의 성공만으로 이 경계를 놓칠 수 있었다는 실패도 기록에 남긴다.

## 5. 실제 구현과 비용

신규 파일은 frg_stage_enclosure.rs와 해당 integration test다. 기존 파일에는 AttemptContext의 다섯 read-only getter와 module export만 추가했다. Native sequential/integrate/controller 알고리즘은 이번 N03에서 변경하지 않았다. Fixed storage 용량은 state 8, stage 8이며 실제 검증 dimension은 1과 2다. 이 capacity가 임의 n≤8 inverse-gain 인증을 뜻하지 않는다. 각 current N02 provider가 gain을 반환해야 하며, 스칼라만 별도 outward reciprocal leaf를 사용한다. 미지원 gain과 norm transport는 명시적으로 unavailable이다.

Actual 8-stage, 2-state affine direct pass에서 기록한 추가 작업은 다음과 같다.

| 항목 | 횟수 |
|---|---:|
| Analytic RHS interval evaluation | 8 |
| Tube derivative interval evaluation | 8 |
| Frozen \(L\) application | 7 |
| Current target witness invocation | 8 |
| \(\beta_{ij}\) blocks | 28 |
| Nonnegative bound operations | 248 |
| 기존 witness가 보고한 verification FLOPs | 128 |

각 main/embedded readout은 추가 bound operations 16회다. Dense readout은 bound operations 16회와 coefficient interval operations 72회를 기록한다. 이 분류는 전체 CPU FLOP count가 아니다. Missing tube에서도 첫 실패 stage와 이미 수행한 work를 보존한다. Fixture setup 이후 측정한 enclosure/readout 경로의 heap allocation은 각각 0회였으며, 전체 solver의 zero allocation이나 속도 향상을 뜻하지 않는다. [WORK_RECEIPT.json](WORK_RECEIPT.json)에 원자료와 범위를 연결했다.

## 6. 근거 상태와 제한

- **derived:** 고정 attempt의 비순환 tube induction, affine combined-block norm, quadratic tube derivative, scalar inverse leaf, 세 readout 부등식.
- **literature-supported:** K-stage와 dense convention, linear special-case의 internal residual propagation.
- **numerically checked:** finite exact rational block/비선형 예제, 실제 binary64 입력과 원본 rational 입력의 구분.
- **implementation-verified:** 선택한 analytic class와 원래 witness를 결합한 finite runtime contracts 및 명시적 failure semantics.
- **unresolved / unavailable:** 일반 callback의 analytic model 동일성, 임의 고차원 inverse gain, 서로 다른 metric transport, uncertain target assembly, 실제 rounded output의 별도 defect, global-flow·LTE·adaptive equivalence·speedup.

문헌의 범위는 [LITERATURE_CHECK.json](LITERATURE_CHECK.json)에 고정했다. [Steinebach 2023](https://link.springer.com/article/10.1007/s10543-023-00967-x)의 식 (1.2)–(1.3), (3.1)–(3.6)은 K/readout/dense convention을 뒷받침한다. [Savcenco 2007](https://ir.cwi.nl/pub/12286/12286D.pdf) §5.1은 linear nonautonomous 식에서 내부 residual 전파를 보인다. 해당 residual 정규화와 dense \(\theta\) convention은 이 저장소와 같다고 가정하지 않았다. 이번 nonlinear tube 정리는 첨부 V1/Proposition S와 직접 유도의 근거로 남기며, 위 문헌에서 그대로 가져온 정리라고 표시하지 않는다.

## 7. 다음 단계: V03-N04

N03의 세 출력 포트는 STAGE_RADII.json, OUTPUT_CONTAMINATION.json, WORK_RECEIPT.json이다. N04에서는 실제 endpoint \(y_1\), tolerances, scale 정의와 N03의 frozen metric을 먼저 대응하고, 직접 output assembly defect가 필요하면 같은 오차를 중복 계산하지 않도록 owner를 명확히 한다.

Positive scale이고 \(\kappa_s<1\)인 범위에서 예정된 식은

\[
B_{\rm guard}=\frac{\rho+\kappa_s\widehat\epsilon}{1-\kappa_s}
\]

이다. \(\rho\)는 embedded contamination을 실제 scale로 옮긴 상계이고, \(\kappa_s\)는 main endpoint contamination이 scale에 만드는 상대 변동을 제어해야 한다. 값의 정확한 정의와 outward implementation은 N04에서 actual norms.rs/driver를 기준으로 확인한다. 이 식을 구현·검증했다는 주장은 아직 없다.

N04의 완료 조건은 다음 세 묶음이다.

1. Actual WRMS predicate의 threshold equality, strict 양쪽, nextafter 인접 값, interval overlap을 판별한다. Overlap 또는 \(\kappa_s\ge1\)에서 임의로 branch를 확정하지 않는다.
2. Zero scale에서 exact-zero/nonzero/NaN, finite-state와 report.accepted 및 clipping/priority를 실제 코드 의미에 맞춘다. 선택된 action의 모든 predicate를 포함한다.
3. 같은 \((t,y)\)라도 PI history가 다르면 다음 h가 달라지는 fixture와 rejected attempt replay를 만든다. Physical state rollback과 변경되는 history/proposed h/reuse/epoch/output cursor/route memory/work를 구분한다.

예정 산출물은 wrms_guard_interval, selected_branch, attempt_trace_receipt다. 자원 상한은 현재 N04 계약의 state dimension 8, trace당 attempts 32, trace pairs 8, guard fixtures 16, 1 thread·512 MiB·총 pilot CPU 300초다. N04는 이번에 실행하지 않았다. N05, N06, N12도 의존성상 ready지만 자동 실행하지 않는다. 고정 14개 graph, RC2 release와 original spatial failures/G0 thresholds는 유지한다.
