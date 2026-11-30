#!/usr/bin/env python3
"""Render deterministic views of the frozen VigilODE v0.3 DAG; --check is read-only."""
from pathlib import Path
import argparse,json,sys
parser=argparse.ArgumentParser()
parser.add_argument('--check',action='store_true')
args=parser.parse_args()
ROOT=Path(__file__).resolve().parents[1]
P=ROOT/'docs/ssot/vigilode-v0.3-frg-20261130'
dag=json.loads((P/'DAG.json').read_text())
nodes=dag['nodes']
owners={k:int(v[-2:]) for k,v in dag['handoff_contract_owners'].items()}
changed=[]
def write(path,content):
    if not path.exists() or path.read_text()!=content:
        changed.append(str(path.relative_to(ROOT)))
        if not args.check:
            path.parent.mkdir(parents=True,exist_ok=True)
            path.write_text(content)
names=['source·표현 접합','attempt·witness','stage·readout','실제 guard','signed dual','P/U 연결','finite closure','discrete goal','whole-slab goal','비선형·event','inner forcing','공간 수렴','비용·자격','패키지·종료']
mmd=['flowchart TD']
for i,n in enumerate(nodes,1):mmd.append(f'  N{i:02d}["N{i:02d} {names[i-1]}"]')
for i,n in enumerate(nodes,1):
    required=sorted({x['node'] for x in n['required_inputs']})
    for a in required:mmd.append(f'  {a[-3:]} --> N{i:02d}')
    for a in n['decision_dependencies']:mmd.append(f'  {a[-3:]} -.-> N{i:02d}')
write(P/'DAG.mmd', '\n'.join(mmd)+'\n')

def esc(s):return str(s).replace('|','\\|').replace('\n',' ')
def bullets(items):return '\n'.join('- '+str(x) for x in items)
def render_node(n):
    text=[f'# {n["id"]} — {n["title"]}', '',f'**목표:** {n["objective"]}', '',f'**계획 상태:** `{n["execution_state"]}` · 실행/수치 결과: `NOT_RUN` · 결과 판정: 미정.', '',f'**원천:** `DAG.json`의 `{n["id"]}`. 이 문서는 생성된 view다. **실행 기록 경로(제안):** `{n["record_directory"]}/`. `H`는 첨부 주 전달서의 절/식이다.', '', '## 선행 입력과 의존성','']
    text.append(bullets(n['inputs']))
    text+=['','| producer | port | 진입 조건 |','|---|---|---|']
    for d in n['required_inputs']:text.append(f'| {d["node"]} | {d["port"]} | {esc(d["admission"])} |')
    if not n['required_inputs']:text.append('| 없음 | 없음 | 기준 입력에서 시작 |')
    text+=['','**결정만 기다리는 노드:** '+(', '.join(n['decision_dependencies']) or '없음')+'. 선택적 성공을 강요하지 않는다.','','## 출력 계약','','| port | 의미 |','|---|---|']
    for x in n['outputs']:text.append(f'| {x["port"]} | {esc(x["description"])} |')
    for title,key in [('가정·적용 범위','assumptions'),('범위 밖 목표','non_goals'),('현재 소스 접점','source_paths'),('신규 파일 위치 — proposed','proposed_paths'),('인터페이스·계산식 — proposed','interfaces')]:
        text+=['','## '+title,'',bullets(n[key])]
    text+=['','## 수용 기준','','| ID | 통과 또는 명시 판정 기준 | 실제 확인 방법 |','|---|---|---|']
    for a in n['acceptance']:text.append(f'| {a["id"]} | {esc(a["criterion"])} | {esc(a["method"])} |')
    text+=['','## 실패·복구','','| 분류 | 조건 | 반환/수정 |','|---|---|---|']
    for a in n['failure_modes']:text.append(f'| {esc(a["class"])} | {esc(a["condition"])} | {esc(a["response"])} |')
    text+=['','**Fallback:** '+n['fallback'],'','## 유한 자원·종료 규약','','```json',json.dumps(n['resource_limits'],ensure_ascii=False,indent=2),'```','']
    text+=bullets([f'{k}: {v}' for k,v in n['completion_contract'].items()]).splitlines()
    for title,key,prefix in [('이론 R1–R10 소연구 스케치','theory_sketch','R'),('코딩 C1–C10 소연구 스케치','coding_sketch','C')]:
        text+=['','## '+title,'','각 항목은 향후 수행할 작업이며 현재 완료 체크가 아니다.','']
        for a in n[key]:text +=[f'- [ ] **{a["id"]}.** {a["action"]} 산출: {a["artifact"]}']
    text+=['','## 실행·검증 명령','']
    for v in n['verification_commands']:text +=[f'상태: `{v["phase"]}`. 기대 판정: {v["expected"]}','','```bash',v['command'],'```','']
    text+=['오프라인 실행은 저장소 `tools/cargo-offline.sh --vendor-dir <실제 vendor>`로 위 Cargo arguments를 전달하고 `--locked`를 `--frozen`으로 치환한다. 새로운 test 파일은 이 노드의 C5에서 구현될 예정이며 현재 명령을 실행한 기록이 아니다.','']
    return '\n'.join(text)
