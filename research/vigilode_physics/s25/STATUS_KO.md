# VigilODE S25 상태 원장 (STATUS_KO)

- 브랜치: `research/vigilode-physics-s25-agy-af567c63`
- 작업트리: `/home/cosmosapjw/worktrees/vigilode-physics-s25-agy-af567c63`
- 기준 S24 SHA: `75f81d6fe714bf58084f72ff7a03ad4576cca87e` (구현 `1345d60e800def140f6ec0bb0e16f6f61c3e1ee8`)
- 동시 세션 격리: research/vigilode-physics-s25 (e455b79138e3f093967c5feee401b07f9d18c5b3) was actively held by live session PID 1325928; isolated on research/vigilode-physics-s25-agy-af567c63.
- 최근 완료 단계: `B1`
- 현재 최선 결과: 동일 τ_opt=40.8 반전 차=0.4050, 평균치환 차=0.7289; 분할오차=1.605e-13(미분할=3.761e-11), S24 상수복귀=4.670e-14
- 직전값 대비 변화: 미분할 점프 오차 3.761e-11(rhs=2574) → 분할 1.605e-13(rhs=2047)
- 유효범위: 평탄 공간 단일 모드 시간 의존 nu(t) (팽창·전단 제외)
- 폐기한 가설: 동일 광학 깊이면 평균 산란률 치환으로 동일 결과를 얻는다는 가설 폐기([S,C] != 0)
- 다음 한 가지 실험: `B2`
- 다음 실행 명령:
  ```bash
  python3 research/vigilode_physics/s25/steps/B2/check.py
  ```
- 공식 릴리스 상태: `HOLD` (기본 솔버·기존 S24·원본 BRR·holdout 미변경)

## 누적 이력 (Append-only)

- `B1` | `PASS_SCOPED` | 동일 `τ_opt=40.8`에서 `early↔late` 차 `0.4050`, `early↔mean` 차 `0.7289`; 분할 적분 오차 `1.605e-13` vs 미분할 `3.761e-11`, 상수 극한 `4.670e-14`.
- `A3` | `PASS_SCOPED` | 20행 5종 오차 분해(`expm`·80자리 `Decimal`·Jones 80/120/160·RODAS5P), `p=4` 시간오차 `7.135e-06` → `temporal_dominated` 분기(L 유지, rtol 축소 권고).
- `A2` | `PASS_SCOPED` | `choose_rigorous` 구현·검증: 1015건 불일치 0·포함 위반 0 (A1 `under=119, over=48`→`0, 0`; 구간 795/정확 209), S24 `T=64` 성공/`T=128` 거부 유지.
- `A1` | `FAIL_REPRODUCED` | `choose_s24` 919건 정확 유리수 대조: `under_cert=119`, `over=48`, `term_low=335` (S24 격자 24건 0/0), 반례 Rust 회귀 테스트 박제.
- `S0` | `PASS_SCOPED` | S24 12/12 SHA-256·8표 재생 일치, 격리 작업트리(`research/vigilode-physics-s25-agy-af567c63`) 및 HDD 캐시·백업 구축, `s25_common.py` 단위테스트 통과.
