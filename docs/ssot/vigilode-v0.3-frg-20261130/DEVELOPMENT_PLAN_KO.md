# VigilODE v0.3 FRG Implementation Plan

> **For agentic workers:** Use the host's available task-by-task implementation workflow. 사용자가 지정한 기존 노드/단계만 수행한다. 각 항목은 체크박스로 추적하며 새 DAG 노드를 자동 생성하지 않는다. Native subagent는 독립 유도·검토와 분리된 쓰기 범위에 사용한다.

**Goal:** FRG의 단계 잔차·출력·실제 guard 계약을 native inner forcing에 연결하고 정확도·비용·지원 범위를 검증한 차기 후보를 만든다.

**Architecture:** 기존 solver와 RC2 지원 영역을 기준선으로 두고, true-target witness → forward enclosure → guard → 선택적 dual/connection/global goal → bounded inner policy를 additive opt-in으로 연결한다. 기존 derivative 권한·부분 결과·work accounting을 유지한다. 연구 목적과 의미 규약은 RESEARCH_PLAN_KO.md와 COMMON_CONTRACTS.md를 따른다.

**Tech Stack:** Rust 1.94.1 workspace, existing directed interval/provider modules, Python 3.12.14/SymPy 1.14.0 exact oracles, pinned Git/Cargo/offline vendor.

**Spec:** [연구계획](RESEARCH_PLAN_KO.md), [공통 계약](COMMON_CONTRACTS.md), [검증 프로토콜](VALIDATION_PROTOCOL.md), [제안 인터페이스](INTERFACES.md).

## Global Constraints

- 이 문서는 DAG.json에서 생성한 view다. 정확히14개 node, 각 R10+C10=총280개 소연구 스케치; 지금은 NOT_RUN.
- RC2 commit/tag/asset, original C1/C2/C7 FAIL와 G0 thresholds, append-only ledger를 보존한다.
- main/embedded/dense, discrete/continuous, state/equation, scientific status/runtime leaf를 각각 분리한다.
- Source/witness identity와 실제 callback 권한, 모든 failed/rejected work, warm hot-loop allocation 목표를 유지한다.
- 변경된 의존성만 재검증하며 node 종료와 capability Verified를 구분한다.

## Review Focus

- N02/N06: 다른 target/epoch/metric의 residual과 gain을 결합하거나 P와 U를 혼동하는 경우.
- N03/N04: main contamination을 빼고 moving WRMS scale, zero scale 또는 실제 branch priority를 잘못 처리하는 경우.
- N05/N08/N09: nonlinear/dual/flow/slab remainder를 빠뜨리거나 defect를 두 번 집계하는 경우.
- N04/N11: rejected attempt에서 history·work를 잃거나 certified fallback/worker가 숨은 allocation을 하는 경우.
- N12/N13/N14: 원 공간 FAIL과 unmatched/failed case를 누락하여 지원·성능·출시 판정을 확대하는 경우.

각 항목의 대응 negative fixture와 수용 기준은 해당 node에 들어 있다.

## 고정 DAG

실선은 named data port, 점선은 terminal decision dependency다. 실제 포트/진입조건의 원천은 DAG.json이다.

```mermaid
flowchart TD
  N01["N01 source·표현 접합"]
  N02["N02 attempt·witness"]
  N03["N03 stage·readout"]
  N04["N04 실제 guard"]
  N05["N05 signed dual"]
  N06["N06 P/U 연결"]
  N07["N07 finite closure"]
  N08["N08 discrete goal"]
  N09["N09 whole-slab goal"]
  N10["N10 비선형·event"]
  N11["N11 inner forcing"]
  N12["N12 공간 수렴"]
  N13["N13 비용·자격"]
  N14["N14 패키지·종료"]
  N01 --> N02
  N02 --> N03
  N03 --> N04
  N03 --> N05
  N02 --> N06
  N03 --> N06
  N06 --> N07
  N03 --> N08
  N05 --> N08
  N06 --> N08
  N04 -.-> N08
  N03 --> N09
  N06 --> N09
  N04 -.-> N09
  N06 --> N10
  N04 -.-> N10
  N03 --> N11
  N04 --> N11
  N05 -.-> N11
  N07 -.-> N11
  N08 -.-> N11
  N09 -.-> N11
  N10 -.-> N11
  N01 --> N12
  N11 --> N13
  N12 -.-> N13
  N13 --> N14
  N05 -.-> N14
  N06 -.-> N14
  N07 -.-> N14
  N08 -.-> N14
  N09 -.-> N14
  N10 -.-> N14
  N12 -.-> N14
```

## 노드 목록

| ID | 목표 | 선행 노드 | 계획 상태 |
|---|---|---|---|
| [V03-N01](nodes/V03-N01.md) | 현재 코드와 FRG 수학의 의미·source 접합 | 없음 | ready |
| [V03-N02](nodes/V03-N02.md) | Attempt·witness·true-target residual 계약 | V03-N01 | planned |
| [V03-N03](nodes/V03-N03.md) | V1 순차 stage enclosure와 main·embedded·dense 출력 | V03-N02 | planned |
| [V03-N04](nodes/V03-N04.md) | Endpoint-dependent WRMS와 full attempt guard | V03-N03 | planned |
| [V03-N05](nodes/V03-N05.md) | V2 signed stage adjoint와 잔차 예산 | V03-N03 | planned |
| [V03-N06](nodes/V03-N06.md) | V5 typed P/U mass connection과 physical output | V03-N02, V03-N03 | planned |
| [V03-N07](nodes/V03-N07.md) | V6 finite-family all-shift observation closure | V03-N06 | planned |
| [V03-N08](nodes/V03-N08.md) | V3 discrete global goal 주경로 | V03-N03, V03-N04, V03-N05, V03-N06 | planned |
| [V03-N09](nodes/V03-N09.md) | V4 scalar·2×2 whole-slab reconstruction 보조경로 | V03-N03, V03-N04, V03-N06 | planned |
| [V03-N10](nodes/V03-N10.md) | Nonlinear q·physical event의 제한적 opt-in adapter | V03-N04, V03-N06 | planned |
| [V03-N11](nodes/V03-N11.md) | 관측·guard 오차 예산 기반 inner forcing과 실제 hot-loop 최적화 | V03-N03, V03-N04, V03-N05, V03-N07, V03-N08, V03-N09, V03-N10 | planned |
| [V03-N12](nodes/V03-N12.md) | 기존 공간 수렴 실패의 분리·교정 또는 명시적 유지 | V03-N01 | planned |
| [V03-N13](nodes/V03-N13.md) | 동일 달성 오차·출력·실행조건에서 성능과 allocation 검증 | V03-N11, V03-N12 | planned |
| [V03-N14](nodes/V03-N14.md) | 차기 scoped version 지원표·패키지·게시 결정과 DAG 종료 | V03-N05, V03-N06, V03-N07, V03-N08, V03-N09, V03-N10, V03-N12, V03-N13 | planned |

---

## V03-N01 — 현재 코드와 FRG 수학의 의미·source 접합

**목표:** rc2 기준선, 첨부 FRG의 pinned 연구 소스, 차기 개발 source를 연결하고 실제 facade의 K/U 표현, output assembly, callback·잔차·작업계수를 보존하는 최소 구현 계약을 만든다.

**계획 상태:** `ready` · 실행/수치 결과: `NOT_RUN` · 결과 판정: 미정.

**원천:** `DAG.json`의 `V03-N01`. 이 문서는 생성된 view다. **실행 기록 경로(제안):** `research/vigilode_v03/N01/`. `H`는 첨부 주 전달서의 절/식이다.

### 선행 입력과 의존성

- 공개 v0.2.0-scoped-rc2 tag target efcad405a62f8cdd6b4ca8afb84e2f3ea296cf76, offline asset SHA256 402734a46f4a323ac5e1d9a66f3321bd54e20319e52127f4f9cafa4a796ea751
- 첨부 ZIP SHA256 83dc2eb0062317e2e2b298c3c794da53007c4698e3bca65b8ef35cecada4e54e, 내부 MANIFEST.sha256, source manifest와 167개 exact assertion의 원기록
- FRG source commit 933922495045796c99c530b0f1f1efd8fec83ed0, public main 확인 commit 8d0c79184e09efb5bdadc24a6315c60a71a44264
- 현재 계획 작성 중 확인한 13개 core/integrator 파일의 FRG-source 대 rc2 byte identity 예비근거; facade와 실제 callback/accounting 의미는 별도 접합 대상
- 현재 개발 HEAD/tree, dirty 상태, active SSOT pointer, 이전 G0·공간 수렴 실패와 release 지원표

| producer | port | 진입 조건 |
|---|---|---|
| 없음 | 없음 | 기준 입력에서 시작 |

**결정만 기다리는 노드:** 없음. 선택적 성공을 강요하지 않는다.

### 출력 계약

| port | 의미 |
|---|---|
| source_bridge | source별 exact commit/blob/hash, same-bytes/changed/source-unavailable 구분과 재사용할 evidence의 범위 |
| representation_bridge | 실제 kernel의 K/U stage 변환과 main/embedded/dense rows, ft·mass·residual 부호 및 norm의 대응식 |
| callback_work_contract | RHS/JVP/Jacobian/time derivative/failed·rejected attempt 호출 의미 및 계수 위치의 provenance |
| minimal_integration_scope | 차기 version의 첫 consumer, additive opt-in 변경경계와 N02가 소비할 target schema 요구 |

### 가정·적용 범위

- 동일 source bytes는 그 파일에 관한 기존 source-inspection을 재사용할 근거이며 전체 call graph의 의미 동등성을 자동 보장하지 않는다.
- FRG의 K-stage는 상태 단위를 갖는다. facade가 다른 U-stage를 쓰면 변환을 유도하고 output rows와 residual ports를 함께 변환한다.
- 이미 측정된 rc2 결과는 선언된 source·환경·scope에서 재사용하고 이번 노드에서 새 runtime 결과로 표시하지 않는다.

### 범위 밖 목표

- solver 수치알고리즘 최적화
- 기존 실패의 판정기준 변경
- main branch 또는 rc2 tag/asset 변경
- FRG 이론의 새 전면 증명심사

### 현재 소스 접점

- crates/vigilode/src/release_endpoint.rs
- crates/vigilode/src/release_mol.rs
- crates/rodas5p-integrators/src/sequential.rs
- crates/rodas5p-integrators/src/integrate.rs
- crates/rodas5p-integrators/src/adaptive.rs
- crates/rodas5p-integrators/src/g4_s5b0_inner_tolerance.rs
- crates/rodas5p-core/src/norms.rs
- crates/rodas5p-core/src/residual_gain.rs
- crates/vigilode-coupled/src/residual_first.rs
- crates/vigilode-coupled/src/switching.rs
- docs/vigilode_vr6b_final_scoped_review_20261129/TEST_INVENTORY.txt
- docs/vigilode_vr6b_final_scoped_review_20261129/QUALIFICATION_RESULTS.json

### 신규 파일 위치 — proposed

- research/vigilode_v03/N01/SOURCE_BRIDGE.json
- research/vigilode_v03/N01/REPRESENTATION_BRIDGE.md
- research/vigilode_v03/N01/CALLBACK_WORK_CONTRACT.json
- crates/vigilode/tests/frg_representation_bridge.rs

### 인터페이스·계산식 — proposed

- Proposed semantic record SourceBridge { baseline_commit, theory_commit, current_commit, file_path, blob_ids, semantic_obligations, evidence_refs }.
- Proposed mathematical adapter: k = T_stage(h, tableau) u; C_u = C_k T_stage; r_k = T_equation r_u plus explicitly bounded operator/RHS defects. T_stage/T_equation must be derived from the actual implementation; an h factor is not assumed.
- Work receipt input is actual callback entry/exit and attempt status; output partitions successful, retryable, fatal and rejected work without replacing observed counts by nominal stages × colors.

### 수용 기준

| ID | 통과 또는 명시 판정 기준 | 실제 확인 방법 |
|---|---|---|
| N01-A1 | 13개의 비교 대상이 exact commit/blob에 묶이고 facade까지의 call-chain에서 의미 확인이 남은 지점을 명시한다. | 저장된 source hash 및 function/caller 읽기; 미변경 file의 중복 감사 생략 |
| N01-A2 | 같은 물리 endpoint·embedded difference·dense output을 두 stage 표현에서 복원하며 부호·h 차수·단위가 일치한다. | 작은 rational affine fixture 및 실제 tableau row로 대조; h를 추가하면 실패하는 negative fixture |
| N01-A3 | projected LHS−RHS와 physical RHS−LHS, target-used discrepancy, mass/state/equation map을 이름과 식으로 구분한다. | FRG V1/V5 및 실제 residual producer/consumer 대응 검토 |
| N01-A4 | 기존 callback 계수·failure prefix·rejection history가 새 contract에서 유실되지 않는다. | 기존 계수 tests/evidence 재사용, 변경되는 adapter에 한해 failure injection |
| N01-A5 | 후속 코드 작업의 위치와 미구현 API를 구분하고 source-inspected/exact-checked/runtime-verified 상태를 혼동하지 않는다. | 근거-주장 mapping과 신규 path의 proposed 표시 검사 |

### 실패·복구

| 분류 | 조건 | 반환/수정 |
|---|---|---|
| input_dependency | 참조 commit 또는 file source가 없다. | 해당 path와 port만 unavailable로 표시하고 확보된 baseline·첨부 근거는 유지한다. |
| theoretical | K/U 변환이 readout·residual·단위를 동시에 보존하지 않는다. | 반례와 실제 변환식을 남기고 N02의 target 정의를 교정한다; 의미가 맞지 않는 branch를 합치지 않는다. |
| implementation | 계수가 명목 stage/color 수를 쓰거나 실패 callback을 빠뜨린다. | 오류 위치와 기존 증거를 기록하고 좁은 adapter 교정을 N01 내부에 수행한다. |
| policy_scope | 새 SSOT를 default main 전체의 변경 또는 rc2 재승인으로 표현하게 된다. | canonical branch/commit과 successor 범위를 정확히 기록하고 historical release authority는 보존한다. |

**Fallback:** 확인된 연구 consumer의 K-stage 경로부터 additive opt-in으로 연결하고, 아직 접합되지 않은 facade는 기존 rc2 동작·지원범위를 유지한다.

### 유한 자원·종료 규약

```json
{
  "source_files_initial_max": 20,
  "representation_fixtures_max": 8,
  "callback_failure_modes_max": 6,
  "numerical_benchmark_runs": 0,
  "full_suite_runs_for_unchanged_sources": 0,
  "limit_result": "실제 접합에 필요한 file이 상한 밖이면 같은 노드의 입력목록을 근거와 함께 교정한다. 새 DAG node를 만들거나 모르는 source를 동일하다고 가정하지 않는다."
}
```

- positive: Produce the declared outputs, real evidence and a scoped disposition; activate only supported capability ports.
- limited_or_negative: Preserve exact failed claim/domain or unresolved obligation and disable the affected optional capability; downstream decision edges continue.
- blocked: Record actual input/environment/access dependency without claiming refutation or Verified capability.
- stop: Stop at this node after the selected scope and finite computation envelope; never append a successor node automatically.
- rollback: Preserve RC2 and prior valid artifacts; revert only this node implementation if it breaks its admitted contract; keep negative evidence.

### 이론 R1–R10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **R1.** 증명할 동등성의 대상을 physical readout, target equation, complete attempt observables로 고정한다. 산출: REPRESENTATION_BRIDGE.md: target statement
- [ ] **R2.** FRG의 V1/V5 전제와 13개 동일 source 근거를 재사용하고 facade에서 남은 의미 의무만 추린다. 산출: SOURCE_BRIDGE.json: reusable and changed obligations
- [ ] **R3.** 실제 sequential K-stage와 facade U-stage 식을 coefficient·h·mass 단위까지 기록한다. 산출: REPRESENTATION_BRIDGE.md: definitions
- [ ] **R4.** 두 stage 좌표 사이 T_stage 및 equation residual 변환을 직접 유도한다. 산출: REPRESENTATION_BRIDGE.md: transformation identities
- [ ] **R5.** main, 이미 차분된 embedded row, dense row, 시간미분 항의 변환을 각각 계산한다. 산출: READOUT_MAP.json
- [ ] **R6.** nonidentity mass, h 변화, projected residual 부호 반례로 잘못된 단순치환을 구별한다. 독립 담당자가 원자료·식·반례를 직접 대조한다. 산출: BRIDGE_COUNTEREXAMPLES.json
- [ ] **R7.** target-used operator/model 차이를 별도 defect ports로 분해하고 차원을 확인한다. 산출: TARGET_DEFECT_MAP.md
- [ ] **R8.** 계약이 보존하는 상태·관측량과 아직 보존되지 않는 전체 driver 의미를 판정한다. 산출: SEMANTIC_SCOPE.json
- [ ] **R9.** 변환 결과를 attempt/witness와 실제 계수·실패 반환 타입의 요구사항으로 전달한다. 산출: CALLBACK_WORK_CONTRACT.json
- [ ] **R10.** 도출식·재사용 근거·미해결 접점을 한 번 닫고 N02 입력을 고정한다. 산출: NODE_CLOSEOUT.json

### 코딩 C1–C10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **C1.** 개발 branch HEAD/tree와 working tree 상태를 확인하고 rc2 및 첨부 identities를 고정한다. 산출: EXECUTION_INPUTS.json
- [ ] **C2.** 관련 function과 caller를 rg로 추적해 현재 source bridge를 생성한다. 산출: SOURCE_BRIDGE.json
- [ ] **C3.** K/U/readout 부호·단위 오류를 검출할 최소 rational fixture를 정의한다. 산출: BRIDGE_FIXTURE_SPEC.json
- [ ] **C4.** source별 연결 순서, 최대20개 초기 source·8개 representation fixture·6개 callback failure mode와 독립 read-only 검토/단일 writer의 실행 배치를 고정한다. 산출: 같은 node record의 실행순서·source/fixture manifest·자원 배치
- [ ] **C5.** 필요한 작은 representation adapter 또는 검사용 계산 코드를 해당 opt-in 경계에 작성한다. 산출: frg_representation_bridge.rs
- [ ] **C6.** 실제 tableau와 h 여러 값으로 endpoint/embedded/dense 복원을 대조한다. 산출: BRIDGE_TEST_RESULTS.json
- [ ] **C7.** retryable/fatal/rejection callback 기록을 읽고 변경된 계수 접점만 failure-injection으로 검증한다. 산출: CALLBACK_ACCOUNTING_RESULTS.json
- [ ] **C8.** 동일 source의 기존 테스트를 재사용하고 변경된 adapter에 한해 회귀검증한다. 산출: DELTA_VALIDATION.json
- [ ] **C9.** 독립 검토자가 actual call-chain, stage 변환, readout·residual sign·callback accounting mapping을 source 및 exact fixture와 대조하고 현재 누락만 교정한다. 산출: RUN_MANIFEST.json
- [ ] **C10.** 계획/adapter 변경을 노드 단위 commit으로 남기고 remote identity와 깨끗한 상태를 확인한다. 산출: NODE_CLOSEOUT.json

### 실행·검증 명령

상태: `future_after_implementation`. 기대 판정: All registered positive and negative contract assertions pass; no claim before actual execution.

```bash
cargo test --locked -p vigilode --profile measurement --test frg_representation_bridge
```

오프라인 실행은 저장소 `tools/cargo-offline.sh --vendor-dir <실제 vendor>`로 위 Cargo arguments를 전달하고 `--locked`를 `--frozen`으로 치환한다. 새로운 test 파일은 이 노드의 C5에서 구현될 예정이며 현재 명령을 실행한 기록이 아니다.

---

## V03-N02 — Attempt·witness·true-target residual 계약

**목표:** 하나의 forward attempt에서 source/model/operator/mass/metric/epoch와 residual/gain의 의미를 결합하고 target-minus-used defect를 한 번만 계상한다.

**계획 상태:** `planned` · 실행/수치 결과: `NOT_RUN` · 결과 판정: 미정.

**원천:** `DAG.json`의 `V03-N02`. 이 문서는 생성된 view다. **실행 기록 경로(제안):** `research/vigilode_v03/N02/`. `H`는 첨부 주 전달서의 절/식이다.

### 선행 입력과 의존성

- N01의 source/semantic bridge와 selected live integration seam
- h>0, t,y,M,L,gamma, actual K-stage tableau/output rows
- state/equation norms 및 component reference scales
- current residual/gain provider와 model/operator evaluation uncertainty

| producer | port | 진입 조건 |
|---|---|---|
| V03-N01 | representation_bridge | derived mapping on actual pinned source |
| V03-N01 | callback_work_contract | source-inspected and fixture-bound |

**결정만 기다리는 노드:** 없음. 선택적 성공을 강요하지 않는다.

### 출력 계약

| port | 의미 |
|---|---|
| attempt_context | 불변 target, epoch, tableau, norm, callback domain, arithmetic semantics의 최소 식별 record |
| target_stage_residual | 각 stage의 r_target enclosure 또는 precise unavailable; target-used discrepancy의 unique ports |
| witness_status | κ/η의 verified·estimated·unavailable와 domain/reason |

### 가정·적용 범위

- D=M−hγL은 state space에서 equation space로 가는 regular pencil이며 h>0이다. M 자체의 invertibility는 stage identity에 필수적이지 않다.
- r=rhs−Dkhat; projected residual의 LHS−RHS convention은 adapter에서 negation한다.
- 기존 LinearTargetId::shifted는 I−hγJ이므로 일반 mass에는 represented target 또는 명시적 mass normalization 증명이 필요하다.
- 첨부 연구 기준 933922495045796c99c530b0f1f1efd8fec83ed0에서 읽은 수치 핵심 13개 소스는 부모의 현재 원격 검사에서 rc2 efcad405a62f8cdd6b4ca8afb84e2f3ea296cf76와 byte-identical로 확인되었다. 새 release_endpoint/facade/options의 결합은 N01 mapping을 따른다.
- 이 노드의 모든 R/C 단계는 향후 실행 계획이다. 첨부의 derived/exact checked/source-inspected 근거를 implementation-verified로 승격하지 않는다.
- 필수 leaf witness의 target/domain/norm/epoch/arithmetic semantics를 충족할 때만 verified를 반환한다. Conditional f64 bound와 point/sample estimate는 estimated에 남긴다.
- 기존 오프라인 rc2, original spatial failures 및 historical G0 disposition을 보존하고 opt-in feature와 기존 행동의 변경을 명시한다.

### 범위 밖 목표

