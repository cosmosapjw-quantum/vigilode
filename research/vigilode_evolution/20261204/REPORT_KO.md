# VigilODE 비용·정확성 병렬 연구와 fusion/공진화 인계

기준일: 2026-12-04 KST. 출발 commit: a890b8c9f7f68765897f9856f6bcdceb74cb943e. Branch: research/vigilode-coevolution-20261204.

## 결론과 증거 상태

P0의 비용·정확성 각각 R1–R10 뒤 C1–C10을 실제 수행하여 두 scoped 변경을 구현·검증했다. 비용 경로에서는 원 CSC 연산자를 보존하는 명시적 periodic spectral backend를 도입했다. 정확성 경로에서는 PreparedSparse가 요청한 WFilteredEnforce를 실제로 수행하도록 고치고 cache 복구·실제 계측·미지원 요청 거절을 연결했다.

후속 연구는 9개 수학적 mutation grammar, 6개 유한 wave, full R/C 계약, 전수 source inventory와 실제 consumer/ablation map으로 설계했다. W1 준비 packet에는 구현 전 후보12개가 있고 비활성 alias5개를 따로 보존했다. 현재 새 mixed solver를 구현·차수 검증·최종 채택했다고 보고하지 않는다. 원 G0와 production default/release 권한을 유지했다.

| 결과 | 상태 | 적용 범위 |
|---|---|---|
| Fourier symbol·shifted inverse·defect transport | derived | 명시한 연산자/단위/clock 가정 |
| finite exact/scalar/matrix checks | numerically checked | 명시한 유한 witness |
| cost9, accuracy41개 계약 사례 | implementation verified | 실제 선택한 API/오류/계측 경로 |
| H08 fresh10.924437/reuse12.014061배 | numerically checked | known-case, same-error target1e-6 diagnostic |
| 원 G0 및 범용 fusion solver 우월성 | unresolved / not established | 현재 개선과 별도 |
| W1–W6 실험 | prepared / planned | W1 native trial0 |
| mutation harness1.0→1.1 | implementation verified, scoped | inactive gene fault와 정상 대조 |
| 장기 local agent | setup verified, not launched | 준비 확인; 실제 실행은 인계 명령 |

실행 자료는 cost/TRACEABILITY.json, cost/RESULT.json, accuracy/THEORY_ACCURACY.md, accuracy/RESULT.json, root TRACEABILITY.json에 연결되어 있다. 게시/backup/remote/cleanup의 commit 이후 결과는 /home/cosmosapjw/vigilode-preserved/20261204-coevolution/PUBLISHED_CLOSEOUT.json에 별도 보존한다.

## 1. 정확성 경로

### 실제 결함과 수정

PreparedSparse dense 경로가 WFilteredEnforce 요청을 받아도 내부 경로에서 Off를 실행했다. endpoint embedded control만으로는 coarse-step dense 오류를 잡지 못했다. 지원되지 않는 Enforce 요청도 실행될 수 있었고, 잘못된 입력 이후 cache의 client가 반환되지 않는 오류가 있었다.

이제 explicit-control client dense entry와 auxiliary solve를 연결한다. 매 embedded-accepted attempt에서 추가 RHS1회와 기존 W factorization을 사용하는 auxiliary solve1회를 수행한다. factorization을 추가하지 않는다. controller는 embedded/interior WRMS의 최댓값을 accept/reject와 next-step 둘 다에 사용한다. interior rejection과 실패·재시도·Jacobian 재사용을 실제 통계로 노출한다. cache는 validation 전 take하지 않고 ordinary Result 오류에서도 client를 회수한다.

기존 low-level Off entry는 유지한다. PreparedSparse의 지원하지 않는 Enforce와 separable 경로의 non-Off는 callback 실행 전에 typed refusal을 돌려준다. 독립 C9에서 발견한 separable false-advertisement도 같은 pass에서 수정했다.

### 유도

theta=(t-t_n)/h이고 기존 quartic을

p(theta)=(1-theta)y_n+theta[y_{n+1}+(1-theta)(d0+theta(d1+theta d2))]

라 두면

p'_t(1/2)=[y_{n+1}-y_n+(d1+d2)/4]/h.

