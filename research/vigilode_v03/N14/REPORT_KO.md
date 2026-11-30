# V03-N14 결과 — 연구 패키지 재현 검증과 유한 DAG 종료

**N14의 판정은 completed / qualified_limited이며, solver release는 NO_SOLVER_RELEASE / SCIENTIFIC_HOLD다.** 고정 N01–N14를 모두 종료하고 next_node=null, ready_nodes=[]로 정리했다. G0는 NOT_REQUALIFIED, 일반 production은 HOLD다. 이 결과는 유효한 연구 스냅샷의 보존·재현 성공과 아직 충족하지 못한 솔버 목표를 함께 기록한다.

현재 연구 candidate는 **vigilode-frg-research-20261130-n14**다. Distribution version은 0.3.0-frg-research.20261130.n14이며 Cargo workspace version은 **0.2.0** 그대로다. 새 solver 버전 게시나 default 정책 활성화는 수행하지 않았다. [게시 결정](RELEASE_DECISION.json), [DAG 종료](DAG_CLOSEOUT.json), [노드 수용 기준](NODE_CLOSEOUT.json)을 따른다.

## 이번에 실제로 수행한 일

N01–N13의 terminal decisions와43개 고유 output port를 읽고 identity를 대조해17개 capability의 reference·domain·provider·입력 조건·한계를 연결했다. [지원표](SUPPORT_MATRIX.json)와 [근거 연결](CAPABILITY_EVIDENCE_MAP.json)은 derived, finite numerical/implementation evidence, provider status 및 production activation을 구분한다. 모든14개 노드의 completed는 각 고정 계약의 한정된 종료이며, 원래 계획한 모든 capability의 달성을 뜻하지 않는다.

새 builder/verifier와 bounded offline runner를 만들고 현재 source/lock/vendor/review/지원표를 묶었다. 2개의 deterministic archive를 생성해 SHA256과 bytes를 직접 비교했다. 필수 review 삭제, manifest 변조, vendor payload 변조를 실험용 추출본에 적용했고 각각 exit1 및 의도한 진단으로 거절됐다. 각 변조를 복구한 원본은 다시 검증에 통과했다. [무결성 결과](INTEGRITY_RESULTS.json), [패키지 manifest](RELEASE_MANIFEST.json).

검증된 archive의 새 추출 source에서 처음에는 존재하지 않던 전용 Cargo target과 호출별 새 Cargo home을 사용했다. Rust1.94.1, Python3.12.3, Linux x86-64에서 --frozen/measurement/-j2로 quickstart와 선언한18개 integration binary를 실행했다. 첫4개 native library와 신규 executable은 compiler JSON의 fresh=false, 실제 source path 및 unique target path로 결합했다. [실행 결과](OFFLINE_AND_REPRODUCTION_RESULTS.json), [원 실행 기록](offline01/EXECUTION.json), [compiler artifacts](offline01/COMPILER_ARTIFACTS.json).

Crates/Cargo.lock/toolchain 및 production solver source에는 변경이 없다. 변경된 것은 N14 연구 패키징·근거·보고서와 현재 SSOT/실행 overlay다. Fixed DAG, topology lock, original handoff, RC2, 기존 raw failures를 보존했다. 최종 Git remote readback과 local backup 완료 여부는 [게시 receipt](PUBLICATION_RECEIPT.json) 및 preserved delivery receipt에서 별도 확인한다.

## 실제 검증 결과

| 항목 | 관측 결과 | 의미 |
|---|---:|---|
| Archive 생성 |2회, bytes 동일|기록된 환경의 패키지 재현성|
| Archive 크기 |23,130,965bytes|하나의 연구 envelope|
| Source files |2,683|고정 Git tree에 결합한 명시적 subset|
| 전체 envelope files |7,394|manifest 자신 포함|
| Vendor |125packages /4574payloadfiles|Cargo.lock과 checksum metadata에 전수 대조|
| Negative integrity fixtures |3/3거절|선택한 누락·변조 cases|
| Quickstart |exit0, SCOPED_ENDPOINT_QUICKSTART_OK|explicit/band/Fourier의 명시된 예제|
| Integration tests |18binaries,108pass,0fail,0ignored|정확한 declared inventory|
| Adaptive pilot records |108/108등록 조합 완료,t=1|별도 finite population의 완료·accounting 검사|
| 실행 전후 envelope |모든 file bytes 동일|실행 입력 불변|
| Fresh offline episode |1회,534.710초|빌드·실행·무결성 검사 총 wall time, solver benchmark 아님|