- 임의 callback에 대한 derivative/inverse-gain 인증 생성
- identity hash를 수학적 inequality 증명으로 취급
- general singular DAE flow 지원
- 프로젝트 전체의 신규 policy/ledger framework

### 현재 소스 접점

- crates/rodas5p-core/src/residual_gain.rs
- crates/rodas5p-core/src/norms.rs
- crates/rodas5p-integrators/src/sequential.rs
- crates/rodas5p-integrators/src/integrate.rs
- crates/vigilode-coupled/src/residual_first.rs

### 신규 파일 위치 — proposed

- crates/rodas5p-integrators/src/frg_attempt.rs
- crates/rodas5p-integrators/tests/frg_attempt_contract.rs

### 인터페이스·계산식 — proposed

- PROPOSED semantic interface: bind_attempt(target_id, epoch, tableau_id, norm_id, h, callback_domain) -> AttemptContext | ContextError
- PROPOSED math I/O: r_target=r_used+h δf+h²g δf_t+h Σ_(j≤i)Γ_ij δL khat_j−δM khat_i; output includes enclosure of each term and unique ownership
- PROPOSED typed witness view: (AttemptContext, gain_domain, arithmetic_semantics, bound, EvidenceStatus); it must reuse existing GainEvidence rather than merely copy the label

### 수용 기준

| ID | 통과 또는 명시 판정 기준 | 실제 확인 방법 |
|---|---|---|
| N02-A1 | same-target identity and target-minus-used residual match direct exact matrix subtraction including diagonal δL and −δM terms | exact rational fixture with independently assembled target/used pencils |
| N02-A2 | wrong sign, stale epoch/operator/metric, wrong tableau and negative/nonfinite bound each return specific errors; matched identity reaches consumer | negative contract tests plus current producer→consumer integration |
| N02-A3 | existing I−hγJ and admitted general-mass represented target retain distinct semantics | inspection plus 2×2 regular-pencil exact example |

### 실패·복구

| 분류 | 조건 | 반환/수정 |
|---|---|---|
| implementation | context mismatch/sign error passes silently | fix adapter at the observed seam and rerun the matching discriminating test |
| numerical | finite mathematical bound overflows floating storage | return unavailable/nonfinite bound with conservative solver fallback; do not clamp to finite success |
| environment | 선택한 toolchain/dependency/provider 실행을 현재 호스트에서 재현할 수 없다. | 코드·입력·명령·미실행 상태를 보존하고 실행 의존성만 blocked로 표시한다. 과학 실패로 바꾸지 않는다. |
| input_dependency | 필수 analytic derivative/inverse-gain/tube witness가 없거나 target/context identity가 다르다. | 정확한 missing/mismatched leaf를 unavailable reason으로 반환한다. 기존 solver 또는 forward diagnostic 정책을 유지한다. |

**Fallback:** 현재 solver와 existing heuristic을 유지하고 FRG result만 unavailable/estimated로 반환한다. Missing witness를 검증됐다고 표시하지 않는다.

### 유한 자원·종료 규약

```json
{
  "scope": "initial deterministic pilot only; scaling beyond this needs the same node contract to identify new cost, not a new DAG node",
  "threads": 1,
  "memory_mib": 512,
  "per_fixture_timeout_seconds": 30,
  "total_pilot_cpu_seconds": 300,
  "randomness": "none; explicitly listed exact/analytic inputs",
  "max_dimension": 8,
  "max_operator_contexts": 4,
  "max_fixtures": 16
}
```

- positive: Produce the declared outputs, real evidence and a scoped disposition; activate only supported capability ports.
- limited_or_negative: Preserve exact failed claim/domain or unresolved obligation and disable the affected optional capability; downstream decision edges continue.
- blocked: Record actual input/environment/access dependency without claiming refutation or Verified capability.
- stop: Stop at this node after the selected scope and finite computation envelope; never append a successor node automatically.
- rollback: Preserve RC2 and prior valid artifacts; revert only this node implementation if it breaks its admitted contract; keep negative evidence.

### 이론 R1–R10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **R1.** 한 forward attempt의 state/equation spaces, norm, target과 output 계약을 고정한다. 산출: 동일 노드 기록의 목적·범위·완료조건 및 I/O 계약
- [ ] **R2.** H(1)–(3),(15)와 current `LinearTargetId` 필드를 대응한다. 산출: 동일 노드 기록의 첨부 정리·현재 소스 대응표
- [ ] **R3.** target/used, residual/correction, symbolic/rounded value의 진리조건을 구별한다. 산출: 동일 노드 기록의 가정·정의역·부호·단위·근거 상태
- [ ] **R4.** general mass를 represented target으로 유지할지, 증명된 mass normalization으로 바꿀지 실제 class에서 비교한다. 산출: 동일 노드 기록의 bounded candidate 선택과 판별량
- [ ] **R5.** used→target residual 변환과 norm transport를 해당 데이터에 직접 유도한다. 산출: 동일 노드 기록의 유도식·보조정리·실제 계산식
- [ ] **R6.** 독립 substitution으로 δM, δL diagonal과 residual 부호를 확인한다. 산출: 동일 노드 기록의 독립 검산 및 material finding 처리
- [ ] **R7.** tiny rational mass/sign fixture와 stale identity fixture를 구성한다. 산출: 노드 fixture 원입력·명령·실제 출력 또는 explicit not-run 사유
- [ ] **R8.** 제공 가능한 κ·η leaf와 conditional/estimated leaf를 판정한다. 산출: 동일 노드 기록의 claim별 채택·제한·미해결 판정
- [ ] **R9.** 함수 pre/postcondition, status reason, serialization schema에 이 결과를 옮긴다. 산출: 노드 API/수치 계약과 source-to-formula mapping
- [ ] **R10.** source-diff map 및 재사용 가능한 witness의 정확한 domain을 보존한다. 산출: 노드 closeout/checkpoint, provenance와 다음 소비자 입력

### 코딩 C1–C10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **C1.** rc2 및 첨부 research source의 실제 commits와 baseline tests를 읽는다. 산출: baseline commit/tree/source identities와 unchanged acceptance targets
- [ ] **C2.** producer→`sequential`→`finish_step`→adaptive consumer의 residual 전달 경로를 추적한다. 산출: 실제 호출 경로·수정 seam·데이터 ownership mapping
- [ ] **C3.** hot path allocation 없이 borrowed/fixed-size context와 typed residual view를 설계한다. 산출: 알고리즘·arithmetic·오류처리·allocation 설계
- [ ] **C4.** schema/adapter와 판별 fixture를 같은 node의 작업 항목으로 순서화한다. 산출: 고정 fixture manifest·실행순서·resource budget
- [ ] **C5.** identity validation, sign conversion, used→target discrepancy bookkeeping을 구현한다. 산출: 요청된 최소 opt-in implementation과 proposed API의 실제 채택 diff
- [ ] **C6.** matched/mismatched identities와 malformed/nonfinite inputs를 실제 실행한다. 산출: 재현 command/log/exit와 positive·negative contract outcomes
- [ ] **C7.** rational matrix residual과 implemented residual을 동일 단위·부호로 비교한다. 산출: 독립 oracle에 대한 수학·단위·의미 일치 결과
- [ ] **C8.** 평가·operator application 수를 세고 context 재사용/epoch 변경을 재현한다. 산출: 정확도·conditioning·재현성·전체 비용 결과와 한계
- [ ] **C9.** 독립 검토자는 target binding과 숨은 trust promotion만 검사한다. 산출: 원자료에 근거한 bounded independent code review와 수정 근거
- [ ] **C10.** source SHA, commands, status matrix, 미지원 leaf 및 다음 V03-N03 입력을 남긴다. 산출: 정확한 shipped scope·소스/입력/결과 identities·재개점

### 실행·검증 명령

상태: `future_after_implementation`. 기대 판정: All registered positive and negative contract assertions pass; no claim before actual execution.

```bash
cargo test --locked -p rodas5p-integrators --profile measurement --test frg_attempt_contract
```

오프라인 실행은 저장소 `tools/cargo-offline.sh --vendor-dir <실제 vendor>`로 위 Cargo arguments를 전달하고 `--locked`를 `--frozen`으로 치환한다. 새로운 test 파일은 이 노드의 C5에서 구현될 예정이며 현재 명령을 실행한 기록이 아니다.

---

## V03-N03 — V1 순차 stage enclosure와 main·embedded·dense 출력

**목표:** 비순환 tube construction으로 true residual을 actual K-stage errors 및 세 종류 output contamination으로 옮긴다.

**계획 상태:** `planned` · 실행/수치 결과: `NOT_RUN` · 결과 판정: 미정.

**원천:** `DAG.json`의 `V03-N03`. 이 문서는 생성된 view다. **실행 기록 경로(제안):** `research/vigilode_v03/N03/`. `H`는 첨부 주 전달서의 절/식이다.

### 선행 입력과 의존성

- N02 attempt context와 η_i,κ
- actual α,Γ,b,btilde,dense rows; computed khat and Yhat
- Q_i 근방에 대한 C1 callback domain 및 β_ij enclosure
- 초기 지원 class: affine/linear 또는 analytic derivative bounds를 가진 small polynomial fixture

| producer | port | 진입 조건 |
|---|---|---|
| V03-N02 | attempt_context | valid target/units/epoch |
| V03-N02 | target_stage_residual | Verified on the selected domain for certified output; Estimated remains diagnostic |
| V03-N02 | witness_status | valid inverse-gain/derivative leaf status |

**결정만 기다리는 노드:** 없음. 선택적 성공을 강요하지 않는다.

### 출력 계약

| port | 의미 |
|---|---|
| stage_radii | R_i,Q_i,a_i를 stage 순서로 생성; unavailable은 최초 missing leaf와 stage index를 보존 |
| output_contamination | B_main,B_embedded,B_dense(θ-domain)의 별도 enclosure와 row identity |
| work_receipt | true-residual reevaluation/derivative-bound construction/operator application 비용 |

### 가정·적용 범위

- R_i=Σ_(j<i)|α_ij|a_j; Q_i는 이미 확립한 앞 stage 반경에만 의존한다.
- β_ij≥sup_(z∈Q_i)||h(α_ij f_y(z)+Γ_ij L)||; computed-point Jacobian alone은 허용 witness가 아니다.
- K-stage는 state units이고 btilde는 이미 difference row다. Output assembly에 추가 h를 넣지 않는다.
- 초기 dense inverse-gain provider 범위 n≤8을 유지한다.
- 첨부 연구 기준 933922495045796c99c530b0f1f1efd8fec83ed0에서 읽은 수치 핵심 13개 소스는 부모의 현재 원격 검사에서 rc2 efcad405a62f8cdd6b4ca8afb84e2f3ea296cf76와 byte-identical로 확인되었다. 새 release_endpoint/facade/options의 결합은 N01 mapping을 따른다.
- 이 노드의 모든 R/C 단계는 향후 실행 계획이다. 첨부의 derived/exact checked/source-inspected 근거를 implementation-verified로 승격하지 않는다.
- 필수 leaf witness의 target/domain/norm/epoch/arithmetic semantics를 충족할 때만 verified를 반환한다. Conditional f64 bound와 point/sample estimate는 estimated에 남긴다.
- 기존 오프라인 rc2, original spatial failures 및 historical G0 disposition을 보존하고 opt-in feature와 기존 행동의 변경을 명시한다.

### 범위 밖 목표

- main local truncation error를 embedded contamination과 동일시
- generic high-dimensional matrix-free inverse norm provider
- arbitrary callback/Hessian 인증
- source tableau 또는 accuracy threshold를 완화

### 현재 소스 접점

- crates/rodas5p-integrators/src/sequential.rs
- crates/rodas5p-integrators/src/integrate.rs
- crates/rodas5p-core/src/residual_gain.rs
- crates/rodas5p-integrators/src/g4_s5b0_inner_tolerance.rs

### 신규 파일 위치 — proposed

- crates/rodas5p-integrators/src/frg_stage_enclosure.rs
- crates/rodas5p-integrators/tests/frg_stage_enclosure.rs

### 인터페이스·계산식 — proposed

- PROPOSED math I/O: a_i=κ(η_i+Σ_(j<i)β_ij a_j), R_i=Σ_(j<i)|α_ij|a_j; then B_C=Σ_i||C_i||a_i
- PROPOSED semantic interface: enclose_stages(context, residuals, derivative_provider, scratch) -> StageEnclosure | MissingWitness
- PROPOSED semantic interface: readout_bound(stage_enclosure, actual_row, declared_theta_domain) -> OutputContamination; main/embedded/dense identities remain distinct

### 수용 기준

| ID | 통과 또는 명시 판정 기준 | 실제 확인 방법 |
|---|---|---|
| N03-A1 | affine L≠J and noncommuting-block cases match independent direct block solve and all actual readout rows | rational/dense oracle independent of composer |
| N03-A2 | 첨부 nonlinear 3-stage fixture에서 a1=1/360 및 각 exact stage/main/embedded error가 해당 bound에 포함된다 | reuse work/global_defects_exact.py input plus independently ported Rust calculation |
| N03-A3 | missing tube, extra h, wrong btilde, NaN/overflow and dense parameter-domain mismatch are detected | negative fixtures and declared dense-domain enclosure checks |

### 실패·복구

| 분류 | 조건 | 반환/수정 |
|---|---|---|
| theory | proposed β bound lacks Q_i-wide derivative validity | derive the selected class bound or return unavailable; do not substitute a point sample |
| numerical | bound is valid but too wide for a useful guard/goal | retain valid bound and forward status; test sharper block enclosure within same class, otherwise use existing policy |
| environment | 선택한 toolchain/dependency/provider 실행을 현재 호스트에서 재현할 수 없다. | 코드·입력·명령·미실행 상태를 보존하고 실행 의존성만 blocked로 표시한다. 과학 실패로 바꾸지 않는다. |
| input_dependency | 필수 analytic derivative/inverse-gain/tube witness가 없거나 target/context identity가 다르다. | 정확한 missing/mismatched leaf를 unavailable reason으로 반환한다. 기존 solver 또는 forward diagnostic 정책을 유지한다. |

**Fallback:** 유효한 broad forward bound를 보존한다. β/κ가 없으면 기존 heuristic 및 diagnostic-only residual report로 돌아간다.

### 유한 자원·종료 규약

```json
{
  "scope": "initial deterministic pilot only; scaling beyond this needs the same node contract to identify new cost, not a new DAG node",
  "threads": 1,
  "memory_mib": 512,
  "per_fixture_timeout_seconds": 30,
  "total_pilot_cpu_seconds": 300,
  "randomness": "none; explicitly listed exact/analytic inputs",
  "max_dimension": 8,
  "max_stage_count": 16,
  "max_fixtures": 16,
  "step_sizes": [
    0.5,
    0.25,
    0.125
  ],
  "max_dense_parameter_intervals": 4
}
```

- positive: Produce the declared outputs, real evidence and a scoped disposition; activate only supported capability ports.
- limited_or_negative: Preserve exact failed claim/domain or unresolved obligation and disable the affected optional capability; downstream decision edges continue.
- blocked: Record actual input/environment/access dependency without claiming refutation or Verified capability.
- stop: Stop at this node after the selected scope and finite computation envelope; never append a successor node automatically.
- rollback: Preserve RC2 and prior valid artifacts; revert only this node implementation if it breaks its admitted contract; keep negative evidence.

### 이론 R1–R10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **R1.** 지원 state dimension, fixed norm, h>0 및 실제 stage count를 고정한다. 산출: 동일 노드 기록의 목적·범위·완료조건 및 I/O 계약
- [ ] **R2.** V1 귀납과 existing dense gain provider를 그대로 재사용한다. 산출: 동일 노드 기록의 첨부 정리·현재 소스 대응표
- [ ] **R3.** exact stages와 computed stages의 시작 상태가 같다는 local comparison 조건을 명시한다. 산출: 동일 노드 기록의 가정·정의역·부호·단위·근거 상태
- [ ] **R4.** β의 direct block enclosure와 triangle bound를 concrete class에서 비교한다. 산출: 동일 노드 기록의 bounded candidate 선택과 판별량
- [ ] **R5.** Qᵢ가 aᵢ에 의존하지 않는 순차 construction과 세 readout bound를 도출한다. 산출: 동일 노드 기록의 유도식·보조정리·실제 계산식
- [ ] **R6.** L≠J 및 α/Γ cancellation이 있는 경우 독립 block solve와 대조한다. 산출: 동일 노드 기록의 독립 검산 및 material finding 처리
- [ ] **R7.** 첨부 rational fixture의 a₁=1/360 및 main/embedded를 구현용 oracle로 고정한다. 산출: 노드 fixture 원입력·명령·실제 출력 또는 explicit not-run 사유
- [ ] **R8.** enclosing radius가 커서 실용성이 낮은 경우와 invalid bound를 구별한다. 산출: 동일 노드 기록의 claim별 채택·제한·미해결 판정
- [ ] **R9.** β provider의 domain, output mode, dense θ-domain 계약을 자료구조로 정한다. 산출: 노드 API/수치 계약과 source-to-formula mapping
- [ ] **R10.** 재사용한 증명과 새 class-specific derivative lemma를 함께 보존한다. 산출: 노드 closeout/checkpoint, provenance와 다음 소비자 입력

### 코딩 C1–C10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **C1.** current coefficient arrays 및 k-state units를 읽고 reference arrays를 pin한다. 산출: baseline commit/tree/source identities와 unchanged acceptance targets
- [ ] **C2.** stored khat, target residual and output assembly 접근 지점을 찾는다. 산출: 실제 호출 경로·수정 seam·데이터 ownership mapping
- [ ] **C3.** fixed stage storage와 interval/nonnegative bound arithmetic, early missing-witness 반환을 설계한다. 산출: 알고리즘·arithmetic·오류처리·allocation 설계
- [ ] **C4.** affine→polynomial→dense-row 순서로 최소 fixture를 실행한다. 산출: 고정 fixture manifest·실행순서·resource budget
- [ ] **C5.** triangular radius pass와 독립 main/embedded/dense outputs를 구현한다. 산출: 요청된 최소 opt-in implementation과 proposed API의 실제 채택 diff
- [ ] **C6.** no-extra-h, already-differenced btilde, missing tube, overflow cases를 검증한다. 산출: 재현 command/log/exit와 positive·negative contract outcomes
- [ ] **C7.** direct exact-stage error가 선언한 enclosure 안에 들어가는지 확인한다. 산출: 독립 oracle에 대한 수학·단위·의미 일치 결과
- [ ] **C8.** residual magnitude/conditioning/step size 축을 작은 고정 sweep으로 조사하고 비용을 기록한다. 산출: 정확도·conditioning·재현성·전체 비용 결과와 한계
- [ ] **C9.** 동일 implementation 식을 복사한 oracle 대신 exact block/rational oracle을 검토한다. 산출: 원자료에 근거한 bounded independent code review와 수정 근거
- [ ] **C10.** 유효 class와 enclosure 폭/실제 error/추가 work를 함께 보고해 V03-N04에 넘긴다. 산출: 정확한 shipped scope·소스/입력/결과 identities·재개점

### 실행·검증 명령

상태: `future_after_implementation`. 기대 판정: All registered positive and negative contract assertions pass; no claim before actual execution.

```bash
cargo test --locked -p rodas5p-integrators --profile measurement --test frg_stage_enclosure
```

오프라인 실행은 저장소 `tools/cargo-offline.sh --vendor-dir <실제 vendor>`로 위 Cargo arguments를 전달하고 `--locked`를 `--frozen`으로 치환한다. 새로운 test 파일은 이 노드의 C5에서 구현될 예정이며 현재 명령을 실행한 기록이 아니다.

---

## V03-N04 — Endpoint-dependent WRMS와 full attempt guard

**목표:** main/embedded contamination을 실제 endpoint scale에 합성하고 선택한 driver predicates·history·rejected work의 의미를 보존한다.

**계획 상태:** `planned` · 실행/수치 결과: `NOT_RUN` · 결과 판정: 미정.

**원천:** `DAG.json`의 `V03-N04`. 이 문서는 생성된 view다. **실행 기록 경로(제안):** `research/vigilode_v03/N04/`. `H`는 첨부 주 전달서의 절/식이다.

### 선행 입력과 의존성

- N03 main/embedded bounds와 actual y0,y1,atol,rtol
- norms.rs의 positive/zero-scale semantics
- all selected predicates, clipping/priority/tie policy
- controller history, h, Krylov/reuse snapshots, epoch, output cursor, route memory 및 declared work

| producer | port | 진입 조건 |
|---|---|---|
| V03-N03 | output_contamination | main and embedded enclosures with compatible frozen scale |

**결정만 기다리는 노드:** 없음. 선택적 성공을 강요하지 않는다.

### 출력 계약

| port | 의미 |
|---|---|
| wrms_guard_interval | εhat±B_guard 또는 exact zero-scale constraint 판정 |
| selected_branch | preserved accept/reject action 또는 threshold-overlap unresolved |
| attempt_trace_receipt | rejected attempt를 포함한 실제 future-relevant state transition 및 work |

### 가정·적용 범위

- shat>0,κ_s<1일 때만 B_guard=(ρ+κ_s εhat)/(1−κ_s)를 사용한다.
- zero scale 좌표는 exact-zero error만 zero contribution; nonzero/NaN error는 actual endpoint rule에 맞춘다.
- branch equality alone은 equality of h/grid가 아니며 current/adaptive history를 유지한다.
- selected action의 모든 predicate가 유효해야 complete branch preservation을 주장한다.
- 첨부 연구 기준 933922495045796c99c530b0f1f1efd8fec83ed0에서 읽은 수치 핵심 13개 소스는 부모의 현재 원격 검사에서 rc2 efcad405a62f8cdd6b4ca8afb84e2f3ea296cf76와 byte-identical로 확인되었다. 새 release_endpoint/facade/options의 결합은 N01 mapping을 따른다.
- 이 노드의 모든 R/C 단계는 향후 실행 계획이다. 첨부의 derived/exact checked/source-inspected 근거를 implementation-verified로 승격하지 않는다.
- 필수 leaf witness의 target/domain/norm/epoch/arithmetic semantics를 충족할 때만 verified를 반환한다. Conditional f64 bound와 point/sample estimate는 estimated에 남긴다.
- 기존 오프라인 rc2, original spatial failures 및 historical G0 disposition을 보존하고 opt-in feature와 기존 행동의 변경을 명시한다.

### 범위 밖 목표

- 모든 controller를 자동 인증하는 generic state quotient
- guard overlap에서 branch를 임의 확정
- algorithmic reject에 physical saltation 적용
- unrelated implementation byte의 전체 snapshot 의무

