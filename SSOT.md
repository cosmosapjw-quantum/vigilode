# VigilODE — 현재 차기 버전 SSOT

**활성 계획:** `VIGILODE-V03-FRG-20261130`, version1.0.0, 2026-11-30 Asia/Seoul. 현재 사용자의 연구계획·개발계획·유한 DAG 작성 및 새 SSOT 지정 요청에 따라 활성화한다.

**Canonical branch:** `research/v0.3-frg-plan-20261130`.

**시작 문서:** [차기 버전 계획 안내](docs/ssot/vigilode-v0.3-frg-20261130/README.md).

| 목적 | 원천 |
|---|---|
| 과학 목표·유도·범위 | [연구계획서](docs/ssot/vigilode-v0.3-frg-20261130/RESEARCH_PLAN_KO.md) |
| 노드 계약·이론/코딩 각10단계 | [전체 개발계획서](docs/ssot/vigilode-v0.3-frg-20261130/DEVELOPMENT_PLAN_KO.md) |
| 고정14개 node·dependencies·상태 | [DAG.json](docs/ssot/vigilode-v0.3-frg-20261130/DAG.json) |
| 공통 의미·비증식·종료 | [COMMON_CONTRACTS.md](docs/ssot/vigilode-v0.3-frg-20261130/COMMON_CONTRACTS.md) |
| 첨부 이론의 실제 채택 | [ADOPTION_MATRIX.md](docs/ssot/vigilode-v0.3-frg-20261130/ADOPTION_MATRIX.md) |

현재 상태는 **계획 지정 완료 / 연구노드 실행 미시작**이다. 첫 노드는 **V03-N01**이다. 사용자가 지정한 기존 노드 또는 R/C 단계의 범위만 수행한다.

새 SSOT가 대체하는 것은 차기 버전 연구·개발의 우선순위와 계약이다. Root의 과거 `DAG.json`, switcher-v2 task files, `research/LEDGER.jsonl`, 기존 보고서와 실패 기록은 역사적 근거로 보존한다. Legacy task를 실제 수행할 때 그 task 규약은 유지된다.

Baseline은 게시된 `v0.2.0-scoped-rc2` / `efcad405a62f8cdd6b4ca8afb84e2f3ea296cf76`다. Original C1/C2/C7 spatial FAIL 및 general production HOLD를 보존한다. 이 계획은 default-main merge 또는 새 solver release가 아니다.

Machine pointer는 [SSOT.json](SSOT.json), 계획의 구조 검증 명령은 `python3 tools/validate_vigilode_v03_plan.py`다.