defect d=p'_t-f(t,p), error e=p-y를 사용하면 e'=Je+d+O(||e||²)이다. A=I-h gamma J0와 native W=A/(h gamma)를 구별하여

E=A^{-1}(h d(1/2)/2)

를 계산한다. E는 상태 단위다. native W의 역시간 단위를 무시하거나 h gamma를 중복/누락하지 않는다. 현재 norm은 atol_i+rtol max(|y_n,i|,|y_n+1,i|)를 분모로 한 WRMS다.

이는 midpoint sample 기반 local indicator다. p(theta)=theta²(1-theta)², f=0이면 endpoint 오차와 midpoint derivative가0이어도 midpoint 상태는1/16이다. 따라서 단일 midpoint defect를 uniform dense bound 또는 global-error certificate로 승격할 수 없다. 원 논문의 RODAS5P dense polynomial과 이번 native W transport의 직접 유도를 구별했다. 문헌: Steinebach, 2023, DOI https://doi.org/10.1007/s10543-023-00967-x .

### 실제 수치 결과

제조해:
y'=-10^5(y-sin t)+cos t, y(0)=0, t∈[0,2], exact y=sin t.
dense grid는201점, atol=.01 rtol. 아래 수치는 max |p(t)-sin t|/(atol+rtol|sin t|)이며 controller 내부 WRMS와 다른 관측 metric이다.

| rtol | Off dense norm | WFiltered dense norm | Off→WFiltered RHS/linear solve |
|---|---:|---:|---:|
| 1e-4 | 7.656437 | 0.373267 | 48→72 |
| 1e-6 | 321.049319 | 0.349528 | 56→135 |
| 1e-8 | 208.632555 | 0.351233 | 88→351 |

rtol1e-6에서 absolute dense error는3.241229e-4→3.439421e-7이며 accepted steps는7→15다. 이는 추가 작업으로 정확성을 회복한 결과다. 같은 오차의 속도 개선을 측정한 자료가 아니다.

비선형 stiff witness는24attempts/22accepted/2interior rejections를 실제 기록했다. auxiliary ninth-solve failure는 정확히 한 번 계수하고 재시도·재사용 의미를 유지했다. quintic 제조해의 single-step quartic dense 오류는 h=.4,.2,.1에서 local slope5,5였지만 global fifth-order/G0 증거로 쓰지 않았다.

최종 production source에서41개 고유 계약 사례가 통과했다. 마지막 prepared suite13개와 동일 최종 source의 다른4 suites28개를 합한 수다. 한 번의 monolithic41-test 실행이라고 주장하지 않는다. 역사적 H01 Off binary와 새 binary는 trajectory/clock f64값410개, work/route 등 scalar137개가 정확히 일치했다. 다른 toolchain의 역사적 binary와 비교한 numerical parity이며 wall-time 비교가 아니다.

남는 한계는 midpoint의 blind spot, 일반 Enforce/separable non-Off 미지원, caller 소유 sparsity-pattern 의미 identity, panic/abort까지 보장하지 않는 Result 기반 cache 복구다.

## 2. 비용 경로

### 유도와 구현

주기 격자에서
(Lu)_x=sum_a r_a(u_{x-e_a}-2u_x+u_{x+e_a}), r_a>=0
를 사용한다. rate는1/time, shifted parameter sigma는time 단위다. Fourier eigenvalue는

lambda_k=-4 sum_a r_a sin²(pi k_a/n_a).

따라서 W=I-sigma L의 역행렬은 Q* diag(1/(1-sigma lambda_k)) Q다. sigma>=0이면 exact-real W는 SPD이고 ||W^{-1}||₂<=1이므로 원 CSC의 true residual은 algebraic solution error를 제어한다. Floating FFT 전과정의 엄밀한 roundoff bound까지 증명한 것은 아니다.

새 공개 생성자:
SeparableImexLinear::from_checked_sparse_periodic_diffusion(&SparseLinearPart, cells, rates, rows).

