# VigilODE S25 최종 보고서 (`FINAL_REPORT_KO`)

- **브랜치**: `research/vigilode-physics-s25-agy-af567c63` (동시 세션 `PID 1325928`의 `research/vigilode-physics-s25`로부터 격리)
- **작업트리**: `/home/cosmosapjw/worktrees/vigilode-physics-s25-agy-af567c63`
- **기준 S24 SHA**: `75f81d6fe714bf58084f72ff7a03ad4576cca87e` (구현 `1345d60e800def140f6ec0bb0e16f6f61c3e1ee8`)
- **백업 루트**: `/home/cosmosapjw/vigilode-preserved/physics-s25-agy-af567c63` (HDD 심볼릭 링크)
- **변경 범위**: `crates/rodas5p-integrators/examples/physics_s25/` 및 `research/vigilode_physics/s25/` 한정 (`Cargo.toml`, `Cargo.lock`, `crates/vigilode`, `src`, `tests`, `examples/physics_s24`, `20261231_s24` 변경 0줄 — `F1 zero_core_diff_guard` 확인)
- **공식 릴리스 상태**: **`HOLD`** (기본 솔버·공식 태그·BRR 원본·holdout 미변경)

## 1. 단계별 결과 요약 (`S0`–`F2`, 21단계)

