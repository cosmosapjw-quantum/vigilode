# VigilODE v0.3 연구계획서 — FRG에서 검증 가능한 적응형 계산으로

문서 버전 **1.0.0**, 기준일 **2026-11-30, Asia/Seoul**. 이 문서는 사용자가 요청한 차기 버전 연구계획의 규범 문서다. 개발선 이름을 **v0.3.0**으로 정한다. Cargo 버전 변경과 차기 release 발행은 후속 구현·자격 판정의 산출물이다. 현재 상태는 `PLAN_ADOPTED / NODE_EXECUTION_NOT_STARTED`다.

## 1. 목표와 성공의 의미

VigilODE의 차기 목표는 기존 semi-discrete endpoint 계산 위에 **동일한 방정식·단계·관측량을 가리키는 오차 계약**을 연결하고, 그 정보를 inner solve와 재사용 정책에 적용하여 실제 계산비용을 줄이는 것이다. 첨부 연구의 FRG는 **Filtered Relational Geometry**다. FRG의 관계·관측·표현 전환 구조를 단계 잔차, 주 출력과 embedded 출력, 실제 adaptive guard, 제한된 전역 관측량에 구체적으로 연결한다.

주 독자는 수치해석·계산물리 연구자와 Rust 구현자다. 연구 성공은 정리의 적용 조건을 실제 공급자와 소비자에 연결한 결과, 반례에 의해 한정된 지원 영역, 그리고 동일 정확도에서의 측정 결과로 판정한다. API나 문서의 수는 성과 지표로 쓰지 않는다.

차기 버전의 최소 제품 성과는 다음 세 가지다.

1. 동일 attempt의 true residual에서 main/embedded 오염 구간을 만들고 실제 WRMS guard까지 전달하는 opt-in 경로.
2. 그 경로를 사용한 bounded inner-forcing 정책과 실패·거절·재사용·인증 비용을 포함하는 완전한 계산 기록.
3. 기존 RC2 지원 영역과 새로운 영역을 구분하는 지원표, 회귀 결과, 재현 가능한 패키지 후보.

Signed adjoint, observation quotient, global goal, nonlinear/event adapter는 각각 독립된 채택 판정을 갖는다. 하나의 선택적 경로가 미해결이어도 최소 제품 경로를 평가할 수 있다. 최소 제품 경로 자체가 정확성·비용 조건을 충족하지 못하면 RC2를 계속 기준선으로 유지하고 차기 발행을 보류한다.

## 2. 실제 기준선과 첨부의 지위

| 대상 | 고정 identity 또는 관측 상태 | 사용 방식 |
|---|---|---|
| 게시된 기준선 | `v0.2.0-scoped-rc2`, commit `efcad405a62f8cdd6b4ca8afb84e2f3ea296cf76` | 수치·공개 지원·패키지 회귀 기준 |
| 기준선 offline asset | SHA-256 `402734a46f4a323ac5e1d9a66f3321bd54e20319e52127f4f9cafa4a796ea751` | 이미 게시된 bytes를 보존 |
| 첨부 ZIP | SHA-256 `83dc2eb0062317e2e2b298c3c794da53007c4698e3bca65b8ef35cecada4e54e` | 원형을 `inputs/FRG_HANDOFF.zip`에 보존 |
| 첨부의 연구 소스 | `933922495045796c99c530b0f1f1efd8fec83ed0` | V1–V6와 source mapping의 원래 범위 |
| default main 관측값 | `8d0c79184e09efb5bdadc24a6315c60a71a44264` | 이번 계획 branch와 구분 |
| 현재 대조 | 위 연구 소스는 RC2의 ancestor, 관련 수치 핵심 13개 파일 byte-identical | 유지된 소스 근거 재사용; facade 연결은 N01에서 명시 |
| 첨부 무결성 | 내부 manifest의 54개 항목 일치 | 파일 무결성 확인 |
| 첨부 exact checks | Python 3.12.14 / SymPy 1.14.0에서 31+22+114=167 assertion 재현 | 유한 exact fixture 근거 |

