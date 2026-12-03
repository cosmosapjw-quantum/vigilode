# Z1 — VIGILODE-RDI-v1.0 최종 결론

## 결정

**기존 production API별 solver·라우팅 동작을 유지한다. 새로운 범용 RDI mixed solver는 채택하지 않으며, K1을 production default로 승격하지 않는다.**

동결한 `RDI-K1-ARK43-TRANSPORT-FIXED-L`은 기존 ARK4(3)6L2SA와 물리적 image transport를 결합한 제한된 연구용 recipe로 보존한다. 유효한 대수적 유도와 구현 기여는 남기되, 원래 G0의 범용 고차·경제성 목표를 달성했다고 판정하지 않는다. 연구 DAG는 이 결정에서 `next=null`로 끝난다. 독립 로컬 재벤치마크는 닫힌 DAG 밖의 재현 작업이며 새 연구 노드를 자동 생성하지 않는다.

여기서 `Tier::Protected`는 계약 tier다. 그것을 모든 public API를 지배하는 하나의 solver selector로 부르지 않는다. 명시적 `Rodas5p` facade는 기존 protected RODAS5P driver family를 유지하며, `AutomaticOde`와 `ProductionSolver`의 별도 입력·미분·replay·라우팅 계약도 그대로 유지한다.

정확한 V1/V2 terminal commits와 모든 소비 port의 SHA-256은 `SOURCE_PINS.json`에 결합했다. 후보의 동결 source는 `b3522ac3fc9e72c213e883e52099519c9e662078`, 정정한 평가 harness의 measured source는 `00366d6a1e9f4ede2567b2ea27e5a1390f10dbc3`다. 후보 source와 평가 harness source를 구분한다.

## 실제 과학 검증과 한계

신규 10개와 역사적 10개 모델에 대해 Radau/BDF 각각 두 tolerance를 사용한 **80개 기준해 호출이 모두 완료**됐다. 가장 큰 독립 기준해 disagreement proxy는 H04의 `1.2675138462824437e-11`이다. 모든 모델에서 가장 엄격한 target `1e-8`의 1% 기준을 충족한다. 이 proxy는 경험적 신뢰도 지표이며 엄밀한 enclosure가 아니다.

후보의 300개 적응형 실행은 **263개 complete, 30개 unsupported, 7개 attempt-cap incomplete**다. 두 cohort에서 세 target `[1e-4,1e-6,1e-8]`을 평가한 coverage는 다음과 같다.

| Cohort | 목표 달성 | 지원 범위 밖 | 완료 실행의 목표 미달 |
|---|---:|---:|---:|
| 신규 RDI | 20/30 | 6/30 | 4/30 |
| 역사적 adversarial 회귀 | 28/30 | 0/30 | 2/30 |

지원 범위는 immutable homogeneous `G(y)=Ly`, identity mass, 고정된 물리적 Euclidean 좌표와 identity preconditioner, `n<=8192`다. Explicit `F(t,y)`에는 부드러운 비선형성과 시간 의존성을 허용한다. H06의 시간 의존 implicit operator와 H10의 nonlinear implicit part는 typed unsupported로 남긴다. 불리한 결과를 피하려고 split을 바꾸거나 tolerance grid를 넓히지 않았다.

| Case | 완료한 실행 중 최소 requested-time relative error | 미달 target |
|---|---:|---|
| H03 | `1.2325164997484425e-8` | `1e-8` |
| H04 | `2.8775676910169643e-8` | `1e-8` |
| H05 | `5.9503708742066005e-6` | `1e-6`, `1e-8` |
| IMEX-6 | `2.2210497806379076e-8` | `1e-8` |
| ADV-2 | `2.5034149633382458e-8` | `1e-8` |

H05의 더 엄격한 여섯 tolerance와 IMEX-6의 가장 엄격한 한 tolerance는 10,000 attempt cap에서 끝났다. 이는 정해진 실행 자원 안에서의 미완주이며 수학적 불가능성의 증거가 아니다. 작은 오차의 coverage witness를 timing 선택으로 사용하지 않았다.

고정 스텝 검증은 7개 모델/진단 family × 7개 step count의 **49개 완주 관측**이다. 이 수치는 49개 accuracy PASS를 뜻하지 않는다. 안정적인 smooth 구간의 endpoint slope는 약 4로 접근한다. H05의 stiff tracking 구간은 endpoint가 약 1, interior가 약 2로 감소하며, `hL`을 고정하는 다른 문제족에서는 약 1의 거동을 보였다. 고정된 ODE의 최종 고전적 극한과 stiffness를 함께 바꾸는 극한을 구분했다. H04의 coarse error `8.39e19`, `3.34e9`와 H05EXACT의 큰 초기 오차도 보존했으며 그 급격한 감소를 높은 order로 해석하지 않았다.