1D/2D/3D scalar constant periodic diffusion, axis0-fastest, 각축 최소2cells를 전체 CSC와 대조한다. 계수1ULP 변화, extra/missing edge, layout 차이, negative rate, 정확한 대각 균형 위반은 거절한다. n=2에서 두 이웃이 합쳐지는2r을 처리한다. [0.1,0.2]와 rounded diagonal -0.6000000000000001의 exact row sum -1/18014398509481984도 인식해 원 상수 mode를 몰래 바꾸지 않는다.

호출자가 명시적으로 선언하고 검증을 통과해야 기존 FFT kernel을 사용한다. case ID나 문제 이름을 보고 backend를 선택하지 않는다. 일반 SparseDirectImexLinear도 남아 있다. 기존 일반 경로에도 symbolic/workspace/same-shift cache는 이미 있었다. 실제 병목은 바뀐 shift마다 수행되는 numeric LU와 그 contribution-work allocation이었다.

생성된 geometry는 unit index cells다. rates만으로 원 physical coordinates/volumes를 되살릴 수 없으므로 공간 적분·weighted goal·adjoint에는 caller가 원 geometry를 보존해야 한다.

### 검증과 성능

여섯 shapes [2],[5],[2,3],[5,3],[4,3,2],[36,28]에서 Fourier/resolvent78checks 및 TwoSum expansion 대 rational2048checks를 실행했다. Native9개 계약 사례는 원 CSC residual/LU 비교, constant mode, zero shift, shift reuse/refresh, false declarations, setup 후 allocation-free backend apply/prepare/solve를 검증했다.

H08 n1008, cells[36,28], rates[32.4,19.6], q12, rtol1e-8, atol1e-10에서:
direct E=3.374693399565669e-8,
checked E=3.3746933986103614e-8,
reference disagreement proxy=3.851722180935185e-13.

strict gate의 target은1e-6이다. E+d≤target, d≤target/100, positive lower error, upper/lower error ratio≤1.25를 모두 만족했고 마지막 ratio는1.0000228276376795다. **global target1e-8 달성은 아니다.**

| Lifecycle | Direct median | Checked median | Paired direct/checked ratio | 95% bootstrap CI |
|---|---:|---:|---:|---:|
| Fresh | 19.764239ms | 1.787325ms | 10.924437 | [10.595959,11.452567] |
| Reuse | 18.014013ms | 1.489324ms | 12.014061 | [11.885016,12.162055] |

ratio=exp(median(log(Tdirect/Tchecked)))다. 두 arm median의 단순 몫과 구별한다. lifecycle마다3warmup+15alternating paired blocks, bootstrap10000(seed20261204). Fresh는 준비 비용을 포함한다. Reuse는 prime의 output/work를 보존한 뒤 실제 같은 workspace의 두 번째 solve를 측정한다. 두 arm 모두15accepted/0rejected/90RHS/75linear solves다.

| Lifecycle | Allocation requests | Requested-byte volume |
|---|---:|---:|
| Fresh | 5841→87 | 14,543,144→369,770 |
| Reuse | 4902→27 | 7,132,117→137,767 |

전체 IVP allocation은27회가 남는다.0회는 준비 후 backend loop에 한정된다. bytes는 cumulative alloc/realloc requests로 peak live/RSS가 아니다. Callback audit 한 번에서 prepare14.491949ms→.001183ms, solve4.042524ms→.363926ms가 관측됐지만 이를 독립 CI가 있는 시간 결과로 제시하지 않는다.

최종 campaign80/80calls유효, audit8개의 같은 arm plain bits/work parity 통과. campaign72plain+8audit이며 timed native output60개가30paired blocks를 이룬다. 최종 preflight4를 더한 source cohort84profilecalls, 별도 preserved earlier preflight4 포함 전체88calls, fixture2개다. 중간 setup failure는 native0회이며 분모를 꾸미지 않았다.

Rust/Cargo1.94.1, measurement profile, core2, numeric thread1, shared-host load 약14.8/14.3/12.9, SMT sibling 미예약이었다. 이전 Rust1.99.0 결과와 pooling하지 않았다. 현재 결과는 known-case optimization diagnostic이며 새 external comparison/fresh holdout/generic solver 승리는 아니다.

## 3. 후속 fusion 설계

