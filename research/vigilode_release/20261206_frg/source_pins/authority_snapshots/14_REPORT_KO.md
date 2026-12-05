# V03-N02 — attempt·witness·true-target residual 실행 보고

## 판정

V03-N02를 **qualified_limited**로 완료했다. 한 forward attempt의 target, tableau, norm, epoch, arithmetic semantics와 현재 RHS/candidate를 결합하는 계약을 구현했고, exact assertion 20개, 신규 Rust 계약 테스트 14개, 기존 public-facade 회귀 3개가 각각 기록된 범위에서 통과했다. 독립 R6/C9 검토에는 열린 scoped blocker가 없다. Generic native callback의 certified residual과 inverse gain은 필요한 leaf가 없어 unavailable에 남는다. [판정](NODE_CLOSEOUT.json), [검증 요약](VALIDATION_SUMMARY.json), [검토](REVIEW.md)

기준 commit은 `35650deae0fa6bcfcfec65e3931214e5dcbb5e98`이다. 실제 변경은 integrator의 소스 3개와 테스트 1개다. 고정 N01–N14 계획, RC2, 원래 spatial failure와 G0 판정, N01 증거와 legacy ledger는 보존했다. [SOURCE_IDENTITIES.json](SOURCE_IDENTITIES.json)은 변경·의존 소스 13개 및 보호 파일 9개의 identity를 기록한다. 파일 hash는 callback의 수학적 대응을 증명하지 않는다.

## 수학적 결과

고정된 `t,y0,h>0,khat`와 K-tableau에서 state space를 \(X\), equation space를 \(E\)라 하자. \(M:X\to E\), \(L:X\to E/\mathrm{time}\), \(f\in E/\mathrm{time}\), \(f_t\in E/\mathrm{time}^2\), \(\widehat k_i\in X\)로 두면

\[
D=M-h\gamma L,\qquad
b_i=h f_i+h^2g_i f_t+h\sum_{j<i}\Gamma_{ij}L\widehat k_j,\qquad
r_i=b_i-D\widehat k_i
\]

이다. residual 부호는 **RHS−LHS**이며 K output readout에 추가 \(h\)를 붙이지 않는다. target−used 차이를 \(\delta\)로 정의해 같은 frozen candidate에 대입하면

\[
\boxed{
r_i^T=r_i^U+h\,\delta f_i+h^2g_i\,\delta f_t
+h\sum_{j<i}\Gamma_{ij}\delta L\,\widehat k_j
+h\gamma\,\delta L\,\widehat k_i-\delta M\,\widehat k_i
}
\]

를 얻는다. 이 항등식에는 \(M,D\)의 invertibility가 필요 없다. Correction \(d=D^{-1}r\)와 inverse gain에는 **현재 \(h\gamma\)에서 \(D\)가 비특이**여야 한다. Polynomial pencil regularity만으로 실제 shift의 invertibility가 보장되지는 않는다. [정의·유도·단위](THEORY.md)

구현은 실제 sequential 소비 규칙대로 strict-lower에 저장된 \(\Gamma_{ij}\), diagonal에 scalar \(\gamma\), upper에 0을 사용하고 시간미분에는 별도 `gamma_rows`를 쓴다. 반올림된 raw tableau의 diagonal/upper leakage를 지우거나 exact triangularity를 요구하지 않았다. [context 계약](ATTEMPT_CONTEXT.json), [검토](REVIEW.md)

독립 rational fixture는 \(\det M_T=0\)이지만

\[
D_T=\begin{pmatrix}19/8&13/48\\-1/32&1/4\end{pmatrix},
\qquad \det D_T=925/1536
\]

이며

\[
r_T=\begin{pmatrix}-2109/12320\\-229021/443520\end{pmatrix},
\quad
r_T-r_U=\begin{pmatrix}-24811/221760\\-3631/887040\end{pmatrix}.
\]

diagonal \(\delta L\) 누락 mutant는 \((-15/1232,-47/3080)^T\), mass 부호 반전 mutant는 \((-138/385,1/11)^T\)의 불일치를 보인다. Fraction, 독립 SymPy, Wolfram 결과가 일치했다. 합성 coefficient fixture는 이 대수식 검산용이며 완전한 Rosenbrock method나 order 시험이 아니다. [exact 원입력·결과](EXACT_RESULTS.json), [실행](EXACT_RUN.json), [독립 검산](independent_review/RUN.json), [Wolfram](WOLFRAM_EXACT.json)

일반 mass에는 represented target을 선택했다. 기존 `LinearTargetId::shifted`는 \(I-h\gamma J\)이며 임의 \(M-h\gamma L\)과 다르다. singular-\(M\) fixture에서는 \(M^{-1}\) normalization을 사용할 수 없으므로 이 구분이 실질적이다. 일반 singular DAE flow·consistency·convergence 지원을 주장하지 않는다.

## norm과 신뢰 경계

서로 다른 frozen scale \(S_X,S_E\)에서는