근거 파일은 [BASELINE_AUDIT.json](evidence/BASELINE_AUDIT.json), [입력 검증](evidence/INPUT_VERIFICATION.json), [exact 재현](evidence/exact/REPRODUCTION_RESULT.json), [원 연구 전달서](inputs/FRG_HANDOFF/VIGILODE_FRG_THEORY_HANDOFF_20261130.md)다. Wolfram의 별도 exact mass-pencil/guard 항등식 확인도 기록했다. 이 계획 작성에서 새 Rust solver 실험, 새 성능 측정, 공간 수렴성 복구 실험은 수행하지 않았다.

첨부의 V1–V6는 명시된 가정 아래의 `derived` 결과다. Exact fixture는 그 유한 입력에서의 `exact-checked` 근거이고, 소스 관찰은 `source-inspected` 근거다. 첨부의 `Verified`는 해당 leaf inequality의 의미이며 모든 현재 runtime을 일괄 인증하는 상태명이 아니다.

### 유지하는 실패와 원래 목표

| 원래 공간 시험 | 최소 관측 차수 | 원래 기준 | 현재 판정 |
|---|---:|---:|---|
| C1 Cartesian Helmholtz | 1.7849483342823311 | 모든 인접 refinement에서 ≥1.9 | FAIL 보존 |
| C2 sphere band | 1.489466984922203 | 모든 인접 refinement에서 ≥1.9 | FAIL 보존 |
| C7 reaction truncation | 1.3328077123911466 | 모든 인접 refinement에서 ≥1.9 | FAIL 보존 |

사용자가 수용한 범위는 현재 검증된 semi-discrete endpoint 지원이다. 공간 격자를 연속 극한으로 보내는 정확도는 N12의 별도 검증 대상이다. 기존 상세 근거는 저장소 `docs/vigilode_vr6b_final_scoped_review_20261129/QUALIFICATION_RESULTS.json`과 `docs/vigilode_vr0b_qualification_20261129/REPORT_KO.md`다. 과거의 더 미세한 격자에서 나온 좋은 차수는 원래 실패 기록을 대체하지 않는다.

원래 G0 목표도 보존한다: median causal depth ≤8(가능하면 <8), P95 ≤6은 목표, fallback ≤10%, temporal order ≥4.8, matched-error speedup ≥1.15, accepted-step ratio ≤1.2. 현재 일반 production 판정은 HOLD다. 본 계획의 제한된 기능 채택과 원래 G0 전체 통과는 서로 다른 판정이다.

## 3. 핵심 수학에서 계산 계약으로

### 3.1 실제 K-stage와 비선형 잔차 전파

첨부와 low-level `sequential.rs`의 convention을 사용한다. 전진 attempt에서 \(h>0\), \(D=M-h\gamma L\)이고, \(k_i\)는 이미 상태의 단위를 갖는다.

\[
Y_i=y+\sum_{j<i}\alpha_{ij}k_j,\qquad
Dk_i=h f(t+c_i h,Y_i)+hL\sum_{j<i}\Gamma_{ij}k_j+h^2g_i f_t(t,y).
\]

\(L\)은 제공된 frozen operator이며 실제 Jacobian과 같다는 가정은 별도다. \(r_i=\operatorname{rhs}_i(\widehat k_{<i})-D\widehat k_i\), \(d_i=k_i-\widehat k_i\)로 둔다. \(\|D^{-1}\|\le\kappa\), true residual 상계 \(\eta_i\), 실제 stage tube에서 유효한 전달 상계 \(\beta_{ij}\)가 있을 때

\[
R_i=\sum_{j<i}|\alpha_{ij}|a_j,\qquad
Q_i=\overline B(\widehat Y_i,R_i),\qquad
a_i=\kappa\left(\eta_i+\sum_{j<i}\beta_{ij}a_j\right).
\]

