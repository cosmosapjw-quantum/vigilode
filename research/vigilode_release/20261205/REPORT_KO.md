# VigilODE 0.3.0-exp.2 릴리즈 준비 연구 루프

작성 기준일: 2026-12-05 Asia/Seoul.
단위: VIGILODE-REL-PREP-20261205.
검토한 로컬 완료 HEAD: f02d91fdcac409914fcef4bf66651e83559d8b45.
현재 상태: native 수리·수학 정정·harness 검증 및 두 고정 paired 실행/재생 완료. 이 문서는 최종 commit 이전의 evidence freeze다. 그 정확한 commit의 archive/복원/게시 결과는 외부 PUBLISHED_CLOSEOUT.json으로 판정한다.

## 결론의 범위

W1–W6 유한 계획은 실제로 종료됐다. 다음 작업을 W7로 확대하지 않고,
완료 결과를 별도 릴리즈 준비 단위에서 검토했다. 준비하는 배포물은
0.3.0-exp.2 opt-in 실험적 source candidate다. 원 G0 달성과 범용 solver
채택을 주장할 수 있는 상태는 아니다. 기존 protected RODAS5P/DOPRI의
계수와 production 기본 선택은 이 단위의 변경 대상이 아니다.

새로운 수치 방법을 추가하는 것보다 실제 공개 API의 의미론, 수학적
주장의 가정, 측정 자료의 보존을 먼저 바로잡는 것이 이번 결과에
필요했다. 다섯 native 결함은 수정 전 실행으로 재현했고, 두 수학적
일반 주장에는 정확한 반례를 확보했다. W6 ledger의 원시 paired
distribution은 현재 파일만으로 복원할 수 없어 summary-only로 분류한다.

## 1. 실제로 검토한 연구 결과

W1은 residual lift의 classical order3, 특수 pure-L 극한 및 제한된
stiff PR 결과를 만들었고, Krylov pooling과 recycle의 이득을 구분했다.
W2의 band/ETD3 자산, W3의 requested-only dense control, W4의 checked
periodic Fourier 및 source chart, W5의 causal affine chart와 delayed
quintic correction, W6의 세 조합은 각각 다른 문제 선언과 derivative
permission을 요구한다. 이를 하나의 범용 5차 solver 성능으로 합칠 수 없다.

현재 주력 조합은 다음과 같다.

| 조합 | 필요한 계약 | 실제 남는 제한 |
|---|---|---|
| W6-C1 | 검증된 periodic1D/2D/3D fixed L, nonlinear RHS, derivative forbidden | 구조 검증과 초기화 비용, 단순 자율계에서 chart 이득이 작거나 음수 |
| W6-C2 | fixed L shifted solve와 nonlinear JVP, 요청한 interior output | 특수 PR dense slope와 일반 classical/global order를 분리해야 함 |
| W6-C3 | full JVP, solver/출력 계약, 해석에 필요한 resolvent 가정 | frozen-J budget은 일반 nonlinear certificate가 아님 |

과거 C8의 속도비는 그 source, case, tolerance, output mode, lifecycle,
reference에 묶인 진단 결과다. 이번 수리가 과거 모든 측정값을 다시
자격화하지는 않는다.

## 2. 수학 연구 루프의 실질적 산출물

### 2.1 Split-resolvent 주장 정정

s=h*gamma>0, J=L+N, R_A=(I-sA)^(-1)라 두면 비가환 행렬에도
R_J-R_L=s R_J N R_L이 정확히 성립한다. 전공간 Euclidean norm에서
mu_2(A)<=-alpha_A 및 1+s*alpha_A>0이면

||R_J-R_L|| <= s||N|| / [(1+s*alpha_J)(1+s*alpha_L)].

이는 내적의 symmetric-part bound와 Cauchy–Schwarz로 직접 유도된다.
Neumaier(1993), Proposition2.11 equation(31)의 logarithmic-norm resolvent
부등식과 일치한다: https://arnold-neumaier.at/ms/ode.pdf.

그러나 ||N||=O(1)<<||L||만으로 두 denominator가 모두 stiffness에
비례한다고 결론낼 수 없다. s=1/10,
L=diag(-M,0), N=[[0,1],[0,-1]]이면

R_J-R_L = [[0, 10/(11*(10+M))], [0,-1/11]].

J의 대칭 부분은 M>1/4에서 음의 정부호이고 [L,N]도 0이 아니지만,
slow-mode 성분은 M을 크게 해도 사라지지 않는다. Fraction으로
M=100,10000,1000000을 검산했고 별도 Wolfram symbolic 계산이 일치했다.
따라서 강한 전공간 O(M^-2) 주장은 반례로 기각된다. C2의 특수 PR
관측값을 삭제하거나 실제 수락 trajectory 실패라고 해석할 이유는 없다.
전체 dense algorithm 차수는 별도의 조건과 검증이 필요한 문제다.