\[
\kappa_{E\to X}=\|S_X^{-1}D^{-1}S_E\|_\infty,\qquad
\|S_X^{-1}d\|_\infty\le
\kappa_{E\to X}\|S_E^{-1}r\|_\infty
\]

가 필요하다. Exact fixture의 \(S_X=\mathrm{diag}(2,3)\),
\(S_E=\mathrm{diag}(5,7)\)에서는 \(\kappa=8592/925\)이며 양쪽에 state metric만 사용한 \(736/185\)와 다르다. WRMS-to-WRMS의 induced norm도 이 infinity gain과 자동으로 같아지지 않는다. [이론](THEORY.md), [exact 결과](EXACT_RESULTS.json)

N02는 일반 norm transport를 구현하지 않았다. 기존 correction evidence는 원래 target/state metric·assembly·arithmetic 계약 안에서 보존한다. `inverse_gain_inf()`는 equation metric과 witness state metric이 일치할 때만 기존 infinity gain을 노출하고, 다르면 `NormTransportUnavailable`이다. N03에서 \(a_i=\kappa(\eta_i+\cdots)\)의 \(\eta_i\)를 residual norm으로 쓸 때 기존 forward correction bound를 그 자리에 다시 넣어서는 안 된다.

| 경로 | 제공 상태 | 남은 조건 |
|---|---|---|
| complete target와 현재 RHS/candidate가 일치하는 represented witness | 기존 `GainEvidence`의 Verified/Estimated/Unavailable 보존 | 원래 arithmetic·assembly·domain |
| point discrepancy 5개 항 | Estimated | `PointDefectEnclosure` 없음 |
| native observer | 실제 RHS/candidate/scale/report/work | `NativeTargetUnbound`, `NativeResidualVectorUnavailable` |
| point callback 인증 요청 | `ArithmeticUnverified` | point 계산을 Verified로 승격하지 않음 |
| distinct metric의 inverse gain | `NormTransportUnavailable` | 증명된 transport 필요 |
| stale identity·assembly·structure, 음수·NaN·overflow | 구체적 error/unavailable | 유한 성공값으로 clamp하지 않음 |

세 출력 port는 [ATTEMPT_CONTEXT.json](ATTEMPT_CONTEXT.json),
[TARGET_STAGE_RESIDUAL.json](TARGET_STAGE_RESIDUAL.json),
[WITNESS_STATUS.json](WITNESS_STATUS.json)에 있다. Node 완료는 blanket Verified flag가 아니다.

## 실제 구현

| 파일 | 역할 |
|---|---|
| `crates/rodas5p-integrators/src/frg_attempt.rs` | borrowed context와 current-input witness, sign adapter, 5개 defect port, local owner token, fixed-storage observer |
| `crates/rodas5p-integrators/src/sequential.rs` | 실제 stage solve의 opt-in observer 연결 및 `finish_step` 이후 기록·실패 work 보존 |
| `crates/rodas5p-integrators/src/lib.rs` | additive lower-level entrypoint 공개 |
| `crates/rodas5p-integrators/tests/frg_attempt_contract.rs` | exact oracle·negative contract·live consumer·failure accounting·allocation 비교 |

`certify_stage`는 complete target equality를 확인한 뒤 기존 `ResidualGainWitness::certify`를 **현재 RHS/candidate로 다시 호출**한다. 반환 `StageWitness`는 context와 두 현재 입력을 borrow하고 원래 evidence를 보존한다. 기존 core comparator가 빠뜨린 assembly uncertainty와 declared structure 비교는 N02 adapter에서 추가했다. Legacy core나 다른 caller의 전역 수정은 아니다. [review finding·해결](REVIEW.md)

`DefectOwner`는 같은 token의 두 번째 injection을 거부한다. Caller가 `(run,attempt,stage,target)`마다 한 token을 등록한다는 전제이며 전역 중복 방지 장치가 아니다. Sign adapter는 LHS−RHS의 명시적 negation만 수행하고 raw-U/projected 좌표 lift나 \(h\gamma\) normalization을 자동 수행하지 않는다. [target 계약](TARGET_STAGE_RESIDUAL.json)

새 entrypoint는 `sequential_matrix_free_step_with_inner_forcing_and_frg_observer`이고 기존 entrypoint는 observer 없이 같은 수치 경로를 사용한다. 실제 stage RHS/candidate와 iteration scale, report를 수집하지만 native callback과 외부 target의 동등성을 인증하지 않는다. Adaptive/public FRG endpoint는 추가하지 않았으며 해당 연결은 N11 범위다. [closeout](NODE_CLOSEOUT.json)

## 검증 결과와 provenance

| 실행 | 결과 | 원자료 |
|---|---|---|
| Python 3.12.3 Fraction | 20 exact assertions, exit 0 | [EXACT_RUN.json](EXACT_RUN.json) |
| 독립 Python 3.12.14 / SymPy 1.14.0 | symbolic identity와 rational solve 일치, exit 0 | [RUN.json](independent_review/RUN.json) |
| Wolfram exact | residual·determinant·gain·mutant 일치, `isError=false` | [WOLFRAM_EXACT.json](WOLFRAM_EXACT.json) |
| Rust attempt02 | 14 passed, 0 failed/ignored/filtered; input hashes unchanged | [EXECUTION.json](implementation_evidence/attempt02/EXECUTION.json) |
| 기존 public-facade 회귀 | 3 passed, 0 failed/ignored/filtered; input hashes unchanged | [EXECUTION.json](evidence/public_regression/EXECUTION.json) |
| 독립 R6/C9 | 열린 scoped blocker 없음 | [REVIEW.md](REVIEW.md) |