### 현재 소스 접점

- crates/rodas5p-core/src/norms.rs
- crates/rodas5p-integrators/src/adaptive.rs
- crates/rodas5p-integrators/src/integrate.rs
- crates/vigilode-coupled/src/switching.rs

### 신규 파일 위치 — proposed

- crates/rodas5p-integrators/src/frg_guard.rs
- crates/rodas5p-integrators/tests/frg_guard_contract.rs

### 인터페이스·계산식 — proposed

- PROPOSED math I/O: endpoint enclosure -> δs_bound -> κ_s -> B_guard; input contains main and embedded bounds in declared frozen scale
- PROPOSED semantic interface: certify_selected_guards(context, endpoint_bounds, actual_predicates, retained_history) -> Preserved(action) | Overlap(predicates) | Invalid(reason)
- PROPOSED trace interface: AttemptTransition {before_future_state,action,after_future_state,declared_work}; exact fields are selected from actual future-read dependencies

### 수용 기준

| ID | 통과 또는 명시 판정 기준 | 실제 확인 방법 |
|---|---|---|
| N04-A1 | positive scale variation과 threshold equality/strict sides/overlap를 actual WRMS predicate와 일치하게 판정한다 | analytic perturbation fixture and nextafter-adjacent values |
| N04-A2 | zero-scale exact-zero/nonzero/NaN and finite-state/report.accepted/clipping priorities retain existing semantics | direct current-driver fixtures |
| N04-A3 | rejected attempt는 physical state rollback과 changed controller/history/proposed-h/work를 정확히 기록한다 | same (t,y) different PI-history pair and rejection replay |

### 실패·복구

| 분류 | 조건 | 반환/수정 |
|---|---|---|
| input_dependency | κ_s≥1 or threshold interval intersects actual boundary | return overlap/unresolved; refine within declared resource budget or retain existing controller decision without equivalence claim |
| implementation | trace omits a future-read history/cache field | add the exact field to receipt and rerun discriminating history fixture, without a new DAG node |
| environment | 선택한 toolchain/dependency/provider 실행을 현재 호스트에서 재현할 수 없다. | 코드·입력·명령·미실행 상태를 보존하고 실행 의존성만 blocked로 표시한다. 과학 실패로 바꾸지 않는다. |
| input_dependency | 필수 analytic derivative/inverse-gain/tube witness가 없거나 target/context identity가 다르다. | 정확한 missing/mismatched leaf를 unavailable reason으로 반환한다. 기존 solver 또는 forward diagnostic 정책을 유지한다. |

**Fallback:** 기존 controller의 실제 action을 유지하되 guard certification을 unresolved로 기록한다. Bound가 부족한 것을 integration failure와 혼동하지 않는다.

### 유한 자원·종료 규약

```json
{
  "scope": "initial deterministic pilot only; scaling beyond this needs the same node contract to identify new cost, not a new DAG node",
  "threads": 1,
  "memory_mib": 512,
  "per_fixture_timeout_seconds": 30,
  "total_pilot_cpu_seconds": 300,
  "randomness": "none; explicitly listed exact/analytic inputs",
  "max_dimension": 8,
  "max_attempts_per_trace": 32,
  "max_trace_pairs": 8,
  "max_guard_fixtures": 16
}
```

- positive: Produce the declared outputs, real evidence and a scoped disposition; activate only supported capability ports.
- limited_or_negative: Preserve exact failed claim/domain or unresolved obligation and disable the affected optional capability; downstream decision edges continue.
- blocked: Record actual input/environment/access dependency without claiming refutation or Verified capability.
- stop: Stop at this node after the selected scope and finite computation envelope; never append a successor node automatically.
- rollback: Preserve RC2 and prior valid artifacts; revert only this node implementation if it breaks its admitted contract; keep negative evidence.

### 이론 R1–R10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **R1.** 보존할 observation을 endpoint, next h, routing, declared work로 고정한다. 산출: 동일 노드 기록의 목적·범위·완료조건 및 I/O 계약
- [ ] **R2.** H(16),(49),(50)와 현재 controller fields를 대응한다. 산출: 동일 노드 기록의 첨부 정리·현재 소스 대응표
- [ ] **R3.** branch label 보존, step-size 보존, endpoint-error 보증을 각각 정의한다. 산출: 동일 노드 기록의 가정·정의역·부호·단위·근거 상태
- [ ] **R4.** positive-scale theorem과 exact zero-scale constraint의 분기 표현을 선택한다. 산출: 동일 노드 기록의 bounded candidate 선택과 판별량
- [ ] **R5.** main bound→scale bound→WRMS interval→전체 selected predicate의 함의를 유도한다. 산출: 동일 노드 기록의 유도식·보조정리·실제 계산식
- [ ] **R6.** endpoint scale 변화가 acceptance를 뒤집는 small fixture와 q(x)=x²/guard x>0 반례를 대조한다. 산출: 동일 노드 기록의 독립 검산 및 material finding 처리
- [ ] **R7.** 같은 (t,y), 다른 PI history 및 rejected attempt를 판별한다. 산출: 노드 fixture 원입력·명령·실제 출력 또는 explicit not-run 사유
- [ ] **R8.** preserved/unresolved/invalid-context의 결과를 실제 predicate에 맞춰 판정한다. 산출: 동일 노드 기록의 claim별 채택·제한·미해결 판정
- [ ] **R9.** trace receipt에 필요한 state만 정의하고 unrelated bytes는 포함하지 않는다. 산출: 노드 API/수치 계약과 source-to-formula mapping
- [ ] **R10.** trace domain과 다음 V03-N08에서 사용할 common-grid/admitted-trace 선택을 남긴다. 산출: 노드 closeout/checkpoint, provenance와 다음 소비자 입력

### 코딩 C1–C10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **C1.** current acceptance conjunction과 controller implementation을 baseline으로 기록한다. 산출: baseline commit/tree/source identities와 unchanged acceptance targets
- [ ] **C2.** rejected attempt rollback과 변경되는 counters/history/reuse의 실제 data flow를 읽는다. 산출: 실제 호출 경로·수정 seam·데이터 ownership mapping
- [ ] **C3.** interval predicate evaluator와 explicit equality/tie policy를 설계한다. 산출: 알고리즘·arithmetic·오류처리·allocation 설계
- [ ] **C4.** positive, zero, overlap, clipped, rejected, terminal-failure cases를 고정한다. 산출: 고정 fixture manifest·실행순서·resource budget
- [ ] **C5.** guard report 및 history-aware transition capture를 구현한다. 산출: 요청된 최소 opt-in implementation과 proposed API의 실제 채택 diff
- [ ] **C6.** threshold-adjacent values와 NaN/inf, zero atol/rtol cases를 실행한다. 산출: 재현 command/log/exit와 positive·negative contract outcomes
- [ ] **C7.** actual WRMS recomputation이 report interval과 일치하고 main omission fixture를 잡는지 확인한다. 산출: 독립 oracle에 대한 수학·단위·의미 일치 결과
- [ ] **C8.** 같은 input/history로 replay하고 diagnostic overhead 및 rejected work를 측정한다. 산출: 정확도·conditioning·재현성·전체 비용 결과와 한계
- [ ] **C9.** source predicates 중 receipt에서 빠진 항목과 duplicated state를 독립 검사한다. 산출: 원자료에 근거한 bounded independent code review와 수정 근거
- [ ] **C10.** verified guard domain, overlap policy, rollback semantics를 다음 nodes에 전달한다. 산출: 정확한 shipped scope·소스/입력/결과 identities·재개점

### 실행·검증 명령

상태: `future_after_implementation`. 기대 판정: All registered positive and negative contract assertions pass; no claim before actual execution.

```bash
cargo test --locked -p rodas5p-integrators --profile measurement --test frg_guard_contract
```

오프라인 실행은 저장소 `tools/cargo-offline.sh --vendor-dir <실제 vendor>`로 위 Cargo arguments를 전달하고 `--locked`를 `--frozen`으로 치환한다. 새로운 test 파일은 이 노드의 C5에서 구현될 예정이며 현재 명령을 실행한 기록이 아니다.

---

## V03-N05 — V2 signed stage adjoint와 잔차 예산

**목표:** forward stage bound를 바탕으로 signed cancellation, inexact dual 및 nonlinear remainder를 모두 포함하는 출력별 center+radius를 구성한다.

**계획 상태:** `planned` · 실행/수치 결과: `NOT_RUN` · 결과 판정: 미정.

**원천:** `DAG.json`의 `V03-N05`. 이 문서는 생성된 view다. **실행 기록 경로(제안):** `research/vigilode_v03/N05/`. `H`는 첨부 주 전달서의 절/식이다.

### 선행 입력과 의존성

- N03 stage radii and residual enclosures
- selected row C and output covector ℓ
- Japp, ε_J and Hessian bound H_i on Q_i
- computed stage covector ψ와 actual dual residual s
- main/embedded/goal residual budgets and full cost counters

| producer | port | 진입 조건 |
|---|---|---|
| V03-N03 | stage_radii | valid nonlinear stage tube |
| V03-N03 | output_contamination | actual row identity |

**결정만 기다리는 노드:** 없음. 선택적 성공을 강요하지 않는다.

### 출력 계약

| port | 의미 |
|---|---|
| signed_output_enclosure | center ψ*r와 nonlinear/dual/pairing evaluation을 포함한 radius |
| residual_budget_candidate | Σω_i^(q)η_i≤B_q를 same candidate의 recomputed gains/radii로 만족하는 candidate 또는 rejected candidate |
| policy_choice | forward-only 또는 signed refinement의 scoped 선택 및 all-in work |

### 가정·적용 범위

- Bhat_ii=D, Bhat_ij=−h(α_ij Japp_i+Γ_ij L), s=C*ℓ−Bhat*ψ.
- ζ_i=h(ε_J_i R_i+H_i R_i²/2); radius는 Σ(||ψ_i||ζ_i+||s_i||a_i)와 pairing evaluation enclosure를 포함한다.
- 공통 residual uncertainty를 independent random error로 바꾸지 않는다.
- nonlinear gain이 η에 의존하면 allocation 뒤 same candidate의 enclosure를 다시 확인한다.
- 첨부 연구 기준 933922495045796c99c530b0f1f1efd8fec83ed0에서 읽은 수치 핵심 13개 소스는 부모의 현재 원격 검사에서 rc2 efcad405a62f8cdd6b4ca8afb84e2f3ea296cf76와 byte-identical로 확인되었다. 새 release_endpoint/facade/options의 결합은 N01 mapping을 따른다.
- 이 노드의 모든 R/C 단계는 향후 실행 계획이다. 첨부의 derived/exact checked/source-inspected 근거를 implementation-verified로 승격하지 않는다.
- 필수 leaf witness의 target/domain/norm/epoch/arithmetic semantics를 충족할 때만 verified를 반환한다. Conditional f64 bound와 point/sample estimate는 estimated에 남긴다.
- 기존 오프라인 rc2, original spatial failures 및 historical G0 disposition을 보존하고 opt-in feature와 기존 행동의 변경을 명시한다.

### 범위 밖 목표

- signed center만으로 certified output 반환
- global adjoint를 모든 solve에 강제
- 새 범용 automatic Hessian enclosure provider
- measured speedup 없는 성능 우위 주장

### 현재 소스 접점

- crates/rodas5p-integrators/src/sequential.rs
- crates/rodas5p-integrators/src/g4_s5b0_inner_tolerance.rs
- crates/rodas5p-core/src/laguerre_adjoint.rs
- crates/rodas5p-core/src/transform_bound.rs

### 신규 파일 위치 — proposed

- crates/rodas5p-integrators/src/frg_stage_dual.rs
- crates/rodas5p-integrators/tests/frg_stage_dual.rs

### 인터페이스·계산식 — proposed

- PROPOSED semantic interface: signed_readout(context, stages, derivative_bounds, row, goal_covector, approximate_dual, scratch) -> CenterRadius | MissingWitness
- PROPOSED math I/O: center=Σψ_i*r_i; radius=Σ(||ψ_i||ζ_i+||s_i||a_i)+ε_pairing
- PROPOSED allocation I/O: choose η_i under all selected nonnegative output-gain budgets; return candidate and verified candidate constraints, not an unconditional optimum

### 수용 기준

| ID | 통과 또는 명시 판정 기준 | 실제 확인 방법 |
|---|---|---|
| N05-A1 | affine exact-dual identity 및 perturbed-dual residual identity를 정확히 만족한다 | independent rational block-transpose oracle |
| N05-A2 | nonlinear 3-stage main center 6558947/73156608000과 correction을 포함해 exact output을 enclosing한다 | attached rational fixture plus nonzero ε_J and ψ perturbation |
| N05-A3 | missing H/s/pairing uncertainty를 생략하면 negative fixture가 실패하고 forward fallback은 유지된다 | mutation-style discriminating fixture within node test code |
| N05-A4 | signed policy 비용에 extra transpose/JVP/setup/iterations/rejections를 모두 포함한다 | fixed same-goal same-accuracy work receipt; no mandatory speedup claim |

### 실패·복구

| 분류 | 조건 | 반환/수정 |
|---|---|---|
| theory | approximate Jacobian or dual residual remainder omitted | restore explicit ε_J and s terms at the mathematical port and rerun exact discriminator |
| numerical | signed bound more expensive/wider than forward result | choose forward policy for that class and retain measured finding |
| environment | 선택한 toolchain/dependency/provider 실행을 현재 호스트에서 재현할 수 없다. | 코드·입력·명령·미실행 상태를 보존하고 실행 의존성만 blocked로 표시한다. 과학 실패로 바꾸지 않는다. |
| input_dependency | 필수 analytic derivative/inverse-gain/tube witness가 없거나 target/context identity가 다르다. | 정확한 missing/mismatched leaf를 unavailable reason으로 반환한다. 기존 solver 또는 forward diagnostic 정책을 유지한다. |

**Fallback:** N03 forward output enclosure를 사용한다. Hessian/dual 정보가 없으면 signed mode만 unavailable이며 기본 solve는 유지한다.

### 유한 자원·종료 규약

```json
{
  "scope": "initial deterministic pilot only; scaling beyond this needs the same node contract to identify new cost, not a new DAG node",
  "threads": 1,
  "memory_mib": 512,
  "per_fixture_timeout_seconds": 30,
  "total_pilot_cpu_seconds": 300,
  "randomness": "none; explicitly listed exact/analytic inputs",
  "max_dimension": 8,
  "max_stage_count": 16,
  "max_scalar_goals": 2,
  "max_fixtures": 12,
  "max_budget_candidates": 4
}
```

- positive: Produce the declared outputs, real evidence and a scoped disposition; activate only supported capability ports.
- limited_or_negative: Preserve exact failed claim/domain or unresolved obligation and disable the affected optional capability; downstream decision edges continue.
- blocked: Record actual input/environment/access dependency without claiming refutation or Verified capability.
- stop: Stop at this node after the selected scope and finite computation envelope; never append a successor node automatically.
- rollback: Preserve RC2 and prior valid artifacts; revert only this node implementation if it breaks its admitted contract; keep negative evidence.

### 이론 R1–R10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **R1.** selected scalar outputs와 main/embedded budgets, inner-solve policy를 고정한다. 산출: 동일 노드 기록의 목적·범위·완료조건 및 I/O 계약
- [ ] **R2.** V2와 current inner tolerance heuristic의 의미를 대조한다. 산출: 동일 노드 기록의 첨부 정리·현재 소스 대응표
- [ ] **R3.** exact ψ 요구를 제거하고 실제 s의 가정을 명시한다. 산출: 동일 노드 기록의 가정·정의역·부호·단위·근거 상태
- [ ] **R4.** forward-only와 signed refinement의 예상 gain/cost를 정의한다. 산출: 동일 노드 기록의 bounded candidate 선택과 판별량
- [ ] **R5.** approximate J의 first-order remainder와 Hessian remainder를 포함한 center+radius를 유도한다. 산출: 동일 노드 기록의 유도식·보조정리·실제 계산식
- [ ] **R6.** 독립 block transpose solve와 ψ perturbation으로 부호·pairing을 확인한다. 산출: 동일 노드 기록의 독립 검산 및 material finding 처리
- [ ] **R7.** rational fixture의 main center와 nonlinear correction을 재사용한다. 산출: 노드 fixture 원입력·명령·실제 출력 또는 explicit not-run 사유
- [ ] **R8.** cancellation benefit, huge remainder, missing Hessian provider를 구별해 정책을 선택한다. 산출: 동일 노드 기록의 claim별 채택·제한·미해결 판정
- [ ] **R9.** paired residual enclosure, covariance를 가정하지 않는 arithmetic 계약을 API로 옮긴다. 산출: 노드 API/수치 계약과 source-to-formula mapping
- [ ] **R10.** residual budget의 fixed-gain 조건과 nonlinear candidate 재검사 의무를 보존한다. 산출: 노드 closeout/checkpoint, provenance와 다음 소비자 입력

### 코딩 C1–C10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **C1.** 기존 per-stage heuristic 및 actual iteration counts를 baseline으로 읽는다. 산출: baseline commit/tree/source identities와 unchanged acceptance targets
- [ ] **C2.** stage Jacobian/transpose access와 stored stage data의 소비자를 찾는다. 산출: 실제 호출 경로·수정 seam·데이터 ownership mapping
- [ ] **C3.** backward triangular pass, dual residual evaluation, preallocated scratch를 설계한다. 산출: 알고리즘·arithmetic·오류처리·allocation 설계
- [ ] **C4.** no-dual fallback→affine dual→nonlinear dual→budget policy 순으로 묶는다. 산출: 고정 fixture manifest·실행순서·resource budget
- [ ] **C5.** center/radius evaluator와 candidate residual targets를 구현한다. 산출: 요청된 최소 opt-in implementation과 proposed API의 실제 채택 diff
- [ ] **C6.** inexact ψ, approximate J, missing H, nonfinite outputs를 판별한다. 산출: 재현 command/log/exit와 positive·negative contract outcomes
- [ ] **C7.** exact output error가 signed interval에 들고 모든 defect가 한 번만 계상되는지 확인한다. 산출: 독립 oracle에 대한 수학·단위·의미 일치 결과
- [ ] **C8.** 같은 accuracy에서 additional JVP/transpose/setup/iterations/rejections/adjoint cost를 모두 기록한다. 산출: 정확도·conditioning·재현성·전체 비용 결과와 한계
- [ ] **C9.** 동일-stage oracle 및 cherry-picked center improvement 여부를 독립 검토한다. 산출: 원자료에 근거한 bounded independent code review와 수정 근거
- [ ] **C10.** 실용적인 class에서 policy를 결정하고 불리한 class의 fallback을 문서화한다. 산출: 정확한 shipped scope·소스/입력/결과 identities·재개점

### 실행·검증 명령

상태: `future_after_implementation`. 기대 판정: All registered positive and negative contract assertions pass; no claim before actual execution.

```bash
cargo test --locked -p rodas5p-integrators --profile measurement --test frg_stage_dual
```

오프라인 실행은 저장소 `tools/cargo-offline.sh --vendor-dir <실제 vendor>`로 위 Cargo arguments를 전달하고 `--locked`를 `--frozen`으로 치환한다. 새로운 test 파일은 이 노드의 C5에서 구현될 예정이며 현재 명령을 실행한 기록이 아니다.

---

## V03-N06 — V5 typed P/U mass connection과 physical output

**목표:** 표현·projection·equation preconditioning 차이를 target residual 및 common physical readout의 explicit defect로 구성한다.

**계획 상태:** `planned` · 실행/수치 결과: `NOT_RUN` · 결과 판정: 미정.

**원천:** `DAG.json`의 `V03-N06`. 이 문서는 생성된 view다. **실행 기록 경로(제안):** `research/vigilode_v03/N06/`. `H`는 첨부 주 전달서의 절/식이다.

### 선행 입력과 의존성

- N02 context; needed N03 stage-coupling bounds
- P:V→Vbar, U:E→Ebar and common output maps C,Cbar
- D,Dbar,E_M,E_L,b,bbar, same-iterate residuals ρ,ρbar
- current inverse-gain and norm transport witnesses; off-image RHS component

| producer | port | 진입 조건 |
|---|---|---|
| V03-N02 | attempt_context | typed source and target spaces |
| V03-N03 | stage_radii | when connecting stage solves; exact algebra uses its direct residual fixture |

**결정만 기다리는 노드:** 없음. 선택적 성공을 강요하지 않는다.

### 출력 계약

| port | 의미 |
|---|---|
| connection_defects | E_M,E_L,E_D applied-vector or operator bounds; RHS/readout/residual ports |
| physical_readout_enclosure | common output difference from typed computed-vector identity |
| transport_status | target/domain/iterate/epoch-aware verified·estimated·unavailable |

### 가정·적용 범위

- D,Dbar are regular pencils; M need not be invertible.
- E_D=UD−DbarP and computed residuals use RHS−LHS.
- C and Cbar target the same physical output space/units.
- image relation BV=VH does not imply quotient WB=HW; (I−VW)b is retained.
- 첨부 연구 기준 933922495045796c99c530b0f1f1efd8fec83ed0에서 읽은 수치 핵심 13개 소스는 부모의 현재 원격 검사에서 rc2 efcad405a62f8cdd6b4ca8afb84e2f3ea296cf76와 byte-identical로 확인되었다. 새 release_endpoint/facade/options의 결합은 N01 mapping을 따른다.
- 이 노드의 모든 R/C 단계는 향후 실행 계획이다. 첨부의 derived/exact checked/source-inspected 근거를 implementation-verified로 승격하지 않는다.
- 필수 leaf witness의 target/domain/norm/epoch/arithmetic semantics를 충족할 때만 verified를 반환한다. Conditional f64 bound와 point/sample estimate는 estimated에 남긴다.
- 기존 오프라인 rc2, original spatial failures 및 historical G0 disposition을 보존하고 opt-in feature와 기존 행동의 변경을 명시한다.

### 범위 밖 목표

- general singular DAE consistency/index theory
- P=U by convention
- projected residual substituted for full-space residual
- full state discrepancy reported as physical output without readout term

### 현재 소스 접점

- crates/rodas5p-core/src/residual_gain.rs
- crates/rodas5p-core/src/invariant_module.rs
- crates/vigilode-coupled/src/residual_first.rs
- crates/rodas5p-integrators/src/sequential.rs

### 신규 파일 위치 — proposed

- crates/rodas5p-core/src/frg_connection.rs
- crates/rodas5p-core/tests/frg_connection.rs

### 인터페이스·계산식 — proposed