for n in nodes:write(P/n['node_contract_file'], render_node(n))

header='''# VigilODE v0.3 FRG Implementation Plan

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
'''+ '\n'.join(mmd)+ '\n```\n\n## 노드 목록\n\n| ID | 목표 | 선행 노드 | 계획 상태 |\n|---|---|---|---|\n'
for n in nodes:header+=f'| [{n["id"]}]({n["node_contract_file"]}) | {esc(n["title"])} | {", ".join(n["depends_on"]) or "없음"} | {n["execution_state"]} |\n'
parts=[]
for n in nodes:
    body=render_node(n)
    # Each embedded node has its own H2, and internal headings become H3.
    lines=body.splitlines()
    lines=[('#'+x if j==0 or x.startswith('## ') else x) for j,x in enumerate(lines)]
    parts.append('\n'.join(lines))
write(P/'DEVELOPMENT_PLAN_KO.md', header+'\n---\n\n'+'\n\n---\n\n'.join(parts)+'\n')

adopt=['# 첨부 FRG 연구 채택 대응표','','첨부 원문과 bytes는 inputs/FRG_HANDOFF.zip 및 추출본에 보존한다. 아래 계약은 계획상의 owner이며 구현 성공 선언이 아니다.','','| 첨부 계약 | owner | 직접 사용할 내용 |','|---|---|---|']
desc={'attempt_context':'target/epoch/tableau/metric와 true residual discrepancy','stage_enclosure':'V1 삼각 radius와 main/embedded/dense 분리','adaptive_guard':'endpoint scale 변화, zero scale, full history·predicate','signed_output':'V2 signed center와 nonlinear/dual/evaluation 반경','typed_connection':'V5 P/U, mass pencil, off-image 및 readout defect','algebraic_reduction':'V6 fixed-family row closure, localization·denominator·gain','discrete_global_goal':'V3 reference enum, τ, tangent/tube, unique defect ports','continuous_global_goal':'V4 whole-slab residual/jump, metric, first-exit','nonlinear_or_event_adapter':'nonlinear finite-step defect, curvature, transverse physical event'}
for k,v in owners.items():adopt.append(f'| `{k}` | V03-N{v:02d} | {desc[k]} |')
adopt+=['','## 수학적 결과와 실제 소비자','','| 첨부 | 실제 기존 source | 계획 접점 |','|---|---|---|','| K-stage/잔차 V1/V2 | integrators/sequential.rs → finish_step → integrate.rs | N01–N05 |','| gain/metric | core/residual_gain.rs, norms.rs | N02–N06 |','| full adaptive state | integrators/adaptive.rs, coupled/switching.rs | N04/N11 |','| original-space 연결 | coupled/residual_first.rs, core/invariant_module.rs | N06/N07 |','| all-shift closure | integrators/polynomial_resolvent.rs | N07/N11 |','| signed/representation defects | core/laguerre_adjoint.rs, transform_bound.rs | N05/N08 |','| validated 2×2 slab | core/nonnormal_observers.rs | N09 |','| 오류예산 식52 | current inner forcing heuristic | N11 |','','## 첨부를 실제로 활용한 이번 준비','','- 원본 ZIP SHA 및 내부54개 manifest 항목 확인.','- 원 연구 9339224와 RC2 efcad405의 관련 수치13개파일 byte identity 확인.','- exact fixture31+22+114=167 assertions 재현; 원기록 미수정.','- typed mass-pencil와 guard scalar identity의 별도 Wolfram exact 확인.','- 원문 V1–V6,9계약과 현재 source mapping을 각 node의 입력·수용·실패·R/C10에 반영.','- 이 준비는 node 실행 또는 새 solver qualification 결과로 표시하지 않는다.','']
write(P/'ADOPTION_MATRIX.md', '\n'.join(adopt))


print(json.dumps({'mode':'check' if args.check else 'render','mismatched_or_updated':changed},ensure_ascii=False))
if args.check and changed:sys.exit(1)
