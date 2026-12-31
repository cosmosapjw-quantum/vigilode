# VigilODE S25 상태 원장 (STATUS_KO)

- 브랜치: `research/vigilode-physics-s25-agy-af567c63`
- 작업트리: `/home/cosmosapjw/worktrees/vigilode-physics-s25-agy-af567c63`
- 기준 S24 SHA: `75f81d6fe714bf58084f72ff7a03ad4576cca87e` (구현 `1345d60e800def140f6ec0bb0e16f6f61c3e1ee8`)
- 동시 세션 격리: research/vigilode-physics-s25 (e455b79138e3f093967c5feee401b07f9d18c5b3) was actively held by live session PID 1325928; isolated on research/vigilode-physics-s25-agy-af567c63.
- 최근 완료 단계: `B3`
- 현재 최선 결과: S24 계승 상계 붕괴 3건 재현(k=0,σ=0.8,L=2: 상계=0 vs 실측=5.1149e-02); L=64 λ_max(σ=±0.8)≤μ_∞(초과 -1.673e-03)
- 직전값 대비 변화: 수축 가정 → 비수축 전단 μ_∞(σ≥0: 5σ/4, σ<0: 5|σ|/2) 및 보상 가중치 W(t) 도입
- 유효범위: 축대칭 Bianchi I(k_cov||e_3); S24 계승식은 sigma_par==0에서만 허용
- 폐기한 가설: 전단이 있는 Bianchi I 수송에 S24 최근접 계승 상계를 그대로 재사용할 수 있다는 가설 폐기
- 다음 한 가지 실험: `B4`
- 다음 실행 명령:
  ```bash
  python3 research/vigilode_physics/s25/steps/B4/check.py
  ```
- 공식 릴리스 상태: `HOLD` (기본 솔버·기존 S24·원본 BRR·holdout 미변경)

## 누적 이력 (Append-only)

- `B3` | `PASS_SCOPED` | S24 최근접 상계 붕괴 3건 재현(`k=0,σ=0.8,L=2`: `0`→`5.115e-02`), `A†W+WA+Ẇ` `L=4..64` 고유값 `≤ μ_∞`(여유 `-1.673e-03`), `choose_s24_if_shear_free` 거부 가드 추가.
- `B2` | `PASS_SCOPED` | Bianchi I `24×24` 행렬(`s=0,2`, `L≤12`) vs 64점 GL 최대차 `5.773e-14`, 4D 평행이동 누설 `0.000e+00`, Misner `-8/15`·EMT 보존·3극한 검증.
- `B1` | `PASS_SCOPED` | 동일 `τ_opt=40.8`에서 `early↔late` 차 `0.4050`, `early↔mean` 차 `0.7289`; 분할 적분 오차 `1.605e-13` vs 미분할 `3.761e-11`, 상수 극한 `4.670e-14`.
- `A3` | `PASS_SCOPED` | 20행 5종 오차 분해(`expm`·80자리 `Decimal`·Jones 80/120/160·RODAS5P), `p=4` 시간오차 `7.135e-06` → `temporal_dominated` 분기(L 유지, rtol 축소 권고).
- `A2` | `PASS_SCOPED` | `choose_rigorous` 구현·검증: 1015건 불일치 0·포함 위반 0 (A1 `under=119, over=48`→`0, 0`; 구간 795/정확 209), S24 `T=64` 성공/`T=128` 거부 유지.
- `A1` | `FAIL_REPRODUCED` | `choose_s24` 919건 정확 유리수 대조: `under_cert=119`, `over=48`, `term_low=335` (S24 격자 24건 0/0), 반례 Rust 회귀 테스트 박제.
- `S0` | `PASS_SCOPED` | S24 12/12 SHA-256·8표 재생 일치, 격리 작업트리(`research/vigilode-physics-s25-agy-af567c63`) 및 HDD 캐시·백업 구축, `s25_common.py` 단위테스트 통과.
