# VIGILODE · production 준비 연구

0.3.0-exp.2 HOLD. 부모 RC-MASS-COST 재검증과 개발 패널의 후속 결과다. solver 코드와 기존 연구는 변경하지 않았다.

- [연구 결과와 근거](REPORT_KO.md)
- [40개 노드와 재개 방법](PLAN_KO.md) · [기계 판독 계획](DAG.json)
- [MathHarness 조합 탐색과 반증 규격](MATHHARNESS_KO.md)
- [로컬 인계문](HANDOFF_PROMPT_KO.txt)

저장소 루트에서 실행한다.

```bash
D=research/vigilode_release/20261213_rc_production_dag
bash "$D/check.sh"
python3 -B "$D/track.py"
python3 -B "$D/space.py"
```

check.sh는 부모 증거와 새 원시 기록을 다시 분석한다. 전체 개발 실험 재실행은 Rust toolchain, offline cargo cache, Python 3, Linux와 CPU affinity를 준비한 뒤 새 경로로 실행한다. 아래 경로는 아직 존재하지 않아야 한다. 외부 출력의 target을 포함해 약 5 GiB 이상 여유를 둔다.

```bash
bash "$D/rerun.sh" "$HOME/vigilode-preserved/new-vigilode-dag-replay"
```

재현 데이터의 시간은 독립 관측이다. 검증 성공이 공식 배포, 확인 자료 접근, 새 비용 기준, H0 변경을 승인하지 않는다. 이 디렉터리 자체를 변경할 때에는 새 revision과 출처를 남긴다.

최초 576개 선택 복원에서는 부모 pins.py가 필요로 하는 계약 소스가 빠졌다. 복원 목록에 SELECTED_EPOCH_V3_BASELINE.json의 비보호 119개 전부를 합쳤다. 보호된 1개는 Git worktree에서만 ls-tree로 확인하며 gitless 복원에서는 제외한다. 최초 실패 로그는 외부에 보존한다.
