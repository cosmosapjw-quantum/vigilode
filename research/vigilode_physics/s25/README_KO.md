# VigilODE S25 연구 원장 (격리 브랜치)

- 브랜치: `research/vigilode-physics-s25-agy-af567c63`
- 기준 SHA: `75f81d6fe714bf58084f72ff7a03ad4576cca87e` (구현 `1345d60e800def140f6ec0bb0e16f6f61c3e1ee8`)
- 격리 사유: 기본 브랜치 `research/vigilode-physics-s25` (`e455b79138e3f093967c5feee401b07f9d18c5b3`)가 기존 활성 세션(PID `1325928`)에 의해 점유·수정 중이었으므로 작업 간섭과 타인 변경 혼입을 피하기 위해 고유 후속 브랜치로 분리했다.
- 선택형 Rust 예제 위치: `crates/rodas5p-integrators/examples/physics_s25/` (Cargo 자동 탐지 `--example physics_s25`)
- 검산·원장 위치: `research/vigilode_physics/s25/`
- 외부 백업 및 빌드 캐시(HDD): `/home/cosmosapjw/vigilode-preserved/physics-s25-agy-af567c63` (`Cargo` 타깃은 `/media/cosmosapjw/backup/research-backups/cosmosapjw/current/build/vigilode-s25-agy-af567c63`에 격리)
- 비변경 경계: `main`, `release`, 기존 S24 예제·근거, `crates/rodas5p-integrators/src/**`, `crates/rodas5p-integrators/tests/**`, `Cargo.toml`, `Cargo.lock`, BRR 6개 저장소, holdout·confirmatory corpus. 공식 릴리스 상태는 `HOLD`.

## 공통 실행 환경

```bash
export CARGO_BUILD_JOBS=3 OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 RAYON_NUM_THREADS=1 \
       MKL_NUM_THREADS=1 NUMEXPR_NUM_THREADS=1 PYTHONDONTWRITEBYTECODE=1 CARGO_INCREMENTAL=0
export CARGO_TARGET_DIR=/media/cosmosapjw/backup/research-backups/cosmosapjw/current/build/vigilode-s25-agy-af567c63
export TMPDIR=/media/cosmosapjw/backup/research-backups/cosmosapjw/current/tmp/vigilode-s25-agy-af567c63
```

## 단계 목록

- `S0`: 기준점 확인, 격리 작업트리, S24 저장 자료 무결성·8개 표 재생 및 `s25_common.py`
- `A1`–`A3`: `thomson.rs::choose` 경계 검산, 외향 반올림+정확 유리수 선택기, 5종 오차 분해
- `B1`–`B5`: 시간 의존 $\nu(t)$, 축대칭 Bianchi I 수송 유도, 전단 비수축성·에너지, 수반 꼬리 상계, RODAS5P 연결 및 각도/시간 정련
- `C1`–`C3`: 미지의 초기 고차 모멘트 반례·타입 분리, BRR 개발 자료 읽기 점검·조건부 $\eta$, 꼬리 전달 이득·재적분 단락
- `D1`–`D4`: 구면 FV4 음수 반례·차수 장벽, `polar` 입력 계약·오용 거부, 구면 FCT-FV4 보존 플럭스, 5종 구면 시험장
- `E1`–`E3`: 주기 격자 $R<1/6$ 장애·$[1/6,1/5)$ 판정, 6/8차 분할·반복·비등방·고주파 검증, 동일 오차 전주기 비용 및 단일 병목 ABAB 측정
- `F1`–`F2`: 통합 선택형 예제·계약 회귀, 최종 보고서·재현 스크립트·외부 전체 소스/증분 번들 복원 검증