### 2.2 비선형 stage transport와 B_dual

원 raw-U stage 식을 정확/비정확 solve 사이에서 빼면 stage-state
선분 위 평균 Jacobian Jbar_i가 등장한다. 유효한 상계
||R||<=kappa, ||R-I||<=chi, ||Jbar_i-J0||<=m_i를 갖는 경우 충분한
coupling majorant는

T_ij=|a_ij|(chi+s*kappa*m_i)+kappa*|gamma*C_ij|.

현재 frozen-J beta에는 m_i가 없다. backward transpose recurrence는
유효한 T가 주어졌을 때 residual을 readout으로 전파하는 상계를
계산하지만, 누락된 nonlinear/model error를 스스로 보충하지 않는다.

정확한 유한 판별 예는 f(t,y)=-K*t*y, t0=0, h=1/10, K=10000,
stage0 residual=1e-12다. 고정된 RODAS5P binary64 계수를 유리수로
정확히 표현해 계산했다. 실제 endpoint perturbation은
1.47304411147701e-4이고 embedded perturbation은
1.540216946602987e-4다. 기존 B_dual=3.2388978598575506e-7은 둘을
포함하지 못한다. 수정 majorant의 B_dual=1.664228155090954e-3는
8개 stage 및 해당 readout들을 포함한다.

이 계산은 고정 numerical map의 residual propagation에 관한 반례다.
실제 GMRES가 이 residual을 생성했다거나 native adaptive solver가
그 step을 수락했다는 주장은 하지 않는다. 완전한 exact-ODE dense
enclosure도 아직 확보되지 않았다. 현재 공개 문구는
frozen-linear/model-conditional diagnostic으로 제한한다.

Mathbox v2 계약, 실제 Python 버전, coefficient hash, 유한 예산,
입력 before/after hash와 결과가 math/에 보존돼 있다.
상세 증명은 math/RELEASE_R3_R7_MATH_ERRATUM.md를 따른다.

## 3. Native 수리: 재현한 문제와 acceptance contract

수정 전 native regression은14개 중12개 실패,2개 통과였다.
처음의 test-fixture compile error와 실제 runtime RED는 별도 기록이다.

| ID | 재현된 결함 | 수리 계약 |
|---|---|---|
| N1 | t0=1e12에서 representable interior sample이 y0/끝점으로 바뀜 | 정확한 시각 분류, 저장된 tq-t0에 대한 analytic 비교 |
| N2 | Strict max_step 무시, W6의 큰 epoch landing이 cap을 크게 초과 | 기존 represented-clock policy 공유, 불가능한 cap 명시 실패, retry shortening |
| N3 | 동일 h의 backend 교체 시 W5 workspace가 prepare를 건너뜀 | supplied backend가 매번 자신의 prepare/cache를 소유 |
| N4 | fixed-L 공식을 쓰는 API가 time-dependent backend를 수용 | callback/출력 mutation 전에 typed refusal |
| N5 | cofactor probe clamp 하한이 상한보다 커 panic | representable probe, typed failure, zero-span 처리 |
| N6 | 거절 후 clock 해상도 소진 시 accepted prefix와 charged work 소실 | MinimumStep 부분해와 수락/거절·failure counters 보존 |

실행 로그와 source/binary identity는 native/에 있다. 결과의 정확도,
clock 계약과 작업량은 각각의 regression에서 따로 확인한다.
원 계수나 controller 공식 변경으로 테스트를 통과시키지 않았다. 최종 검증은 focused16개, 기존 W4–W6 계약/할당30개, protected represented-clock9개로 총55개 통과다. 실패 후 clock을 더 줄일 수 없는 경우에도 accepted prefix, untouched output suffix, 수락/거절1/1과 charged failure를 보존하는 회귀를 추가했다.

추가 analytic cofactor 관측은 다음과 같다. rtol=1e-7은 global error 상계라는 뜻이 아니다.

| t0 | h_max | 최대 절대오차 | 수락/거절 |
|---:|---:|---:|---:|
| 0 | 1/32 | 3.49232301966e-7 | 5/0 |
| 0 | 1/64 | 2.26463736652e-9 | 8/0 |
| 1e12 | 1/32 | 8.51527293211e-6 | 21/6 |
| 1e12 | 1/64 | 1.01800898120e-5 | 20/3 |

큰 epoch의 clock ULP는1.220703125e-4다. step 상한을 줄여도 비자율 callback의 시각 해상도 한계를 제거하지 못했다. 정상 epoch의 coarse 관측이 더 엄격한2e-7 판별 기준을 놓친 사실도 기록했다. 높은 시간 정확도가 필요하면 물리적 기준 epoch와 상대시각을 분리해 모델을 정식화해야 한다. 이 관측으로 보편 차수를 추정하지 않는다.

