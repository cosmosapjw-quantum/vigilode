# VigilODE — 현재 차기 버전 SSOT

**활성 계획:** `VIGILODE-V03-FRG-20261130`, version1.0.0, 2026-11-30 Asia/Seoul. 현재 사용자의 연구계획·개발계획·유한 DAG 작성 및 새 SSOT 지정 요청에 따라 활성화한다.

**Canonical branch:** `research/v0.3-frg-plan-20261130`.

**현재 실행:** V03-N09 `completed / qualified_limited`. 다음 실행은 **V03-N10**이다. [N09 연구 결과](research/vigilode_v03/N09/REPORT_KO.md), [실행 상태](research/vigilode_v03/EXECUTION_STATE.json), [게시 근거](research/vigilode_v03/N09/PUBLICATION_RECEIPT.json)를 따른다. N10·N12가 의존성상 ready이며 이번에는 N09만 실행했다. N09는 actual stored scalar quartic와 sealed 2x2 analytic model의 whole-slab continuous residual·moving conformal metric·first-exit·dual goal을 검증했다. 동일 native trajectory에서 N08보다 enclosure가 크게 넓으므로 N08 주경로 유지. 일반 SPD·nonidentity·adaptive·DAE 및 production speedup 미검증. N10은 nonlinear q 및 physical event의 제한적 opt-in adapter를 검증한다.

**시작 문서:** [차기 버전 계획 안내](docs/ssot/vigilode-v0.3-frg-20261130/README.md).

| 목적 | 원천 |
|---|---|
| 과학 목표·유도·범위 | [연구계획서](docs/ssot/vigilode-v0.3-frg-20261130/RESEARCH_PLAN_KO.md) |
| 노드 계약·이론/코딩 각10단계 | [전체 개발계획서](docs/ssot/vigilode-v0.3-frg-20261130/DEVELOPMENT_PLAN_KO.md) |
| 고정14개 node·dependencies·최초 계획 상태 | [DAG.json](docs/ssot/vigilode-v0.3-frg-20261130/DAG.json) |
| 현재 실행 상태·다음 node | [SSOT.json](SSOT.json)의 `execution_state`와 `next_node` |
| 공통 의미·비증식·종료 | [COMMON_CONTRACTS.md](docs/ssot/vigilode-v0.3-frg-20261130/COMMON_CONTRACTS.md) |
| 첨부 이론의 실제 채택 | [ADOPTION_MATRIX.md](docs/ssot/vigilode-v0.3-frg-20261130/ADOPTION_MATRIX.md) |

최초 계획의 진입점은 **V03-N01**이다. 현재 진행 상태는 `SSOT.json`이 지정하는 `research/vigilode_v03/EXECUTION_STATE.json`에서 읽는다. 이 실행 기록이 아직 없을 때만 `NOT_STARTED`와 N01 진입점을 사용한다. 실행 기록은 고정 DAG 위에 노드별 완료 판정·근거 위치·사용 가능한 출력 포트와 다음 ready node를 연결하며, DAG와 280개 계획 스케치는 원래 상태를 유지한다. 사용자가 지정한 기존 노드 또는 R/C 단계의 범위만 수행한다.

실행 기록의 `completed`는 해당 노드의 범위 내 종료이며 모든 capability의 인증을 뜻하지 않는다. 실제 주장과 제한은 각 노드의 `NODE_CLOSEOUT.json` 및 연결된 근거에서 읽는다. 구조 검증기는 파일·포트·의존성의 일관성을 확인하며 solver 정확도·수렴성·성능 판정을 대신하지 않는다.

새 SSOT가 대체하는 것은 차기 버전 연구·개발의 우선순위와 계약이다. Root의 과거 `DAG.json`, switcher-v2 task files, `research/LEDGER.jsonl`, 기존 보고서와 실패 기록은 역사적 근거로 보존한다. Legacy task를 실제 수행할 때 그 task 규약은 유지된다.

Baseline은 게시된 `v0.2.0-scoped-rc2` / `efcad405a62f8cdd6b4ca8afb84e2f3ea296cf76`다. Original C1/C2/C7 spatial FAIL 및 general production HOLD를 보존한다. 이 계획은 default-main merge 또는 새 solver release가 아니다.

Machine pointer는 [SSOT.json](SSOT.json), 계획의 구조 검증 명령은 `python3 tools/validate_vigilode_v03_plan.py`다.