독립 RHS/JVP·Jacobian 검산, 정확히 같은 represented initial vector, 보존구조 검산도 수행했다. H03은 모든 고유값 실수부가 `<=-20`이지만 sampled semigroup 2-norm이 약 `1642.62`에 이르는 비정규 증폭 사례다. 음의 고유값만으로 비증폭을 가정하지 않았다. 실제 singular shifted system `W=0`, `b=1`은 잔차 1과 typed GMRES failure를 반환했다. 완주·finite·clock 검사와 실제 정확도 검사를 별도로 유지했다.

## 관측 harness 오류의 교정

초기 K1/reset/ARK43 적응형 harness는 전체 requested clock을 `integrate_observed`에 넘겨 출력 시각마다 step을 잘랐다. H2가 동결한 실제 정책은 `integrate_dense_observed([0,T])`로 적분하고 native cubic dense representation을 요청 시각에서 평가하는 것이다. 초기 data의 배열과 metric을 재계산하는 것만으로 이 정책 차이를 찾을 수 없었다.

오류를 발견한 뒤 기존 원자료·초기 결론·실행파일·부분 timing은 `OBSERVATION_CLIPPED`에 보존하고, 영향을 받은 900개 calibration과 모든 종속 pair selection/timing을 정정 실행했다. 변경되지 않은 독립 기준해, 고정 스텝 관측과 다른 대조군은 각각의 원래 provenance를 유지해 재사용했다. 후보의 계수, controller, tolerance, transport configuration은 바꾸지 않았다.

독립 검토는 H2와 수정 harness의 실제 호출 경로를 대조하고, 정정된 complete 관측들의 native schedule `[0,T]`, interior boundary hit 0, clipped step 0을 확인했다. V1에 복사한 300개 raw hash 및 263개 완주 trajectory의 global/endpoint/interior error를 다시 계산했다. 최종 coverage와 정확히 일치하며 open required finding은 없다. 정정 전의 coverage 21/30·29/30과 종속 시간 결과는 최종 판정에 사용하지 않는다.

## 같은 오차에서의 비용 판정

Strict matching으로 600개 비교 셀 중 308개가 성립했고, 중복 parameter pair를 합치면 282개다. 각 pair에 3 warmup과 15 alternating paired block을 수행해 **10,152/10,152 호출, 282/282 pair가 완주**했다. 9,979개 trajectory는 정확히 같은 calibration hash에 연결되고, 달라진 173개는 full raw를 새로 보존했다. 정정된 campaign에서 누락된 vector는 없다. 독립 검토가 17개 비교 층의 통계와 10,000회 bootstrap을 재계산해 일치함을 확인했다.

아래 비율은 모두 **후보 시간 / 대조군 시간**이며 1보다 크면 후보가 느리다. Case-balanced 기하평균은 각 case 내부 target의 paired-log median을 평균한 뒤 case에 같은 가중치를 주어 계산한다. Case median의 중앙값과는 별도 통계량이다. 95% CI는 그 기하평균의 계층형 bootstrap 구간이며 비전용 호스트·성립한 finite match에 조건부다.

| Cohort | 대조군 | Strict cells | Case median의 중앙값 | Case-balanced 기하평균 | 95% CI | 최악 cell 비율 |
|---|---|---:|---:|---:|---|---:|
| new | `reset` | 20/30 | 1.08 | 1.048 | [0.9355, 1.139] | 1.365 |
| new | `ark43` | 20/30 | 2.609 | 1.89 | [0.9727, 3.345] | 7.893 |
| new | `ark548` | 13/30 | 4.752 | 2.228 | [0.8757, 5.073] | 7.316 |
| new | `sbdf3` | 13/30 | 0.7907 | 0.8655 | [0.5211, 1.652] | 7.422 |
| new | `rodas` | 17/30 | 7 | 5.138 | [1.304, 28.41] | 434 |
| new | `composite` | 13/30 | 3.175 | 2.45 | [1.454, 4.007] | 4.971 |
| new | `dopri5` | 10/30 | 10.22 | 5.745 | [1.379, 23.82] | 37.93 |
| historical | `reset` | 28/30 | 1.102 | 1.043 | [0.928, 1.123] | 1.291 |
| historical | `ark43` | 28/30 | 10.62 | 9.935 | [6.048, 17.59] | 87.99 |
| historical | `ark548` | 20/30 | 13.51 | 12.93 | [8.083, 22.08] | 88.35 |
| historical | `sbdf3` | 22/30 | 11.45 | 9.483 | [4.355, 21.72] | 173.7 |
| historical | `rodas` | 18/30 | 3.209 | 4.758 | [1.249, 20.9] | 408.4 |
| historical | `composite` | 18/30 | 1.495 | 2.609 | [0.9099, 7.64] | 42.14 |
| historical | `dopri5` | 20/30 | 1.644 | 2.799 | [1.3, 6.457] | 33.94 |
| historical | `sundials_ark436_spgmr` | 10/30 | 0.4746 | 0.4491 | [0.3179, 0.6311] | 1.205 |
| historical | `sundials_ark548_klu` | 23/30 | 1.357 | 1.605 | [0.7801, 3.448] | 16.98 |
| historical | `sundials_ark548_fftw` | 15/30 | 1.261 | 1.11 | [0.6098, 2.039] | 6.152 |