108개의 libtest test functions와 그 중 한 test가 실행하는108개 pilot configurations는 서로 다른 계수다. 이를216개의 독립 tests로 더하지 않는다. 전체 workspace/all-features/모든 플랫폼, 각 과거 Python oracle 전체를 새로 실행했다는 주장도 하지 않는다.

### 정확한 실행 inventory

| Crate | Binary | Passed | Failed | Ignored |
|---|---|---:|---:|---:|
| vigilode | scoped_release_qualification | 7 | 0 | 0 |
| vigilode | release_endpoint_contracts | 5 | 0 | 0 |
| vigilode | release_mol_contracts | 1 | 0 | 0 |
| vigilode | low_rank_endpoint_contracts | 2 | 0 | 0 |
| vigilode | release_sparse_jvp_failure | 3 | 0 | 0 |
| vigilode | release_time_aware | 1 | 0 | 0 |
| vigilode | frg_representation_bridge | 3 | 0 | 0 |
| rodas5p-core | frg_connection | 5 | 0 | 0 |
| rodas5p-core | frg_shifted_gain_transport | 1 | 0 | 0 |
| rodas5p-integrators | frg_adapter_examples | 5 | 0 | 0 |
| rodas5p-integrators | frg_attempt_contract | 14 | 0 | 0 |
| rodas5p-integrators | frg_discrete_goal | 6 | 0 | 0 |
| rodas5p-integrators | frg_guard_contract | 14 | 0 | 0 |
| rodas5p-integrators | frg_inner_budget | 5 | 0 | 0 |
| rodas5p-integrators | frg_observation_closure | 6 | 0 | 0 |
| rodas5p-integrators | frg_reconstruction_goal | 6 | 0 | 0 |
| rodas5p-integrators | frg_stage_dual | 10 | 0 | 0 |
| rodas5p-integrators | frg_stage_enclosure | 14 | 0 | 0 |

기존 scoped6개 binaries/19tests와 신규FRG12개 binaries/89tests의 합계다. Pilot 출력은 exit0만 확인하지 않고 id1–12 ×rtol3개 ×policy3개의 정확한108조합, completed outcome, final time1, failure 부재, attempts=committed+rejected를 확인했다. Test 실행 중 기록된 elapsed나 allocation 출력은 N11/N13의 고정 성능 결정을 대체하는 새로운 paired benchmark가 아니다.

## 남겨 둔 과학적 경계

| 영역 | 현재 의미 | 확대하지 않은 주장 |
|---|---|---|
| RC2 endpoint/MOL |기존 선언된 endpoint 및 반이산 방정식 시간적분 scope|일반 continuum 공간수렴성, 모든 public API|
| N01–N05 |current target/residual, sealed local stage·readout, 실제 WRMS guard 및 signed local goal|전체 adaptive trajectory, LTE/global error, 임의 callback equivalence|
| N06–N07 |fixed mass pencil, P/U connection, fixed observation-family algebra|일반 DAE, live nonidentity adapter, adaptive quotient speedup|
| N08–N09 |named exact-stage/exact-ODE reference와 sealed discrete/continuous global-goal 예제|임의 nonlinear/vector/adaptive global certificate, 두 route의 중복 합산|
| N10 |scalar nonlinear-chart/isolated-event 예제|일반 production RODAS5P covariance, derivative만으로 finite reset error 인증|
| N11 |sealed pilot의 실제 inner-budget/JVP 실험|complete zero-allocation, frozen 성능 후보, production facade|
| N12–N13 |원 spatial 실패의 원인 분해 및 source-bound baseline 보존|원 gate PASS, optimized same-error speedup, 새 global certificate|

N03 최초 검증은 n=1,2이며 n≤8은 workspace capacity다. n=4,8 pilot의 explicit shifted-gain 경로는 N11의 별도 근거로 연결했다. residual은 RHS−LHS, D=M−hγL이며 K-stage readout에 불필요한 h를 더하지 않는다. ExactStageMethod와 ExactOde는 별도 reference고, N09 continuous residual에는 이미 들어간 결함을 다시 더하지 않는다. [사용자 계약](USER_CONTRACT.md), [범위 검토](RELEASE_REVIEW.md), [claim ledger](CLAIM_LEDGER.json).

### G0와 release를 보류한 근거