전수 catalog에는9crates의 tracked src376개, Rust lexical-reference population1236개가 있다.13자동 lexical 그룹과26수학적 의미 그룹을 구분했다. Curated map은124주요 source를 직접 읽고 baseline identity를 보존한다. 카탈로그는 현재 working-tree bytes의 hash가 authority이며 base HEAD를 현재 변경 source의 commit으로 오인하지 않는다.

실제 consumer가 확인된 부분과 빠진 부분도 분리했다. 예를 들어 CayleyTransport는 rodas5p_lagged, collective는 원8stage integrator에 연결되어 있다. Leja polynomial action은 그 자체로 full IVP algorithm이 아니고 InvariantModulePlan과 일부 discrete goal 모듈은 generic trajectory certificate로 연결되었다고 주장하지 않는다. sphere pole의 공간차수, 시간차수, full-state/observable error는 구별한다.

9grammars: TRI_GARK5, RESIDUAL_LIFT, SHIFTED_STRUCTURE, KRYLOV_TRANSPORT, DENSE_DEFECT, PHI_SOURCE, CAUSAL_CHART, SOURCE_SPATIAL, GOAL_CONSTRAINT.

중심 식은 y'=f_E+f_R+Ly이며 typed explicit evaluation, linearly implicit ROS correction, implicit ARK operation을 구분한다. 각 partition의 stage increment와 cross-coupling을 만들고 main/embedded/dense 출력은 독립 map으로 유지한다. 단일 component의 차수가 결합법에 자동 상속되지 않는다.

GARK의 order theory와 GARK-ROS/ROW는 이 분리의 문헌상 기반이다. 일반 nonlinear colored coupling, exact/approximate Jacobian, nonautonomous clock 조건을 실제 풀어야 한다. 참고:
https://arxiv.org/abs/1310.5573
https://arxiv.org/abs/2008.01612
후자의 실제 제시된 방법은4차까지이며 우리5차 후보의 증명이 아니다.

각 wave는12proposals/최대3native implementations, 최대6waves. 전체 R1–R10/C1–C10 산출물·stop condition은 구현 계획에 있다. W1 mixed-stage, W2 shifted structure, W3 dense/source, W4 spacetime/chart, W5 goal/constraint, W6 compatible survivor fusion+fresh confirmation 순서다. 후보가 모두 반증되면 원 baseline을 유지하고 그 결론으로 wave를 닫는다.

## 4. 하네스 공진화: Kernweave 방식의 이식

실제 읽은 Kernweave R74 archive는 Git repository가 아니므로 file SHA를 기록했다. R74는 VigilODE94c312의 MathHarness 규율을 먼저 수입했던 사례다. 이번 이식은 그 후 관측된 결과와 연구 운영 방법을 되돌려오는 관계다.

Kernweave의4훈련사례 work는89,449→78,160(-12.6206%)였지만 fresh matched7사례 aggregate는3,708,345→3,709,162(+817,+.0220314%)였다. baseline을 유지했다. 한 사례의 큰 개선이나 read-request 감소만으로 total-cost 승리를 선언하지 않은 점을 가져왔다. R/C20단계 기록은20번 learning update가 아니었고 실제6cost15witness events를 분리했다. 동일 독립 반례를 공유하는 유해 mutation도 중복 scientific witness로 세지 않았다. 해당 file pins와 읽은 위치는 design/KERNWEAVE_METHOD.md 및 SOURCE_PINS.json에 있다.

연구 하네스는 비교 계약·oracle·계측·reference·분모를 관리하고 mutation 하네스는 수학적 내부 parameter와 native 구현 후보를 제안한다. 구현은 기존 MathHarness를 재사용한다. contextual heuristic을 UCT/Bayesian optimizer라고 부르지 않는다.

이번 independent C9에서 event_id override로 witness dedup을 무효화할 수 있던 문제와, 사용자가 제출한 detected boolean만 믿어 reject-all checker를 개선으로 인정할 수 있던 문제를 수정했다. generated ID를 예약하고 실제 source/input/output의 fault+normal panel을 요구했다. focused15tests를 실제 통과했다.