- PROPOSED math I/O: Puhat−ubarhat=Dbar⁻¹(Ub−bbar−E_D uhat−Uρ+ρbar)
- PROPOSED readout I/O: Cuhat−Cbar ubarhat=(C−CbarP)uhat+Cbar times transported-state difference
- PROPOSED semantic interface: connect_computed_vectors(source_context,target_context,state_map,equation_map,readouts,vectors,residuals) -> PhysicalConnectionResult

### 수용 기준

| ID | 통과 또는 명시 판정 기준 | 실제 확인 방법 |
|---|---|---|
| N06-A1 | P≠U, noncommuting maps, singular M/regular D 및 readout mismatch의 signs/units가 exact identity와 일치한다 | attached typed mass-pencil symbolic fixture and direct multiplication |
| N06-A2 | off-image RHS 및 wrong projected residual sign을 full-space validation에서 검출한다 | selected actual invariant/projection path fixture |
| N06-A3 | singular pencil, stale iterate/epoch, output-space mismatch는 explicit domain errors다 | negative contract fixtures |

### 실패·복구

| 분류 | 조건 | 반환/수정 |
|---|---|---|
| implementation | P substituted for U or residual sign reversed | repair typed adapter and test the exact mass example |
| input_dependency | original-space residual unavailable after projection | return unavailable for physical certificate while projected iteration diagnostics remain available |
| environment | 선택한 toolchain/dependency/provider 실행을 현재 호스트에서 재현할 수 없다. | 코드·입력·명령·미실행 상태를 보존하고 실행 의존성만 blocked로 표시한다. 과학 실패로 바꾸지 않는다. |
| input_dependency | 필수 analytic derivative/inverse-gain/tube witness가 없거나 target/context identity가 다르다. | 정확한 missing/mismatched leaf를 unavailable reason으로 반환한다. 기존 solver 또는 forward diagnostic 정책을 유지한다. |

**Fallback:** 원래 full-space solve/validation 경로로 되돌린다. Transport certificate가 없으면 represented optimization만 사용하지 않는다.

### 유한 자원·종료 규약

```json
{
  "scope": "initial deterministic pilot only; scaling beyond this needs the same node contract to identify new cost, not a new DAG node",
  "threads": 1,
  "memory_mib": 512,
  "per_fixture_timeout_seconds": 30,
  "total_pilot_cpu_seconds": 300,
  "randomness": "none; explicitly listed exact/analytic inputs",
  "max_dimension": 8,
  "max_target_dimension": 8,
  "max_connections": 4,
  "max_fixtures": 12
}
```

- positive: Produce the declared outputs, real evidence and a scoped disposition; activate only supported capability ports.
- limited_or_negative: Preserve exact failed claim/domain or unresolved obligation and disable the affected optional capability; downstream decision edges continue.
- blocked: Record actual input/environment/access dependency without claiming refutation or Verified capability.
- stop: Stop at this node after the selected scope and finite computation envelope; never append a successor node automatically.
- rollback: Preserve RC2 and prior valid artifacts; revert only this node implementation if it breaks its admitted contract; keep negative evidence.

### 이론 R1–R10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **R1.** state/equation/common output spaces 및 unit maps를 정의한다. 산출: 동일 노드 기록의 목적·범위·완료조건 및 I/O 계약
- [ ] **R2.** V5와 current projected residual의 반대 부호를 재사용한다. 산출: 동일 노드 기록의 첨부 정리·현재 소스 대응표
- [ ] **R3.** image invariance와 global quotient, mass invertibility와 pencil invertibility를 구별한다. 산출: 동일 노드 기록의 가정·정의역·부호·단위·근거 상태
- [ ] **R4.** matrix defect 또는 applied-vector defect 중 값싼 충분한 표현을 고른다. 산출: 동일 노드 기록의 bounded candidate 선택과 판별량
- [ ] **R5.** computed-vector connection 및 physical readout 항등식을 실제 maps에 대입한다. 산출: 동일 노드 기록의 유도식·보조정리·실제 계산식
- [ ] **R6.** 양변에 Dbar를 곱해 signs/type correctness를 독립 검산한다. 산출: 동일 노드 기록의 독립 검산 및 material finding 처리
- [ ] **R7.** 첨부 singular-mass fixture와 off-image RHS를 판별한다. 산출: 노드 fixture 원입력·명령·실제 출력 또는 explicit not-run 사유
- [ ] **R8.** verified transport, conditional gain, unavailable original residual을 판정한다. 산출: 동일 노드 기록의 claim별 채택·제한·미해결 판정
- [ ] **R9.** connection inputs의 epoch/iterate ownership과 readout identity를 계약으로 정한다. 산출: 노드 API/수치 계약과 source-to-formula mapping
- [ ] **R10.** reuse 가능한 exact identities와 현재 chart-specific witness를 보존한다. 산출: 노드 closeout/checkpoint, provenance와 다음 소비자 입력

### 코딩 C1–C10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **C1.** current chart/projection APIs와 full-space validation 시점을 읽는다. 산출: baseline commit/tree/source identities와 unchanged acceptance targets
- [ ] **C2.** source residual→lift/projection→target residual→readout 경로를 mapping한다. 산출: 실제 호출 경로·수정 seam·데이터 ownership mapping
- [ ] **C3.** signed defect ports와 metric transport를 기존 타입 위에 설계한다. 산출: 알고리즘·arithmetic·오류처리·allocation 설계
- [ ] **C4.** P≠U fixture와 실제 chart를 독립 구현 작업으로 분리한다. 산출: 고정 fixture manifest·실행순서·resource budget
- [ ] **C5.** typed adapter, original-space residual check, readout difference를 구현한다. 산출: 요청된 최소 opt-in implementation과 proposed API의 실제 채택 diff
- [ ] **C6.** omitted (I−VW)b, wrong-sign, stale epoch, singular pencil을 reject하는지 실행한다. 산출: 재현 command/log/exit와 positive·negative contract outcomes
- [ ] **C7.** 물리 readout discrepancy를 exact matrix oracle로 확인한다. 산출: 독립 oracle에 대한 수학·단위·의미 일치 결과
- [ ] **C8.** projection/setup/transport/full-residual cost를 계상하고 same-iterate replay를 보존한다. 산출: 정확도·conditioning·재현성·전체 비용 결과와 한계
- [ ] **C9.** transformed internal norm만을 physical output bound로 보고하는 경로를 검사한다. 산출: 원자료에 근거한 bounded independent code review와 수정 근거
- [ ] **C10.** supported connection class와 V03-N07/V03-N08이 소비할 defect ports를 전달한다. 산출: 정확한 shipped scope·소스/입력/결과 identities·재개점

### 실행·검증 명령

상태: `future_after_implementation`. 기대 판정: All registered positive and negative contract assertions pass; no claim before actual execution.

```bash
cargo test --locked -p rodas5p-core --profile measurement --test frg_connection
```

오프라인 실행은 저장소 `tools/cargo-offline.sh --vendor-dir <실제 vendor>`로 위 Cargo arguments를 전달하고 `--locked`를 `--frozen`으로 치환한다. 새로운 test 파일은 이 노드의 C5에서 구현될 예정이며 현재 명령을 실행한 기록이 아니다.

---

## V03-N07 — V6 finite-family all-shift observation closure

**목표:** fixed finite operator family의 retained outputs/ports/guards를 finite row closure로 처리하고 모든 admissible shifts의 conditional reduced action을 구성한다.

**계획 상태:** `planned` · 실행/수치 결과: `NOT_RUN` · 결과 판정: 미정.

**원천:** `DAG.json`의 `V03-N07`. 이 문서는 생성된 view다. **실행 기록 경로(제안):** `research/vigilode_v03/N07/`. `H`는 첨부 주 전달서의 절/식이다.

### 선행 입력과 의존성

- fixed family B_a and retained C rows plus residual/input maps
- N06 typed physical output connection and N04 guard factorization if reducing guarded state
- annihilator m_B, denominator d_B(z), original-space relation and inverse-gain evidence
- declared central admissible z=hγ and exact family identity

| producer | port | 진입 조건 |
|---|---|---|
| V03-N06 | connection_defects | exact relation or bounded defect with explicit status |

**결정만 기다리는 노드:** 없음. 선택적 성공을 강요하지 않는다.

### 출력 계약

| port | 의미 |
|---|---|
| closure_record | O_H stabilized module, rank/relations, field scope and retained ports |
| all_shift_action | polynomial resolvent formula and denominator/conditioning status |
| reduction_decision | proper quotient with explicit context, or full-dimensional closure closed without optimization |

### 가정·적용 범위

- operator family is fixed and finite; coefficients commute and z is central.
- over a field, H≤d−rank(C); over a DVR equal rank does not prove module equality.
- d_B(z) being a unit proves algebraic invertibility; analytic inverse gain is a separate witness.
- adaptive h/mode must factor through retained state if the quotient claims adaptive-trace preservation.
- 첨부 연구 기준 933922495045796c99c530b0f1f1efd8fec83ed0에서 읽은 수치 핵심 13개 소스는 부모의 현재 원격 검사에서 rc2 efcad405a62f8cdd6b4ca8afb84e2f3ea296cf76와 byte-identical로 확인되었다. 새 release_endpoint/facade/options의 결합은 N01 mapping을 따른다.
- 이 노드의 모든 R/C 단계는 향후 실행 계획이다. 첨부의 derived/exact checked/source-inspected 근거를 implementation-verified로 승격하지 않는다.
- 필수 leaf witness의 target/domain/norm/epoch/arithmetic semantics를 충족할 때만 verified를 반환한다. Conditional f64 bound와 point/sample estimate는 estimated에 남긴다.
- 기존 오프라인 rc2, original spatial failures 및 historical G0 disposition을 보존하고 opt-in feature와 기존 행동의 변경을 명시한다.

### 범위 밖 목표

- state-varying arbitrary operator family closure
- restricted controller language minimal realization theorem
- formal ε-adic precision equated with IEEE tolerance
- finite relation horizon equated with finite observation algebra generation or speedup

### 현재 소스 접점

- crates/rodas5p-integrators/src/polynomial_resolvent.rs
- crates/rodas5p-core/src/invariant_module.rs
- crates/rodas5p-core/src/residual_gain.rs

### 신규 파일 위치 — proposed

- crates/rodas5p-integrators/tests/frg_observation_closure.rs
- research/vigilode_v03/N07/closure_exact.py

### 인터페이스·계산식 — proposed

- PROPOSED exact setup I/O: finite {B_a},C,ports -> O_H, annihilators, quotient Q, induced family and declared context
- PROPOSED math I/O: (I−zB)P_B(z)=d_B(z)I; Q(I−zB)⁻¹=(I−zBbar)⁻¹Q on admitted domain
- PROPOSED runtime interface: apply_declared_closure(context,shift,rhs,output,scratch) with existing polynomial-resolvent margin and original residual checks retained

### 수용 기준

| ID | 통과 또는 명시 판정 기준 | 실제 확인 방법 |
|---|---|---|
| N07-A1 | 첨부 two noncommuting 3×3 modes에서 first-two-coordinate quotient 및 arbitrary symbolic z identity가 성립한다 | exact rational symbolic matrix algebra |
| N07-A2 | initial actual family의 complete row closure를 계산하고 proper/full dimension을 정확히 구별한다 | finite field/rational closure with exact one-step invariance verification |
| N07-A3 | denominator pole, B_K nonnormal gain, omitted residual port, changed family는 허용되지 않는다 | exact discriminators plus runtime domain cases |
| N07-A4 | runtime conditional f64 relation status를 outward certified status로 승격하지 않는다 | inspection and evidence-status regression tests |

### 실패·복구

| 분류 | 조건 | 반환/수정 |
|---|---|---|
| theory | candidate actual family has no useful proper closure | close with full-dimensional result for that family; preserve theorem and avoid a new no-go claim or family-search DAG growth |
| numerical | relation conditioning/setup cost erases savings | retain full-space route and record complete cost; no accuracy threshold relaxation |
| environment | 선택한 toolchain/dependency/provider 실행을 현재 호스트에서 재현할 수 없다. | 코드·입력·명령·미실행 상태를 보존하고 실행 의존성만 blocked로 표시한다. 과학 실패로 바꾸지 않는다. |
| input_dependency | 필수 analytic derivative/inverse-gain/tube witness가 없거나 target/context identity가 다르다. | 정확한 missing/mismatched leaf를 unavailable reason으로 반환한다. 기존 solver 또는 forward diagnostic 정책을 유지한다. |

**Fallback:** 현재 full-space polynomial/residual checked path를 유지한다. Closure가 full rank이거나 gain/guard factorization이 없으면 reduced runtime route를 비활성화한다.

### 유한 자원·종료 규약

```json
{
  "scope": "initial deterministic pilot only; scaling beyond this needs the same node contract to identify new cost, not a new DAG node",
  "threads": 1,
  "memory_mib": 512,
  "per_fixture_timeout_seconds": 30,
  "total_pilot_cpu_seconds": 300,
  "randomness": "none; explicitly listed exact/analytic inputs",
  "max_dimension": 8,
  "max_operator_modes": 3,
  "max_initial_rows": 8,
  "max_closure_rounds": 8,
  "max_symbolic_word_length": 4,
  "max_test_shifts": 4
}
```

- positive: Produce the declared outputs, real evidence and a scoped disposition; activate only supported capability ports.
- limited_or_negative: Preserve exact failed claim/domain or unresolved obligation and disable the affected optional capability; downstream decision edges continue.
- blocked: Record actual input/environment/access dependency without claiming refutation or Verified capability.
- stop: Stop at this node after the selected scope and finite computation envelope; never append a successor node automatically.
- rollback: Preserve RC2 and prior valid artifacts; revert only this node implementation if it breaks its admitted contract; keep negative evidence.

### 이론 R1–R10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **R1.** 정확히 유한한 operator family와 보존할 rows/ports를 선언한다. 산출: 동일 노드 기록의 목적·범위·완료조건 및 I/O 계약
- [ ] **R2.** V6, Cayley–Hamilton, existing polynomial-resolvent 관계를 연결한다. 산출: 동일 노드 기록의 첨부 정리·현재 소스 대응표
- [ ] **R3.** relation depth/module closure/proper reduction/analytic conditioning를 분리한다. 산출: 동일 노드 기록의 가정·정의역·부호·단위·근거 상태
- [ ] **R4.** exact rational or field row closure와 approximate relation 후보를 비교한다. 산출: 동일 노드 기록의 bounded candidate 선택과 판별량
- [ ] **R5.** chosen family의 annihilator와 resolvent polynomial, quotient identity를 구성한다. 산출: 동일 노드 기록의 유도식·보조정리·실제 계산식
- [ ] **R6.** noncommuting words와 input ports에 독립 symbolic composition을 적용한다. 산출: 동일 노드 기록의 독립 검산 및 material finding 처리
- [ ] **R7.** denominator≠0이 gain bound를 주지 않는 B_K fixture를 포함한다. 산출: 노드 fixture 원입력·명령·실제 출력 또는 explicit not-run 사유
- [ ] **R8.** full rank인 family는 reduced route 불필요로 판정하고 no-go로 부풀리지 않는다. 산출: 동일 노드 기록의 claim별 채택·제한·미해결 판정
- [ ] **R9.** family identity, denominator margin, norm witness, guard factorization을 코드 계약으로 옮긴다. 산출: 노드 API/수치 계약과 source-to-formula mapping
- [ ] **R10.** exact finite family closure와 남은 restricted-language 문제를 구별해 닫는다. 산출: 노드 closeout/checkpoint, provenance와 다음 소비자 입력

### 코딩 C1–C10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **C1.** `polynomial_resolvent.rs`와 `invariant_module.rs`의 기존 의미/검사 범위를 읽는다. 산출: baseline commit/tree/source identities와 unchanged acceptance targets
- [ ] **C2.** current declared relation, q(1), original residual과 new row module의 대응을 정한다. 산출: 실제 호출 경로·수정 seam·데이터 ownership mapping
- [ ] **C3.** setup-time closure와 per-attempt shifted action의 저장/재사용을 설계한다. 산출: 알고리즘·arithmetic·오류처리·allocation 설계
- [ ] **C4.** symbolic constructor fixture와 runtime conditional provider를 같은 node의 두 산출물로 둔다. 산출: 고정 fixture manifest·실행순서·resource budget
- [ ] **C5.** fixed-family optional action 및 target identity invalidation을 구현한다. 산출: 요청된 최소 opt-in implementation과 proposed API의 실제 채택 diff
- [ ] **C6.** pole/near-pole, family change, rank-saturated, off-image port cases를 실행한다. 산출: 재현 command/log/exit와 positive·negative contract outcomes
- [ ] **C7.** original physical outputs와 full-space residual을 direct solve와 비교한다. 산출: 독립 oracle에 대한 수학·단위·의미 일치 결과
- [ ] **C8.** setup amortization과 solve/transport/check 비용을 포함해 equal-accuracy cost를 비교한다. 산출: 정확도·conditioning·재현성·전체 비용 결과와 한계
- [ ] **C9.** finite closure를 speedup 보장 또는 arbitrary-family 인증으로 확대하지 않았는지 검사한다. 산출: 원자료에 근거한 bounded independent code review와 수정 근거
- [ ] **C10.** family별 chosen policy와 exact relation/provenance를 보존한다. 산출: 정확한 shipped scope·소스/입력/결과 identities·재개점

### 실행·검증 명령

상태: `future_after_implementation`. 기대 판정: All registered positive and negative contract assertions pass; no claim before actual execution.

```bash
cargo test --locked -p rodas5p-integrators --profile measurement --test frg_observation_closure
```

오프라인 실행은 저장소 `tools/cargo-offline.sh --vendor-dir <실제 vendor>`로 위 Cargo arguments를 전달하고 `--locked`를 `--frozen`으로 치환한다. 새로운 test 파일은 이 노드의 C5에서 구현될 예정이며 현재 명령을 실행한 기록이 아니다.

---

## V03-N08 — V3 discrete global goal 주경로

**목표:** 고정된 declared reference map의 local stage/connection defects를 terminal goal까지 합성한 complete center+radius 경로를 완성한다.

**계획 상태:** `planned` · 실행/수치 결과: `NOT_RUN` · 결과 판정: 미정.

**원천:** `DAG.json`의 `V03-N08`. 이 문서는 생성된 view다. **실행 기록 경로(제안):** `research/vigilode_v03/N08/`. `H`는 첨부 주 전달서의 절/식이다.

### 선행 입력과 의존성

- N03 stage/output defects; N05 signed refinement or N03 forward-only substitute; needed N06 connections
- fixed common grid or N04-admitted full-state trace
- E0,tubes E_n,B_n,derivative error ε_n,Hessian bounds and terminal goal
- global adjoint λ and actual dual/terminal residuals
- ODE reference를 선택한 class에는 valid τ_n=flow−exact-stage-map enclosure

| producer | port | 진입 조건 |
|---|---|---|
| V03-N03 | output_contamination | valid local defects |
| V03-N05 | signed_output_enclosure | signed or valid forward refinement; same target |
| V03-N06 | connection_defects | each used transition accounted; identity transition allowed |

**결정만 기다리는 노드:** V03-N04. 선택적 성공을 강요하지 않는다.

### 출력 계약

| port | 의미 |
|---|---|
| reference_semantics | exact-stage-method / exact-ODE / admitted-full-state라는 explicit reference label와 grid/context |
| global_goal_enclosure | initial,local,global nonlinear/derivative,dual,terminal,evaluation terms를 포함한 single center+radius |
| defect_ownership | 각 defect가 단 하나의 port에 들어가는 traceable map |

### 가정·적용 범위

- F_n are C2 on independently established comparison tubes.
- fixed-grid exact-stage comparison을 initial mandatory pilot로 택하고 ODE reference는 valid τ provider가 있는 analytic class에 한정한다.
- state-dependent M/L/h/controller를 재구성하는 map이면 그 derivative 또는 bound를 포함한다.
- no duplicated ports: d_n=τ_n+η_n, η_n=C_m d_stage+δ_out.
- 첨부 연구 기준 933922495045796c99c530b0f1f1efd8fec83ed0에서 읽은 수치 핵심 13개 소스는 부모의 현재 원격 검사에서 rc2 efcad405a62f8cdd6b4ca8afb84e2f3ea296cf76와 byte-identical로 확인되었다. 새 release_endpoint/facade/options의 결합은 N01 mapping을 따른다.
- 이 노드의 모든 R/C 단계는 향후 실행 계획이다. 첨부의 derived/exact checked/source-inspected 근거를 implementation-verified로 승격하지 않는다.
- 필수 leaf witness의 target/domain/norm/epoch/arithmetic semantics를 충족할 때만 verified를 반환한다. Conditional f64 bound와 point/sample estimate는 estimated에 남긴다.
- 기존 오프라인 rc2, original spatial failures 및 historical G0 disposition을 보존하고 opt-in feature와 기존 행동의 변경을 명시한다.

### 범위 밖 목표

- τ 없이 ODE-error certification
- equal branch labels로 common grid 추론
- full adaptive driver의 generic differentiation
- N09 complete reconstruction budget과 total-error sum

### 현재 소스 접점

- crates/rodas5p-integrators/src/integrate.rs
- crates/rodas5p-integrators/src/sequential.rs
- crates/rodas5p-integrators/src/adaptive.rs
- crates/rodas5p-core/src/laguerre_adjoint.rs

### 신규 파일 위치 — proposed

- crates/rodas5p-integrators/src/frg_discrete_goal.rs
- crates/rodas5p-integrators/tests/frg_discrete_goal.rs

### 인터페이스·계산식 — proposed

- PROPOSED semantic interface: compose_discrete_goal(reference,grid,contexts,local_defects,tubes,tangents,dual,terminal_goal) -> GlobalGoalEnclosure | MissingWitness
- PROPOSED math I/O: e_(n+1)=B_n e_n+d_n+R_n, ||R_n||≤ε_nE_n+L_nE_n²/2; center=λ0*e0+Σλ_(n+1)*τ_n+Σψ_(n,i)*r_(n,i)+Σλ_(n+1)*δ_out
- PROPOSED reference enum prevents exact-stage results from being serialized as exact-ODE results

### 수용 기준