Same-backend reset 대비 종합 비율은 신규 1.0485, 역사적 1.0430이다. 두 CI 모두 1을 포함하므로 전체 이득을 입증하지 못하며, 통계적으로 확정된 slowdown이라고도 해석하지 않는다. 국소적 이득은 남아 있다. H05의 성립한 한 target에서는 0.7254, IMEX-6의 성립한 두 target의 case median은 0.6393이었다. 따라서 transport identity와 kernel 기여를 폐기할 근거로 쓰지 않는다.

강한 native controls에 대해서는 역사적 matched cohort에서 ARK43 약 9.94배, ARK548 약 12.93배, SBDF3 약 9.48배의 비용 비율을 보였다. 신규 SBDF3 대비 기하평균 0.8655처럼 후보에 유리한 점추정도 있지만 CI가 1을 포함한다. 외부 SUNDIALS-ARK436/SPGMR 대비는 10/30 cells에서 비율 0.4491, CI [0.3179, 0.6311]의 제한된 긍정 결과다. 이를 누락하지 않으며 다른 external/backend 또는 전체 corpus에 일반화하지 않는다.

별도의 single-sample best-under-ceiling frontier에서는 후보와 native control이 함께 target을 달성한 신규20·역사적28 cells에서 K1이 가장 빠른 native arm을 이긴 cell이 0개였다. 이 frontier는 시간으로 고른 사후 진단이고 반복 strict-match 결과가 아니며, 일부 control calibration은 원래 실행파일 identity를 유지한다. 이를 통합된 routing policy나 같은 실행파일의 확정적 end-to-end speedup으로 바꾸지 않는다.

각 timing leg는 새 process와 backend/workspace를 만든다. 세 warmup은 실행파일·OS·CPU 상태를 데우며, solver/Krylov cache를 다음 호출에 넘기지 않는다. Backend setup, integration, reject/rollback와 output은 native 주 timer에 포함하고 입력 fixture 생성·전체 process 시간은 별도로 보존했다. 역사적 fixture factory가 매번 전체 열 모델을 구성하는 input 시간은 최소 production cold-start 비용이 아니다.

오차는 모든 requested time에서 `||y-y_ref||_2/max(||y_ref||_2,1e-30)`의 최댓값이다. Strict matching은 양쪽 모두 `E+d<=target`, `d<=target/100`, 양의 lower error와 최대 upper/minimum lower ratio `<=1.25`를 요구한다. 짝 선택은 error만 사용한다. Best-under-ceiling frontier와 strict matched timing을 같은 통계량처럼 섞지 않는다.

Candidate/reset은 같은 CSC operator와 GMRES backend를 사용하므로 transport 정책의 비용을 분리할 수 있다. Sparse/spectral과 external peers는 입력·미분·backend 권한이 다른 비교 층으로 유지한다. 모든 arm은 같은 물리적 문제와 요청 clock을 평가하지만, 고정된 output API의 방식은 다르다. ARK43 계열은 정본 cubic dense, ARK548/SBDF는 cubic Hermite, sparse RODAS는 native dense expansion, DOPRI endpoint API는 clipping이다. Composite는 선택 경로에 따라 DOPRI dense와 Current-W endpoint clipping을 사용한다. 각 방식의 output 비용을 포함했다.

측정은 한 CPU core에 고정했지만 unrelated 연구 작업이 있는 비전용 호스트에서 수행됐다. 따라서 paired statistics와 CI는 **이 호스트·campaign에 대한 diagnostic evidence**다. SMT sibling과 background work를 제거한 authoritative hardware 결과로 주장하지 않는다. C peer의 기존 inner 3초 cap과 native 105초 callback cap도 구분한다. 둘 모두 outer 120초 cap 아래 있으며 censoring을 숨기지 않았다. 새로운 corpus용 C adapter가 없는 450행은 not-run-adapter이지 수학적 unsupported가 아니다. 과거 57-arm 전체를 이번에 다시 실행했다고 주장하지 않는다.

