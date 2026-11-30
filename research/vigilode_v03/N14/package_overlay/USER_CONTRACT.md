# VigilODE FRG 연구 스냅샷 사용자 계약

배포 봉투: **vigilode-frg-research-20261130-n14**  
Distribution version: **0.3.0-frg-research.20261130.n14**  
Cargo library version: **0.2.0**

이 스냅샷은 연구 구현과 그 범위별 근거를 재현하기 위한 소스·의존성 봉투다. Solver release 결정은 **NO_SOLVER_RELEASE / SCIENTIFIC_HOLD**이고, `scientific_release_ready=false`, production **HOLD**, G0 **NOT_REQUALIFIED**다. Frozen optimized solver candidate는 없다. Distribution version은 봉투 identity이며 Cargo library version 변경이나 새 solver 성능 승격을 뜻하지 않는다.

## 원천과 현재 상태

고정 source commit은 `461e71d18e6d2e0a51d9bba13219b5857b4ff6a4`, tree는 `df53c74bf380fc9cccc8d4855a4b830af6bc65d8`이다. `source/` 아래 SSOT와 EXECUTION_STATE에는 그 시점의 N13 완료·N14 다음 pointer가 보존된다. 이는 source snapshot의 역사적 상태다. 현재 N14 종료와 자동 다음 노드 없음은 외부 최종 `research/vigilode_v03/N14/DAG_CLOSEOUT.json` 및 현재 EXECUTION_STATE에서 확인한다.

이 문서의 `source/...`는 archive-relative 경로다. `SUPPORT_MATRIX.json`과 `CAPABILITY_EVIDENCE_MAP.json`에는 repository-relative identity도 명시한다. 외부 실행 결과는 이 봉투·source·archive SHA256에 연결되어야 한다.

## 사용 가능한 의미와 범위

기존 RC2 endpoint 계약은 유한 전진 시간, 유한 초기 상태, identity mass와 양의 scalar tolerance를 전제로 한다. Native 성공과 실제 final time을 확인해야 요청한 endpoint로 해석할 수 있다. Partial accepted result는 요청 endpoint가 아니다. 명시적 derivative/replay 권한, exact declared sparse pattern, source-owned 구조의 전제는 그대로 유지한다. 모든 기존 public API가 scoped 지원표에 포함되는 것은 아니다.

기존 MOL 지원은 이미 시험한 선언된 반이산 diffusion/Allen–Cahn 방정식의 시간적분 범위다. 원 C1/C2/C7 공간 gate가 FAIL이므로 일반 continuum 공간 정확도나 PDE 수렴성을 보증하지 않는다. Generic custom MOL/P1은 experimental이다. 기존 declared low-rank/Lawson 경로의 원 residual/fallback와 documented tight-goal misses도 유지한다.

FRG 경로는 명시된 research opt-in 구현이다. N02는 현재 target의 true residual과 witness 상태를 묶는다. N03/N05는 같은 numerical method의 exact-stage 결과에 대한 local readout 오염을 제한한다. N04는 선택된 실제 endpoint/WRMS predicate를 검사한다. N06/N07은 fixed pencil/family에서 검증된 algebra·connection 범위를 제공한다. N08/N09의 global goal은 아래 reference와 sealed domain 안에서만 읽는다. N10은 제한된 nonlinear chart·isolated event 예제다. N11은 12개 등록 source의 bounded pilot이며 production facade를 추가하지 않는다.

세부 domain, 차원, provider, 필수 포트와 거절 조건은 SUPPORT_MATRIX의 capability별 항목을 따른다. Buffer capacity를 지원 차원 전체의 witness로 해석하지 않는다. N03 원래 n=1,2 검사와 N11 explicit shifted-gain을 통한 n=4,8 pilot 확장은 별도 근거다.

## Reference·단위·오차의 해석

고정 shifted target은 `D=M-h*gamma*L`, residual은 **RHS-LHS**다. K-stage는 state increment이며 main/embedded/dense readout의 contamination에 추가 h를 곱하지 않는다. `btilde`는 이미 difference row다. Main, embedded, dense output을 서로 바꾸지 않는다.

`ExactStageMethod`는 같은 start·tableau·target의 numerical method를 exact stage solve로 계산한 reference다. `ExactOde`는 exact ODE flow이며, N08에서 독립적인 `tau=flow-exact-stage-map` enclosure가 필요하다. Embedded error estimator는 tau가 아니다. N08 실제 native domain은 scalar homogeneous decay, fixed exactly accumulated grid, identity mass/connection이다. 임의 nonlinear/vector ODE나 adaptive full-state certificate를 제공하지 않는다.