실제 toolchain은 Rust/Cargo **1.94.1**이다. Offline vendor와 `--frozen --profile measurement -j 2 --no-run --message-format=json`으로 build를 분리했다. Attempt02 build는 69.870844초, test process는 0.004864초였고 public regression은 각각 86.891870초, 0.005679초였다. 이는 실행 provenance이며 speedup 측정이 아니다.

Test binary에는 thread 1, address-space 512 MiB, CPU 300초, suite wall timeout 30초를 적용했다. Build는 별도 600초·2 jobs 예산이며 512 MiB 한계를 build에도 적용했다고 주장하지 않는다. 신규 suite는 14개 test function, numerical operator data set 4개이며 \(n\le8\) 허용 범위에서 \(n=1,2\)를 실제 사용했다. Exact의 5개 fixture family는 같은 residual/mass/sign/norm/assembly 계약의 교차검산이다. Wolfram service 자원은 이 host limit으로 측정하지 않았다. [실행 규약](implementation_evidence/RUN_CONTRACT.json), [재현 명령](REPRODUCE.md)

Native fixture에서는 baseline/observer의 state, stages, error vector와 WorkCounters가 일치했다. RHS 8회, \(f_t\) 1회, JVP 36회, linear solve 8회와 record 8개가 관찰되었다. 실패 callback도 실패한 호출을 포함해 RHS 2회, \(f_t\) 1회, JVP 4회, linear solve 1회를 보존했다. 신규 algebra·verified witness 경로 allocation은 0, native baseline/observer는 각각 366회로 **추가 allocation 0**이었다. 전체 solver가 allocation-free라는 주장은 아니다. [실제 stdout](implementation_evidence/attempt02/test.stdout)

최초 attempt01은 assertion 14개가 통과했어도 build 중 input 변경으로 `inputs_unchanged=false`, status `FAIL`이므로 비권위적 기록으로 보존한다. 다섯 번째 redundant operator fixture를 기존 scalar fixture로 대체해 cap 4를 지켰고, worktree 밖 cwd의 잘못된 version query를 수정했다. 고정 source의 attempt02가 최종 근거다. 이는 수학·solver failure가 아닌 실행 identity/metadata 실패다. [attempt01](implementation_evidence/attempt01/EXECUTION.json), [수정 사유](implementation_evidence/PREPILOT_REPAIR.md)

별도의 TDD red 실행이나 Rust mutant binary, 전체 historical suite, benchmark, order/convergence campaign, 일반 DAE 검증, G0 재자격 심사는 수행하지 않았다. 잘못된 부호·항 누락은 exact mutant와 negative assertion으로 판별했다.

## 근거 재사용과 다음 단계

N01의 representation/callback 근거와 고정 baseline을 재사용했다. 필요한 convention은 Steinebach의 Rosenbrock mass-stage 식, LAPACK Working Note 165의 residual arithmetic/scaled-norm 조건, LAPACK Users Guide의 backward/forward error 구분으로 확인했다. 이 문헌이 프로젝트의 rigorous witness를 대신하지 않으며 Steinebach 원고의 review-pending 상태를 출판 완료로 취급하지 않는다. URL과 locator는 [LITERATURE_CHECK.json](LITERATURE_CHECK.json)에 있다. 실제 R1–R10/C1–C10 수행·재사용·미실행 구분은 [EXECUTION_RECORD.json](EXECUTION_RECORD.json)에 기록했다. Publication과 remote readback은 별도 delivery 단계다.

다음은 [V03-N03 — V1 순차 stage enclosure와 main·embedded·dense 출력](../../../docs/ssot/vigilode-v0.3-frg-20261130/nodes/V03-N03.md)이며 **이번에 실행하지 않았다**. 먼저 small affine/linear 또는 analytic derivative bound가 있는 polynomial class에서 실제 residual, 올바른 norm의 inverse gain, tube 전역 derivative leaf를 확보해야 한다. 앞 stage 반경에만 의존하는 \(Q_i\)와 \(R_i=\sum_{j<i}|\alpha_{ij}|a_j\)를 순서대로 구성하고, 누락 leaf와 최초 stage index를 보존한다.

그다음 actual main, embedded difference, dense row와 dense parameter domain을 각각 사용해 output contamination을 계산한다. 추가 \(h\), 잘못된 \(\widetilde b\), missing tube, NaN/overflow와 domain mismatch를 판별해야 한다. Main local truncation error와 embedded contamination은 다르다. N02의 세 port 준비는 dependency 준비이며, N03 certified capability의 자동 활성화가 아니다.
