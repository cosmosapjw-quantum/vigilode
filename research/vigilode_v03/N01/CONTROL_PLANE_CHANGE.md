# N01 execution overlay: bounded control-plane repair

작성 범위: `/root/n01_callbacks`, 2026-11-30 UTC. 이 문서는 control-plane 변경과 그 구조 검증을 기록한다. N01의 실제 계산·Rust 테스트·과학적 종료 판정·최종 promotion은 parent 소유다.

## 발견한 결함과 최소 교정

기존 validator는 활성 SSOT의 `node_execution == NOT_STARTED`, `next_node == V03-N01`을 항상 요구했다. 고정 DAG의 최초 계획 상태를 보존하면서 실제 노드를 종료하면 이 조건 때문에 후속 실행을 기록할 수 없었다. 이를 별도 실행 overlay의 유무에 따른 검사로 바꿨다.

고정 계획 `docs/ssot/vigilode-v0.3-frg-20261130/DAG.json`과 14개 노드의 이론 140개·코딩 140개 스케치는 수정하지 않았다. DAG SHA-256은 `cff708f1a444666b079bef29a661d09006cfec77f58817797432773132ad910a`이며, 변경 전 `PLAN_MANIFEST.json`에 기록된 해시와 일치한다. 기존 graph validation, 음성 graph probes, 원본 ZIP·source identity 검사, manifest 검사와 생성 문서의 `render --check` 의미를 유지했다.

새 실행 원천 경로는 `research/vigilode_v03/EXECUTION_STATE.json`이다. 실행 기록이 없으면 기존 `NOT_STARTED`와 N01 진입점을 허용한다. 기록이 있으면 고정 계획에 대한 참조·실행 상태·산출물 가용성을 검사하고, 그 노드의 실제 과학적 주장은 closeout에서 읽었다고 명시한다. 구조 검사 결과가 solver 정확도·수렴성·성능을 인증하지 않는다.

## 변경 파일과 백업

| 파일 | 변경 |
|---|---|
| `plan_repo/tools/validate_vigilode_v03_plan.py` | `execution_checks` 추가, 고정 N01-only pointer 검사 교체, 구조 검사와 실제 closeout 주장 구분 |
| `plan_repo/SSOT.json` | 고정 `execution_state` 경로 추가; 현재 `NOT_STARTED`/N01 값 유지 |
| `plan_repo/SSOT.md` | frozen 최초 계획과 현재 실행 기록의 권위를 분리 |
| `plan_repo/README.md` | 활성 SSOT 설명을 현재 실행 기록을 읽도록 수정 |
| `plan_repo/docs/ssot/vigilode-v0.3-frg-20261130/README.md` | 최초 NOT_RUN 기록, 후속 closeout, 다음 ready node 읽는 위치를 명시 |
| `n01_work/EXECUTION_STATE_DRAFT.json` | parent가 검토·검증 후 설치할 실행 overlay 초안; `status: DRAFT` |

처음 다섯 파일의 변경 전 bytes를 `n01_work/control_plane_before/`에 경로를 보존해 복사했다. 동 디렉터리의 `MANIFEST.json`은 각 SHA-256·크기와 base commit `6e4d94d1d5d004fb4707bcf715997e7305cf3a3b`를 기록한다. 다섯 백업의 bytes/size를 manifest와 재대조했다. `PLAN_MANIFEST.json`은 수정하지 않았다.

실제 실행 overlay는 이 작업에서 설치하지 않았다. root SSOT는 아직 `node_execution: NOT_STARTED`, `next_node: V03-N01`이다. 따라서 초안의 N01 완료 제안이 현재 SSOT 완료 주장으로 승격되지 않는다.

## 설치된 overlay의 검사 계약

