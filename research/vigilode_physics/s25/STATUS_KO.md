# VigilODE S25 상태 원장 (STATUS_KO)

- 브랜치: `research/vigilode-physics-s25-agy-af567c63`
- 작업트리: `/home/cosmosapjw/worktrees/vigilode-physics-s25-agy-af567c63`
- 기준 S24 SHA: `75f81d6fe714bf58084f72ff7a03ad4576cca87e` (구현 `1345d60e800def140f6ec0bb0e16f6f61c3e1ee8`)
- 동시 세션 격리: research/vigilode-physics-s25 (e455b79138e3f093967c5feee401b07f9d18c5b3) was actively held by live session PID 1325928; isolated on research/vigilode-physics-s25-agy-af567c63.
- 최근 완료 단계: `A1`
- 현재 최선 결과: S24 choose 919건 정확 유리수 대조: under_cert=119, over=48, agree_L_term_low=335 (기존 S24 격자 24건은 일치)
- 직전값 대비 변화: 경계 미검산 → 과소 인증 119건·과차수 48건 분리 재현(root_cause=float)
- 유효범위: S24 thomson.rs::choose 기존 격자만 일치; 일반 부동소수점 경계는 미보증(FAIL_REPRODUCED)
- 폐기한 가설: S24 일반 f64 평가기가 경계에서 엄밀 상계로 작동한다는 가설 폐기
- 다음 한 가지 실험: `A2`
- 다음 실행 명령:
  ```bash
  python3 research/vigilode_physics/s25/steps/A2/check.py
  ```
- 공식 릴리스 상태: `HOLD` (기본 솔버·기존 S24·원본 BRR·holdout 미변경)

## 누적 이력 (Append-only)

- `A1` | `FAIL_REPRODUCED` | `choose_s24` 919건 정확 유리수 대조: `under_cert=119`, `over=48`, `term_low=335` (S24 격자 24건 0/0), 반례 Rust 회귀 테스트 박제.
- `S0` | `PASS_SCOPED` | S24 12/12 SHA-256·8표 재생 일치, 격리 작업트리(`research/vigilode-physics-s25-agy-af567c63`) 및 HDD 캐시·백업 구축, `s25_common.py` 단위테스트 통과.