이 삼각 재귀의 결과가 N03의 forward enclosure다. Main, 이미 차분된 embedded row, dense row는 각각 \(C\)를 지정하여 \(B_C=\sum_i\|C_i\|a_i\)를 얻는다. 출력 조립에 추가 \(h\)를 곱하지 않는다. 사용한 RHS·Jacobian이 target과 다르면 그 discrepancy와 평가 rounding을 residual/derivative port에 포함한다. Point sample 하나로 tube 전체 derivative 상계를 선언하지 않는다. [첨부 §§2–3, V1; N02–N03]

기존 small dense gain 공급자의 초기 범위는 \(n\le8\)이다. Strict matrix-free 주경로에서는 명시적 행렬 조립 없이 해석적·구조적 공급자가 있어야 certified leaf가 생긴다. 작은 dense oracle은 테스트 또는 명시적으로 허용한 별도 route에 쓴다. 일반 opaque callback은 공급자가 없을 때 정확한 `Unavailable` 원인을 반환한다.

### 3.2 실제 WRMS guard

현재 endpoint scale은 \(s_j=\mathrm{atol}_j+\mathrm{rtol}\max(|y_{0,j}|,|y_{1,j}|)\)다. Endpoint를 바꾸면 embedded vector와 norm의 scale이 함께 바뀐다. 양의 scale에 대해

\[
\rho=\|e_*-\widehat e\|_{\widehat S,\mathrm{RMS}},\quad
\kappa_s=\max_j\frac{|s_{*,j}-\widehat s_j|}{\widehat s_j}<1,
\quad B_{\rm guard}=\frac{\rho+\kappa_s\widehat\epsilon}{1-\kappa_s}.
\]

실제 comparator가 `error <= 1`이면 구간 전체가 그 predicate를 만족하는지 판정한다. Threshold와 겹치면 `Overlap`이며, 추가 계산의 비용 한도 안에서 정밀화하거나 선언된 fallback을 쓴다. Zero scale은 기존의 exact-zero/nonzero/NaN 의미를 분리한다. Main contamination, report.accepted, 상태 finiteness, clipping, representable time, attempt/budget 한도, retryable/fatal 우선순위까지 포함해야 전체 action을 확정할 수 있다. [첨부 식(16), (49)–(50); N04]

거절된 attempt는 \((t,y)\)를 되돌릴 수 있으나 controller history, proposed \(h\), work counters는 달라진다. FRG의 상태 quotient와 replay는 선택한 미래 관측량·guard에 필요한 상태를 보존한다. 같은 action label에서 같은 다음 step size가 따라온다고 가정하지 않는다.

### 3.3 Signed adjoint와 전역 목표의 두 경로