1. 명시된 경로, schema `1.0.0`, `status: ACTIVE`, plan ID/version, canonical branch와 frozen DAG의 실제 bytes 해시가 일치해야 한다. `DRAFT`는 거절한다.
2. 노드는 정확히 순서대로 V03-N01부터 V03-N14까지여야 한다. 허용된 상태·outcome만 사용한다. completed는 모든 선언된 출력 포트의 disposition을 포함한다.
3. 포트 이름은 frozen DAG의 선언과 일치하고 `owner`는 해당 노드다. available/unavailable과 근거 분류가 필요하다. 연결 파일은 실제로 존재하며 해당 노드의 `research/vigilode_v03/Nxx/` 경계를 벗어나지 않는다. 선택적으로 제공된 artifact SHA-256도 대조한다. unavailable 포트는 부재/제약을 설명하는 실제 기록 파일을 가리킬 수 있다.
4. completed/blocked에는 실제 JSON closeout이 필요하다. closeout의 `node_id` 또는 `node`, `execution_state`, `outcome`은 overlay와 일치해야 한다.
5. ready/running/completed 노드의 required data producer는 completed이며 지정 포트가 available이어야 한다. decision dependency는 completed 또는 blocked여야 한다. 소비자의 과학적 admission 조건 자체는 구조 검사 밖이며 해당 노드가 실제 근거로 검사한다.
6. `ready_nodes`는 개별 노드 상태와 일치하고 root SSOT와 overlay의 `node_execution`/`next_node`가 일치해야 한다. next node는 ready여야 하며 ready 노드가 있는데 next를 null로 둘 수 없다.

반환된 `closeout_claims`의 해석은 **“Claim read from node closeout; not established by this structural check.”**이다. `rust_solver_tests_this_task`는 `NOT_RUN_BY_THIS_VALIDATOR`다. 검사하는 것은 현재 계획 구조·입력 identity·실행 참조 일관성이다.

## N01 초안과 실제 의존성

N01은 `completed`, `outcome: qualified_limited`, `closeout_status: closed_scoped`로 제안했다. 이는 COMMON_CONTRACTS의 유한 종료 상태를 사용하며 과학적 무제한 승인과 구분한다. N02와 N12는 ready, 나머지는 planned이며 next node는 N02다.

| 소비 노드 | frozen DAG에서 확인한 필요 포트 |
|---|---|
| V03-N02 | N01의 `representation_bridge`, `callback_work_contract` |
| V03-N12 | N01의 `source_bridge` |

| N01 출력 포트 | 초안 artifact 경로 |
|---|---|
| `source_bridge` | `research/vigilode_v03/N01/SOURCE_BRIDGE.json` |
| `representation_bridge` | `research/vigilode_v03/N01/REPRESENTATION_BRIDGE.md` |
| `callback_work_contract` | `research/vigilode_v03/N01/CALLBACK_WORK_CONTRACT.json` |
| `minimal_integration_scope` | `research/vigilode_v03/N01/SEMANTIC_SCOPE.json` |

최종 포트 경로는 parent가 실제 N01 payload와 대조한다. parent는 `SEMANTIC_SCOPE.json` 생성과 이 포트 경로의 일치를 확인했다. closeout 경로는 `research/vigilode_v03/N01/NODE_CLOSEOUT.json`이다.

## 실제로 수행한 제한 검증

증거 상태는 **implementation-verified, control-plane 구조 범위 한정**이다. 임시 fixture는 가상 N01 record를 만들어 validator 분기만 검사했으며 실제 N01 연구 결과로 사용하지 않는다. fixture 디렉터리는 실행 종료 후 삭제했다. Rust/solver 테스트는 이 child에서 실행하지 않았다.

