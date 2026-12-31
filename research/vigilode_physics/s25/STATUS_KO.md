# VigilODE S25 상태 원장 (STATUS_KO)

- 브랜치: `research/vigilode-physics-s25-agy-af567c63`
- 작업트리: `/home/cosmosapjw/worktrees/vigilode-physics-s25-agy-af567c63`
- 기준 S24 SHA: `75f81d6fe714bf58084f72ff7a03ad4576cca87e` (구현 `1345d60e800def140f6ec0bb0e16f6f61c3e1ee8`)
- 동시 세션 격리: research/vigilode-physics-s25 (e455b79138e3f093967c5feee401b07f9d18c5b3) was actively held by live session PID 1325928; isolated on research/vigilode-physics-s25-agy-af567c63.
- 최근 완료 단계: `A2`
- 현재 최선 결과: choose_rigorous 1015건(구간 795 + 정확 유리수 209) 불일치 0·포함 위반 0 (A1: under 119/over 48 → 0/0)
- 직전값 대비 변화: under_cert 119→0, over_order 48→0 (ln/exp 미사용, TwoSum/FMA 외향 구간 + BigUint 정확 유리수 전환)
- 유효범위: 선언된 도메인 내 Thomson 닫힘 차수 상계의 수학적/부동소수점 엄밀성 (시간·물리 오차 별도)
- 폐기한 가설: 로그(ln/exp) 근사만으로 경계 엄밀성을 보장할 수 있다는 접근 배제
- 다음 한 가지 실험: `A3`
- 다음 실행 명령:
  ```bash
  python3 research/vigilode_physics/s25/steps/A3/check.py
  ```
- 공식 릴리스 상태: `HOLD` (기본 솔버·기존 S24·원본 BRR·holdout 미변경)

## 누적 이력 (Append-only)

- `A2` | `PASS_SCOPED` | `choose_rigorous` 구현·검증: 1015건 불일치 0·포함 위반 0 (A1 `under=119, over=48`→`0, 0`; 구간 795/정확 209), S24 `T=64` 성공/`T=128` 거부 유지.
- `A1` | `FAIL_REPRODUCED` | `choose_s24` 919건 정확 유리수 대조: `under_cert=119`, `over=48`, `term_low=335` (S24 격자 24건 0/0), 반례 Rust 회귀 테스트 박제.
- `S0` | `PASS_SCOPED` | S24 12/12 SHA-256·8표 재생 일치, 격리 작업트리(`research/vigilode-physics-s25-agy-af567c63`) 및 HDD 캐시·백업 구축, `s25_common.py` 단위테스트 통과.
