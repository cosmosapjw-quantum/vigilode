# S0 노트 · 기준점 확인 및 격리 작업트리

- 출발 SHA: `75f81d6fe714bf58084f72ff7a03ad4576cca87e` (구현 커밋 `1345d60e800def140f6ec0bb0e16f6f61c3e1ee8`).
- 동시 세션 확인: 기본 브랜치 `research/vigilode-physics-s25` (`e455b79138e3f093967c5feee401b07f9d18c5b3`), `/home/cosmosapjw/worktrees/vigilode-physics-s25`, `/home/cosmosapjw/worktrees/vigilode-physics-s25-prep`, `/home/cosmosapjw/vigilode-preserved/physics-s25`가 실행 중인 다른 세션(PID `1325928`) 소유임을 확인하고 간섭을 피하기 위해 고유 브랜치 `research/vigilode-physics-s25-agy-af567c63`와 전용 작업트리·HDD 빌드 타깃·HDD 백업 경로를 생성했다.
- NVMe 여유 공간은 약 `208.3 GB`로 `200 GB` 하한 근방(`watch`)이므로, `CARGO_TARGET_DIR`, `TMPDIR`, 백업 디렉터리를 모두 검증된 1 TB HDD(`/media/cosmosapjw/backup`)에 배치했다.
- S24 `results/SHA256SUMS` 12개 파일이 모두 `OK`였고, `bash research/vigilode_physics/20261231_s24/reproduce.sh`로 저장된 자료 기준 8개 표(`low_block.csv` 120, `periodic.csv` 24, `periodic8.csv` 24, `periodic_check.csv` 32, `polar.csv` 9, `positive.csv` 21, `pulse_check.csv` 9, `thomson.csv` 120)가 모두 재생·일치했다. 유효한 S24 재현 기록이 있으므로 `--native` 198행 전체 재적분은 반복하지 않았다.
- `s25_common.py`에 정확 유리수(`fractions.Fraction`) S24 상계 검산기, 유한 JSON/CSV 기록기, S24 8표 검증기, `physics_s25` HDD Cargo 실행기를 구축하고 `test_s25_common.py`로 검증했다.
- 다음 단계: `A1`에서 `crates/rodas5p-integrators/examples/physics_s25/`를 신설해 `thomson.rs::choose`의 부동소수점 경계 거동을 독립 유리수 기준과 대조하고 최소 반례를 확보한다.