N05는 approximate stage adjoint \(\psi\)로 signed center \(\sum_i\psi_i^*r_i\)를 만들되, Hessian에 따른 비선형 항, approximate-Jacobian 오차, 실제 dual residual, pairing rounding을 반경에 포함한다. Forward bound가 충분하면 이 추가 작업을 생략한다. 선형 adjoint 항등식은 [Cao–Petzold](https://people.cs.vt.edu/~ycao/publication/siam_42096.pdf)의 a posteriori 분석과 연결되며, 첨부 V2는 필요한 remainder를 명시한 구현 계약을 제공한다.

**주경로 N08**은 fixed common grid에서 discrete reference map을 명시한다. Reference는 `ExactStageMethod`, `ExactOdeFlow`, `AdmittedAlgorithmicTrace` 중 하나다. 첫 완결 대상은 exact-stage comparison이고, ODE-flow 목표는 analytic \(\tau_n=\phi_{h_n}-\Phi_{h_n}\) 공급자가 있는 제한된 선형·affine 문제에 연다. 일반 비선형 exact-flow 항이 없으면 exact-stage 결과를 보존한다. 오류 재귀

\[
e_{n+1}=B_ne_n+\delta_n+\mathcal R_n
\]

를 초기 오차, terminal goal의 remainder, tangent/Hessian/tube bound, global dual/terminal residual과 합성한다. Controller 미분이 없는 fixed-grid 비교는 adaptive algorithm derivative와 구분한다. [첨부 V3; N08]

**별도 경로 N09**는 실제 piecewise \(C^1\) reconstruction \(U\)에서 \(r=F(t,U)-\dot U\), \(j=U^- -U^+\)를 사용한다. 목표 중심값은

\[
\psi(0)^*e(0)+\int_0^T\psi^*r\,dt+\sum_n\psi(t_n)^*j_n
\]

이며, whole-slab residual·state tube·nonlinear/dual/terminal/integration remainder를 갖춘다. 초기 구현은 현재 validated 공급자의 **2×2** domain이다. Moving metric은 \(\dot H+J^TH+HJ\)와 metric jump를 포함하고, first-exit 또는 invariant-set argument로 tube의 유효성을 닫는다. [첨부 V4; [Ranocha–Giesselmann](https://arxiv.org/html/2307.12677v3)]

각 run은 전역 accounting route 하나를 선택한다. 두 경로를 서로 검산할 수 있으나 같은 stage error를 discrete defect와 reconstruction residual 양쪽에서 더하지 않는다. `defect_id`의 주입 위치와 소유자는 하나다.

### 3.4 표현 연결과 finite observation 구조

상태 사상 \(P:V\to\bar V\), 방정식 사상 \(U:E\to\bar E\)를 구분한다. \(E_D=UD-\bar DP\), \(\rho=b-D\widehat u\), \(\bar\rho=\bar b-\bar D\widehat{\bar u}\)이면

\[
P\widehat u-\widehat{\bar u}
=\bar D^{-1}(Ub-\bar b-E_D\widehat u-U\rho+\bar\rho).
\]

물리 readout에는 추가로 \((C-\bar CP)\widehat u\)가 들어간다. Singular mass라도 stage pencil은 regular일 수 있으며, 이 사실만으로 ODE flow 또는 일반 DAE 전역 보증을 만들지 않는다. Projected residual과 original-space residual의 관계, \((I-VW)b\), residual sign 전환을 N06의 실제 데이터로 보존한다. [첨부 V5]

N07은 고정된 유한 operator family \(B_a\)와 readout \(C\)에서 \(\mathcal O_H=\sum_{|w|\le H}\operatorname{row}(CB_w)\)를 구성한다. Field 위 rank 증가, 명시적 annihilator와 denominator margin을 사용하여 admissible resolvent word의 관측 보존을 검사한다. Noetherian relation 안정화와 finite-type observation algebra는 별도 명제다. Formal \(\epsilon\)-adic precision, IEEE rounding, inverse-gain 크기도 각각 관리한다. [첨부 V6; [Stacks 00FN](https://stacks.math.columbia.edu/tag/00FN), [05G6](https://stacks.math.columbia.edu/tag/05G6)]

N10은 \(Dq f=\bar f q\)의 flow relation에 finite-step defect와 curvature 항을 붙인다. Physical event에서는 동일한 isolated event, 횡단성, 유한 event 수, reset/remainder를 요구한다. [Saltation 원전](https://arxiv.org/html/2306.06862v1)의 event 전이와 adaptive accept/reject 전이를 구분한다. 이 노드의 첫 결과는 작은 explicit adapter와 counterexample fixture이며, 일반 event/DAE 지원을 최소 release 요건에 포함하지 않는다.

## 4. 연구 선택과 개발 순서

고정 노드는 **V03-N01부터 V03-N14까지 14개**다. [DAG.json](DAG.json)이 node ID·의존성·계약·계획 상태의 machine SSOT이며, [개발계획서](DEVELOPMENT_PLAN_KO.md)는 그 내용을 읽기 좋게 생성한 전체 문서다. 각 노드는 상세 계약과 별도의 R1–R10, C1–C10을 갖는다. 총 **이론 140개 + 코딩 140개 스케치**이며, 이들 단계는 실행 완료 표시가 아니다.

| 구간 | 노드 | 실제로 닫을 질문 |
|---|---|---|
| 연결 기반 | N01–N02 | RC2와 FRG의 표현·target·callback·witness가 같은 대상을 가리키는가? |
| 최소 제품 경로 | N03–N04 | 단계 잔차에서 출력 오염과 실제 guard를 계산할 수 있는가? |
| 정밀도·표현 | N05–N07 | signed dual·typed connection·유한 관측 축약이 유효한 조건과 실익은 무엇인가? |
| 전역·전환 | N08–N10 | 한정된 전역 goal과 nonlinear/event 연결을 완결할 수 있는가? |
| 계산 경제 | N11 | 오류 예산으로 native inner solve·재사용 비용을 줄일 수 있는가? |
| 공간 정확도 | N12 | 원래 C1/C2/C7 실패의 원인을 분리하고 원 기준에서 고칠 수 있는가? |
| 자격·종료 | N13–N14 | 같은 achieved error에서 가치가 있고 차기 지원표와 패키지를 만들 수 있는가? |

N11은 \(\sum_i\omega_i^{(q)}\eta_i\le B_q\)를 쓰는 **실제 알고리즘 연구**다. Candidate-dependent gain은 같은 후보에서 재평가한다. 내부 수정 축은 per-stage forcing, basis/reuse/refresh, 제한된 correction depth, 선택적 adjoint와 계측 비용이다. 기존 provider·resolvent·invariant module을 재사용하며 새로운 범용 optimizer나 새 method family를 자동 생성하지 않는다. Candidate generation, calibration, frozen holdout과 ablation을 구별하고, 실제 호출·거절·실패·setup·certification 비용을 모두 계수한다.

선택한 방향은 다음 대안과 비교해 정했다.

- **Forward/guard 우선 채택:** 현재 첫 소비자와 직접 연결되고 실패 범위가 국소적이다. 이 경로를 기본 연구 축으로 택한다.
- **처음부터 범용 전역 인증:** nonlinear tube, flow defect, controller derivative, 모든 차원의 inverse gain을 동시에 요구한다. 현재 계획에서는 N08/N09의 한정된 두 경로로 분해한다.
- **Observation quotient 우선 전면 교체:** 고정 operator에서는 유용하나 일반 callback·history까지 보존한다는 추가 의무가 크다. N07 opt-in 결과로 판단한다.
- **RC2 유지:** 새 정책의 total cost 또는 정확성 결과가 나쁘면 실행 가능한 최종 선택이다. 이 결정은 연구 실패 기록을 지우거나 차기 버전을 임의로 성공 처리하지 않는다.

## 5. 검증과 비용의 공통 기준

Verification layers는 exact algebra → outward enclosure fixtures → 실제 low-level driver → facade opt-in → matched-achieved-error qualification 순서다. 유지된 source identity와 가정에 대한 근거는 재사용한다. Build 성공은 수학적 정리의 증명으로, interval fixture 성공은 generic callback의 보증으로 승격하지 않는다.

정확도는 동일 reference, output schedule, 물리 readout, norm, units에서 비교한다. Reference 자체가 disputed이면 성능 표에서 qualified 비교를 분리한다. Cold/warm, setup, RHS/JVP/Jacobian, factorization/iterations, failure/rejection, bound/adjoint/transport, 출력·작업공간과 heap allocation을 함께 기록한다. 기존 `timing_authority: diagnostic_only`는 공정한 새 실험을 실제 수행하기 전까지 유지한다. 새 timing의 자격도 그 선언된 장비·컴파일러·workload 범위에 한정한다.

Allocation 목표는 **warm numerical hot call에서 모든 worker 합산 0 heap allocation**이다. 최초 arena 구성과 반환 trajectory의 저장 비용은 별도 계수한다. Fallback과 retry도 hot-call 경계 안에 있으면 해당 비용에 포함한다. FRG 모드 off는 RC2의 output·status·work 의미를 회귀 기준으로 갖는다. FRG 모드 on에서 계산을 바꾼 경우에는 byte equality 대신 선언한 정확도와 계약 보존으로 비교한다.

검증 명령, 초기 fixture 영역, negative cases, stop/fallback은 [공통 규약](COMMON_CONTRACTS.md), [검증 프로토콜](VALIDATION_PROTOCOL.md), 개별 노드 문서에 있다. 연구·수치·구현·환경·권한·입력 의존성 오류는 별도 분류한다.

## 6. 비증식과 계획 종료

노드 집합과 topology는 이 계획 버전에서 고정한다. Subtask, R/C 단계, 반례, test fixture, 수정·재실행은 기존 node record에 속한다. 자동으로 N15, N03a, 후속 audit node를 만들지 않는다. 새 아이디어는 노드가 없는 deferred note로만 기록한다. 새로운 scientific objective가 필요하면 기존 결과를 보존하고 사용자가 요청한 SSOT revision에서 별도 결정한다.

각 계산은 노드의 finite resource envelope를 갖고 `achieved`, `qualified_limited`, `refuted_within_scope`, `inconclusive`, `not_selected` 중 적합한 결과를 기록한다. 실제 입력·환경·권한이 없으면 `blocked`를 보존한다. 노드의 종료와 capability의 Verified 여부는 별도다. Required data port가 없으면 그 capability는 채택하지 않으며, terminal-decision edge는 성공을 강요하지 않는다.

각 objective에 한 차례의 주 검증과 필요할 때 한 차례의 독립 검토를 배정한다. 새 진단에 따른 productive repair는 같은 node 안에서 수행한다. 바뀌지 않은 실패 입력의 반복, reviewer의 reviewer, 모든 과거 증거 재감사를 종료조건으로 추가하지 않는다. 처리 결과는 N14의 지원표 또는 no-release 결정으로 합류한다. N14가 끝나면 새 연구 주기를 자동 시작하지 않는다.

## 7. 새 SSOT의 적용과 다음 실행

새 SSOT는 root [SSOT.md](../../../SSOT.md) / `SSOT.json`이 가리키는 이 디렉터리와 `research/v0.3-frg-plan-20261130` 개발선이다. 과거 root DAG, switcher-v2 task state, append-only ledger와 RC2 artifact는 역사적 근거로 보존한다. 기존 `OWNER_APPROVAL_PENDING` 문구는 당시 기록이며, 현재 RC2의 실제 게시 상태는 GitHub release와 이번 baseline evidence가 보완한다.

이 계획은 차기 버전의 연구 우선순위·계약을 대체한다. 과거 결과의 진위·실패·출시 지원 범위는 대체하지 않는다. Default main의 merge, 새 solver 구현, 새 version 발행은 이번 계획 작성·업로드에 포함하지 않는다.

첫 실행 단위는 **V03-N01의 source/semantic bridge**다. 이미 완료한 13개 파일 identity 대조와 167 exact fixture 재현은 재사용하고, low-level K-stage와 실제 facade/readout·callback/accounting 접점을 표로 닫는다. 사용자가 특정 R/C 단계를 지정하면 그 범위만 수행한다. 노드 전체 실행을 지정하면 그 노드의 계약과 필요한 R/C 단계를 마치고 다음 노드로 자동 확장하지 않는다.

추가 사용자 결정이 없어도 현재 계획은 구현 가능한 상태로 지정한다. 후속 연구에서 목표 정확도·물리 가정·지원 범위를 바꿔야 하는 실제 선택이 생기면 해당 근거와 대안을 기록한다.
