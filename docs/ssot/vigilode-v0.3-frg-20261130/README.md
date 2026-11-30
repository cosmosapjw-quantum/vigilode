# VigilODE v0.3 FRG — 활성 연구·개발계획

**Plan1.0.0 · 2026-11-30 Asia/Seoul · 고정14개 node · 이론140 + 코딩140개 소연구 스케치.**

현재 사용자의 요청에 따라 차기 버전의 새 SSOT로 지정했다. 기준선은 게시된 `v0.2.0-scoped-rc2`이며, 새 노드는 아직 실행하지 않았다. Canonical branch는 `research/v0.3-frg-plan-20261130`이다.

## 읽는 순서

1. [연구계획서](RESEARCH_PLAN_KO.md): 목표, 기준선, 실제 채택할 FRG 수학, 연구 선택과 종료.
2. [전체 개발계획서](DEVELOPMENT_PLAN_KO.md):14개 node 각각의 I/O·가정·수용 기준·실패·자원·R/C10·예상 검증 명령.
3. [공통 규약](COMMON_CONTRACTS.md): typed evidence, dependency 의미, 유한 실행·실패·백업.
4. [검증 프로토콜](VALIDATION_PROTOCOL.md): 고정12개 analytic ODE,108 pilot configurations와36개 qualification cases.
5. [제안 인터페이스](INTERFACES.md) 및 [첨부 채택 대응표](ADOPTION_MATRIX.md).

## 기계 원천과 원자료

- [DAG.json](DAG.json): node contracts와 정확한 의존성의 원천.
- [DAG.mmd](DAG.mmd): 같은 graph의 Mermaid view. 실선은 named data, 점선은 terminal decision.
- [TOPOLOGY_LOCK.json](TOPOLOGY_LOCK.json):14개 node 및 topology 고정 기록.
- [PLAN_MANIFEST.json](PLAN_MANIFEST.json): 계획 payload의 SHA-256 inventory.
- [FRG 원본 ZIP](inputs/FRG_HANDOFF.zip), [원 연구 전달서](inputs/FRG_HANDOFF/VIGILODE_FRG_THEORY_HANDOFF_20261130.md), [9개 원 의미 계약](inputs/FRG_HANDOFF/VIGILODE_FRG_CONTRACTS.json).
- [현재 source 관측](evidence/BASELINE_AUDIT.json), [exact 재현](evidence/exact/REPRODUCTION_RESULT.json), [문헌 적용 범위](evidence/literature_review.md).

## 실제 준비와 미실행 범위

이번 계획 작성에서 ZIP 내부54개 manifest 항목, 기존 수치13개 source file identity,167 exact assertions, 별도 Wolfram 항등식을 확인했다. DAG 구조·포트·각 R/C10·생성 문서의 동기화는 validator로 확인한다. 이것은 신규 Rust 구현·공간 수렴·성능·release qualification의 실행 결과가 아니다.

원래 C1/C2/C7 finite-ladder FAIL, original G0와 general production HOLD를 보존한다. 기존 scoped release에 대한 사용자의 승인을 더 넓은 continuum/global/DAE 지원으로 확대하지 않는다.

## 다음 실행

**V03-N01:** [현재 코드와 FRG의 의미·source 접합](nodes/V03-N01.md). 이미 확보한13파일 identity와 exact 재현을 재사용하고 실제 K/U stage·readout·callback/work 계약을 닫는다. 그 결과를 N02에 전달한다.

사용자가 특정 node 또는 R/C 단계만 요청하면 그 범위를 완료하고 반환한다. N14 뒤의 새 버전·새 연구 cycle은 자동 생성하지 않는다.

```bash
python3 tools/validate_vigilode_v03_plan.py --require-repo
python3 tools/render_vigilode_v03_plan.py --check
```

다운로드한 계획 묶음만 검사할 때는 첫 명령의 `--require-repo`를 생략한다. 재생성은 `render_vigilode_v03_plan.py`이며, 먼저 DAG.json을 편집하고 생성 view를 직접 수정하지 않는다. 실제 연구 목표·topology 변경은 명시적인 새 SSOT revision에서만 한다.