두 runtime RED executable은 해시를 확인해 별도로 보존했다. 중간 test-source 변형의 exact snapshot은 저장하지 않아 해당 변형의 source rebuild까지 보장하지 않는다. 원 baseline solver source는 Git에서 회수 가능하고, 최종 source와 binary는 별도 snapshot으로 보존했다.

## 4. 벤치마크 근거 정정과 새 보존 경로

W1–W6 performance ledger는 총369행이다. W1–W5의307행은 각15쌍을
보존했지만, W6의62행은 각각 candidate median과 baseline median을
한 쌍으로 넣었다. 62행 모두 원 paired statistic과 달랐다. 최대 차이는
IMEX-5 C2/rl-seed, target1e-6,fresh 사례에서 나타났다.

- 실제 C8A paired-median summary:1.5324765365962505.
- 두 개별 median의 비를 넣은 ledger 값:1.1454533665849342.
- 상대 차이:25.2547533857%.

W6_LEGACY_ADMISSION.json은 원 ledger SHA를 고정하고62행 모두를
release learning/promotion에서 제외한다. 과거 파일은 수정하지 않는다.
새 도구 tools/vigilode_release/paired_benchmark.py는 실제 block별
관측, 순서, full stdout, clock/state/work, source/binary/reference hash,
output/permission 계약을 보존하고 원시 관측에서 통계를 재계산한다.
두 fixed-setting IMEX-5 비교만 수행하며 기존 holdout을 재튜닝하지 않는다. 신규 harness 의미론 회귀20개가 통과했고, #[path]로 연결되는 Rust source와 transitive include 자료도 identity에 포함한다.

외부16-job archive는16행,42 timed samples,31 artifacts의 보존 재생을
통과했다.14개 successful job 중 target1e-6 달성은5개였다. FC02의
C3 error1.206e-8과 SciPy Radau6.966e-7처럼 오차가57.8배 차이 나는
결과를 same-error 속도비로 해석해서는 안 된다.

C8A 분모는180 요청 중121 matched,51 empty/unsupported,8 unmatched다.
242개 timing summary 행은208개 고유 measured cell을 뜻한다.
C8B는28 pair 중26 matched이고 fresh/reuse를 합해52 lifecycle 행이다.
2개 unmatched pair는 lifecycle 실행4개가 없으므로52/54를 독립 성공률로
읽지 않는다. Frozen-rtol transfer66개 중48개는 성공하며 target을
충족했고18개는 unsupported였다. Performance ledger의 holdout learning
유입은 발견되지 않았다. 다만 FC cases를 생성하는 코드가 seed를 쓰지
않으므로 무작위 blind holdout으로 부르지 않는다.

## 4.1 이번 source에서 실제 실행한 두 비교

실행 source commit은 e4b07201f071d790b478948f7060ad81fd3e2e1c이며,
workspace source input1415개의 fingerprint는
96f1bac5d3169bf99d836f005767c86dc08b20e1d175991c7711f885f1c5aeef다.
새 target에서 measurement profile을 locked/offline으로 빌드했고 exit0,
wall189.905초였다. Rust/Cargo1.94.1 및 실제 build argv/env/log를 보존했다.

IMEX-5, n512, [0,0.2]의 요청시각11개, fresh lifecycle,
caller setup+integration+requested output 비용이다.
각 비교는 warmup3쌍과 교대 AB/BA15쌍, 별도 callback/allocation audit를 사용한다.
총80관측(시간측정60, warmup12, audit8)을 실행하고169개 artifact의 hash 및
원시값 기반 통계를 offline으로 재계산했다. Campaign driver wall5.051초,
exit0였으며 재생도 exit0다.

| 후보 / baseline | rtol(둘 모두) | 오차 후보 / baseline | 오차비 상계 proxy | paired 속도비 중앙값 | 기술적95% bootstrap 구간 |
|---|---:|---:|---:|---:|---:|
| W6-C1 / ss-seed | 3e-6 | 1.3700020e-5 / 1.2601286e-5 | 1.087193 | 1.088608 | [1.081863,1.096862] |
| W6-C2 / rl-seed | 1e-6 | 5.0423592e-7 / 4.4649946e-7 | 1.129321 | 1.445538 | [1.438666,1.453360] |

C1 target1e-4, C2 target1e-6이며 두 후보/기준 모두 사전 target을 충족했다.
Reference disagreement proxy는2.53596456623e-12다. 이는 인증된 reference
오차 상계가 아니므로 같은 proxy에 따른 오차비<=1.25라는 운영 기준을
충족한 것으로 표현한다. 정확히 같은 오차에서의 연속 Pareto frontier나
다른 case/host에 대한 우월성은 입증하지 않는다.