- N11은 frozen_candidate=null, baseline retained다. JVP 감소와 single diagnostic elapsed만으로 achieved-error-matched 총비용 개선을 확정하지 않았다.
- N13의 optimized36개 case는 모두 unmatched다. Baseline controls36개가 matched여도 speedup/CI는 null이다. 유효168controls,84 endpoint/recorded-trace/work parity는 baseline 보존 근거이며, shared-target current84개 무효 기록은 보존되어 있다.
- N11 raw scalar success/reject100회는 allocation0이지만, complete certified success/reject는 각각100회에1000allocations 및57600allocated bytes였다. Full zero-allocation은 NOT_MET다.
- 원 C1/C2/C7 spatial minima는1.7849483342823311 /1.489466984922203 /1.3328077123911466으로, 모든 기존 인접 쌍에서1.9 이상이라는 gate를 충족하지 못했다. N12의 추가 spectral/continuous-band diagnostics는 원판정을 바꾸지 않는다.
- 원 G0 median depth≤8(<8preferred),P95≤6,fallback≤0.1,temporalorder≥4.8,speedup≥1.15,accepted-stepratio≤1.2 및 spatial gate는 그대로다.8-stage와 depth,rtol sweep과 method order를 혼동하지 않는다.

## 독립 검토와 관측된 수정

이번에는 실제 native agents를 사용했다. 한 agent는 scope 근거를 합류했고, 다른 agent는 packaging source map과 builder/verifier를 작성했다. 별도 fresh reviewer가 하나의 review pass에서 실제 소스·archive·무결성 로그·offline 결과·closure를 확인했고 연구 패키지와 유한 종료 범위에 Looks good 판정을 내렸다. 저자 검토와 독립 검토를 구분한다. 최종 verdict는 [독립 검토](INDEPENDENT_REVIEW.md)에 기록했다.

패키지 생성 전에 실제 source-selection preflight가 보존된 .rs 복사본의 상대 include를 live source처럼 추적하는 문제를 발견했고, 실제 crates source에만 include closure를 적용했다. 독립 검토에서는 timeout이 bash만 종료해 Cargo descendants가 남을 수 있는 source 결함을 발견했다. Dedicated process group 전체를 kill/wait하도록 수정하고 원 버전과 진단을 보존했다. Timeout exceptional branch는 fault-injection으로 실행하지 않았다. [수정 기록](IMPLEMENTATION_REPAIRS.json).

## Archive identity와 재현

Source commit:

    461e71d18e6d2e0a51d9bba13219b5857b4ff6a4

Source tree:

    df53c74bf380fc9cccc8d4855a4b830af6bc65d8

Archive SHA256:

    6f14056071aa901c36d68f65ffb5212f9647bc6b1fd893c2a0cd9ed600529320

Envelope manifest SHA256:

    6882f47cc00db9221143b2363fb4bcbae473f03d6dede5ae8ee660c7c193f7bf

[연구 archive](package/vigilode-frg-research-20261130-n14.tar.gz), [frozen 실행 안내](REPRODUCE.md), [최종 Git에서 archive 재생성](REBUILD_FROM_GIT.md), [전체 member identities](ENVELOPE_MANIFEST.json)를 제공한다. Toolchain/linker는 archive에 없다. 재생성에는 source commit의 새 detached worktree와 최종 N14 packaging scripts/frozen overlay를 구분한다. 최종 SSOT를 과거 source bytes로 간주해 재포장하면 builder가 거절하는 것이 정상이다.

## 종료 후 선택할 다음 일

**우선 권고는 complete certified attempt의 비용을 줄이는 한정된 실험 하나다.** 지금 확인된 raw/full allocation 차이를 출발점으로 target/witness/certification/guard/receipt의 실제 할당·시간을 측정하고, 의미와 freshness를 보존하는 workspace 재사용 후보 하나를 선택한다. 특정 함수가 원인이라고 미리 단정하지 않는다. 후보가 같은 achieved error에서 전체 비용을 줄이지 못하면 baseline을 유지하고 멈춘다.

실익 있는 후보가 생긴 뒤에만 freeze하고36-case denominator/unmatched 보존, 서로 다른 source의 isolated build, complete allocation 및 실제 paired timing으로 qualification한다. Continuum 공간 지원이나 generic certificates가 필요하면 각각 별도의 명시적 과제로 선택한다. 이 목록은 비활성 선택지이며 N15나 새 version cycle을 만들지 않았다.

EXECUTION_STATE의 status=ACTIVE는 기존 validator가 요구하는 호환값이다. 실제 DAG 종료는 dag_status=CLOSED_SCOPED_NO_RELEASE,14개 terminal node,next_node=null,ready_nodes=[]가 명시한다. 원 validator나 frozen 계획을 완화·재작성하지 않았다.
