# F2 노트 · 최종 보고서, 재현 스크립트 및 외부 보존 인계

- `FINAL_REPORT_KO.md`에 `S0..F2` 전 21단계의 수치·판정·미해결 반례·복원 구분·다음 최소 실험을 연결했다.
- `reproduce_s25.sh`는 기본 모드에서 S24 무결성/재생, Python 단위테스트, 커밋별 `source_sha256`·finite·CSV 검증을 수행하며, `--native` 모드에서 Rust 빌드/회귀/`f1` 게이트까지 실행한다.
- `F2` 커밋·push·원격 확인 직후 `$backup/final/<FINAL_SHA>/`에 단독 복원본 `S25-source.tar.zst`, 증분 번들 `S25.bundle`(기준 `75f81d6fe` 필요), 원자료·영수증 `S25-evidence.tar.zst`, `RESTORE_MANIFEST.json`, `SHA256SUMS`를 작성하고 별도 디렉터리 복원 검증을 수행한다.