## DAG가 남긴 것과 채택하지 않은 것

H1의 unified stage algebra는 raw Rosenbrock displacement U와 canonical state-unit increment K 사이의 coefficient map을 유도·구현·검산했다. Native derivative buffer는 h를 한 번 곱해 K로 옮긴다. Main, embedded와 dense output을 모두 같은 map으로 옮겨야 한다. 실제 MathHarness는 `0.3.0+rdi`이며 기존 24-test·mutation 근거를 그대로 재사용했다. Scalar/main-only probe는 4개 mutation을 하나도 잡지 못했고, coupled stage/embedded/dense 관측은 4개 모두를 잡았다.

P2는 raw residual의 직접 feedthrough를 포함하는 affine error propagation을 남겼다. K1은 다음 fixed-operator identity를 실제 solver에 구현했다.

$$W_\sigma=I-\sigma L,\quad C_\tau=W_\tau V,
\qquad C_\sigma=(1-\sigma/\tau)V+(\sigma/\tau)C_\tau.$$

이는 operator action 절감의 대수적 근거다. 현재 true residual 확인, orthogonalization, refresh/reset, rejected work와 output 비용을 함께 계산해야 전체 wall time의 이득을 판단할 수 있다. JVP 수 감소를 solver 전체 speedup으로 바꾸어 말하지 않는다.

T1/T2와 H2는 실제 mixed-stage recipe를 만들고 검증했다. H2의 Richardson Rich readout은 strict left half plane의 `z=-0.001+10i`에서 `|R(z)|^2=1.0754719445578085>1`이므로 A-stable하지 않다. Fine readout도 관측된 stiff order·경제성 조건에서 채택 근거를 얻지 못했다. P1 selector와 P2 controller, K2의 후속 kernel도 해당 범위에서 promotion 근거가 부족했다. 이 유한 recipe 집합의 부정적 결과를 모든 mixed integrator의 불가능성 정리로 확대하지 않는다.

원래 G0의 order `>=4.8`, same-error median wall speedup `>=1.15`, accepted-step ratio `<=1.2`와 나머지 고정 문턱은 `G0_DISPOSITION.json`에 그대로 남겼다. 좁은 fixed-L fourth-order ARK43 검증으로 범용 G0를 대신하지 않는다. IMEX-FRG의 A20/G84/IMEX18과 과거 spatial·G0 실패는 역사적 근거로 유지했으며 신규 heldout 성공으로 재분류하지 않았다.

## 재현, 게시와 로컬 인계

`FINAL_DECISION.json`과 `REPRODUCIBLE_HANDOFF.json`이 Z1의 두 output port다. `LOCAL_CODING_AGENT_PROMPT.md`는 실제 case grid, strict matching, timing blocks, caps, source·binary identity와 실패 보존 규칙을 담은 완성된 인계문이다. `prepare_local_bench.py`는 정확한 게시 commit에서 별도 worktree를 만들고 runtime context·tool versions·실제 agent input을 기록한다. `local_smoke.py`는 native 완주/오차와 unsupported/singular 응답을 네 번의 유한 실행으로 확인한다.

Source commit은 자신의 미래 push·원격 확인 결과를 포함할 수 없으므로 C10의 source-side marker는 `PARTIAL`이다. 실제 게시, remote readback, bundle restoration, 새 local worktree/preflight/smoke, superseded worktree 정리는 **이 exact commit을 가리키는 coordinator의 `research/vigilode_rdi/final_delivery/` receipt**에서 완료시킨다. 이는 scientific result를 다시 쓰거나 새 node를 만드는 절차가 아니다.

Agent 실행은 자동으로 시작하지 않는다. 실제 준비 receipt는 `PREPARED_NOT_LAUNCHED`를 기록하며, 같은 source·branch·prompt를 확인하는 명시적 `--launch` 명령이 로컬 Codex를 실행한다. 기존 설정과 정상 workspace-write 권한을 사용한다. 최종 coordinator는 12개 node가 terminal인 `CLOSED`, ready list는 빈 배열로 닫힌다.

계약 이력의 한계도 남긴다. H0의 `R2`는 원전 전체 정리 검토를 H1/T2로 미룬 `PARTIAL` 기록이다. Z1은 그 역사적 marker를 소급해 `DONE`으로 바꾸지 않는다. 따라서 12개 node의 terminal 판정은 240개 계약 모두가 완전히 충족됐다는 뜻이 아니다. 최종 비용·관측 오차·유한 안정성 반례에 기초한 위 결정과, ARK order reduction 문헌의 완전한 정리 검토는 별개다. 이 결정은 문헌 완전성이나 일반적 불가능성 정리를 주장하지 않는다.