| ID | 핵심 결과 (전 → 후) | 코드/근거 | 판정 | 원격 커밋 |
| --- | --- | --- | --- | --- |
| `S0` | S24 `SHA256SUMS` 12/12 OK, 8표 저장 재생 일치(`polar_max=6.937e-15`, 충격 음수 0, 주기8 `3.712e-11`, 편광 `1e-7→2.204e-09`) | [steps/S0/result.json](steps/S0/result.json) | `PASS_SCOPED` | `e4cb95d00` |
| `A1` | S24 `choose` 919건 정확 유리수 대조: `under_cert=119`, `over_order=48`, `term_low=335` (S24 격자 24건 0/0) | [a1_choose_audit.rs](../../../crates/rodas5p-integrators/examples/physics_s25/a1_choose_audit.rs), [steps/A1/result.json](steps/A1/result.json) | `FAIL_REPRODUCED` | `10579bbda` |
| `A2` | 바깥쪽 반올림 구간 + `BigUint` 정확 유리수 `choose_rigorous`: 1015건 불일치 `0`·포함 위반 `0`, `T=64` 성공/`T=128` 거부 유지 | [a2_rigorous_choose.rs](../../../crates/rodas5p-integrators/examples/physics_s25/a2_rigorous_choose.rs), [steps/A2/result.json](steps/A2/result.json) | `PASS_SCOPED` | `b30f4d5a2` |
| `A3` | 저차 4좌표 5종 오차 분해(`expm`·80자리 `Decimal`·Jones·RODAS5P), `p=4` 시간오차 `7.135e-06` → 차수 상승 중지 분기 | [a3_error_decomposition.rs](../../../crates/rodas5p-integrators/examples/physics_s25/a3_error_decomposition.rs), [steps/A3/result.json](steps/A3/result.json) | `PASS_SCOPED` | `6c1f683c9` |
| `B1` | 동일 `τ_opt=40.8`에서 `early↔late` 차 `0.4050`, `early↔mean` 차 `0.7289`; 불연속 분할 적분 `1.605e-13` vs 미분할 `3.761e-11` | [b1_timedep_nu.rs](../../../crates/rodas5p-integrators/examples/physics_s25/b1_timedep_nu.rs), [steps/B1/result.json](steps/B1/result.json) | `PASS_SCOPED` | `0f997b720` |
| `B2` | 축대칭 Bianchi I `24×24` 행렬 vs 64점 GL 최대차 `5.773e-14`, 4D 평행이동 누설 `0.0`, Misner `-8/15`·EMT 보존·3극한 | [b2_bianchi_i_derivation.rs](../../../crates/rodas5p-integrators/examples/physics_s25/b2_bianchi_i_derivation.rs), [steps/B2/result.json](steps/B2/result.json) | `PASS_SCOPED` | `989be968d` |
| `B3` | 전단 시 S24 최근접 상계 붕괴 3건 재현(`k=0,σ=0.8,L=2`: `0→5.115e-02`), `L=4..64` 고유값 `≤ μ_∞`, 영전단 가드 | [b3_shear_contractivity.rs](../../../crates/rodas5p-integrators/examples/physics_s25/b3_shear_contractivity.rs), [steps/B3/result.json](steps/B3/result.json) | `PASS_SCOPED` | `a4e3cefbc` |
| `B4` | 5조건 Tier 1/2 무한 꼬리 상계 전수 `≥ actual`, 미패딩 `L+1` 과소 추정 거부(`L_adj≥L+6`), 최대 `196170.2×` 협소화 | [b4_residual_adjoint_bound.rs](../../../crates/rodas5p-integrators/examples/physics_s25/b4_residual_adjoint_bound.rs), [steps/B4/result.json](steps/B4/result.json) | `PASS_SCOPED` | `7ca69f36f` |
| `B5` | 4영역 RODAS5P `L=20,p=12` vs 독립 각도적분(`N_μ=100`) 최대차 `2.421e-12`, 시간/각도 정련 분리, 미지원 거부 | [b5_bianchi_rodas5p.rs](../../../crates/rodas5p-integrators/examples/physics_s25/b5_bianchi_rodas5p.rs), [steps/B5/result.json](steps/B5/result.json) | `PASS_SCOPED` | `b9c9a2a99` |
| `C1` | 동일 저차 초기값 반례: Stokes `P3±` 차 `1.338e-02`, Fourier `P4±` 차 `2.374e-01`; `InitialTail::Unknown` 거부 | [c1_unknown_tail.rs](../../../crates/rodas5p-integrators/examples/physics_s25/c1_unknown_tail.rs), [steps/C1/result.json](steps/C1/result.json) | `PASS_SCOPED` | `62a29826f` |
| `C2` | BRR 개발 3건 감사(`HOLD_AWAITING_PRIOR`), 조건부 `η` 5종 일치, GL8 `100·P_8` 잔차 `2.72e-13` vs `L2=24.254`, 유한표본 거부 | [c2_conditional_eta.rs](../../../crates/rodas5p-integrators/examples/physics_s25/c2_conditional_eta.rs), [steps/C2/result.json](steps/C2/result.json) | `PASS_SCOPED` | `b00de0b44` |
| `C3` | 전달 이득 `ν=10: γ_cert=2.381e-04`, `ν=100: 2.202e-07`(전 6조건 `≥ expm(L=32)`), `est/cert` 분리·재적분 단락 거부 | [c3_tail_gain.rs](../../../crates/rodas5p-integrators/examples/physics_s25/c3_tail_gain.rs), [steps/C3/result.json](steps/C3/result.json) | `PASS_SCOPED` | `0bb7fc5e2` |
| `D1` | `FV4` 단시간 음수(`-2.357e-04`) vs `r=1` 비음수, 내부(`Y32`) `4.017` vs `1.991`, 평균/중심 차수 `1.998`, `M_4≥2Dh²` 장벽 | [d1_sphere_barrier.rs](../../../crates/rodas5p-integrators/examples/physics_s25/d1_sphere_barrier.rs), [steps/D1/result.json](steps/D1/result.json) | `PASS_SCOPED` | `48da79927` |
| `D2` | S24 `polar` 5종 실패(극환 min `-1.877e-02`, 평균 `L2` 차수 `1.993`), 비가시 alias 3종 `AliasUnobservableOnGrid`, 거부 가드 | [d2_polar_contract.rs](../../../crates/rodas5p-integrators/examples/physics_s25/d2_polar_contract.rs), [steps/D2/result.json](steps/D2/result.json) | `PASS_SCOPED` | `3bae81ad9` |
| `D3` | 쌍별 반대칭 `SphereFctFv4`(무클리핑·무재정규화) 발산차 `4.547e-13`, 충격 `min≥0`, 평활 제한기 `0.0`, `dt>dt_pos` 거부 | [d3_sphere_fct.rs](../../../crates/rodas5p-integrators/examples/physics_s25/d3_sphere_fct.rs), [steps/D3/result.json](steps/D3/result.json) | `PASS_SCOPED` | `781f5ee7c` |
| `D4` | 6장족×3격자(18행) 전수 `min≥0`·표류 `<1e-12`, 내부(`16→32`) 평활 `4.002`·회전 `3.954`(제한기 `0.0`), 경로 선택기 | [d4_sphere_suite.rs](../../../crates/rodas5p-integrators/examples/physics_s25/d4_sphere_suite.rs), [steps/D4/result.json](steps/D4/result.json) | `PASS_SCOPED` | `8f3d99a0d` |
| `E1` | 정확 유리수: `R<1/6` 보편 불가, `[1/6, 0.18377)` 5점만 비음수·7점 `w_2<0`, `[0.18377, 1/5)` 7점 `m=1` 비음수, 목표 열거형 | [e1_moment_obstruction.rs](../../../crates/rodas5p-integrators/examples/physics_s25/e1_moment_obstruction.rs), [steps/E1/result.json](steps/E1/result.json) | `PASS_SCOPED` | `d7d79c518` |
| `E2` | `4.5/5.5·r*` 반올림 점프, 짧은 반복호출(`r≈0.25`) `6.09`차 저하 vs 단일 `r*` `8.87`차, 비등방 `1.084e-08`, `m=2000` 표류 `1.377e-13` | [e2_periodic_regimes.rs](../../../crates/rodas5p-integrators/examples/physics_s25/e2_periodic_regimes.rs), [steps/E2/result.json](steps/E2/result.json) | `PASS_SCOPED` | `811b07d1c` |
| `E3` | ABAB 비트-동등(`to_bits`) 가속비: `2D-64²: 7.34×`, `3D-32³: 5.95×`, `3D-48³: 7.32×`; 미달 `19`건 `TARGET_NOT_REACHED` 분리 | [e3_consumer_cost.rs](../../../crates/rodas5p-integrators/examples/physics_s25/e3_consumer_cost.rs), [steps/E3/result.json](steps/E3/result.json) | `PASS_SCOPED` | `821e34e00` |
| `F1` | 통합 게이트 12종·CLI 11항목 PASS, `physics_s25` `rustc` 경고 `0`·F1 `clippy/fmt` `0`, S24/MOL 회귀, 원장 19건 커밋 해시 일치 | [f1_integration_gate.rs](../../../crates/rodas5p-integrators/examples/physics_s25/f1_integration_gate.rs), [steps/F1/result.json](steps/F1/result.json) | `PASS_SCOPED` | `3f1b35ba9` |
| `F2` | 최종 보고서·`reproduce_s25.sh`·외부 보존본(`S25-source.tar.zst`·`S25.bundle`·`S25-evidence.tar.zst`)·별도 디렉터리 복원 검증 | [steps/F2/result.json](steps/F2/result.json) | `PASS_SCOPED` | *(push.tsv 참조)* |