| ID | 통과 또는 명시 판정 기준 | 실제 확인 방법 |
|---|---|---|
| N08-A1 | 첨부 nonlinear three-map fixture의 full nonlinear terminal difference를 exact telescope로 재현한다 | independent rational forward and backward recurrence |
| N08-A2 | perturbed global dual와 nonlinear terminal goal에서도 remainder를 포함한 bound가 exact goal을 포함한다 | exact fixture then small floating implementation comparison |
| N08-A3 | missing τ for ODE, stale tangent, omitted δM/δL, duplicate port, unresolved trace는 explicit errors/status다 | negative semantic contract fixtures |
| N08-A4 | initial actual solver pilot는 exact-stage fixed-grid reference에 대한 complete bound이며 추가 analytic ODE class에는 independent τ evidence가 있다 | independent exact/analytic oracle, not embedded estimator substitution |

### 실패·복구

| 분류 | 조건 | 반환/수정 |
|---|---|---|
| input_dependency | τ provider unavailable for exact ODE request | return unavailable for that reference; keep valid exact-stage-method result with its label |
| theory | global tube self-containment not established | construct valid forward tube on selected class or close unsupported domain; do not assume exact trajectory inclusion |
| implementation | tangent freezes a quantity that reference map changes | align derivative with declared map or add explicit derivative-discrepancy bound |
| environment | 선택한 toolchain/dependency/provider 실행을 현재 호스트에서 재현할 수 없다. | 코드·입력·명령·미실행 상태를 보존하고 실행 의존성만 blocked로 표시한다. 과학 실패로 바꾸지 않는다. |
| input_dependency | 필수 analytic derivative/inverse-gain/tube witness가 없거나 target/context identity가 다르다. | 정확한 missing/mismatched leaf를 unavailable reason으로 반환한다. 기존 solver 또는 forward diagnostic 정책을 유지한다. |

**Fallback:** exact-stage fixed-grid path와 conservative forward bound를 유지한다. ODE/adaptive reference의 필수 leaf가 없으면 그 result만 unavailable로 닫는다.

### 유한 자원·종료 규약

```json
{
  "scope": "initial deterministic pilot only; scaling beyond this needs the same node contract to identify new cost, not a new DAG node",
  "threads": 1,
  "memory_mib": 512,
  "per_fixture_timeout_seconds": 30,
  "total_pilot_cpu_seconds": 300,
  "randomness": "none; explicitly listed exact/analytic inputs",
  "max_dimension": 8,
  "max_accepted_steps": 64,
  "max_scalar_goals": 2,
  "max_reference_classes": 3,
  "max_fixtures": 12,
  "max_checkpoints": 64
}
```

- positive: Produce the declared outputs, real evidence and a scoped disposition; activate only supported capability ports.
- limited_or_negative: Preserve exact failed claim/domain or unresolved obligation and disable the affected optional capability; downstream decision edges continue.
- blocked: Record actual input/environment/access dependency without claiming refutation or Verified capability.
- stop: Stop at this node after the selected scope and finite computation envelope; never append a successor node automatically.
- rollback: Preserve RC2 and prior valid artifacts; revert only this node implementation if it breaks its admitted contract; keep negative evidence.

### 이론 R1–R10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **R1.** numerical-method reference와 ODE reference 중 지원 목표를 version contract로 고정한다. 산출: 동일 노드 기록의 목적·범위·완료조건 및 I/O 계약
- [ ] **R2.** V3 telescope와 V2 stage bridge의 기존 유도를 재사용한다. 산출: 동일 노드 기록의 첨부 정리·현재 소스 대응표
- [ ] **R3.** common grid/full-state trace, tube, differentiable map의 정확한 전제를 정렬한다. 산출: 동일 노드 기록의 가정·정의역·부호·단위·근거 상태
- [ ] **R4.** forward propagation과 global dual의 비용/폭을 selected goal에서 비교한다. 산출: 동일 노드 기록의 bounded candidate 선택과 판별량
- [ ] **R5.** d_n=τ_n+η_n와 terminal remainder를 포함한 complete goal formula를 구성한다. 산출: 동일 노드 기록의 유도식·보조정리·실제 계산식
- [ ] **R6.** 독립 recurrence telescoping으로 s_gl/s_terminal 부호를 확인한다. 산출: 동일 노드 기록의 독립 검산 및 material finding 처리
- [ ] **R7.** nonlinear 3-map fixture와 τ=0이 아닌 ODE fixture를 판별한다. 산출: 노드 fixture 원입력·명령·실제 출력 또는 explicit not-run 사유
- [ ] **R8.** valid exact-stage claim과 ODE scope가 확보되지 않은 class를 구별한다. 산출: 동일 노드 기록의 claim별 채택·제한·미해결 판정
- [ ] **R9.** map identity, tangent differentiation policy, unique defect ports를 인터페이스로 확정한다. 산출: 노드 API/수치 계약과 source-to-formula mapping
- [ ] **R10.** global certificate에서 사용한 모든 leaf와 reference semantics를 보존한다. 산출: 노드 closeout/checkpoint, provenance와 다음 소비자 입력

### 코딩 C1–C10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **C1.** accepted step data와 terminal observable API의 실제 상태를 읽는다. 산출: baseline commit/tree/source identities와 unchanged acceptance targets
- [ ] **C2.** stage report→local defect→propagation→goal의 단일 ownership 경로를 만든다. 산출: 실제 호출 경로·수정 seam·데이터 ownership mapping
- [ ] **C3.** retained checkpoints/adjoint storage와 bounded memory 전략을 설계한다. 산출: 알고리즘·arithmetic·오류처리·allocation 설계
- [ ] **C4.** fixed-grid method path→analytic τ-provider→admitted trace 순으로 실행을 제한한다. 산출: 고정 fixture manifest·실행순서·resource budget
- [ ] **C5.** recurrence, tangent/dual residuals, terminal goal and interval result를 구현한다. 산출: 요청된 최소 opt-in implementation과 proposed API의 실제 채택 diff
- [ ] **C6.** missing τ, wrong reference label, stale tangent, duplicate defect IDs를 검증한다. 산출: 재현 command/log/exit와 positive·negative contract outcomes
- [ ] **C7.** independent exact map/analytic ODE oracle로 final goal containment를 확인한다. 산출: 독립 oracle에 대한 수학·단위·의미 일치 결과
- [ ] **C8.** step count, conditioning, goal scale에 따른 bound width와 all-in cost를 기록한다. 산출: 정확도·conditioning·재현성·전체 비용 결과와 한계
- [ ] **C9.** frozen-operator derivative가 실제 declared map과 맞는지 독립 검토한다. 산출: 원자료에 근거한 bounded independent code review와 수정 근거
- [ ] **C10.** 지원되는 complete path를 인계하고 generic global-certification claim은 만들지 않는다. 산출: 정확한 shipped scope·소스/입력/결과 identities·재개점

### 실행·검증 명령

상태: `future_after_implementation`. 기대 판정: All registered positive and negative contract assertions pass; no claim before actual execution.

```bash
cargo test --locked -p rodas5p-integrators --profile measurement --test frg_discrete_goal
```

오프라인 실행은 저장소 `tools/cargo-offline.sh --vendor-dir <실제 vendor>`로 위 Cargo arguments를 전달하고 `--locked`를 `--frozen`으로 치환한다. 새로운 test 파일은 이 노드의 C5에서 구현될 예정이며 현재 명령을 실행한 기록이 아니다.

---

## V03-N09 — V4 scalar·2×2 whole-slab reconstruction 보조경로

**목표:** 실제 dense reconstruction의 residual·jump·moving metric·first-exit tube와 continuous dual을 existing 2×2 provider 범위에서 합성한다.

**계획 상태:** `planned` · 실행/수치 결과: `NOT_RUN` · 결과 판정: 미정.

**원천:** `DAG.json`의 `V03-N09`. 이 문서는 생성된 view다. **실행 기록 경로(제안):** `research/vigilode_v03/N09/`. `H`는 첨부 주 전달서의 절/식이다.

### 선행 입력과 의존성

- actual piecewise C1 reconstruction U and derivative
- explicit ODE F or proved invertible-mass normalization
- whole-time-slab and state-tube residual/Jacobian/Hessian enclosures
- H,Hdot and actual metric jumps; candidate tube and initial enclosure
- continuous piecewise C1 dual, terminal goal, quadrature/pairing enclosures

| producer | port | 진입 조건 |
|---|---|---|
| V03-N03 | output_contamination | reconstruction source provenance; stage errors are not added again |
| V03-N06 | connection_defects | each actual reconstruction boundary accounted |

**결정만 기다리는 노드:** V03-N04. 선택적 성공을 강요하지 않는다.

### 출력 계약

| port | 의미 |
|---|---|
| continuous_tube | first-exit/invariant argument가 성립한 a(t)와 declared candidate domain |
| continuous_goal_enclosure | ψ(0)*e0+∫ψ*r+Σψ*j center와 nonlinear/dual/terminal/evaluation radius |
| path_semantics | complete reconstruction representation이며 N08과 double counting하지 않는 error ownership |

### 가정·적용 범위

- initial support is scalar/2×2; current validated slab API does not prove arbitrary-dimensional enclosures.
- r=F(t,U)−Udot; j=U−−U+; continuous dual residual s=−ψdot−Jᵀψ.
- tube-wide mean Jacobian inequality includes Hdot, and metric changes use cross-metric jump factor.
- candidate tube lies in callback domain and computed majorant is strictly inside every potential exit boundary or supported by explicit invariant-set argument.
- 첨부 연구 기준 933922495045796c99c530b0f1f1efd8fec83ed0에서 읽은 수치 핵심 13개 소스는 부모의 현재 원격 검사에서 rc2 efcad405a62f8cdd6b4ca8afb84e2f3ea296cf76와 byte-identical로 확인되었다. 새 release_endpoint/facade/options의 결합은 N01 mapping을 따른다.
- 이 노드의 모든 R/C 단계는 향후 실행 계획이다. 첨부의 derived/exact checked/source-inspected 근거를 implementation-verified로 승격하지 않는다.
- 필수 leaf witness의 target/domain/norm/epoch/arithmetic semantics를 충족할 때만 verified를 반환한다. Conditional f64 bound와 point/sample estimate는 estimated에 남긴다.
- 기존 오프라인 rc2, original spatial failures 및 historical G0 disposition을 보존하고 opt-in feature와 기존 행동의 변경을 명시한다.

### 범위 밖 목표

- time samples used as whole-slab/state-tube proof
- arbitrary-dimensional validated provider
- generic DAE continuous-flow certificate
- stage solve errors added again after being included in reconstruction residual

### 현재 소스 접점

- crates/rodas5p-core/src/nonnormal_observers.rs
- crates/rodas5p-integrators/src/sequential.rs
- crates/rodas5p-integrators/src/integrate.rs

### 신규 파일 위치 — proposed

- crates/rodas5p-integrators/src/frg_reconstruction_goal.rs
- crates/rodas5p-integrators/tests/frg_reconstruction_goal.rs

### 인터페이스·계산식 — proposed

- PROPOSED semantic interface: enclose_reconstruction_goal(reconstruction,ode_provider,slab_provider,metric_path,candidate_tube,dual,goal) -> ContinuousGoalEnclosure | TubeFailure
- PROPOSED math I/O: a_next=exp(∫μ)a+∫exp(∫μ)ρ; jumps a+=θa−+β; the stored a is an upper enclosure of this RHS
- PROPOSED continuous goal I/O: center and radius use one full residual representation with explicit evaluation/quad errors

### 수용 기준

| ID | 통과 또는 명시 판정 기준 | 실제 확인 방법 |
|---|---|---|
| N09-A1 | y′=y²,U=1,T=1/4,ψ=1 gives true goal1/3, center1/4 and omitted-correction1/12; full formula includes the difference | exact attached fixture and independent analytic integration |
| N09-A2 | pure jump and H=e^(2νt),H+=4H− fixtures preserve signs, Hdot and metric factor2 | exact symbolic/2×2 interval checks |
| N09-A3 | sample-only J, inconsistent metric path, missing jump, insufficient tube and duplicated stage ports fail precisely | negative provider/contract fixtures |
| N09-A4 | a selected actual dense reconstruction supplies valid slab/time+state coverage using existing provider domain | bounded scalar/2×2 analytic class, no sampled certification |

### 실패·복구

| 분류 | 조건 | 반환/수정 |
|---|---|---|
| input_dependency | current dense data cannot provide a valid full-slab residual on candidate tube | close that class unavailable; retain sampled diagnostic with its label |
| numerical | interval subdivision budget cannot establish strict containment | return unresolved tube with reason and preserve N08 primary result; no unlimited subdivision |
| environment | 선택한 toolchain/dependency/provider 실행을 현재 호스트에서 재현할 수 없다. | 코드·입력·명령·미실행 상태를 보존하고 실행 의존성만 blocked로 표시한다. 과학 실패로 바꾸지 않는다. |
| input_dependency | 필수 analytic derivative/inverse-gain/tube witness가 없거나 target/context identity가 다르다. | 정확한 missing/mismatched leaf를 unavailable reason으로 반환한다. 기존 solver 또는 forward diagnostic 정책을 유지한다. |

**Fallback:** N08 complete discrete path remains primary. N09는 현재 2×2 whole-slab provider가 충족되는 class만 채택하고 다른 class는 diagnostic/unavailable로 보존한다.

### 유한 자원·종료 규약

```json
{
  "scope": "initial deterministic pilot only; scaling beyond this needs the same node contract to identify new cost, not a new DAG node",
  "threads": 1,
  "memory_mib": 512,
  "per_fixture_timeout_seconds": 30,
  "total_pilot_cpu_seconds": 300,
  "randomness": "none; explicitly listed exact/analytic inputs",
  "max_dimension": 2,
  "max_slabs": 32,
  "max_subdivision_depth": 8,
  "max_interval_boxes": 256,
  "max_scalar_goals": 1,
  "max_fixtures": 8
}
```

- positive: Produce the declared outputs, real evidence and a scoped disposition; activate only supported capability ports.
- limited_or_negative: Preserve exact failed claim/domain or unresolved obligation and disable the affected optional capability; downstream decision edges continue.
- blocked: Record actual input/environment/access dependency without claiming refutation or Verified capability.
- stop: Stop at this node after the selected scope and finite computation envelope; never append a successor node automatically.
- rollback: Preserve RC2 and prior valid artifacts; revert only this node implementation if it breaks its admitted contract; keep negative evidence.

### 이론 R1–R10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **R1.** 실제 reconstruction, physical interval, ODE class와 2×2 범위를 고정한다. 산출: 동일 노드 기록의 목적·범위·완료조건 및 I/O 계약
- [ ] **R2.** V4와 existing slab/moving-metric interfaces를 재사용한다. 산출: 동일 노드 기록의 첨부 정리·현재 소스 대응표
- [ ] **R3.** time slab과 state tube의 coverage, metric path compatibility를 구별한다. 산출: 동일 노드 기록의 가정·정의역·부호·단위·근거 상태
- [ ] **R4.** analytic polynomial bound와 interval subdivision 중 bounded provider를 선택한다. 산출: 동일 노드 기록의 bounded candidate 선택과 판별량
- [ ] **R5.** candidate tube의 first-exit majorant 및 signed continuous-dual budget을 구성한다. 산출: 동일 노드 기록의 유도식·보조정리·실제 계산식
- [ ] **R6.** derivative of ψ*e로 −s term과 jump sign을 독립 검산한다. 산출: 동일 노드 기록의 독립 검산 및 material finding 처리
- [ ] **R7.** 1/3/1/4/1/12 example, pure jump, moving metric examples를 판별한다. 산출: 노드 fixture 원입력·명령·실제 출력 또는 explicit not-run 사유
- [ ] **R8.** strict containment/overlap/failure를 보고하고 sample diagnostic과 certified enclosure를 구별한다. 산출: 동일 노드 기록의 claim별 채택·제한·미해결 판정
- [ ] **R9.** full-slab provider inputs와 quadrature/error port ownership을 계약으로 옮긴다. 산출: 노드 API/수치 계약과 source-to-formula mapping
- [ ] **R10.** scalar/2×2 applicability와 재사용된 observer evidence를 보존한다. 산출: 노드 closeout/checkpoint, provenance와 다음 소비자 입력

### 코딩 C1–C10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **C1.** `ValidatedSlabEnclosureObserver::step_slab_2x2`의 current implementation을 읽는다. 산출: baseline commit/tree/source identities와 unchanged acceptance targets
- [ ] **C2.** dense polynomial coefficients와 derivative, model residual의 접근 경로를 찾는다. 산출: 실제 호출 경로·수정 seam·데이터 ownership mapping
- [ ] **C3.** interval slab splitting, first-exit check, dual quadrature의 고정 resource cap을 설계한다. 산출: 알고리즘·arithmetic·오류처리·allocation 설계
- [ ] **C4.** scalar exact fixture→2×2 analytic class→moving metric 순으로 한정한다. 산출: 고정 fixture manifest·실행순서·resource budget
- [ ] **C5.** residual/J/H/Hdot provider 및 continuous budget composer를 구현한다. 산출: 요청된 최소 opt-in implementation과 proposed API의 실제 채택 diff
- [ ] **C6.** time samples만 공급, inconsistent metric path, missing jump, double-counted stage ports를 판별한다. 산출: 재현 command/log/exit와 positive·negative contract outcomes
- [ ] **C7.** full interval에서 valid analytic/interval oracle와 tube/goal containment를 비교한다. 산출: 독립 oracle에 대한 수학·단위·의미 일치 결과
- [ ] **C8.** slab subdivision depth, arithmetic precision, bound width와 total cost를 기록한다. 산출: 정확도·conditioning·재현성·전체 비용 결과와 한계
- [ ] **C9.** input enclosures의 truthful domain과 first-exit 비순환성을 검토한다. 산출: 원자료에 근거한 bounded independent code review와 수정 근거
- [ ] **C10.** scoped complete reconstruction result와 unsupported domain reasons를 기록한다. 산출: 정확한 shipped scope·소스/입력/결과 identities·재개점

### 실행·검증 명령

상태: `future_after_implementation`. 기대 판정: All registered positive and negative contract assertions pass; no claim before actual execution.

```bash
cargo test --locked -p rodas5p-integrators --profile measurement --test frg_reconstruction_goal
```

오프라인 실행은 저장소 `tools/cargo-offline.sh --vendor-dir <실제 vendor>`로 위 Cargo arguments를 전달하고 `--locked`를 `--frozen`으로 치환한다. 새로운 test 파일은 이 노드의 C5에서 구현될 예정이며 현재 명령을 실행한 기록이 아니다.

---

## V03-N10 — Nonlinear q·physical event의 제한적 opt-in adapter

**목표:** 첨부의 nonlinear finite-step connection과 saltation을 구체적인 bounded examples 및 typed adapter prototype으로 도입한다.

**계획 상태:** `planned` · 실행/수치 결과: `NOT_RUN` · 결과 판정: 미정.

**원천:** `DAG.json`의 `V03-N10`. 이 문서는 생성된 view다. **실행 기록 경로(제안):** `research/vigilode_v03/N10/`. `H`는 첨부 주 전달서의 절/식이다.

### 선행 입력과 의존성

- explicit q, transformed field and actual numerical maps
- N06 typed physical readout and connection defect interface
- physical event를 쓰면 g,R,f−,f+, isolated same event, finite count, transversality margin and C2 remainder bound
- N04 algorithmic guard와 event category 구별

| producer | port | 진입 조건 |
|---|---|---|
| V03-N06 | connection_defects | typed readout convention for explicit adapter |

**결정만 기다리는 노드:** V03-N04. 선택적 성공을 강요하지 않는다.

### 출력 계약

| port | 의미 |
|---|---|
| coordinate_defect | χ=qΨ−Ψbarq와 transformed Jacobian의 curvature contribution, declared domain |
| event_derivative | Xi 및 dual jump; finite-error certificate 요청에는 explicit remainder evidence |
| prototype_scope | selected scalar examples의 actual implementation 및 unsupported production event features |

### 가정·적용 범위

- exact flow descent Dq f=fbar q does not imply same-tableau numerical descent.
- transformed Jacobian includes D²q[f,(Dq)⁻¹·].
- physical event denominator d=g_t+g_x f− has |d|≥ν>0 on a same-event neighborhood.
- algorithmic accept/reject is a full-state transition, not the physical event model.
- 첨부 연구 기준 933922495045796c99c530b0f1f1efd8fec83ed0에서 읽은 수치 핵심 13개 소스는 부모의 현재 원격 검사에서 rc2 efcad405a62f8cdd6b4ca8afb84e2f3ea296cf76와 byte-identical로 확인되었다. 새 release_endpoint/facade/options의 결합은 N01 mapping을 따른다.
- 이 노드의 모든 R/C 단계는 향후 실행 계획이다. 첨부의 derived/exact checked/source-inspected 근거를 implementation-verified로 승격하지 않는다.
- 필수 leaf witness의 target/domain/norm/epoch/arithmetic semantics를 충족할 때만 verified를 반환한다. Conditional f64 bound와 point/sample estimate는 estimated에 남긴다.
- 기존 오프라인 rc2, original spatial failures 및 historical G0 disposition을 보존하고 opt-in feature와 기존 행동의 변경을 명시한다.

### 범위 밖 목표

- production event detection/reset engine
- general nonlinear chart invariance
- generic grazing-event treatment
- general DAE/event consistency theory
- arbitrary adaptive switch saltation

### 현재 소스 접점

- crates/rodas5p-integrators/src/sequential.rs
- crates/rodas5p-integrators/src/integrate.rs
- crates/vigilode-coupled/src/switching.rs

### 신규 파일 위치 — proposed

- crates/rodas5p-integrators/tests/frg_adapter_examples.rs
- research/vigilode_v03/N10/adapter_exact.py

### 인터페이스·계산식 — proposed

- PROPOSED example adapter I/O: q,Ψ,Ψbar,domain -> χ and declared remainder; prototype only until actual API is adopted
- PROPOSED physical-event I/O: (g_t,g_x,R_x,R_t,f−,f+,ν_event) -> Xi=R_x+(f+−R_xf−−R_t)g_x/(g_t+g_xf−), domain status and remainder obligation
- PROPOSED enum separation: AlgorithmicTransition versus PhysicalEvent; a guard threshold cannot be passed as an event without its event data

### 수용 기준

| ID | 통과 또는 명시 판정 기준 | 실제 확인 방법 |
|---|---|---|
| N10-A1 | q(y)=y², y′=λy fixture yields χ=−1/12 at y=1,hλ=−1; q(y)=y²,y′=1 gives −5/48 at y=1,h=1/4 | attached exact expressions and independent symbolic/analytic implementation |
| N10-A2 | scalar crossing a→b with identity reset yields Xi=b/a and identity at a=b | independent endpoint derivative b(T+x0/a) |
| N10-A3 | grazing/zero denominator, q-domain exit, missing curvature and algorithmic-event category confusion are explicit unsupported errors | negative bounded example fixtures |
| N10-A4 | first-order derivative result is not serialized as a finite-error certificate without quadratic remainder evidence | evidence-status/interface regression |

