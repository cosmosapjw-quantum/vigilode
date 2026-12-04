# Resume: VIGILODE repair003

## 현재 기준

③ 계산량 profile·실제 API 선택 정책의 구현·유한 검증은 완료됐다. 기준 base7479a6bad6d955fb45771c63af064d355b43da1d에서 branch `research/vigilode-profile-policy-20261204`를 만들었다. 원래 RDI DAG는 Z1/next=null 그대로다.

현재 source workspace:
`/home/cosmosapjw/worktrees/vigilode-profile-policy-20261204`

과학 판정은 RESULT.json, 수치는 campaign_001/RESULTS.json 및 analysis/SUMMARY.json, 설명은 REPORT_KO.md다. 실제 command와 input identity는 CAMPAIGN_COMMAND.json 및 EXECUTION_INPUTS.json이다. 기존 검증을 반복할 필요 없이 이 파일에서 다음 선택 범위를 정한다.

## 정확한 보존 위치

`/home/cosmosapjw/vigilode-preserved/20261204-profile-policy/`

- POST_REPAIR_BACKUP.json: 최종 source commit/tree, archive·incremental bundle identity와 복원 prerequisite.
- IMPLEMENTATION_AND_EVIDENCE_MANIFEST.json: 실제 실행 source/data/binary 및 현재 evidence 각 member hash.
- REMOTE_VERIFICATION.json: 정상 push 이후 원격 head와 주요 파일 Git blob 비교.
- CLEANUP.json: 이전 owned worktree의 보존 후 정상 제거 결과.
- OLD_DENSE_TARGET_MANIFEST.json 및 OLD_DENSE_TARGET.tar.gz: 이전 ignored target 전체.

이 receipt들은 commit 이후 생성되는 경계 기록이다. 최종 상태는 실제 파일을 읽고 판단한다. Incremental bundle은 base7479의 reachable objects가 있어야 복원할 수 있다. 완전히 빈 저장소를 incremental 하나로 복원했다고 주장하지 않는다.

## 같은 유한 실험을 재현할 때

기존 결과를 덮지 않는다. 현재 도구/host와 core2 가용성을 확인하고 source/binary hash를 먼저 읽는다. 공개 CLI는 API_USAGE_KO.md에 있다. 전체 campaign의 고정 계약을 재실행할 명시적 요청이 있을 때는 새로운 output 이름과 해당 실행 단위의 실제 UTC deadline을 넣는다.

```sh
taskset -c 2 python3 research/vigilode_rdi/profile_policy_20261204/launch_campaign.py \
  --unit-deadline-utc NEW_AUTHORIZED_UNIT_DEADLINE_UTC \
  --output-name campaign_reproduction_new
```

이 launcher는 최대30분 campaign wall cap 및900초 closeout 여유를 사용한다. Native call당120초/8GiB, numerical thread1이다. 재현을 위해 tolerance·target·reference를 바꾸지 않는다. Plain binary0026a130…와 allocation binary5026fea7…의 전체 SHA는 execution manifest에 있다.

## 다음 보수를 local coding agent에게 맡길 경우

아래는 **다음 범위를 선택했을 때** 사용할 준비된 요청문이다. 이번 unit에서 다음 solver 변경을 실행하지 않았다.

> research/vigilode-profile-policy-20261204의 게시된 정확한 commit을 읽고 새 isolated worktree에서 legacy PreparedSparse 직접 진입점의 interior-control 계약을 정리하라. RDI_SSOT/AGENTS, profile_policy_20261204/RESULT.json·REPORT_KO.md·api_policy/README.md·review/CODE_REVIEW.md를 먼저 읽어라. 현재 새 execute_prepared_sparse는 Off만 허용하고 WFiltered/Enforce를 callback/cache take 전에 거절하지만 legacy solve_prepared_sparse는 actual Off와 Stats.options가 어긋날 수 있다. 현재 수치식·tableau·RDI frozen DAG·원래 G0를 유지하고, 명시적인 unsupported refusal 또는 실제 지원 구현 중 가장 작은 올바른 변경을 제시·구현하라. 요청한 control을 조용히 Off로 바꾸지 마라. 정상 Off parity, unsupported 요청의 callback0/cache 보존, native 실패/partial 상태, 실제 WFiltered 수행 유무를 구분하여 검사하라. 기존 전체 benchmark를 무조건 재실행하지 말고 수정된 경로에 필요한 최소 회귀만 실행하라. 수정 전후 exact source/binary identity와 원본 실패를 남기고, 정상 commit·백업·push·remote 확인·검증된 이전 worktree 정리를 수행하라. 성능 또는 default 승격은 이 correctness 보수의 자동 결론으로 삼지 마라.

H08 backend 비용, K1 refresh 비용, 수정된 계약을 적용한 외부 matched-error benchmark는 별도의 가능한 후속 작업이다. Source가 다른 실험을 같은 성능표에 합치지 않는다.