## 2. 미해결 반례 및 정직한 적용 한계

- **실입력 초기 고차 모멘트(`C2`)**: 허용된 BRR 개발 자료(`q18`, `brr_joint`, `hierarchy.py`)에는 초기 꼬리 `η` 사전조건이 없어 실입력 인증은 **`HOLD_AWAITING_PRIOR`**다.
- **비가시 Alias(`D2`)**: Gauss 절점의 `P_N(μ)`, 중점 격자의 `cos(Nθ)`, 경도의 `cos((M+m)φ)`는 표본 잔차가 0이므로 검출을 약속하지 않고 **`AliasUnobservableOnGrid`**로 남긴다.
- **구면 극환 및 영점 접촉(`D1`, `D4`)**: 위경도 격자 극환의 비대상(`Y_1^1` 포함) 항은 1차 한계를 가지며, `D4`의 `zero_grazing_smooth`에서 극환이 포함된 `err_away_zero` 차수가 `0.904`로 관측되었다(내부 `[π/6, 5π/6]` 평활·회전 장은 `4.002`, `3.954`). 극환 4차 동시 요구는 `select_verified_sphere_route`가 거부한다.
- **주기 4차 비음수 장벽과 짧은 반복 호출(`E1`, `E2`)**: `R < 1/6`에서는 임의 폭 비음수 정수 격자 커널도 4차 모멘트를 정합할 수 없다. 고정 끝점 8차 분할은 짧은 반복 호출(`r≈0.25`)에서 ~6차로 저하되므로 임의 호출에 8차를 확대 주장하지 않는다.
- **기존 베이스라인 관찰(`F1`)**: `epoch_v2_source_baseline_contracts` (`solve.rs` 133604 vs 동결핀 127741, 조상 커밋 `5fb90bcf1`), 상속된 sparse-checkout에 미포함된 `epoch_v3` JSON, 기존 V11 자격 실패 기록(`mol_sphere` 3/4, `mol_cartesian` 4/5), 기존 lib `clippy` lint 99건은 기준 보존 규칙에 따라 무수정 유지했다.
- **수명주기 미달 분리(`E3`)**: 목표오차 미달 사례 `19`건은 `TARGET_NOT_REACHED`로 분리해 가속비 산정에서 제외했다.