### 실패·복구

| 분류 | 조건 | 반환/수정 |
|---|---|---|
| input_dependency | event isolation/transversality/remainder is unavailable | return derivative-only/unsupported scoped output as appropriate; no finite-error claim |
| theory | finite-step χ is nonzero for exact dynamical quotient | keep χ as an explicit connection defect; do not reinterpret as failure of exact-flow theorem |
| environment | 선택한 toolchain/dependency/provider 실행을 현재 호스트에서 재현할 수 없다. | 코드·입력·명령·미실행 상태를 보존하고 실행 의존성만 blocked로 표시한다. 과학 실패로 바꾸지 않는다. |
| input_dependency | 필수 analytic derivative/inverse-gain/tube witness가 없거나 target/context identity가 다르다. | 정확한 missing/mismatched leaf를 unavailable reason으로 반환한다. 기존 solver 또는 forward diagnostic 정책을 유지한다. |

**Fallback:** 실제 solver runtime에는 영향 없는 opt-in example/prototype을 유지한다. Unsupported physical events는 이 버전의 release path에 추가하지 않는다.

### 유한 자원·종료 규약

```json
{
  "scope": "initial deterministic pilot only; scaling beyond this needs the same node contract to identify new cost, not a new DAG node",
  "threads": 1,
  "memory_mib": 512,
  "per_fixture_timeout_seconds": 30,
  "total_pilot_cpu_seconds": 300,
  "randomness": "none; explicitly listed exact/analytic inputs",
  "max_dimension": 2,
  "max_coordinate_examples": 2,
  "max_event_examples": 1,
  "max_event_count": 1,
  "max_step_sizes": 4,
  "max_fixtures": 8
}
```

- positive: Produce the declared outputs, real evidence and a scoped disposition; activate only supported capability ports.
- limited_or_negative: Preserve exact failed claim/domain or unresolved obligation and disable the affected optional capability; downstream decision edges continue.
- blocked: Record actual input/environment/access dependency without claiming refutation or Verified capability.
- stop: Stop at this node after the selected scope and finite computation envelope; never append a successor node automatically.
- rollback: Preserve RC2 and prior valid artifacts; revert only this node implementation if it breaks its admitted contract; keep negative evidence.

### 이론 R1–R10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **R1.** coordinate adapter와 physical-event adapter의 지원 example/domain을 고정한다. 산출: 동일 노드 기록의 목적·범위·완료조건 및 I/O 계약
- [ ] **R2.** χ, curvature, saltation에 대한 첨부 유도와 primary-source antecedents를 재사용한다. 산출: 동일 노드 기록의 첨부 정리·현재 소스 대응표
- [ ] **R3.** exact-flow descent, numerical one-step defect, full adaptive equivalence를 분리한다. 산출: 동일 노드 기록의 가정·정의역·부호·단위·근거 상태
- [ ] **R4.** nonlinear chart test와 physical crossing test를 실제 코드 영향이 작은 prototype으로 설계한다. 산출: 동일 노드 기록의 bounded candidate 선택과 판별량
- [ ] **R5.** 선택 q의 finite-step χ와 event-time correction 및 dual jump를 직접 구성한다. 산출: 동일 노드 기록의 유도식·보조정리·실제 계산식
- [ ] **R6.** analytic transformed ODE와 endpoint derivative를 독립 대조한다. 산출: 동일 노드 기록의 독립 검산 및 material finding 처리
- [ ] **R7.** −1/12, −5/48, b/a 및 grazing/zero-denominator 판별 fixtures를 실행한다. 산출: 노드 fixture 원입력·명령·실제 출력 또는 explicit not-run 사유
- [ ] **R8.** exact identity와 first-order finite-error claim에 필요한 remainder를 구별한다. 산출: 동일 노드 기록의 claim별 채택·제한·미해결 판정
- [ ] **R9.** adapter category, domain, readout, connection defect/remainder interfaces를 기록한다. 산출: 노드 API/수치 계약과 source-to-formula mapping
- [ ] **R10.** 실제 선택한 examples를 닫고 broader event/DAE scope는 backlog reference 한 항목으로 남긴다. 산출: 노드 closeout/checkpoint, provenance와 다음 소비자 입력

### 코딩 C1–C10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **C1.** current solver에 실제 event engine이 있는지 확인하고 prototype scope를 유지한다. 산출: baseline commit/tree/source identities와 unchanged acceptance targets
- [ ] **C2.** typed connection interface에 q/curvature/event derivative를 연결할 위치를 정한다. 산출: 실제 호출 경로·수정 seam·데이터 ownership mapping
- [ ] **C3.** scalar/2×2 fixture 구현, exact oracle, domain-error 반환을 설계한다. 산출: 알고리즘·arithmetic·오류처리·allocation 설계
- [ ] **C4.** coordinate examples와 isolated crossing을 같은 node의 병렬 가능한 subtask로 둔다. 산출: 고정 fixture manifest·실행순서·resource budget
- [ ] **C5.** bounded example adapter와 explicit defect output을 구현한다. 산출: 요청된 최소 opt-in implementation과 proposed API의 실제 채택 diff
- [ ] **C6.** q-domain exit, missing curvature, grazing, wrong adapter category를 검증한다. 산출: 재현 command/log/exit와 positive·negative contract outcomes
- [ ] **C7.** symbolic χ와 endpoint derivative b/a를 독립 arithmetic으로 비교한다. 산출: 독립 oracle에 대한 수학·단위·의미 일치 결과
- [ ] **C8.** h→0 finite-step order 및 transversal margin 의존성을 고정한 작은 sweep에서 조사한다. 산출: 정확도·conditioning·재현성·전체 비용 결과와 한계
- [ ] **C9.** 이 example이 general adaptive covariance/event certification으로 표현되지 않았는지 확인한다. 산출: 원자료에 근거한 bounded independent code review와 수정 근거
- [ ] **C10.** 실제 implemented prototype와 미실행 production features를 구별하여 인계한다. 산출: 정확한 shipped scope·소스/입력/결과 identities·재개점

### 실행·검증 명령

상태: `future_after_implementation`. 기대 판정: All registered positive and negative contract assertions pass; no claim before actual execution.

```bash
cargo test --locked -p rodas5p-integrators --profile measurement --test frg_adapter_examples
```

오프라인 실행은 저장소 `tools/cargo-offline.sh --vendor-dir <실제 vendor>`로 위 Cargo arguments를 전달하고 `--locked`를 `--frozen`으로 치환한다. 새로운 test 파일은 이 노드의 C5에서 구현될 예정이며 현재 명령을 실행한 기록이 아니다.

---

## V03-N11 — 관측·guard 오차 예산 기반 inner forcing과 실제 hot-loop 최적화

**목표:** FRG의 stage/output gain을 실제 Krylov inner forcing·재사용·분기 정책에 연결하고, 동일 물리 목표와 failure 의미를 유지하면서 내부 불필요 작업과 반복 heap allocation을 줄인다.

**계획 상태:** `planned` · 실행/수치 결과: `NOT_RUN` · 결과 판정: 미정.

**원천:** `DAG.json`의 `V03-N11`. 이 문서는 생성된 view다. **실행 기록 경로(제안):** `research/vigilode_v03/N11/`. `H`는 첨부 주 전달서의 절/식이다.

### 선행 입력과 의존성

- N03의 forward stage/readout bound, N04의 actual guard interval, N02의 target identity와 witness 상태
- N05 signed output, N07 algebra reduction, N08/N09 global route, N10 adapter 중 채택된 port와 채택하지 않은 terminal decision
- 기존 rodas5p_inner_forcing_target, sequential adaptive inner consumer, 실제 stage residual·RHS/JVP·rejection receipts
- VALIDATION_PROTOCOL.md의 P01–P12: affine dissipative 4개(n=1,2,4,8), nonnormal affine 4개(n=2,2,4,8), tube-valid nonlinear 4개(n=1,2,4,8); T=1, tol=1e-4,1e-6,1e-8.
- 정책 후보는 기존 heuristic, forward/guard-budget, optional signed refinement의 3개로 고정; 후보별 kernel·workspace memory와 evidence 수준
- FRG mode Off | Observational | Certified와 callback permission/replay-safety 계약; Off는 RC2 baseline 경로를 재현한다.

| producer | port | 진입 조건 |
|---|---|---|
| V03-N03 | output_contamination | Verified forward capability for Certified mode |
| V03-N04 | wrms_guard_interval | valid actual metric guard interval and Overlap fallback |

**결정만 기다리는 노드:** V03-N05, V03-N07, V03-N08, V03-N09, V03-N10. 선택적 성공을 강요하지 않는다.

### 출력 계약

| port | 의미 |
|---|---|
| budget_policy | 같은 candidate에서 출력·guard·선택 goal 예산을 재검증한 per-stage absolute residual targets와 finite fallback |
| optimized_attempt_kernel | 미리 확보한 workspace를 쓰는 opt-in attempt kernel, 실제 callback·실패·rejection 계수 보존 |
| allocation_contract | setup/teardown과 별도로 selected full attempt hot loop의 allocation 0 조건 및 capacity failure 의미 |
| candidate_selection | 고정 후보의 정확도·작업량·robustness 결론; wall-time 승격은 N13에 전달 |

### 가정·적용 범위

- 고정 gain 최적화는 omega를 고정한 조건부 문제이며 nonlinear candidate-dependent gain은 같은 candidate의 enclosure로 다시 확인한다.
- 각 eta_i는 선언된 equation norm의 absolute residual bound다. 상대 Krylov tolerance로 변환할 때 실제 RHS norm과 zero-RHS/floor 의미를 포함한다.
- 검증된 bound가 없는 port는 estimated diagnostic으로 남기며 기존 solver 성공과 certificate 성공을 구분한다.
- 기존 verified scope와 선택된 provider domain 안에서 additive opt-in으로 구현한다. 안정적인 warm workspace의 hot loop를 측정하고 setup 비용도 별도로 보고한다.

### 범위 밖 목표

- 새 tolerance로 원래 정확도 기준 완화
- 모든 callback에 대한 전역 goal 보증
- 새 solver family 또는 무제한 policy search
- 기존 runtime coefficient/tableau의 무근거 교체
- microbenchmark만으로 speedup 승인

### 현재 소스 접점

- crates/rodas5p-integrators/src/g4_s5b0_inner_tolerance.rs
- crates/rodas5p-integrators/src/sequential.rs
- crates/rodas5p-integrators/src/integrate.rs
- crates/rodas5p-integrators/src/adaptive.rs
- crates/rodas5p-core/src/residual_gain.rs
- crates/rodas5p-core/src/norms.rs
- crates/rodas5p-core/src/laguerre_adjoint.rs
- crates/rodas5p-core/src/transform_bound.rs
- crates/vigilode-coupled/src/residual_first.rs
- crates/vigilode-coupled/src/switching.rs
- crates/vigilode/src/release_endpoint.rs
- crates/vigilode/src/release_mol.rs

### 신규 파일 위치 — proposed

- crates/rodas5p-integrators/src/frg_inner_budget.rs
- crates/rodas5p-integrators/tests/frg_inner_budget.rs
- crates/vigilode/tests/frg_hotloop_allocations.rs
- research/vigilode_v03/N11/PILOT_MATRIX.json
- research/vigilode_v03/N11/POLICY_DECISION.json
- crates/vigilode/src/frg_endpoint.rs
- crates/vigilode/examples/frg_pilot.rs

### 인터페이스·계산식 — proposed

- Proposed: allocate_inner_budget(ctx: &AttemptContext, gains: &OutputGuardGains, budget: &Budget, scratch: &mut BudgetWorkspace) -> BudgetDecision; BudgetDecision = Feasible(Targets) | NeedRefinement(Reason) | Fallback(Reason).
- Mathematical constraints: eta_i>=0 and sum_i omega_i^(q) eta_i<=B_q for every active q. A candidate-dependent bound is accepted only after reconstructing its stage radii and guard interval from that same eta.
- Proposed: attempt_into(ctx, policy, callbacks, workspace, output_buffers) -> AttemptReceipt, borrowing preallocated buffers; receipt owns scalar counters/status and immutable IDs, while public owned output assembly stays explicit.
- Proposed cost model C_i(eta_i)=a_i eta_i^(-p_i)+b_i is a diagnostic fit, p_i>0; fixed-gain multiplier proposal eta_i=(p_i a_i / sum_q lambda_q omega_i^(q))^(1/(p_i+1)) is clipped to declared admissible bounds then independently checked.
- Proposed opt-in facade: FrgEndpointOutcome { base: EndpointOutcome, frg: FrgRunReport }; base의 partial result, work counters, failure prefix를 보존하고 FRG 보고만 추가한다.
- Proposed FrgMode = Off | Observational | Certified. Off는 추가 callback·enclosure·allocation 없이 baseline path를 따른다. Observational은 허용된 callback/replay-safe 읽기만 추가한다. Certified는 필수 witness가 없으면 typed Unavailable을 반환하며 base solve의 성공/부분결과는 별도로 보존한다.

### 수용 기준

| ID | 통과 또는 명시 판정 기준 | 실제 확인 방법 |
|---|---|---|
| N11-A1 | 활성 main/embedded/guard/goal 제약이 동일 candidate의 실제 stage enclosure에서 충족되거나 명시적 fallback을 반환한다. | 선형 exact fixture 및 nonlinear radii 재계산; zero gain, zero RHS, infeasible budget, invalid witness 사례 |
| N11-A2 | inner solve·Jacobian/JVP·reusable factor·certificate 계산 중 제거한 작업이 같은 target/epoch/metric 의미와 guard 동작을 보존한다. | baseline 대비 endpoint·receipt·branch trace 대조; target/model/metric 변경과 retryable/fatal failure injection |
| N11-A3 | warm workspace에서 selected attempt 전체의 allocations/reallocations/deallocations가 0이다; 성공·거부·retryable/fatal·fallback 경로 각각 포함한다. | allocator probe를 attempt 입출력·certificate·guard·counter 갱신 경계 전체에 적용; setup/finalization 수치 별도 기록 |
| N11-A4 | preallocated capacity 초과를 숨은 resize로 처리하지 않고 typed resource limit 또는 allocation-free fallback으로 반환한다. | n·stage·trace capacity 경계와 workspace alias/rejection rollback tests |
| N11-A5 | 108개 pilot configuration의 정확도·계수·상태가 기록되고 전진 bound보다 비싼 optional refinement는 근거 없이 default가 되지 않는다. | 12 instances×3tols×3policies; 정확한 work count와 같은 output schedule 비교; wall time은 diagnostic |
| N11-A6 | 원래 G0 목표와 실패는 유지되고 이번 결과를 original G0 통과로 표시하지 않는다. | 기준표 및 N13 승격 의무 확인 |
| N11-A7 | Off의 baseline 재현, Observational의 callback permission/replay safety, Certified의 missing-witness typed Unavailable을 구분하고 default mode는 변경하지 않는다. | mode별 callback trace·work·partial result·failure prefix 비교; permission 없는 replay와 missing witness negative fixtures |

### 실패·복구

| 분류 | 조건 | 반환/수정 |
|---|---|---|
| numerical_analysis | candidate를 바꾸자 gain/radii가 변해 budget 제약이 깨진다. | 재계산된 bound로 finite refinement 후 feasible budget 또는 fallback 반환; 이전 gain을 고정한 채 승인하지 않는다. |
| theoretical | 필수 derivative/inverse-gain/goal witness가 unavailable다. | 해당 certificate port를 비활성화하고 기존 scoped solver policy와 diagnostic 상태를 유지한다. |
| implementation | reuse가 stale operator·epoch를 쓰거나 rejected/fatal 작업을 누락한다. | reuse를 무효화하고 해당 접점 수정; 실제 callback entry 기반 계수 회귀 검증. |
| implementation | hot loop가 allocation 또는 alias/rollback 오류를 일으킨다. | workspace ownership을 교정하거나 그 경로의 zero-allocation claim을 미충족으로 기록한다. |
| performance | 새 policy의 비용이 baseline보다 높거나 rejection 증가가 이득을 상쇄한다. | 그 policy를 optional/disabled로 닫고 baseline을 유지한다; 후보를 자동 증식시키지 않는다. |
| runtime_environment | allocator instrumentation/compiler 설정이 서로 다르다. | 측정 비교를 invalid로 분류하고 동일 조건을 확보한 범위만 재실행한다. |

**Fallback:** 검증된 forward/guard-budget을 우선 사용하고 해당 witness가 없거나 비용상 부적합하면 기존 rc2 scoped inner-forcing/reuse 동작을 유지한다. certificate 상태는 unavailable 또는 estimated로 정확히 반환한다.

### 유한 자원·종료 규약

```json
{
  "pilot_instances": 12,
  "dimensions": [
    1,
    2,
    4,
    8
  ],
  "tolerances": [
    0.0001,
    1e-06,
    1e-08
  ],
  "policy_candidates": 3,
  "pilot_configurations": 108,
  "budget_refinement_max": 8,
  "existing_inner_forcing_passes_max": 3,
  "workspace_stage_capacity": "현재 선택된 tableau의 고정 stage count를 생성 시 확보; 실행 중 stage capacity 확장 금지",
  "per_case_attempt_limit": 100000,
  "allocation_probe_attempts_per_path": 100,
  "limit_result": "목표 예산을 상한 안에 얻지 못하면 원인별 Fallback 또는 Unavailable; 새 최적화 노드나 자동 대규모 search를 만들지 않는다."
}
```

- positive: Produce the declared outputs, real evidence and a scoped disposition; activate only supported capability ports.
- limited_or_negative: Preserve exact failed claim/domain or unresolved obligation and disable the affected optional capability; downstream decision edges continue.
- blocked: Record actual input/environment/access dependency without claiming refutation or Verified capability.
- stop: Stop at this node after the selected scope and finite computation envelope; never append a successor node automatically.
- rollback: Preserve RC2 and prior valid artifacts; revert only this node implementation if it breaks its admitted contract; keep negative evidence.

### 이론 R1–R10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **R1.** 기존 residual heuristic과 실제 output/guard budget의 차이를 정확한 norm·unit으로 정의한다. 산출: BUDGET_DERIVATION.md: target and units
- [ ] **R2.** V1/V2, 식16/52, 기존 forcing floor·eta_max·3-pass cap을 재사용한다. 산출: REUSED_CONTRACTS.json
- [ ] **R3.** 활성 output별 omega_i와 B_q를 만들고 local contamination·global defect의 accounting route를 고정한다. 산출: GAIN_BUDGET_MAP.json
- [ ] **R4.** 기존 heuristic, forward/guard budget, 선택적 signed refinement의 세 후보를 구체적으로 구성하고 gain·work·sharpness 판별량을 고정한다. 산출: BUDGET_DERIVATION.md: fixed-gain optimization
- [ ] **R5.** 고정 gain의 constrained cost 최소화 KKT 후보와 nonlinear same-candidate 재검증의 충분조건을 유도한다. zero gain/floor는 별도 분기다. 산출: CANDIDATE_SELF_CHECK.md
- [ ] **R6.** 독립 검토자가 true residual target, KKT 적용 조건, zero RHS·stale witness·near-singular gain·guard overlap 반례를 검사한다. 산출: POLICY_EDGE_CASES.md
- [ ] **R7.** 정확한 affine/nonlinear 작은 예에서 feasible targets와 budget violation을 계산하고 제거할 중복 work의 효과를 판별한다. 산출: REUSE_VALIDITY.md
- [ ] **R8.** forward-only와 signed refinement의 비용 분기를 실제 work model로 판정하고 기여를 한정한다. 산출: POLICY_SELECTION_RULE.json
- [ ] **R9.** bounded refinement와 workspace capacity, failed/rejected work charge, Off/Observational/Certified의 서로 다른 주장·callback 권한을 구현 계약으로 전달한다. 산출: INNER_BUDGET_INTERFACE.md
- [ ] **R10.** 정확도 보존·workspace·비용 가설을 구분하여 N13의 검증 질문을 고정한다. 산출: NODE_CLOSEOUT.json

### 코딩 C1–C10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **C1.** baseline forcing/reuse/attempt의 source와 pilot registry·policy 3개를 freeze한다. 산출: PILOT_MATRIX.json
- [ ] **C2.** actual callback·stage residual·allocation 경계를 계측해 제거할 내부 작업을 특정한다. 산출: BASELINE_WORK_PROFILE.json
- [ ] **C3.** bounded budget refinement와 relative-to-absolute residual 변환, borrowed arena 및 target-aware cache 무효화를 설계한다. 산출: frg_inner_budget.rs
- [ ] **C4.** 고정 12개 pilot×3 tolerances×3 policies와 failure-path allocation probes를 등록하고 병렬 worker·메모리·checkpoint 범위를 정한다. 산출: frg_inner_budget.rs implementation
- [ ] **C5.** BudgetWorkspace, same-candidate budget check, 실제 inner consumer와 proposed FrgEndpointOutcome을 구현한다. 관측된 중복 norm/pairing/snapshot 비용을 그 범위 안에서 줄인다. 산출: INTEGRATION_DIFF.md
- [ ] **C6.** infeasible budget·stale cache·capacity overflow·callback failure·rejection rollback 테스트와 최소 영향 회귀를 실제 실행하고 구현 결함을 수정한다. 산출: OPTIMIZATION_CHANGELOG.md
- [ ] **C7.** 108개 pilot에서 endpoint·guard·failure·work receipt를 baseline과 대조하고 Off/Observational/Certified의 callback permission 및 missing-witness 반환을 검증한다. 산출: PILOT_RESULTS.json
- [ ] **C8.** 각 성공·거부·retryable·fatal·fallback 경로에서 hot-loop allocation 0 및 capacity behavior를 검사한다. 산출: ALLOCATION_RESULTS.json
- [ ] **C9.** 독립 검토자가 selected policy의 수식-코드 대응, 실제 work charging, alias/lifetime, default Off parity와 모든 worker allocator 경계를 diff/원자료로 심사한다. 산출: POLICY_DECISION.json
- [ ] **C10.** 변경 범위 회귀검증과 source/manifest를 고정해 N13 matched campaign으로 넘긴다. 산출: NODE_CLOSEOUT.json

### 실행·검증 명령

상태: `future_after_implementation`. 기대 판정: All registered positive and negative contract assertions pass; no claim before actual execution.

```bash
cargo test --locked -p rodas5p-integrators --profile measurement --test frg_inner_budget
```