| 검사 | 관측 결과 |
|---|---|
| frozen `graph_checks` | 고정14개 node 구조 검사 통과 |
| 실제 payload의 overlay 없는 legacy 분기 | NOT_STARTED/N01 허용 |
| 임시 valid ACTIVE overlay | N02/N12 ready, N01 closeout claim 참조 반환 |
| DRAFT를 활성 원천으로 설치한 임시 fixture | 거절: active supported schema 아님 |
| N15 추가 | 거절: fixed14 IDs 위반 |
| N01 포트 owner 변조 | 거절: wrong port owner |
| N02 미완료 상태에서 N03 ready | 거절: required producer N02 미완료 |
| root SSOT next node 불일치 | 거절: SSOT/실행 record 불일치 |
| next node를 planned인 N03로 변경 | 거절: next node not ready |
| 필요한 artifact 파일 삭제 | 거절: execution artifact absent |
| `python plan_repo/tools/render_vigilode_v03_plan.py --check` | exit 0, `mismatched_or_updated: []` |
| backup와 frozen DAG identity 재확인 | 백업5개 모두 일치, DAG 기존 manifest 일치, 14 nodes/280 sketches 보존 |
| 실제 overlay/pointer 상태 확인 | overlay 없음, root SSOT는 아직 NOT_STARTED/N01 |

새 분기에 대해 두 positive 사례와 일곱 negative 사례를 한 번의 제한 검증에서 실행했다. 기존 전체 scientific campaign은 반복하지 않았다. 위 결과는 실제 도구 stdout에서 이 표로 옮겨 보존했으며 별도 raw JSON log 파일을 생성하지 않았다. `main()` 전체 validator의 최종 통과는 **아직 판정하지 않았다**. 수정된 파일의 `PLAN_MANIFEST.json` 갱신과 실제 N01 artifact 설치를 parent가 마친 뒤 최종 검사를 수행해야 한다.

## Parent의 구체적인 promotion 절차

1. 실제 N01 계산·대상 Rust characterization·검토 결과로 payload와 closeout을 작성한다. C10 publication 전에는 parent의 의도대로 `research_complete_publication_pending`을 보존한다. 네 포트 artifact는 owner 경로에 두고 초안 경로와 일치시킨다. 주장별 근거·제한과 원래 공간 FAIL/production HOLD를 보존한다.
2. 첫 payload commit에서는 overlay를 설치하지 않고 root SSOT의 NOT_STARTED/N01을 유지한다. parent가 현재 변경에 맞게 `PLAN_MANIFEST.json`을 갱신한 뒤 실제 repository에서 `python3 tools/validate_vigilode_v03_plan.py --require-repo`를 실행한다. payload commit/push/readback은 parent가 수행한다.
3. 실제 C10 publication receipt가 확보된 후에만 N01을 완료로 기록한다. 최종 closeout의 최소 JSON 키는 `node_id` 또는 `node` 값이 `V03-N01`, `execution_state: completed`, `outcome: qualified_limited`이다. 초안의 `status`를 ACTIVE로 바꿔 지정 execution path에 설치한다. 같은 docs-only 변경에서 root SSOT를 `node_execution: RECORDED`, `next_node: V03-N02`로 갱신한다.
4. 두 번째 변경에 맞춰 `PLAN_MANIFEST.json`을 parent가 갱신하고 실제 overlay가 존재하는 상태에서 같은 full validator를 실행한다. frozen DAG와 generated node/sketch views를 재작성하지 않는다.
5. 최종 C10/receipt/overlay/pointer 변경의 commit/push/readback을 parent가 마무리한다. 두 구조 검사 결과 모두 구조·source identity·참조 검증이며 N01 solver 결과는 실제 closeout/로그의 주장으로 표시한다.

이 작업은 N02 연구 실행이나 새 DAG 노드 생성·새 광범위 테스트를 포함하지 않는다.

## skill_context_used

직접 범위: parent가 제공한 PhysicsMath1.3 R2/R9 및 C2/C7의 기존 근거 재사용·실제 자료형/호출 경계 추적·변경된 경계의 최소 검증. `n01_work/POLICY_INTEGRATION.md`의 제한된 repair episode, typed identity, 최소 falsifying test, 실제 progress와 scientific claim 구분을 적용했다. 별도 재귀 심사·새 연구 루프를 생성하지 않았다.