## 3. 재현 및 복원 조건

- **빠른 저장 재생**: `bash research/vigilode_physics/s25/reproduce_s25.sh`
- **네이티브 Rust 재검증 포함**: `bash research/vigilode_physics/s25/reproduce_s25.sh --native`
- **보존본 구분** (`$backup/final/<FINAL_SHA>/`):
  - **`S25-source.tar.zst`**: **단독 복원 가능**한 전체 소스·원장 스냅숏(`git archive`).
  - **`S25.bundle`**: **증분 번들**이며, 복원 시 기준 커밋 `75f81d6fe714bf58084f72ff7a03ad4576cca87e`가 필요하다(단독 복원본이 아님).
  - **`S25-evidence.tar.zst`**: 외부 원자료(`raw/`) 및 단계별 영수증(`push.tsv`, `SHA256SUMS`) 묶음(중첩 `.tar.zst` 없음).

## 4. 다음 최소 실험

1. **BRR 실입력 `η` 사전조건 확보(`C2` 후속)**: 실제 초기 조건 생성기에서 Sobolev/에너지 상한 `S_m` 또는 `I_max`를 내보내는 스키마 계약을 추가해 `HOLD_AWAITING_PRIOR` 해소 가능성을 판정한다.
2. **기울어진(tilted) Bianchi I 및 공간 비균질 파수(`B2`/`B5` 후속)**: `k_⊥ != 0`(`m != 0` 방위각 결합) 최소 2차/4차 행렬을 독립 2D 구적 미분과 대조해 적용 범위를 확장한다.
3. **구면 극환 차수 저하 없는 비위경도 격자 후보(`D4` 후속)**: cubed-sphere 또는 icosahedral/HEALPix 면 플럭스 FCT 후보를 동일 6장족으로 비교한다.

## 5. 업그레이드 수학 모듈 기반 3대 문제 확장 해결 (`G1`–`G3`)

`MathHarness 3.2.2`(원장 87건 `verify strict=true` 통과), `Lean 4.36.0`(순수 코어 10/10 정리 + Mathlib 커널 3건, `sorry` 0건), `Wolfram/xAct`(`xTensor`, `xCoba` CAS 기호 검증 W1–W3 잔차 0)를 결합해 3대 핵심 문제를 `G1`–`G3`로 구현·검증하였다.

