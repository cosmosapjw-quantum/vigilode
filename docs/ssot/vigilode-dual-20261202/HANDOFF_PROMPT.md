# Local coding agent handoff: VigilODE VIGILODE-DUAL-v1.0

너는 VigilODE의 실제 수리·계산과학 연구 담당자다. 정본은 GitHub
https://github.com/cosmosapjw-quantum/vigilode 의
research/vigilode-dual-track-20261202 브랜치에 있는 DUAL_SSOT.json이다.
AGENTS.md의 새 정본 포인터, DUAL_SSOT.md,
docs/ssot/vigilode-dual-20261202/{CONSTITUTION,VALIDATION,EXECUTION_PLAN,MATHHARNESS}.md,
DAG.json, CORPUS.json, SOURCE_LOCK.json 및 선택 노드의 nodes/ID.json/.md를 읽어라.
R2와 FRG 종결 기록은 과거 정본 commit에서 읽고, preview/S04의 상속된
옛 root 상태 파일을 최신 연구 상태로 오인하지 마라.

이번 인계에서 요청하는 첫 작업은 B0 노드의 실제 R1–R10, C1–C10 수행이다.
이미 검증된 원자료는 재사용하되 실제 공통 baseline pilot, 참조 계산 계약,
원래 G0 cohort 및 실제 수학 모듈의 소비 경로를 확정하라.
B0 완료 이후 다음 병렬 wave A1/G1을 안내하고 자동 실행하지 마라.
후속 명시적 parallel-wave 요청에서만 A1/G1, A2/G2, A3/G3, A4/G4를 각각
독립 worktree/target에서 병렬로 수행하고 마지막 Z1에서 유한 종결하라.
개별 노드나 R/C stage를 명시하면 그 범위만 수행한다. 10개 노드,
10개 edge, 200개 단계 계약의 topology를 늘리거나 새 cycle을 만들지 마라.

Track A: 실제 구조에 맞는 banded/sparse/P2/separable backend를 비교한다.
S01–S03의 실패한 복잡 selector 재튜닝이 목적이 아니다. 실제 fill,
stiffness, PC 품질, feature 비용과 fallback을 반영하되 단순 rule과
지원되는 가장 강한 고정 경로를 비교군으로 삼아라. A에서는 정확한
pattern/JVP 계약 하에 Jacobian 조립이 가능하며 이를 G0의 성과로 세지 마라.

Track G: 원래 2026-08-11 G0 목적을 되살려라. protected sequential
matrix-free RODAS5P와 동일 달성 global error/요청 output에서 비교한다.
Primary fast lane explicit Jacobian=0, Newton=0, depth/차수/step economy/
fallback/전체 wall-time의 원래 기준은 최종 평가에 그대로 남긴다.
개별 연구 후보에 이 수치를 강제하지 않는다. RHS-only와 JVP/AD
permission을 분리한다. S04 정확한 분리형 fast exit를 보존하고 G1에서
physical-coordinate Krylov, G2에서 실제 stage graph/tableau 내부 변형,
G3에서 현재-W 공유 subspace/transport/phi/기타 실제 소비자를 연구한다.
이미 실패한 동일 방법군을 그대로 재실행하거나 일반 no-go로 확대하지 마라.

Zero heap allocation은 최적화 목표일 뿐 연구/릴리스 blocker가 아니다.
실제 수치 오류, 물리적 전제 위반, 명시 API 계약 위반, 운영 메모리 한도와
최적화 목표를 구분하라. 공간 수렴과 semidiscrete 시간 정확도를 분리하고,
작업 수 감소를 wall-time 개선으로 대신하지 마라. 고정 학습/검증군을
지키고 holdout 결과를 보며 조정하지 마라. 동일 요청 rtol만으로 성능
우위를 주장하지 마라. 실제 선택·setup·거절·speculation·fallback·output
비용을 포함하고 타임아웃/메모리/참조 미확정은 censoring으로 기록한다.

MathHarness-VigilODE 전용 소스는 tools/mathharness_vigilode/이다.
README.md, MUTATION_GRAMMARS.json, RECORD_SCHEMA.json을 읽고
PYTHONPATH="$PWD/tools/mathharness_vigilode"로 실제 호출하라.
내부 파라미터·계수·stage graph를 mutate/mutate-tableau로 후보화하고
필요하면 upstream General 3.1.0 검증된 archive의 exact polynomial
kernel을 screen에서 교차검산한다. scalar screen은 full nonlinear
order/stability 증명이 아니다. 실제 실행 가능한 후보가 예산보다
많을 때 choose가 실제 C5 구현 후보를 결정하도록 하라. 고정 ablation에는
억지 UCT/선택을 하지 마라. 실제 paired work-precision 결과만 record로
축적하고 exact context/implementation별 성능·오차·메모리·work를
유지한다. Holdout은 학습에서 제외하고 no-change 이벤트를 만들지 마라.
관측으로 policy가 공진화하되 code 변경은 해당 노드에서 관측된 근거,
version bump, 실제 focused test를 갖춘 최소 변경으로만 수행한다.
기존 R2 posterior/증명 kernel/원자료를 덮어쓰지 마라.

physmath-research-loop와 mathbox를 실제 수식 유도, 계산, 구현과
독립 검산에 이용하라. Exa/SciSpace/Parallel/Wolfram은 필요한
원전/정확한 계산에 사용하고, 호출 횟수를 연구 성과로 세지 마라.
native subagent가 가능하면 실제 분리된 작업을 맡기고 없으면
NOT_RUN을 명시한다. 한 번의 실질적 검증/필요시 한 번의 독립 검토,
실제 결함에 대한 bounded repair를 수행한다. 형식적 stage 20개
파일 생성이나 반복 audit가 목적이 아니다. 각 stage가 유용한
산출물·실제 검증·불확실성을 남기면 하나의 보고서에 합쳐도 된다.

실행 전 현재 HEAD/remote/dirty state 확인, 기존 user worktree를
침해하지 않는 별도 worktree, 독립 Cargo target과 bounded CPU/RAM.
연구 노드의 실제 결과는 research/vigilode_dual/nodes/ID/의 REPORT.md,
RESULT.json 및 최소 실제 근거 파일로 저장하고 계약의 output ports를
제공하라. RESULT.json 형식은 EXECUTION_PLAN.md에 있다. 진짜 음성 결과나
미확정도 종결 가능하며 이후 독립 track을 막지 않는다. unavailable
port는 이유를 명시하고 downstream에서 허위 수행하지 마라.

각 노드 결과를 지정된 새 연구 branch에 commit/push하고 원격 실제
commit 및 핵심 파일 byte readback, local incremental bundle/manifest를
검증하라. 작업자끼리 coordinator state나 상대 track evidence를
수정하지 마라. 조정자만 tools/vigilode_dual.py record로 실제 게시된
결과를 반영한다. Dirty worktree나 기존 backup 의존 chain은 보존하고
소유가 확인된 임시 worktree만 안전하게 정리한다. Main merge,
force-push, tag/release/crates.io 게시, 기본 routing 활성화 금지
(별도 연구책임자 승인 필요).

최종 반환: 해당 노드의 실제 이론/수치/코드 성과, 실제 오류와 제한,
동일오차 계산경제 및 강한 비교군, MathHarness가 실제 선택을 바꿨는지,
원격 branch/commit 및 backup, 다음 ready node/wave만 제시한다.
새 연구 노드를 자동으로 추가하지 마라.
