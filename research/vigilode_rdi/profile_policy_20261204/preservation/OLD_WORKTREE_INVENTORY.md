# 이전 dense worktree 보존 목록

관측 시각: `2026-12-04T12:18:03.697631+09:00` (Asia/Seoul). 원자료는 `OLD_WORKTREE_INVENTORY.json`.

대상은 `/home/cosmosapjw/worktrees/vigilode-dense-repair-20261204`이며 main worktree `/home/cosmosapjw/vigilode`에는 변경을 가하지 않았다.

## 확인한 상태

| 항목 | 관측 결과 |
|---|---|
| 연결 branch | `research/vigilode-dense-repair-20261204` |
| Local HEAD | `7479a6bad6d955fb45771c63af064d355b43da1d` |
| Local upstream | `origin/research/vigilode-dense-repair-20261204`, 같은 SHA |
| 원격 branch 직접 조회 | `git ls-remote --heads origin refs/heads/research/vigilode-dense-repair-20261204`, 같은 SHA |
| Tracked 변경 | 없음 |
| Untracked(nonignored) 파일 | 없음 |
| Ignored 경로 | `target/` 하나 |
| `target/` 할당 크기 | 657,702,912 bytes = 627.234375 MiB |
| `target/measurement/` 할당 크기 | 657,686,528 bytes |
| `target/tmp/` 할당 크기 | 4,096 bytes |
| Target symlink 여부 | 아님; resolve 결과도 이전 worktree 내부 |

크기는 `du -B1 --max-depth=1`의 파일시스템 할당량이다. 압축파일 예상 크기나 파일 내용의 byte 수가 아니다. 전체 목록 검사는 1.3702초, 해당 원격 프로세스는 1.41초에 exit 0으로 종료했다. 느린 검사를 보류한 항목은 없다.

## 사용 중인 프로세스 관측

현재 UID 1000 소유 프로세스 396개, FD symlink 16,504개와 memory-map 목록 391개를 검사했다. 접근 가능한 cwd·exe·FD·mapped-file 경로 가운데 이전 worktree를 가리키는 항목은 관찰되지 않았다.

Permission-denied 관측 170건과 종료/descriptor race 1건이 있었다. 그러므로 이 결과는 **접근 가능한 항목에서 사용을 발견하지 못했다는 뜻**이며 모든 프로세스의 사용 부재를 증명하지 않는다. 다른 UID는 검사하지 않았다. 삭제 직전 status와 사용 여부를 다시 확인해야 한다.

## 최소 정리 순서

1. Campaign timing이 끝난 뒤 남은 ignored `target/` 내용을 worktree 외부에 보존하고 archive/hash manifest를 검증한다.
2. 게시 증거의 백업과 원격 branch SHA를 확인한다. 이 관측에서 local/upstream/remote는 모두 위 SHA와 일치했다.
3. 직전 tracked/untracked 상태 및 프로세스 사용을 재확인한다. 사용 중이면 정리하지 않는다.
4. 보존 검증을 마친 ignored build directory를 먼저 안전하게 퇴역시킨 다음, 새 worktree에서 정상 `git worktree remove`를 실행한다. `--force`는 사용하지 않는다.
5. Branch와 remote ref는 유지한다. Main worktree를 제거하거나 변경하지 않는다.

이번 작업은 목록 작성만 수행했다. Archive, compression, 삭제, fetch, worktree remove, ref 변경은 수행하지 않았다.

최종 JSON SHA-256: `2fb1866ab02f72d47c8786804aee30d60a02551726a2cf584f1881a8ffae0e4a`.