| ID | 문제 및 핵심 결과 | 코드/근거 | 판정 | 원격 커밋 |
| --- | --- | --- | --- | --- |
| `G1` | 시간 의존 Bianchi I 2-블록 감쇠 Metzler + 수반 폐쇄 상계: `osc_shear_nu25`에서 `B4` 대비 T1 `119.34×`·T2 `49.18M×` 협소화(`true=2.378e-12 ≤ T2=3.628e-12`), `expm(L=40)` 6조건 전수 sound | [g1_bianchi_damped_closure.rs](../../../crates/rodas5p-integrators/examples/physics_s25/g1_bianchi_damped_closure.rs), [s25_upgraded_theorems.lean](formal/s25_upgraded_theorems.lean), [steps/G1/result.json](steps/G1/result.json) | `PASS_SCOPED` | `48cb22a68` |
| `G2` | `SphereFctSspRk104`(2-pass Zalesak + 볼록 10단 4차 SSP): 시간차수 `4.10`(`30` vs `177` 스텝), `32→64` 내부차수 `smooth_pos=4.372`·`rotated_smooth=3.987`, `18/18`행 `min≥0`·`\|표류\|≤7.674e-13`·평활 제한기 `0.0` | [g2_sphere_fct_rk4.rs](../../../crates/rodas5p-integrators/examples/physics_s25/g2_sphere_fct_rk4.rs), [steps/G2/result.json](steps/G2/result.json) | `PASS_SCOPED` | `01f872f60` |
| `G3` | 실제 BRR `REC v2`(126노트, `c8f397c2...`) + boosted Planck(`β_max=0.091367`, `M3b_corr=64/7`) 3영역 판정: `z=10,000→1,100`(`τ=1342.01`) `L=8` 관측오차 `≤8.83e-19`(`expm` 12쌍 전수 sound); `cp22`(`z=795`) Parseval 대역만 유계; `z=20` REI `HOLD_AWAITING_ANGULAR_PRIOR` | [g3_brr_real_tail_bounds.rs](../../../crates/rodas5p-integrators/examples/physics_s25/g3_brr_real_tail_bounds.rs), [steps/G3/result.json](steps/G3/result.json) | `PASS_SCOPED` | *(push.tsv 참조)* |

### 정식 증명 원장 상태 (`MathHarness 3.2.2`, `ledger_status`만 보고)
- `M1a` (`C22edd4ec02`): `PROVED_EXACT_CERTIFICATE` (`identity`), `defined_where: ["(2 * l + 1) * (2 * l + 3) != 0", "(2 * l - 1) * (2 * l + 1) != 0"]`
- `M1b` (`C154b0f8ae0`): `PROVED_EXACT_CERTIFICATE` (`identity`), `defined_where: ["(2 * l + 1) * (2 * l + 3) != 0", "(2 * l - 1) * (2 * l + 1) != 0"]`
- `M1c` (`Cb00ab214b1`): `PROVED_FORMAL_KERNEL` (Lean 4.36.0 `mh_b00ab214b16055bc`, 표준 공리)
- `M1c_pos` (`C78ec2aa55c`): `PROVED_EXACT_CERTIFICATE` (`sos_deep`)
- `M2a` (`C215340cb4c`): `PROVED_FORMAL_KERNEL` (Lean 4.36.0 `mh_215340cb4c5c3202`, 표준 공리)
- `M2b` (`C57356e8fd3`): `PROVED_FORMAL_KERNEL` (Lean 4.36.0 `mh_57356e8fd345a6b3`, 표준 공리)
- `M3a_corr` (`C534225e8c9`): `PROVED_EXACT_CERTIFICATE` (`identity`)
- `M3b_corr` (`C60c355a037-16c224`): `PROVED_EXACT_CERTIFICATE` (`clear_denominators[sos, sos]`), `defined_where: ["1 - beta^2 != 0", "7 * (1 - beta^2) * (3 + beta^2)^2 != 0"]`
- `M3b` 초안 (`C1689b187dc`): `REFUTED_EXACT` (초안 `64/63` 오기를 반례 `beta = 353552/932911`로 검출 → `64/7` `M3b_corr`로 정정)
- `Wolfram/xAct` W1–W3 결과는 CAS 기호 근거로만 기록하며 증명 상태로 표기하지 않는다.
