# VigilODE S25 상태 원장 (STATUS_KO)

- 브랜치: `research/vigilode-physics-s25-agy-af567c63`
- 작업트리: `/home/cosmosapjw/worktrees/vigilode-physics-s25-agy-af567c63`
- 기준 S24 SHA: `75f81d6fe714bf58084f72ff7a03ad4576cca87e` (구현 `1345d60e800def140f6ec0bb0e16f6f61c3e1ee8`)
- 동시 세션 격리: research/vigilode-physics-s25 (e455b79138e3f093967c5feee401b07f9d18c5b3) was actively held by live session PID 1325928; isolated on research/vigilode-physics-s25-agy-af567c63.
- 최근 완료 단계: `G3`
- 현재 최선 결과: `G1`–`G3` 업그레이드 수학 모듈 해결 완료(`PASS_SCOPED`, 누적 24단계 `S0..F2`, `G1..G3` 검증 완료) — `MathHarness 3.2.2`(원장 87건 `verify strict=true`), `Lean 4.36.0`(10/10 정리, `sorry` 0), `Wolfram/xAct`(W1–W3 잔차 0), 실제 `REC v2` 126노트(`z=10,000→1,100`, `τ=1342.01`)에서 `L≥8` 초기 꼬리 관측오차 `<1e-18` 인증
- 직전값 대비 변화: `G2` 4차 시공간 볼록 SSP 구면 FCT → `G3` 실제 BRR 3영역 초기 꼬리 인증 및 최종 인계
- 유효범위: 선택형 research/vigilode-physics-s25-agy-af567c63 연구 브랜치 한정(기본 솔버·S24·BRR 원본 무수정)
- 폐기한 가설: S24 thomson choose 경계 정확성(A1), 미지의 η 0 가정(C1), 유한표본 꼬리 인증(C2), 비음수 4차 국소 생성자(D1), R<1/6 비음수 4차 열핵(E1), 짧은 반복호출 8차 주장(E2), boost 꼬리 유리상계 초안 `64/63`(`M3b` `REFUTED_EXACT` `C1689b187dc` → `64/7` `C60c355a037-16c224`로 정정)
- 다음 한 가지 실험: `COMPLETE_HOLD_RELEASE`
- 다음 실행 명령:
  ```bash
  bash research/vigilode_physics/s25/reproduce_s25.sh --native
  ```
- 공식 릴리스 상태: `HOLD` (기본 솔버·기존 S24·원본 BRR·holdout 미변경)

## 누적 이력 (Append-only)

- `G3` | `PASS_SCOPED` | 실제 BRR 3영역 `η` 제한: `REC v2` 126노트(`c8f397c2...`, `τ(1e4→1100)=1342.01`) + boosted Planck `M3a/M3b_corr`(`64/7`)으로 `z=1e4` `L=8` 관측오차 `≤8.83e-19`(`expm` 12쌍 전수 sound); `cp22`(`z=795`) Parseval 대역만 유계, `z=20` REI `HOLD_AWAITING_ANGULAR_PRIOR`.
- `G2` | `PASS_SCOPED` | `SphereFctSspRk104`(2-pass Zalesak, 무클리핑/무재정규화): 시간차수 `4.10`(`30` vs `177` 스텝), `32→64` 내부차수 `smooth_pos=4.372`·`rotated_smooth=3.987`, `18/18`행 `min≥0`·`|표류|≤7.674e-13`, `MathHarness` `M2a/M2b`·`Lean 4.36.0` 검증.
- `G1` | `PASS_SCOPED` | 시간 의존 Bianchi I 2-블록 감쇠 Metzler+수반 상계: 6조건 전수 `true ≤ T2 ≤ T1 < B4_ref`(`osc_shear_nu25` T1 `119.3×`·T2 `49.2M×` 협소화), `MathHarness` `M1a/M1b/M1c/M1c_pos`·`Lean 4.36.0` 검증.