상태: `future_after_implementation`. 기대 판정: Every declared hot-call path has zero allocations; setup and output costs are separately reported.

```bash
cargo test --locked -p vigilode --profile measurement --features frg --test frg_hotloop_allocations
```

오프라인 실행은 저장소 `tools/cargo-offline.sh --vendor-dir <실제 vendor>`로 위 Cargo arguments를 전달하고 `--locked`를 `--frozen`으로 치환한다. 새로운 test 파일은 이 노드의 C5에서 구현될 예정이며 현재 명령을 실행한 기록이 아니다.

---

## V03-N12 — 기존 공간 수렴 실패의 분리·교정 또는 명시적 유지

**목표:** 원래 C1/C2/C7 공간 수렴 실패를 원 파일·격자·판정기준과 함께 보존하고, 차기 변경의 실제 영향에 한해 원인을 분리하거나 수정해 continuum 지원 여부를 유한하게 결정한다.

**계획 상태:** `planned` · 실행/수치 결과: `NOT_RUN` · 결과 판정: 미정.

**원천:** `DAG.json`의 `V03-N12`. 이 문서는 생성된 view다. **실행 기록 경로(제안):** `research/vigilode_v03/N12/`. `H`는 첨부 주 전달서의 절/식이다.

### 선행 입력과 의존성

- 원래 mol_cartesian_contracts.rs, mol_sphere_contracts.rs, mol_reaction_contracts.rs 및 해당 operator/source identities
- 기존 min order: C1 1.7849483342823311, C2 1.489466984922203, C7 1.3328077123911466; original 모든 인접 refinement threshold 1.9
- docs/vigilode_vr6b_final_scoped_review_20261129/TEST_INVENTORY.txt 및 QUALIFICATION_RESULTS.json; historical 315 pass,3 fail,4 ignored의 exact scope
- N01 source bridge와 실제 spatial/model/boundary 변경. C1은 static Helmholtz CG, C2/C7은 공간 operator/RHS truncation 시험이며 원시험은 시간적분기를 사용하지 않는다.
- 원래 G0 median depth<=8 mandatory(<8 preferred),P95<=6 target,fallback<=10%,order>=4.8,speedup>=1.15,accepted-step ratio<=1.2

| producer | port | 진입 조건 |
|---|---|---|
| V03-N01 | source_bridge | original test/operator identities |

**결정만 기다리는 노드:** 없음. 선택적 성공을 강요하지 않는다.

### 출력 계약

| port | 의미 |
|---|---|
| spatial_failure_ledger | original test identity·기준·실패·후속 진단을 보존한 append-only 사실표 |
| error_separation | 모델/경계·공간 truncation·시간 integration·구현·환경 오류를 구분한 근거 |
| continuum_scope_decision | original criterion passed-after-fix 또는 historical failure retained; continuum 지원과 semi-discrete endpoint scope를 구분한 결론 |
| g0_status | 다른 G0 조건과 별개로 original spatial gate의 현재 판정; 문서 수용으로 PASS가 되지 않음 |

### 가정·적용 범위

- 새 fine-grid 관측 성공은 original refinement sequence의 실패를 소급 변경하지 않는다.
- 공간 연산자·경계·model 및 original fixture identity가 유지되면 기존 실패 근거를 재사용하며 같은 실패를 확인하기 위한 full suite 재실행을 요구하지 않는다.
- 원래 threshold 1.9와 every-adjacent-refinement 규칙은 유지한다. 다른 목표를 연구하면 명시적인 별도 diagnostic으로 기록한다.
- 전체 temporal order 목표 >=4.8과 spatial order threshold1.9는 서로 다른 contract다.
- 원 finite-ladder FAIL은 그 판정규칙의 실패다. 이것만으로 asymptotic second-order convergence를 반증하지 않는다. 원래 성공을 주장하려면 원 grid/BC/norm/기준 그대로 통과해야 한다.

### 범위 밖 목표

- 모든 PDE와 경계조건의 일반 수렴 정리
- 기존 test를 삭제하거나 threshold 완화
- 새 finer-grid 결과를 original PASS로 대체
- spatial 실패로 qualified semi-discrete endpoint 전체를 미검증으로 되돌리기

### 현재 소스 접점

- crates/rodas5p-integrators/tests/mol_cartesian_contracts.rs
- crates/rodas5p-integrators/tests/mol_sphere_contracts.rs
- crates/rodas5p-integrators/tests/mol_reaction_contracts.rs
- crates/vigilode/src/release_mol.rs
- docs/vigilode_vr6b_final_scoped_review_20261129/TEST_INVENTORY.txt
- docs/vigilode_vr6b_final_scoped_review_20261129/QUALIFICATION_RESULTS.json

### 신규 파일 위치 — proposed

- research/vigilode_v03/N12/ORIGINAL_FAILURES.json
- research/vigilode_v03/N12/ERROR_SEPARATION.md
- research/vigilode_v03/N12/SPATIAL_DIAGNOSTICS.json
- research/vigilode_v03/N12/SCOPE_DECISION.json

### 인터페이스·계산식 — proposed

- 원시험에서는 discretization/truncation, boundary/source/reference, static linear-solve residual, roundoff를 분리한다. 향후 PDE trajectory를 평가할 때에만 Q_continuum-Q_computed=(Q_continuum-Q_semidiscrete_exact)+(Q_semidiscrete_exact-Q_computed)의 시간/공간 분해를 추가한다.
- Proposed diagnostic record SpatialCase { original_test_id, file_blob, grid_sequence, boundary, exact_or_reference_solution, static_reference_control, errors, adjacent_orders, criterion=1.9, result, evidence_ref }.
- Original order report uses the original mesh-ratio convention p_j=log(E_j/E_(j+1))/log(h_j/h_(j+1)) and the original norm; changing either creates a separately named diagnostic.

### 수용 기준

| ID | 통과 또는 명시 판정 기준 | 실제 확인 방법 |
|---|---|---|
| N12-A1 | original 3 failure rows·파일identity·threshold1.9·모든 인접 order 규칙을 원형 보존한다. | 과거 qualification 및 test source와 현재 ledger 직접 비교 |
| N12-A2 | source 변화가 없으면 historical evidence 재사용; 영향 변화가 있으면 관련 original tests를 원 기준으로 재실행한다. | dependency diff와 targeted execution manifest |
| N12-A3 | 수정 성공을 주장할 때 원래 모든 adjacency가 1.9 이상이며 static CG/reference/roundoff 오차가 원 공간 판정을 지배하지 않는 근거가 있다. | 원 grid·BC·forcing·eigen/reference·weights·pole mask를 고정하고 true CG residual 및 roundoff budget과 비교; original test의 실제 pass result |
| N12-A4 | 교정되지 않은 실패는 남은 원인·정확한 범위와 함께 유지하고 차기 continuum claim에서 제외한다. | SCOPE_DECISION에 retained-failure와 downstream capability bit 명시 |
| N12-A5 | 원래 G0 depth·P95·fallback·order·speedup·accepted-step 목표를 별도 항목으로 유지한다. | 원 G0 기준표와 차기 평가 mapping 검토 |

### 실패·복구

| 분류 | 조건 | 반환/수정 |
|---|---|---|
| numerical_analysis | static Helmholtz reference/CG residual 또는 spatial operator의 roundoff가 truncation 비교를 오염시키는 경우 | 원래 grid/BC/forcing/norm을 유지하고 true CG residual·독립 eigen/reference·roundoff bound를 분리한다. 원시험에 temporal-control 조절을 적용하지 않는다. |
| theoretical | 모델·경계·정칙성 조건이 original formal order 가정과 다르다. | 가정과 실제 model 차이를 식으로 기록하고 continuum claim을 해당 domain에서 제외하거나 올바른 model 교정을 수행한다. |
| implementation | stencil/indexing/normalization/source term에 구체적 오류가 있다. | 해당 오류를 좁게 교정하고 original sequence 전부를 재검증한다. |
| runtime_environment | original test를 실행할 도구/의존성이 없다. | 환경 blocker와 exact command를 기록하고 과거 실패 판정은 그대로 유지한다. |
| unresolved | 선언된 diagnostic 범위에서 원인을 확정하지 못했다. | unresolved로 닫고 원래 실패 및 semi-discrete 지원경계를 보존한다; 새 탐색 노드를 생성하지 않는다. |

**Fallback:** C1/C2/C7 historical failures와 original G0 HOLD를 유지하고 차기 지원표를 검증된 semi-discrete endpoint 및 별도 FRG witness domain으로 한정한다.

### 유한 자원·종료 규약

```json
{
  "original_test_families": 3,
  "new_diagnostic_variants_per_family_max": 2,
  "additional_finer_grid_levels_per_family_max": 1,
  "temporal_control_comparisons_per_grid_max": 0,
  "original_grid_sequence": "각 원래 test source의 sequence를 exact input으로 고정; 기존 단계 삭제 금지",
  "runtime_reexecution": "영향을 받는 tests만 실행; identity가 그대로면 기존 evidence 재사용",
  "limit_result": "진단 상한 후 unresolved/retained_failure는 유효한 종료결정이며 criterion 변경 사유가 아니다.",
  "static_solver_reference_controls_per_family_max": 2
}
```

- positive: Produce the declared outputs, real evidence and a scoped disposition; activate only supported capability ports.
- limited_or_negative: Preserve exact failed claim/domain or unresolved obligation and disable the affected optional capability; downstream decision edges continue.
- blocked: Record actual input/environment/access dependency without claiming refutation or Verified capability.
- stop: Stop at this node after the selected scope and finite computation envelope; never append a successor node automatically.
- rollback: Preserve RC2 and prior valid artifacts; revert only this node implementation if it breaks its admitted contract; keep negative evidence.

### 이론 R1–R10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **R1.** 각 original test의 continuum 대상, 경계, norm, mesh-ratio와 기대 order를 정의한다. 산출: ORIGINAL_FAILURES.json
- [ ] **R2.** 과거 failure·fine-grid diagnostic·원 test source를 scope와 identity를 확인해 재사용한다. 산출: REUSED_EVIDENCE.json
- [ ] **R3.** static Helmholtz inverse error와 spatial RHS truncation을 구분하고, 각 norm·forcing·boundary·roundoff 항의 출처를 정렬한다. 산출: ERROR_SEPARATION.md
- [ ] **R4.** pre-asymptotic stencil error, 변경되는 pole-band mask, reference/source quadrature의 후보를 최대 두 개의 독립 진단으로 구성한다. 산출: CONSISTENCY_ANALYSIS.md
- [ ] **R5.** 실제 stencil과 manufactured field의 leading truncation term, CG inverse-error bound 및 격자별 norm/마스크 효과를 유도한다. 산출: DIAGNOSTIC_DESIGN.json
- [ ] **R6.** 독립 검토자가 original test의 대상과 유도식·단위·경계·극한을 대조하여 시간적분 오차의 잘못된 귀속과 반례 확대를 검사한다. 산출: CAUSE_TABLE.md
- [ ] **R7.** 원 raw errors의 adjacent orders를 재계산하고 정확한 eigenmode 또는 high-precision static reference로 원인 후보를 판별한다. 산출: CORRECTION_PREDICTION.md
- [ ] **R8.** 원기준 통과·제한된 진단·미해결을 구별하여 결과를 판정한다. 산출: SPATIAL_DIAGNOSTICS.json
- [ ] **R9.** continuum capability와 semi-discrete capability의 경계를 후속 qualification에 전달한다. 산출: SCOPE_DECISION.json
- [ ] **R10.** 원래 실패를 보존한 채 이 노드를 종료하고 추가 연구는 비활성 아이디어로만 기록한다. 산출: NODE_CLOSEOUT.json

### 코딩 C1–C10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **C1.** original 3 tests와 연산자·reference·qualification 파일의 exact identity를 기록한다. 산출: ORIGINAL_FAILURES.json
- [ ] **C2.** 이번 branch diff가 이 테스트 입력·알고리즘에 영향을 주는지 확인한다. 산출: IMPACT_MAP.json
- [ ] **C3.** 원 grid/BC/norm을 보존하는 static residual·eigenvalue·pole-mask 진단 알고리즘과 roundoff 제어를 설계한다. 산출: DIAGNOSTIC_DESIGN.json
- [ ] **C4.** 원 3 test families와 family당 최대 2개 진단, 최대 1개 추가 finer level의 실행 순서와 비용 한도를 고정한다. 산출: spatial_diagnostic_runner.py
- [ ] **C5.** 확인된 stencil·normalization·reference defect에 대한 최소 수정 또는 독립 static diagnostic runner를 구현한다. 산출: CORRECTION_DIFF.md
- [ ] **C6.** 영향받는 original tests를 unchanged threshold·grid sequence로 실행한다. 산출: ORIGINAL_RETEST_RESULTS.json
- [ ] **C7.** 각 adjacent order와 exact eigen/reference, conservation 및 CG true residual을 비교한다. 원시험에는 temporal refinement를 적용하지 않는다. 산출: SPATIAL_DIAGNOSTICS.json
- [ ] **C8.** 수정된 공간 경로의 roundoff·reference sensitivity·비용 및 영향받은 endpoint 회귀만 측정한다. 산출: DELTA_REGRESSION.json
- [ ] **C9.** 독립 검토자가 원 threshold/grid를 유지했는지와 실패·asymptotic 주장·새 scoped 판정이 분리되었는지 diff와 원자료로 확인한다. 산출: SCOPE_DECISION.json
- [ ] **C10.** 증거·명령·source commit을 고정하고 N13/N14에 원래 판정을 전달한다. 산출: NODE_CLOSEOUT.json

### 실행·검증 명령

상태: `future_only_if_affected`. 기대 판정: Preserve actual exit and original threshold; PASS only after all original relevant assertions pass.

```bash
cargo test --locked -p rodas5p-integrators --profile measurement --test mol_cartesian_contracts -- --nocapture
```

상태: `future_only_if_affected`. 기대 판정: Preserve actual exit and original threshold; PASS only after all original relevant assertions pass.

```bash
cargo test --locked -p rodas5p-integrators --profile measurement --test mol_sphere_contracts -- --nocapture
```

상태: `future_only_if_affected`. 기대 판정: Preserve actual exit and original threshold; PASS only after all original relevant assertions pass.

```bash
cargo test --locked -p rodas5p-integrators --profile measurement --test mol_reaction_contracts -- --nocapture
```

오프라인 실행은 저장소 `tools/cargo-offline.sh --vendor-dir <실제 vendor>`로 위 Cargo arguments를 전달하고 `--locked`를 `--frozen`으로 치환한다. 새로운 test 파일은 이 노드의 C5에서 구현될 예정이며 현재 명령을 실행한 기록이 아니다.

---

## V03-N13 — 동일 달성 오차·출력·실행조건에서 성능과 allocation 검증

**목표:** 새 FRG policy와 내부 최적화의 정확도·work·allocation·wall time을 matched achieved-error 조건에서 측정하고, 기존 diagnostic-only timing을 실측 근거가 있는 제한된 성능 claim으로 승격할지 판정한다.

**계획 상태:** `planned` · 실행/수치 결과: `NOT_RUN` · 결과 판정: 미정.

**원천:** `DAG.json`의 `V03-N13`. 이 문서는 생성된 view다. **실행 기록 경로(제안):** `research/vigilode_v03/N13/`. `H`는 첨부 주 전달서의 절/식이다.

### 선행 입력과 의존성

- N11에서 고정한 12개 pilot problem instances와 채택된 최종 후보 1개 및 rc2 baseline 1개; 후보선택 데이터와 별도 qualification run
- N12 original spatial decision, verified capability matrix, N08/N09 global route의 distinct certificate semantics
- 정확해 또는 독립적으로 정밀화된 reference, 같은 physical goal·component scaling·endpoint/output schedule
- 동일 toolchain·flags·linker·hardware·CPU affinity·threading·warmup 조건과 baseline/current exact source SHA
- 원래 G0: median depth<=8 mandatory(<8 preferred),P95<=6 target,fallback<=10%,order>=4.8,speedup>=1.15,accepted-step ratio<=1.2; 기존 original failure status
- 선택적 external anchors: 기존 repo adapter의 CVODE와 Hairer RADAU5, 각 exact source/toolchain identity를 실행 전에 고정. 최대 2 arms×36 cases=72 correctness/work 비교; 불가하면 external comparison unavailable로 기록.

| producer | port | 진입 조건 |
|---|---|---|
| V03-N11 | candidate_selection | selected candidate or explicit baseline-retained decision |
| V03-N11 | allocation_contract | actual scoped probes or precise missing claim |

**결정만 기다리는 노드:** V03-N12. 선택적 성공을 강요하지 않는다.

### 출력 계약

| port | 의미 |
|---|---|
| matched_accuracy_results | target별 achieved error·reference uncertainty·certificate containment와 unmatched case를 포함한 전체 결과 |
| work_allocation_results | RHS/JVP/Jacobian/setup/reuse/inner iterations/failed·rejected/enclosure/adjoint·transport 및 allocator 수치 |
| performance_decision | 같은 조건의 paired timing과 불확실성, 고정 집계법으로 채택/미채택 판정 |
| qualified_support_matrix | 각 scenario에서 정확도·certificate·allocation·성능 claim을 독립적으로 승인하거나 보류한 지원표 |

### 가정·적용 범위

- 같은 입력 tolerance만으로 같은 achieved error를 주장하지 않는다. 목표 error bound 및 실제 error band를 맞춘 pair만 timing 승격에 사용한다.
- reference의 불확실성은 가장 작은 qualification target의 1% 이하를 확보하거나 그 target을 unqualified로 표시한다.
- external comparator를 쓸 경우 출력개수·problem convention·derivative 공급·toolchain 조건을 동등하게 맞춘다. 맞추지 못한 비교는 별도 diagnostic에 남긴다.
- wall-time 비교는 수학적 certification과 별개다. certified containment, solver endpoint error, work reduction, speedup을 다른 열로 둔다.
- Adaptive tolerance sweep의 기울기는 method order가 아니다. Original fixed-h order evidence는 동일 source/전제에서 재사용하며 영향 변경 시 기존 원 order test만 실행한다. 근거가 없으면 temporal_order=NOT_REQUALIFIED다.

### 범위 밖 목표

- post-hoc workload/tolerance cherry-picking
- 서로 다른 compiler의 과거 timing을 새 speedup 증거로 재사용
- 공간 실패가 남은 상태에서 unrestricted production 선언
- 실패·timeout 결과를 분모에서 제거
- 검증한 zero-allocation 구간 밖의 setup 비용 숨기기

### 현재 소스 접점

- crates/vigilode/src/release_endpoint.rs
- crates/vigilode/src/release_mol.rs
- crates/rodas5p-integrators/src/integrate.rs
- crates/rodas5p-integrators/src/sequential.rs
- crates/rodas5p-integrators/src/adaptive.rs
- crates/rodas5p-core/src/residual_gain.rs
- docs/vigilode_vr6b_final_scoped_review_20261129/QUALIFICATION_RESULTS.json
- docs/vigilode_vr6b_final_scoped_review_20261129/TEST_INVENTORY.txt

### 신규 파일 위치 — proposed

- research/vigilode_v03/N13/QUALIFICATION_MATRIX.json
- research/vigilode_v03/N13/MATCHED_ERRORS.json
- research/vigilode_v03/N13/WORK_AND_ALLOCATIONS.json
- research/vigilode_v03/N13/TIMING_RAW.json
- research/vigilode_v03/N13/PERFORMANCE_DECISION.json
- research/vigilode_v03/N13/SUPPORT_MATRIX.json
- research/vigilode_v03/N13/run_qualification.py
- research/vigilode_v03/N13/analyze_qualification.py

### 인터페이스·계산식 — proposed

- Proposed benchmark record RunKey { problem_hash, goal_hash, reference_hash, output_schedule_hash, source_sha, toolchain, flags, hardware, solver_arm, calibrated_tolerance, repetition }.
- For each case and error target delta∈{1e-4,1e-6,1e-8}, select at most one baseline/current pair with E_old<=delta, E_new<=delta and 0.8<=E_new/E_old<=1.25; reference-floor cases use a declared common floor and are labeled separately.
- Proposed qualification report separates status {matched, unmatched, failed, timeout, reference_unresolved}; all cases remain in the denominator and failed cases have no fabricated timing.
- Performance primary statistic: per-case median paired speedup, then median across the frozen matched case set. Report paired-bootstrap 95% interval using 10000 resamples with a fixed seed. Claim speedup>=1.15 only when the lower confidence bound meets1.15 and the declared required qualification cases all satisfy their correctness contracts.
- 36개 전체 matrix에 관한 aggregate speedup claim에는 36개 모두 matched-and-correct가 필요하다. 일부만 맞으면 그 명명된 subset 또는 개별 case의 결과만 보고하며 전체 승격을 주장하지 않는다.

### 수용 기준

| ID | 통과 또는 명시 판정 기준 | 실제 확인 방법 |
|---|---|---|
| N13-A1 | 동일 문제·goal·출력·derivative 공급·컴파일·하드웨어 조건을 hash와 환경기록으로 확인한다. | run-key identity 검사 및 baseline/current build manifests |
| N13-A2 | 각 paired case가 같은 error target와0.8–1.25 achieved-error ratio를 만족하며 reference uncertainty가 target의1% 이하이다. | 고정7개 tolerance calibration grid와 독립 reference uncertainty 계산; unmatched 전부 보고 |
| N13-A3 | 12 instances×3 error targets의36개 required qualification cases를 전부 보고하고 실패·unmatched를 숨기지 않는다. | QUALIFICATION_MATRIX의전체분모와 result inventory 대조 |
| N13-A4 | selected attempt hot loop의 allocation0이 성공·거부·failure·fallback 경로에서 유지되고 setup/public output allocation은 별도 계수한다. | N11 allocator probe를 최종 selected kernel identity에서 delta 재검증 |
| N13-A5 | 성능 승격은30개 paired repetitions과 고정 집계법에서 speedup lower95% bound>=1.15일 때만 허용한다. | baseline/current 실행순서를 번갈아 배치; paired bootstrap seed·원 timing 보존; microbenchmark별 claim 분리 |
| N13-A6 | 원래 G0 조건의 측정값을 각기 기록하되 original G0 전체가 충족되지 않으면 global G0 PASS를 선언하지 않는다. | median depth<=8 mandatory, <8 preferred; P95<=6target; fallback<=10%; temporal order>=4.8; speedup>=1.15; accepted-step ratio<=1.2와 original spatial 결과 합성 Temporal order는 별도 original fixed-h 근거를 source identity로 재사용/targeted 검증한다. 본 adaptive tolerance matrix만으로 order를 계산하지 않는다. |
| N13-A7 | 새 certificate는 선언된 reference/domain의 containment를 만족하며 estimated·unavailable 결과를 certified 성공으로 세지 않는다. | 독립정확해/정밀reference와 witness status의 분리검사 |
| N13-A8 | 외부 anchor 결과는 고정 native pair의 1.15 판정과 별도 표로 보고한다. 독립 reference로 사용하려면 실제 uncertainty와 agreement를 먼저 확인한다. | 최대 72 external runs, 같은 output/derivative permission, 원자료·환경·failure denominator 보존; 불가한 anchor는 unavailable |