C1은 accepted9/9, RHS55/54, L-matvec18/54, direct solve55/45(후보/기준)다.
C2는 accepted14/105, rejected0/1, RHS345/848, L-matvec1059/1590,
direct solve354/848이며 후보가 nonlinear JVP420개를 추가 사용했다.
시간 이득을 iteration 수만으로 환산하지 않는다.
Allocation audit는 timing과 분리했다. C1 integration_api phase의 Rust
allocation/reallocation은 후보0/0, 기준8/36이다. 후보도 setup에는 alloc42와
alloc_zeroed23, post-output에는 alloc13이 있어 fresh 전체 zero-allocation은 아니다.
C2 integration은 양쪽 모두 alloc8/realloc36이다. Foreign malloc은 unavailable이며
요청 byte 합계를 peak/live memory로 읽지 않는다. 원자료는 RUN_001/raw의
038,039,078,079.stdout.json이다. direct_factorizations라는 공통 counter도
서로 다른 backend의 동일 비용 LU 횟수로 해석하지 않는다.

두 비교의 권한·문제 구조·출력 시각은 각각 고정했으며, frozen holdout 재튜닝은 없다.
Bootstrap은10000회/seed20261204의 무보정 기술통계다.
Shared-host timing은 diagnostic_only이고 learning/promotion은 false다.

## 5. 원 G0와 릴리즈 판단

G0_CROSSWALK.md는 원8개 quantitative 항목을 byte-exact 정본에
대응시킨다. Depth, fallback, Newton을 zero allocation으로 대체하지
않는다. Generic order>=4.8와 same-error speedup>=1.15, accepted-step
ratio<=1.2를 원래 의미대로 유지한다. 측정하지 않은 항목은
not measured이며, 특수 사례의 PASS로 채우지 않는다.

full production CI는 이 준비 단위의 focused local verification과 별도다.
현재 repository workflow는 main/PR 또는 explicit dispatch에서 실행되고,
기존 f02d91f의 push workflow/status는 비어 있었다. 공식 릴리즈 전에
owner의 full-suite gate가 남는다. 연구 branch push 자체를 CI PASS로
표시하지 않는다.

## 6. 재현·보존·후속 인계

기존 완료 worktree는 수정하지 않았고 전체 baseline tracked archive와
commit/tree/SHA receipt를 별도로 보존했다. 새 source candidate는 모든
crates/tools/fixtures, 현재 릴리즈 evidence와 compile-time include 의존성을
포함한다. 과거 캠페인 대용량 원자료는 정확한 Git commit과 baseline
archive에 남는다. Dependency와 toolchain binary는 묶지 않는다.

source_archive.py의 payload 검증, 실제 압축 해제 후 native 실행,
normal research commit/push 및 exact remote readback을 별도 증거로
기록한다. 공식 tag/GitHub release와 production default 변경은 시행하지
않는다. 이 유한 준비 단위가 끝나면 자동 W7 또는 새 mutation wave를
시작하지 않는다.


## 7. 루프 종료와 다음 실행 단위

R1–R10 및 C1–C10의 실제 항목/증거 상태는 TRACEABILITY.json에 있다.
미해결 수학적 일반성을 절차 완료라는 이유로 PASS로 바꾸지 않는다.
C8의 최종 source archive 복원과 C10의 exact remote readback은 최종 commit
자체를 입력으로 하므로, 그 뒤의 외부 closeout에 기록한다.
이 설계는 commit 자기 SHA와 archive 자기 hash를 다시 commit하는 순환을 피한다.

다음 local agent의 작업은 기존 full release gate다.
normal5-package/default-profile coverage, ignored7-package/measurement coverage,
정해진 실패를 확인하는 negative control2개, fmt/clippy/docs/examples,
별도 bench crate gate를 실제로 확인해야 한다.
이번 measurement 빌드는 성공했지만 spatial/primal_replay.rs의 missing_docs,
spatial/adjoint.rs와 output.rs의 dead_code warning이 남아 있다.
-D warnings gate의 결과는 아직 실행하지 않았으므로 추정 PASS/FAIL로 채우지 않는다.
완전한 명령·판정·예산·실패 분류는 HANDOFF_PROMPT_KO.txt에 있다.

보존된 native receipt의 derived-link 오류도 정정했다.
공유 GREEN_CLOSURE_RUN.json이 확정되기 전의 hash를 일부 entry가 참조했던
문제였고, 수정 전 두 manifest는 superseded_metadata에 남겼다.
최종16개 링크를 다시 확인했으며 code, binary 및 runtime 결과는 바뀌지 않았다.
원시 stdout의 마지막 빈 줄과 unified patch의 context 공백은 hash identity를
위해 그대로 보존했다. EXEC_PREFLIGHT.json은 전체 diff whitespace check의
exit2와, raw log/patch만 제외한 source/documentation check exit0을 구분한다.