또한 mutation1.0→1.1의 실제 source2버전과 같은 input을 실행했다. zero-sweep relaxation의 잘못된 proposal2개를0개로 줄였고 one-sweep normal proposal2개는 모두 보존했다. event1건은 ADOPTABLE_SCOPED, performance_reward=null로 기록했다. Krylov zero-dimension은 영구 nonrecycling GMRES bypass로 명시하고 refresh alias를 제외했다. native GCRO-DR의 recycle_dim0은 거절되며 transient empty basis는 같은 의미가 아니다.

현재 adaptive performance updates0, budgeted native choice0, W1native0이다. H08 실제cost 결과는 diagnostic context로 import하며 train reward로 만들지 않는다. 하네스 코드는 source/input hash와 제출 metadata의 일관성을 검증한다. 임의 producer의 진실성이나 수학 정리를 hash로 증명하지 않는다.

## 5. 남은 문제와 최소 후속 행동

1. genuine mixed5차 해의 존재·coupled ROW/clock/embedded/dense 조건·low-depth 구조는 unresolved다. W1에서 이를 우선 해소한다.
2. midpoint dense control은 sample 기반이고 universal certificate가 아니다. W3의 multi-probe/defect integral/dual 후보는 실제 bound와 비용을 함께 증명해야 한다.
3. checked periodic 경로의 exact admission은 일반 sparse/nonconstant/boundary operator를 처리하지 않는다. W2는 perturbation/low-rank/band 확장 시 원 residual과 추가 오차 계약을 세운다.
4. 전체 source 존재와 실제 module 소비 사이의 gap을 consumer/ablation으로 닫아야 한다. 모든 모듈을 한 단계에 강제로 호출하지 않는다.
5. current H08과 과거 corpus를 fresh holdout으로 재사용하지 않는다. 외부 solver와의 완전한 새 비교 및 fresh confirmation은 후속 실험이다.
6. local launcher와 prompt는 준비 확인했지만 장기 local agent는 시작하지 않았다. 현재 승인·접근 설정을 바꾸지 않는 interactive 실행으로 인계한다.

실행:
python3 -B tools/vigilode_evolution/local_handoff.py --launch

본문에서 복사 가능한 전체 인계문은 research/vigilode_evolution/HANDOFF_PROMPT_KO.txt다. 첫 작업은 기존 wave01 R1이며 같은 packet을 덮어쓰지 않는다. 한 wave의 R/C를 실제 수행하거나 유한 예산이 끝나면 checkpoint와 다음 선택을 남기고 멈춘다.

## 보존의 한계

최종 실행 source 집합과 선택된 native binaries, raw outputs, failure logs, current implementation 및 research packet은 EXECUTION_INPUTS/commit/별도 archive에 연결한다. Cost test binary는 실행 당시 SHA가 receipt에 없어 현재 artifact snapshot으로 표시한다. 덮어써진 중간 development binary는 원 hash와 source/log만 남은 경우가 있다. 이를 보존된 실행 byte라고 말하지 않는다. Compiler/sysroot/Cargo registry와 전체 runtime dependency를 vendoring하거나 빈 환경의 완전한 복원 실험을 수행한 것은 아니다.

이전 profile worktree ignored data는 regular1370paths/1649entries, logical712,416,486bytes를 별도 보존했다. Archive242,166,306bytes의SHA는10217985e48384db410fe2254b58c72d7e0b98fd99d4ac34169b376def47cf17이다. 모든 member content와 metadata/link, live tree 재검증을 통과했다. 현재 게시본의 exact remote 확인 뒤에만 이전 owned worktree를 정리한다.

## 최종 evidence replay 주석

새 import_cost.py가 기존80 raw output과30 timed pairs를 재계산하여2개의 MATCHED diagnostic records를 생성했다. 각각eligible_learning=false이고 raw error/work 및 paired ratio/CI가 재현됐다. 잘못된 입력5개를 거절했다. native trial과learning update는0이다. 원 campaign manifest의 randomness.used=false/seed=null 표기는bootstrap10000(seed20261204)와 모순되는 metadata 누락이며 review/BOOTSTRAP_METADATA_CORRECTION.json에 정정 근거를 보존했다. 기존 manifest나 측정값을 덮어쓰지 않았다.
