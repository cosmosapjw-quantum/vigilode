# VigilODE: VIGILODE-DUAL-v1.0 정본

2026-12-02 KST. 본 연구선의 실행 정본은 DUAL_SSOT.json 및 그 안의
고정 DAG/노드 계약, mutable EXECUTION_STATE.json이다. 기존 R2와 FRG는
이미 종결된 별도 연구선이다. 이 브랜치는 공개 preview/S04 소스 계보를
기준으로 하므로 상속된 오래된 R2 파일을 현재 상태로 읽지 않는다.
R2 종결 정본은 d9748b44256e0dcec771be988e2e56c15b333c0c, FRG 종결은
f16a45f740748ffd144b0cf9f09c59061ab94c86이다.

목표: (A) 실제 구조에 맞는 backend routing 계산경제와 (G) 원래
Jacobian-free G0의 알고리즘 개선을 병행한다. Sparse가 A에서 유효해도
G0의 Jacobian-free 성과는 아니다. 무할당은 최적화 목표일 뿐이다.
원래 G0의 quantitative target은 최종 판단에만 보존하며 개별 탐색의
hard gate로 사용하지 않는다.

고정 10노드/10edge, 100R+100C 단계 계약:
B0 -> A1 -> A2 -> A3 -> A4 -> Z1
B0 -> G1 -> G2 -> G3 -> G4 -> Z1.
실제 실행 상태는 research/vigilode_dual/EXECUTION_STATE.json을 읽어라.
계획 작성 시점 B0만 ready; 실제 신규 연구 노드 실행 0개.
별도 owner 지시 없이 다음 wave나 새 DAG를 자동 생성하지 않는다.

- [Constitution](docs/ssot/vigilode-dual-20261202/CONSTITUTION.md)
- [Fixed DAG](docs/ssot/vigilode-dual-20261202/DAG.json)
- [Execution plan](docs/ssot/vigilode-dual-20261202/EXECUTION_PLAN.md)
- [Validation](docs/ssot/vigilode-dual-20261202/VALIDATION.md)
- [Corpus](docs/ssot/vigilode-dual-20261202/CORPUS.json)
- [Node contracts](docs/ssot/vigilode-dual-20261202/nodes/)
- [MathHarness-VigilODE](tools/mathharness_vigilode/README.md)
- [Handoff prompt](docs/ssot/vigilode-dual-20261202/HANDOFF_PROMPT.md)

기존 RC2 및 v0.3.0-exp.1 tag/package/main은 변경하지 않는다.
새 연구 및 검증 결과만 지정된 별도 브랜치에 게시하며 공식 배포는 별도 승인.
