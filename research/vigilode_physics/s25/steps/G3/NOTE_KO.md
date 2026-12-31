# G3 · 실제 BRR 입력 자료 기반 초기 고차 모멘트 불확실성(`η`) 제한

- 판정: `PASS_SCOPED`
- 변경: `crates/rodas5p-integrators/examples/physics_s25/g3_brr_real_tail_bounds.rs`, `main.rs`, `f1_integration_gate.rs`, `research/vigilode_physics/s25/reproduce_s25.sh`

## 정식 증명 및 정직한 반례 정정
- `M3a_corr` (`C534225e8c9`, `PROVED_EXACT_CERTIFICATE`, `identity`): boosted Planck $\ell \ge 3$ 꼬리 소거 항등식 $9(7 + 35\beta^2 + 21\beta^4 + \beta^6) - 7(1-\beta^2)((3+\beta^2)^2 + 3(4\beta)^2 + 5(4\beta^2)^2) = 576\beta^6$.
- `M3b_corr` (`C60c355a037-16c224`, `PROVED_EXACT_CERTIFICATE`, `clear_denominators[sos, sos]`): $|\beta| \le 1/2$에서 $\frac{\eta_{\mathrm{boost},\ge 3}^2}{u_0^2} \le \frac{64}{7(1-\beta^2)}\beta^6$ (`defined_where: ["1 - beta^2 != 0", "7 * (1 - beta^2) * (3 + beta^2)^2 != 0"]`).
- **초안 반례 기록 (`M3b` 초안, `C1689b187dc`, `REFUTED_EXACT`)**: 초안에서 `576/(7*9)`를 `64/63`으로 잘못 적은 오기를 `MathHarness 3.2.2`가 반례 `beta = 353552/932911`로 즉시 검출하였다. 원장 기록을 보존한 채 `64/7`로 정정하였다.
- `Lean 4.36.0` (`s25_upgraded_theorems.lean`): `boosted_planck_tail_cancellation`, `parseval_tail_nonneg` (`sorry` 0건).
- `Wolfram W3`: `eta_boost/u0` 수치 대조 `beta_0 = 0.072284 -> 1.1430158e-3`, `beta_max = 0.091367 -> 2.3095369e-3` (rust 구현 오차 `< 1e-15`).

## 실제 BRR 3개 영역 판정 및 독립 검증 (`REC v2` SHA-256 `c8f397c2...`, 126노트)
1. **초기 코시 슬라이스 (`z = 10,000 -> 1,100`, `direct35/late36` + `REC v2`)**:
   - 실제 `REC v2` 적분 광학 깊이 $\tau_{\mathrm{opt}}(10{,}000 \to 1{,}100) = 1342.0093$, $\tilde{\nu}(10{,}000) = 1814.19$.
   - `beta_max = 0.091367`에서 $\eta_{\mathrm{M3b}} = 2.3160\times 10^{-3}$.
   - 독립 `scipy.linalg.expm` (`L_ref = 20`, 126노트) 대조 12쌍 전수 `sound=True`:
     - `L=8, sigma_tilde=0.0`: oracle `1.756e-32` ≤ cert `1.279e-25` (관측오차 ≤ `2.963e-28`)
     - `L=8, sigma_tilde=1e-2`: oracle `9.634e-25` ≤ cert `2.878e-19` (관측오차 ≤ `6.665e-22`)
     - `L=8, sigma_tilde=1e-1`: oracle `9.672e-21` ≤ cert `3.813e-16` (관측오차 ≤ `8.830e-19`)
   - 따라서 `z = 10,000`에서의 유계 초기 고차 꼬리는 `L >= 8`에서 재결합 이전 배정밀도 이하로 자기정규화(`CERTIFIED_EARLY_DAMPED`)된다.
   - 구현 중 `cutoff_l <-> cutoff_l + 2` 경계 전단 결합과 `l=1 -> 3` 상향 전단 결합을 추가 보완하고 `expm` 오라클 12쌍 전수 `sound=True`를 확인하였다.
2. **중간 체크포인트 (`z = 795.482`, `BRR43` `cp22.json`, `f956a356...`)**:
   - 잔여 광학 깊이 $\tau_{\mathrm{opt}}(795.482 \to 20) = 0.0410$으로 감쇠가 소실된다. `carrier42` 노름 진단으로 저장된 대역($L_{\mathrm{cut}} < \ell \le 22$)의 Parseval 상계는 가능하나, 미저장 $\ell > 22$ 꼬리는 별도 Sobolev/정규성 사전조건 없이는 인증할 수 없다(`BAND_PARSEVAL_BOUNDED_TAIL_AWAITING_PRIOR`).
3. **후기 `REC -> REI` 이음매 (`z = 20.0`, `brr_joint_small_fixture.json` / `electron_state_from_rei`)**:
   - $x_e = 2.1035\times 10^{-4}$, $\tilde{\nu} = 6.228\times 10^{-5}$로 광자 각도 모멘트 사전조건 없이 거시 유체/전리 자료만으로는 $\eta$를 제한할 수 없어 `HOLD_AWAITING_ANGULAR_PRIOR`를 반환한다.