### 실패·복구

| 분류 | 조건 | 반환/수정 |
|---|---|---|
| numerical_analysis | 두 solver의 achieved error가 지정 band에서 맞지 않거나 reference error가 크다. | unmatched/reference_unresolved로 표시하고 timing claim에 사용하지 않는다; 지원된 정확도 결과는 보존한다. |
| performance | speedup lower bound가1.15 미만이거나 accepted-step ratio가1.2 초과다. | 해당 performance promotion을 보류하고 정확도/certificate 기능의 유용성은 별도 판정한다. |
| implementation | RHS/JVP·rejected work·allocation 계수가 어긋난다. | 계측/작업receipt 오류를 구분해 해당 비교를 invalid로 기록하고 변경된 경계만 교정한다. |
| runtime_environment | toolchain/flags/CPU contention 조건이 달라 paired comparison이 성립하지 않는다. | 그 batch를 환경실패로 분류해 동일조건 batch만 다시 얻거나 diagnostic-only로 닫는다. |
| theoretical | certificate center/radius가 exact reference를 포함하지 않는다. | 해당 certificate capability를 차단하고 witness·domain·rounding·중복port 중 실제 원인을 현 노드기록으로 전달한다. |
| scope | original spatial failure가 남아 continuum production범위를 지지하지 못한다. | semi-discrete 지원표를 유지하고 continuum/global G0 release promotion을 보류한다. |

**Fallback:** 정확도·기능 claim은 확보된 범위대로 보존하고 performance/zero-allocation 승격이 실패한 경로는 기존 kernel을 유지하거나 optional로 남긴다. 기존 timing은 diagnostic-only 상태를 유지한다.

### 유한 자원·종료 규약

```json
{
  "instances": 12,
  "error_targets": [
    0.0001,
    1e-06,
    1e-08
  ],
  "required_case_count": 36,
  "selected_solver_arms": 2,
  "tolerance_calibration_grid": [
    0.001,
    0.0001,
    1e-05,
    1e-06,
    1e-07,
    1e-08,
    1e-09
  ],
  "calibration_runs_max": 168,
  "warmup_repetitions_per_case_arm": 3,
  "paired_timing_repetitions": 30,
  "timed_solver_runs_max": 2160,
  "bootstrap_resamples": 10000,
  "bootstrap_seed": 20261130,
  "per_run_attempt_limit": 100000,
  "per_run_timeout_seconds": 30,
  "limit_result": "calibration grid나 시간 상한 밖을 무한 탐색하지 않고 unmatched/timeout으로 보고한다. 새 matrix는 별도 SSOT revision에서만 채택한다.",
  "planned_aggregate_matched_case_count_required": 36,
  "external_anchor_optional_arms_max": 2,
  "external_anchor_runs_max": 72
}
```

- positive: Produce the declared outputs, real evidence and a scoped disposition; activate only supported capability ports.
- limited_or_negative: Preserve exact failed claim/domain or unresolved obligation and disable the affected optional capability; downstream decision edges continue.
- blocked: Record actual input/environment/access dependency without claiming refutation or Verified capability.
- stop: Stop at this node after the selected scope and finite computation envelope; never append a successor node automatically.
- rollback: Preserve RC2 and prior valid artifacts; revert only this node implementation if it breaks its admitted contract; keep negative evidence.

### 이론 R1–R10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **R1.** 비교할 physical goal, achieved-error norm, reference uncertainty와 output schedule를 정의한다. 산출: QUALIFICATION_MATRIX.json
- [ ] **R2.** 기존 rc2·FRG 검증 근거와 timing 환경차이를 분리해 재사용할 항목을 정한다. 산출: BASELINE_EVIDENCE_MAP.json
- [ ] **R3.** 동일 error target와 matched-error band의 기준을 고정하고 reference-floor 처리 규칙을 만든다. 산출: MATCHING_RULE.md
- [ ] **R4.** warm/cold·setup·attempt·output assembly의 비용 분해와 전체 work 합산식을 정의한다. 산출: COST_ACCOUNTING.md
- [ ] **R5.** 36개 case와 paired timing의 집계·uncertainty·실패분모를 실행 전에 고정한다. 산출: STATISTICAL_PLAN.json
- [ ] **R6.** non-normal·stiff·nonlinear case에서 error/certificate·rejection/guard의 의미를 점검한다. 독립 담당자가 원자료·식·반례를 직접 대조한다. 산출: CASE_INTERPRETATION.md
- [ ] **R7.** 기존 G0조건의 mandatory/target/preferred 지위와 새로운 scoped claim의 관계를 명시한다. 산출: G0_SCOPE_MAP.json
- [ ] **R8.** 실제 자료로 accuracy·containment·allocation·speedup을 각각 판정한다. 산출: PERFORMANCE_DECISION.json
- [ ] **R9.** 성공case와 실패case를 포함한 지원표를 N14의 release contract로 전달한다. 산출: SUPPORT_MATRIX.json
- [ ] **R10.** post-hoc 경로 확장 없이 본 campaign의 결론과 남은 불확실성을 닫는다. 산출: NODE_CLOSEOUT.json

### 코딩 C1–C10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **C1.** 기준선·후보·12문제·36target·reference uncertainty·matching 조건과 원 G0의 별도 상태를 고정한다. 산출: QUALIFICATION_MATRIX.json
- [ ] **C2.** 현재 native/external adapters, output schedule, 실제 work/allocator 지점과 이전 qualification inventory를 source로 조사한다. 산출: ADAPTER_SOURCE_MAP.md
- [ ] **C3.** 고정 tolerance calibration, achieved-error pairing, alternating paired timing, seeded bootstrap 및 failed/unmatched 분모 처리 알고리즘을 설계한다. 산출: MEASUREMENT_ALGORITHM.md
- [ ] **C4.** 168 calibration, 최대2160 timed runs, 선택적72 external runs의 manifest와 동일 장비·컴파일 조건, worker 수·timeout·checkpoint를 등록한다. 산출: RUN_MANIFEST.json and frozen matrix
- [ ] **C5.** run_qualification.py와 analyze_qualification.py를 구현하고 각 literal native command/source hash/exit/work/raw timing을 남기는 동일 harness adapters를 연결한다. 산출: run_qualification.py and analyze_qualification.py
- [ ] **C6.** 합성 matched/unmatched/failed/reference-floor 자료와 작은 실제 native smoke에서 harness·분모·집계·계수 구현을 검증한다. 산출: HARNESS_TEST_RESULTS.json
- [ ] **C7.** analytic endpoint와 goal/reference uncertainty 및 certificate containment를 확인한다. Method order는 원 order 근거를 source identity로 재사용하고 영향 변경 때만 원 order test를 실행한다. 산출: ACCURACY_AND_ORDER_EVIDENCE.json
- [ ] **C8.** 동결된 matrix를 실행해 achieved error·전체 work·모든 worker allocation·paired timing 불확실성을 측정하고 scoped performance를 판정한다. 산출: MATCHED_ERRORS.json / WORK_AND_ALLOCATIONS.json / TIMING_RAW.json
- [ ] **C9.** 독립 검토자가 source identities, reference uncertainty, holdout 누출, matching·분모·원자료 및 claimed aggregation을 대조한다. 산출: INDEPENDENT_REVIEW.md
- [ ] **C10.** 실제 명령·환경·원자료와 capability별 지원·보류·미채택 결정을 N14에 전달한다. Unrun 또는 unmatched를 PASS로 바꾸지 않는다. 산출: SUPPORT_MATRIX.json and NODE_CLOSEOUT.json

### 실행·검증 명령

상태: `future_after_harness`. 기대 판정: Runner records every frozen case/arm/limit and literal native command, exit, raw measurements; actual outcomes remain separate.

```bash
python3 research/vigilode_v03/N13/run_qualification.py --matrix research/vigilode_v03/N13/QUALIFICATION_MATRIX.json --output research/vigilode_v03/N13/raw
```

상태: `future_after_campaign`. 기대 판정: 36-case denominator, matching/reference classification and seeded paired analysis; improvement only under preregistered gates.

```bash
python3 research/vigilode_v03/N13/analyze_qualification.py --matrix research/vigilode_v03/N13/QUALIFICATION_MATRIX.json --input research/vigilode_v03/N13/raw
```

오프라인 실행은 저장소 `tools/cargo-offline.sh --vendor-dir <실제 vendor>`로 위 Cargo arguments를 전달하고 `--locked`를 `--frozen`으로 치환한다. 새로운 test 파일은 이 노드의 C5에서 구현될 예정이며 현재 명령을 실행한 기록이 아니다.

---

## V03-N14 — 차기 scoped version 지원표·패키지·게시 결정과 DAG 종료

**목표:** 모든 고정 노드의 결과를 실제 검증된 capability로 합류시켜 차기 version의 지원범위·오프라인 패키지·검증 절차·게시 결정을 완결한다. 현재 요청에서는 이 노드의 계획만 작성한다.

**계획 상태:** `planned` · 실행/수치 결과: `NOT_RUN` · 결과 판정: 미정.

**원천:** `DAG.json`의 `V03-N14`. 이 문서는 생성된 view다. **실행 기록 경로(제안):** `research/vigilode_v03/N14/`. `H`는 첨부 주 전달서의 절/식이다.

### 선행 입력과 의존성

- V03-N01..N13의 terminal decisions, output evidence ports, source commits와 runtime qualification records
- N13 support matrix와 original C1/C2/C7/G0 판정, verified/estimated/unavailable witness별 정확한 domain
- 기존 rc2 offline archive·RELEASE_REVIEW·tag·asset SHA 및 재현 검증 기록; 기존 historical publication markers 설명
- 차기 source snapshot·Cargo.lock·vendored dependencies·toolchain requirements·install/quickstart 명령
- 해당 차기 release에 대한 구체적 게시 권한; 현재 user 요청은 연구개발 계획·SSOT 업로드이며 차기 release 게시 요청은 아님

| producer | port | 진입 조건 |
|---|---|---|
| V03-N13 | qualified_support_matrix | per-capability evidence; may be empty for no-release |

**결정만 기다리는 노드:** V03-N05, V03-N06, V03-N07, V03-N08, V03-N09, V03-N10, V03-N12. 선택적 성공을 강요하지 않는다.

### 출력 계약

| port | 의미 |
|---|---|
| release_scope | 실제 검증된 semantic reference/domain/provider·path를 명시한 차기 scoped 지원표와 known limitations |
| release_candidate | 고정 source·dependency·evidence identity를 가진 오프라인 candidate 및 재현 명령 |
| release_decision | ready 또는 blocked/no-release; 게시가 따로 승인된 경우에만 published-and-verified |
| dag_closeout | 전체14노드 terminal decision·미해결 의무·비활성 아이디어와 다음 자동노드가 없음을 명시한 closeout |

### 가정·적용 범위

- node completed만으로 capability verified가 되지 않는다. 지원표는 실제 required evidence ports를 소비한다.
- rc2 archive/tag/hash는 그대로 보존하며 차기 package는 별도 version과 별도 source/hash를 갖는다.
- 새 scoped 지원범위는 original G0전체의 PASS나 unrestricted production지원과 구별한다.
- 재현 archive의 byte identity와 scientific correctness를 독립 검증한다. 도구/환경이 달라지면 바뀐 의존성만 재검증한다.

### 범위 밖 목표

- 이번 계획 요청에서 v0.3 release 게시
- crates.io 배포 또는 default main 자동 merge
- 과거 rc2 수정/retag
- 미해결 노드 자동 추가
- 검증되지 않은 signature/attestation/CI 성공 표시

### 현재 소스 접점

- docs/vigilode_vr6b_final_scoped_review_20261129/QUALIFICATION_RESULTS.json
- docs/vigilode_vr6b_final_scoped_review_20261129/TEST_INVENTORY.txt
- crates/vigilode/src/release_endpoint.rs
- crates/vigilode/src/release_mol.rs

### 신규 파일 위치 — proposed

- research/vigilode_v03/N14/RELEASE_REVIEW.md
- research/vigilode_v03/N14/SUPPORT_MATRIX.json
- research/vigilode_v03/N14/RELEASE_MANIFEST.json
- research/vigilode_v03/N14/REPRODUCE.md
- research/vigilode_v03/N14/PUBLICATION_RECEIPT.json
- research/vigilode_v03/N14/DAG_CLOSEOUT.json

### 인터페이스·계산식 — proposed

- Proposed release decision function qualify_release(node_decisions, capability_evidence, original_failure_ledger) -> Ready(ScopedMatrix) | Hold(MissingRequiredEvidence).
- Proposed manifest { version, source_commit, source_tree, runtime_contracts, evidence_refs, archive_sha256, dependency_manifest_sha256, toolchain, install_commands, original_failures, publication_state }.
- Publishing is a separate authorized mutation: create draft with exact tag/source, upload immutable assets, read back and hash, publish prerelease with latest=false, reread release/tag/assets. Missing authorization leaves a reviewable ready candidate.

### 수용 기준

| ID | 통과 또는 명시 판정 기준 | 실제 확인 방법 |
|---|---|---|
| N14-A1 | 모든 14개 node의 terminal decision이 있고 지원표의 각 capability에 필수 evidence port가 연결된다. | DAG closure와 producer-port/domain/evidence 검사; optional 실패는 선택적 지원 제외로 반영 |
| N14-A2 | 새 version의 이름·source·tree·lock·vendor·archive hash가 일치하고 rc2 identities는 바뀌지 않는다. | manifest 및 baseline/tag diff 검사 |
| N14-A3 | fresh target + empty CARGO_HOME에서 offline frozen build/quickstart와 선언된 package tests가 실제로 성공한다. | 실행 로그·exit code·환경 manifest; 수치는 실제 결과에서 기입 |
| N14-A4 | 재현 archive를 두 번 생성한 byte identity와 mandatory review/변조 검출을 확인한다. | SHA256 비교와 missing-review/modified-file 3개 negative fixtures; toolchain 미포함 요구 명시 |
| N14-A5 | original spatial failures/G0 HOLD 및 verified/estimated/unavailable 영역이 release 문서에 정확히 반영된다. | support matrix와 원기록 대조; 문서에 의한 PASS 승격 금지 |
| N14-A6 | 게시 권한이 있는 경우에만 remote asset readback·tag·prerelease flag·latest 설정을 검증하고 receipt를 남긴다. | GitHub API/gh readback + download hash; 현재 계획 요청에서는 미실행 |
| N14-A7 | 자동 next node·자동 새 version을 생성하지 않고 DAG를 유한 closeout한다. | node count 14·모든 분기 join·inactive ideas에 실행 권한 없음 확인 |

### 실패·복구

| 분류 | 조건 | 반환/수정 |
|---|---|---|
| input_dependency | 필수 capability evidence가 없거나 node 결론이 아직 미정이다. | 해당 지원범위 또는 candidate를 HOLD로 닫고 missing port를 명시한다. |
| implementation | 패키지에 필수 문서/source/vendor가 누락되거나 offline build가 실패한다. | packaging 오류를 수정해 영향받는 package 검증만 재실행한다. 수치 결과를 가짜로 재생성하지 않는다. |
| runtime_environment | 선언한 toolchain/linker/platform을 확보하지 못한다. | environment blocker로 기록하고 다른 platform 지원 성공을 추정하지 않는다. |
| integrity | 업로드 후 archive/tag/source hash가 expected와 다르다. | 게시 완료를 선언하지 않고 draft 상태에서 원인을 해결한다. 이미 게시됐다면 사실을 기록하고 새 version 교체 정책을 사용한다. |
| authorization | 현재 요청에 차기 release 게시 권한이 없다. | concrete candidate와 게시 절차까지 준비하고 unpublished ready 상태로 종료한다. |
| scope | original G0가 충족되지 않았는데 일반 production 문구가 들어간다. | qualified scoped 문구와 정확한 known failures로 수정한다. |

**Fallback:** 검증된 차기 candidate와 지원표를 ready 또는 HOLD로 보존한다. 실제 게시가 허용되지 않거나 요건을 충족하지 못하면 게시하지 않고 rc2를 사용 가능한 기준선으로 유지한다.

### 유한 자원·종료 규약

```json
{
  "candidate_archive_builds": 2,
  "fresh_offline_builds": 1,
  "package_integrity_negative_fixtures": 3,
  "remote_publication_readback_stages": 2,
  "new_dag_nodes": 0,
  "automatic_next_versions": 0,
  "limit_result": "추가 검증은 관측된 구체적 오류와 변경 의존성에 한정한다. 새 감사 campaign이나 미승인 게시를 자동 시작하지 않는다."
}
```

- positive: Produce the declared outputs, real evidence and a scoped disposition; activate only supported capability ports.
- limited_or_negative: Preserve exact failed claim/domain or unresolved obligation and disable the affected optional capability; downstream decision edges continue.
- blocked: Record actual input/environment/access dependency without claiming refutation or Verified capability.
- stop: Stop at this node after the selected scope and finite computation envelope; never append a successor node automatically.
- rollback: Preserve RC2 and prior valid artifacts; revert only this node implementation if it breaks its admitted contract; keep negative evidence.

### 이론 R1–R10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **R1.** 최종 사용자가 얻는 endpoint·guard·global goal·connection의 정확한 의미와 scope를 정의한다. 산출: RELEASE_REVIEW.md: claims
- [ ] **R2.** 각 claim에 기존 rc2 근거와 새 노드 결과를 identity/domain별로 연결한다. 산출: CAPABILITY_EVIDENCE_MAP.json
- [ ] **R3.** required port와 optional port를 구별하여 지원표의 논리 조건을 구성한다. 산출: SUPPORT_MATRIX.json
- [ ] **R4.** original spatial/G0 미해결이 새 claim에 미치는 범위를 도출한다. 산출: RELEASE_REVIEW.md: limitations
- [ ] **R5.** ExactStageMethod/ExactODEFlow/continuous route와 estimated witness의 사용자 표현을 고정한다. 산출: USER_CONTRACT.md
- [ ] **R6.** 실제 단위·정칙성·provider dimension·toolchain/platform 조건의 경계 사례를 검토한다. 독립 담당자가 원자료·식·반례를 직접 대조한다. 산출: RELEASE_SCOPE_CHECK.json
- [ ] **R7.** 성능·allocation·certificate·재현성 주장을 각각 근거에 맞게 분리한다. 산출: CLAIM_LEDGER.json
- [ ] **R8.** release 가능 범위 또는 HOLD 이유를 고정하고 미해결을 자동 연구 노드로 바꾸지 않는다. 산출: RELEASE_DECISION.json
- [ ] **R9.** 오프라인 사용·실패 보고·rollback 및 새 version 교체 규칙을 전달한다. 산출: REPRODUCE.md
- [ ] **R10.** 14개 노드의 결과를 합류시켜 차기 자동 루프 없이 연구개발 DAG를 닫는다. 산출: DAG_CLOSEOUT.json

### 코딩 C1–C10 소연구 스케치

각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.

- [ ] **C1.** 모든 선행 node의 실제 결정과 required capability evidence를 읽고 차기 지원 영역·원 실패·후보 version을 고정한다. 산출: RELEASE_SCOPE.md
- [ ] **C2.** 기존 RC2 delivery scripts, source/lock/vendor 구조, quickstart/test inventory와 publication receipt 형식을 조사한다. 산출: DELIVERY_SOURCE_MAP.md
- [ ] **C3.** Deterministic source/vendor envelope, exact manifest, typed support matrix와 offline install/verification 알고리즘을 설계한다. 산출: PACKAGING_DESIGN.md
- [ ] **C4.** Archive 두 번 생성, fresh offline build 한 번, 세 integrity negative fixture와 필요한 경우 두 remote readback 단계의 순서·자원을 고정한다. 산출: RUN_MANIFEST.json
- [ ] **C5.** 새 후보의 scope/review/reproduction 문서와 package builder/verifier를 구현하고 현재 지원표·source·toolchain·dependency identities를 결합한다. 산출: package builder/verifier and candidate documentation
- [ ] **C6.** Missing-review·manifest/payload 변조를 거절하는지 검사하고 builder/verifier의 관측된 구현 결함을 수정한다. 산출: INTEGRITY_RESULTS.json
- [ ] **C7.** 패키지 안의 실제 scientific claims가 qualified capability ports 및 원래 실패·reference semantics와 일치하는지 확인한다. 산출: CLAIM_EVIDENCE_MAP.json
- [ ] **C8.** Fresh target/empty Cargo home에서 offline build·quickstart·정확한 test inventory를 실행하고 두 archive의 재현성, 비용·해시를 확인한다. 산출: OFFLINE_AND_REPRODUCTION_RESULTS.json
- [ ] **C9.** 독립 검토자가 실제 source/package identity, 지원표, known failures, offline 실행 증거와 publication 준비 상태를 확인한다. 산출: INDEPENDENT_REVIEW.md
- [ ] **C10.** Ready 또는 no-release 결정과 전체14node closeout을 보존한다. 실제 차기 게시가 별도로 승인된 경우만 draft→asset readback→prerelease publish→final readback을 수행하며 자동 새 cycle은 시작하지 않는다. 산출: RELEASE_DECISION.json / authorized PUBLICATION_RECEIPT.json / DAG_CLOSEOUT.json

### 실행·검증 명령

상태: `future_after_candidate`. 기대 판정: Fresh target and empty Cargo home, actual exit 0; run all newly admitted FRG binaries explicitly in addition to inherited tests.

```bash
bash tools/cargo-offline.sh --vendor-dir "$VIGILODE_CARGO_VENDOR_DIR" test --frozen --profile measurement -p vigilode --test scoped_release_qualification
```

오프라인 실행은 저장소 `tools/cargo-offline.sh --vendor-dir <실제 vendor>`로 위 Cargo arguments를 전달하고 `--locked`를 `--frozen`으로 치환한다. 새로운 test 파일은 이 노드의 C5에서 구현될 예정이며 현재 명령을 실행한 기록이 아니다.