N09 continuous route는 같은 physical chart의 exact ODE와 reconstruction을 비교한다. Whole-slab residual `f(U)-Udot`가 stage와 dense coefficient 효과를 이미 포함한다. Jump 부호는 `Uminus-Uplus`이며 metric 변환은 별도다. N03/N05/N08 오차를 N09에 더하지 않는다. 이 경로는 sealed scalar/2D analytic field와 conformal metric에 한정된다.

모델의 component scales와 state/equation/output units를 명시한다. Pilot 수치는 dimensionless model의 결과이며 임의 물리 단위 또는 일반 모델에 대한 certification으로 확대하지 않는다. 서로 다른 state/equation norm에는 유효한 transport가 필요하다.

## Witness·실패 처리

`Verified`는 해당 provider의 현재 target/arithmetic/domain 전제 안에서 읽는다. `Estimated` 및 `ConditionalF64`는 그 상태 그대로이며, `Unavailable` 또는 missing witness를 성공값으로 치환하지 않는다. Stale stamp/epoch, target·norm·tableau 변경, unsupported model, uncertain assembly, singular actual shift, insufficient tube, nonfinite input은 명시된 오류/거절 조건이다.

N04의 overlapping interval이나 kappa_s>=1은 unresolved다. Selected branch가 같아도 next h, future grid, full trajectory 동등성은 자동으로 따라오지 않는다. N10 physical-event `DerivativeOnly`는 finite-error certificate가 아니다. 별도 finite producer가 exact affine same-event neighborhood와 zero remainder를 확인한 예제만 해당 finite status를 준다.

실패 보고에는 envelope/source/archive identity, 실제 명령, toolchain/platform, model/domain/reference, stderr/exit, actual final time 및 available partial-work receipt를 포함한다. Arbitrary native Err에는 완전한 receipt가 없을 수 있다. Stateful callback의 임의 replay나 성공 재해석을 하지 않는다.

## 비용·정확도 판정

N11 raw warm scalar success/reject에는 각100회 측정에서 allocation 0이지만, complete certified success/reject는 각100회에1000 allocations 및57600 allocated bytes였다. Complete zero-allocation은 NOT_MET다. Setup·error·fallback·proof·receipt 비용을 제외한 raw 결과를 full attempt 보장으로 읽지 않는다.

N13의 source-bound 유효 baseline controls는168개, paired endpoint/recorded-trace/work 일치는84/84다. 초기 current 84 cache-reuse 실행은 invalid로 보존되고 isolated build 결과로 대체됐다. Optimized 36개는 모두 unmatched이며 speedup/CI는 null이다. Baseline parity와 local tolerance sweep은 G0 speedup·depth·temporal order의 근거가 아니다.

원 spatial minima C1=1.7849483342823311, C2=1.489466984922203, C7=1.3328077123911466은 모든 기존 인접 쌍에서1.9 이상이라는 gate를 충족하지 못했다. Finer-grid/static diagnostics는 원판정을 바꾸지 않는다.

## 오프라인 재현과 배포 경계

Rust 1.94.1과 적합한 linker/platform은 별도 준비해야 하며 toolchain 자체는 봉투에 포함되지 않는다. Cargo.lock과 검증된 vendor를 사용하고, fresh target 및 empty Cargo home에서 frozen/offline 검증을 수행한다. 서로 다른 source build에서 Cargo target을 공유하지 않는다. 정확한 실행·검증 명령은 봉투 최상위의 `REPRODUCE.md`와 `TEST_INVENTORY.json`을 따른다.

선언된 검증 inventory는18 test binaries/108 test functions와 `scoped_endpoint_quickstart`다. 이 문서는 실행 전 고정되는 scope 문서이므로 PASS를 기록하지 않는다. 실제 결과·명령·환경·archive identity는 외부 현재 N14 `OFFLINE_AND_REPRODUCTION_RESULTS.json`에서 확인한다. Selected package test 통과와 scientific release/G0 판정은 별도다.

기존 `v0.2.0-scoped-rc2` tag·asset은 그대로 유지한다. 실패 또는 rollback 시 해당 baseline과 보존된 근거로 돌아가며 원 실패를 삭제하거나 retag하지 않는다. 연구 봉투의 Git 보존은 solver release 게시 승인이 아니다. 이 DAG의 종료 후 자동 N15, 새 version cycle, main merge 또는 crates.io 배포를 시작하지 않는다.