- `F2` | `PASS_SCOPED` | 최종 보고서(`FINAL_REPORT_KO.md`), `reproduce_s25.sh` 저장 재생 및 20건 원장 커밋 해시 감사 완료(외부 보존본·독립 복원은 커밋 직후 실행).
- `F1` | `PASS_SCOPED` | 통합 게이트·CLI `11`항목 PASS, `rustc 경고=0`·F1 `clippy/fmt=0`, S24/MOL/epoch 회귀 및 원장 `19`건 해시 일치.
- `E3` | `PASS_SCOPED` | ABAB 비트-동등 가속비(2D-64:7.34×, 3D-32:5.95×, 3D-48:7.32×), 수명주기 미달 `19`건 분리(`달성 쌍 5`건).
- `E2` | `PASS_SCOPED` | `4.5/5.5·r*` 반올림 점프, 짧은 반복호출 `6.09`차 저하, 고주파 `k=15` RMS `3.43e-03`, 비등방 `1.08e-08`, `m=2000` 표류 `1.38e-13`.
- `E1` | `PASS_SCOPED` | 정확 유리수 검산: `R<1/6` 보편 불가, `[1/6,0.18377)` 5점만 비음수(`w_2<0`), `[0.18377,1/5)` 7점 `m=1` 비음수, 목표 열거형 분리.
- `D4` | `PASS_SCOPED` | 18행 전수 `min≥0`·질량표류`<1e-12`, 내부차수 평활 `4.00`·회전 `3.95`(제한기 `0`), 영점접촉 제한기 `0.00e+00`, `select_verified_sphere_route` 거부 가드.
- `D3` | `PASS_SCOPED` | `SphereFctFv4` 발산차 `4.55e-13`, 충격 `min≥0`·표류 `0.00e+00`, 매끄러운 장 제한기 `0.0`, `dt>dt_pos` 거부.
- `D2` | `PASS_SCOPED` | S24 polar 5종 실패 재현(극환 `-1.88e-02`, 혼합 `-5.39e-01`, 평균차수 `1.99`), 비가시 alias 3종 정직 표기, `GuardedPolarGrid` 거부.
- `D1` | `PASS_SCOPED` | FV4 단시간 음수(`-2.36e-04`), 내부 차수 `FV4=4.02` vs `r=1=1.99`, 평균/중심 차수 `2.00`, `M_4≥2Dh²` 장벽 검증.
- `C3` | `PASS_SCOPED` | 전 6조건 `γ_cert≥γ_est,expm(L=32)`, 강산란 `ν=10: 2.38e-04`·`ν=100: 2.20e-07`, 지배 시 재적분 단락 거부.
- `C2` | `PASS_SCOPED` | BRR 개발 3건 감사(`HOLD_AWAITING_PRIOR`), 조건부 `η` 5종(Parseval·Stokes·Sobolev) 일치, GL8 `100·P_8` 잔차 `2.72e-13` vs 실제 `L2=24.254`, 유한표본 거부.
- `C1` | `PASS_SCOPED` | 동일 저차 초기값 반례: Stokes `P3±` 차 `1.338e-02`, Fourier `P4±` 차 `2.374e-01`; `InitialTail::Unknown` 명시적 거부.
- `C1` | `PASS_SCOPED` | 동일 저차 초기값 반례: Stokes `P3±` 차 `1.338e-02`, Fourier `P4±` 차 `2.374e-01`; `InitialTail::Unknown` 명시적 거부.
- `B5` | `PASS_SCOPED` | 4영역(전단반전·영전단FLRW·약/강산란) RODAS5P `L=20,p=12` vs 독립 각도적분(`N_μ=100`) 최대차 `2.421e-12`, 미지원 입력 거부 테스트 통과.
- `B4` | `PASS_SCOPED` | 5조건 Tier 1/2 무한 꼬리 상계 전수 `≥ actual`, 미패딩 `L+1` 과소 추정 `0.000e+00<1.427e-04` 재현·거부 가드, 최대 `196170.2×` 협소화.
- `B3` | `PASS_SCOPED` | S24 최근접 상계 붕괴 3건 재현(`k=0,σ=0.8,L=2`: `0`→`5.115e-02`), `A†W+WA+Ẇ` `L=4..64` 고유값 `≤ μ_∞`(여유 `-1.673e-03`), `choose_s24_if_shear_free` 거부 가드 추가.
- `B2` | `PASS_SCOPED` | Bianchi I `24×24` 행렬(`s=0,2`, `L≤12`) vs 64점 GL 최대차 `5.773e-14`, 4D 평행이동 누설 `0.000e+00`, Misner `-8/15`·EMT 보존·3극한 검증.
- `B1` | `PASS_SCOPED` | 동일 `τ_opt=40.8`에서 `early↔late` 차 `0.4050`, `early↔mean` 차 `0.7289`; 분할 적분 오차 `1.605e-13` vs 미분할 `3.761e-11`, 상수 극한 `4.670e-14`.
- `A3` | `PASS_SCOPED` | 20행 5종 오차 분해(`expm`·80자리 `Decimal`·Jones 80/120/160·RODAS5P), `p=4` 시간오차 `7.135e-06` → `temporal_dominated` 분기(L 유지, rtol 축소 권고).
- `A2` | `PASS_SCOPED` | `choose_rigorous` 구현·검증: 1015건 불일치 0·포함 위반 0 (A1 `under=119, over=48`→`0, 0`; 구간 795/정확 209), S24 `T=64` 성공/`T=128` 거부 유지.
- `A1` | `FAIL_REPRODUCED` | `choose_s24` 919건 정확 유리수 대조: `under_cert=119`, `over=48`, `term_low=335` (S24 격자 24건 0/0), 반례 Rust 회귀 테스트 박제.
- `S0` | `PASS_SCOPED` | S24 12/12 SHA-256·8표 재생 일치, 격리 작업트리(`research/vigilode-physics-s25-agy-af567c63`) 및 HDD 캐시·백업 구축, `s25_common.py` 단위테스트 통과.
