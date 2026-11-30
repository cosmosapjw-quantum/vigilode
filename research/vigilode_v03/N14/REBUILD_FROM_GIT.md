# 고정 source에서 N14 archive 다시 만들기

이 파일은 frozen envelope 외부의 최종 재생성 안내다. 내부 REPRODUCE.md의 archive builder는 source worktree bytes를 source commit과 대조한다. 따라서 **최종 N14 branch의 변경된 SSOT를 source commit461e71d1의 bytes로 간주해 빌드하면 거절되는 것이 정상**이다. Source 전용 새 worktree와 최종 N14 packaging scripts/overlay를 구분해서 사용한다.

아래 예에서 FINAL_REPO는 최종 N14 commit이 포함된 VigilODE checkout이고, SOURCE_WORKTREE와 OUT1/OUT2는 아직 존재하지 않는 경로다. VENDOR는 검증된 N14 envelope의 vendor 또는 보존된 RC2 vendor의 절대경로다. 환경의 HOME이나 다른 시스템 변수를 재정의하지 않는다.

    git -C "$FINAL_REPO" worktree add --detach "$SOURCE_WORKTREE"       461e71d18e6d2e0a51d9bba13219b5857b4ff6a4

    python3 "$FINAL_REPO/research/vigilode_v03/N14/package_candidate.py"       --repo "$SOURCE_WORKTREE"       --source-commit 461e71d18e6d2e0a51d9bba13219b5857b4ff6a4       --vendor "$VENDOR"       --overlay "$FINAL_REPO/research/vigilode_v03/N14/package_overlay"       --output "$OUT1"

동일한 inputs로 output만 OUT2로 바꾸어 두 번째 archive를 만든다. 두 files는 아래 고정 identity여야 한다.

- bytes: 23130965
- SHA256: 6f14056071aa901c36d68f65ffb5212f9647bc6b1fd893c2a0cd9ed600529320
- manifest SHA256: 6882f47cc00db9221143b2363fb4bcbae473f03d6dede5ae8ee660c7c193f7bf

SOURCE_WORKTREE에는 N14 scripts가 없는 것이 정상이다. Scripts와 overlay는 최종 checkout에서, solver/source/evidence bytes는 고정된 이전 source checkout에서 가져온다. Python/tar/gzip 구현 차이에 따른 archive reproducibility는 이 기록의 실제 환경 범위를 넘어서 보장하지 않는다. 실행 환경과 byte identity가 다르면 원자료를 보존하고 차이를 먼저 분류한다.

Archive를 검증하고 새 directory에 안전하게 추출한 뒤 root의 run_offline.py를 사용한다. TARGET과 EVIDENCE는 이전에 존재하지 않는 서로 다른 새 절대경로여야 한다.

    python3 "$EXTRACTED/run_offline.py" "$EXTRACTED"       --expected-manifest-sha256 6882f47cc00db9221143b2363fb4bcbae473f03d6dede5ae8ee660c7c193f7bf       --output "$EVIDENCE" --target "$TARGET"

이는 선언된 범위의 재현 명령이다. 과거 로그를 새 실행 결과로 치환하지 않고, 새 실행 로그/환경/inputs hashes를 별도로 보존한다. G0·원 spatial FAIL·solver HOLD의 변경은 이 명령의 성공만으로 일어나지 않는다.
