# VIGILODE-RC-SAFE-MASS 최종 연구 보고서 (2026-12-13 KST)

## 1. 기준 원천 및 권한 요약
- **저장소**: `cosmosapjw-quantum/vigilode`
- **기준 브랜치/커밋**: `research/vigilode-rc-rows-20261212` @ `928f9952aba9da27ef0e41bc6ecc7fecc5fb10a8`
- **기준 tree / crates tree / parent**: `1065bf902a23cdcd5eeebe9d406b3058a0df30f0` / `27d5ff57f72a1338cf9c6d24a042a92ef72f7066` / `330cfca17d32457ebbe360cd00d9904e9c2ac6f7`
- **외부 기준 영수증**: `/home/cosmosapjw/vigilode-preserved/20261212-rc-rows/PUBLISHED_CLOSEOUT.json` (SHA-256 `89e13d950b6b078704cf7f4d7cbd9bfdf257acfb11cc12dce9c02ee7a8def3ea`, 대조 완료)
- **연구 브랜치**: `research/vigilode-rc-safe-mass-20261213` (독립 전체 worktree, 기존 사용자 작업 및 `20261212_rc_rows` 원본 불변)
- **공식 릴리스 상태**: `0.3.0-exp.2` **HOLD** 유지. Production default 자동 승격 없음, Epoch v3 고정 파일 120개 무수정, OQ-6 유지(확인 corpus/holdout 미생성·미열람, `G-E3-6` 미실행), `band_as_dense` 별도 후속 단위 분리.

---

## 2. R1–R10 이론 연구 루프 요약 (`DERIVATION.json`, `EXACT_EQUIVALENCE_RECEIPT.json`)

- **R1 (Stage Algebra 매핑)**: `M y' = F(t, y)`에 대한 fast client 경로 `W = M/(h γ) - J`, 변환 단계 방정식 `W u_i = F(t + c_i h, y + Σ a_ij u_j) + M Σ (c_ij/h) u_j + h γ_i F_t`, 매립 오차 `u_8`, dense 다항식 `P(t)`, W-filter 결함 `(h/2)(M P'(t_m) - F(P(t_m)))`를 `rodas5p_fast.rs`, `rodas5p_fast_dense.rs`, `mass_dense.rs`에 1:1 매핑하고, 기존 `n <= 64` 경로의 비유한 RHS/해 미검사와 `linearize` 실패 시 stale factor 미무효화 결함을 식별함.
- **R2 (Tiny 반례 및 ADV-08 정상-W 함정)**: `μ = 2^-1074`, `M = k μ I`, `F = k μ 1`, `h = 2^-16`에서 `k ∈ {1,2,3,4,8,16,32,256,4096}` 전 배수를 `fixtures/rodas5p_coefficients_snapshot.json`으로부터 독립 재구성함. `k = 2`에서 `y(h) = -1.3804804505036017e-5` (정확해 `+1.52587890625e-5`, 부호 반전, `K_8 = 0`, `WRMS = 0`)를 재현함. 나아가 `ADV-08`(`h = 2^-55, M = 2μ` 직접 클라이언트 및 `h = 2^-39, M = 1737μ` 공개 API)에서는 `W` 자체가 **정규수(normal)** (`1/W` 유한 → `faer` `n=65, 180`에서도 거짓 성공!)인데 stage RHS subnormal 양자화로 `K_8 = 0`, `η = 0`이 되어 부호 반전(190.5% 오차) 또는 `0.128%` 상대오차를 내는 반례를 구성함. 이는 R6의 "단순 LU 잔차 검사만으로 Tiny 해결 불가"를 엄밀히 입증함.
- **R3 (Split 반례 및 `faer` 경계 닫힌형)**: `λ = 0.5894751544057045`, `c = 1 - λ`, `a = 2^900`, `b = 2^p` (`p = -100, -174, -175, -200`)에서 80자리 Decimal로 `q_8(λ) = 0` 근 구간을 검증함. 소거 승수 소실 시 `η_2 = (1-λ)/(3-λ) = 0.170305...`, `faer` 역수곱 `p = -175`에서는 `fl(1/W_00)` 올림으로 `l_10 = 2μ`가 되어 `U_11 = W_11(2λ - 1)`, `w = λ/(2λ-1) = 3.2940717...`, `η_2 = (1-λ)/(1+λ) = 0.258277...`를 닫힌형으로 도출·검증함. 비-2거듭제곱 `p = -174` (`ADV-09`, `a = 1.5·2^900, b = 1.3·2^-174`)에서 52비트 유효숫자 소실(`|l·W_00 - W_10|/|W_10| = 15.4%`)을 확인함.
- **R4 (실수식 대각 등가성 증명)**: 고정 가역 대각 `D = diag(d_i)` (`d_i > 0`)에 대한 좌측 방정식 변환 `(M', F', J', F_t') = (DM, DF, DJ, DF_t)`이 상태변수 `y`를 변경하지 않고 모든 8단계 `u_i`, `y_new`, `u_8`, dense 다항식, W-filter, 차분 `F_t`, FD Jacobian과 정확히 가환함을 Python 유리수 연산(`DERIVATION.json`) 및 `mathharness` 커널 정확 항등식 증명(`EXACT_EQUIVALENCE_RECEIPT.json`, `C1083fe5222`, `C0763b14073`, `C1e23aecd92`)으로 검증함.
- **R5 (binary64 2-인수 정규 변환)**: 모든 지수 `p ∈ [-1074, 1023]`(2098개)에 대해 `k = clamp(-p, -1022, 1022)`, `j = -p - k`로 두 정규수 2거듭제곱 인수 `(2^k, 2^j)`와 역인수 `(2^-k, 2^-j)`를 구성하여 전수 검증함. `-0.0` 부호 비트 보존, 비가역 subnormal(`3·2^-52` under `2^1023`) 및 overflow 즉시 거부, 실패 시 출력 버퍼 `NaN` 오염을 확인함.
- **R6 (행별 참잔차 및 행 내 상쇄 검출)**:
  - **Skeel (1979) / Higham Thm 9.4 행별 후방오차**: `η_i = |b_i - (Wx)_i| / (|b_i| + max(Σ_j |W_ij x_j|, ||W_{i,:}||_∞ ||x||_∞))`를 `frexp` 정수 지수 재스케일 폴백으로 구현하여 `2^1023` overflow와 subnormal underflow 모두에서 정확·불변(`D` 좌곱 불변)하도록 설계함. 디리클레 경계 대수행(`x_0 ≈ 0`, `||x||_∞ ≈ 10^-4`)에서 부분 피벗팅이 유발하는 순수 성분별 분모의 거짓 양성(`5e-8`)을 제거하면서도 `Split(-175)` (`~0.26`), `Split(-200)` (`~0.17`), `ADV-09` (`~0.08`), Higham `ADV-12` (`0.333`)를 `10^10`배 여유로 검출함.
  - **Higham Ch.9 Schur 보완 유의성 조건**: 256-노드 반응확산 DAE(`syn_diag_dae_256`)의 기하급수 감쇠 그린함수 fill-in(`9.88e-324`)처럼 `|a_ik| max_{j>k} |U_kj| <= u_mach |U_kk| ||W_{i,:}||_∞`인 1 ULP 미만 무해 승수와 `Split(-175/-200)`의 `O(1)` 손실 승수를 정확히 분리함.
  - **행 내 극단 비율 상쇄 (`ADV-07`)**: `M = [[1, 2^150, -2^150], [0, 1, 0], [0, 0, 1]] ⊕ I`에서 행 정규화만으로는 `η ≈ 1.97e-31`, `WRMS ≈ 6.1e-14`이면서 `y_0 = 0` (100% 운동 소실) 거짓 성공이 발생함. 피벗 정규화 불확실성 `u_mach · max(den_comp, 4·rhs_bound_q) / |U_kk| > 0.25 · eff_scale_k`로 `10^36`배 여유로 검출함.
- **R7 (질량 0행 및 특이 `M` vs 특이 `W`)**: 질량행이 0인 대수행은 `M`에서 스케일을 유도할 수 없으므로 `RowScalePlan::from_mass`가 명시적 유한 비영 힌트 없이는 구성 단계(`ZeroMassAndHintRow`)에서 거부함. 특이 `M`이지만 비특이 `W`인 index-1 DAE는 통과하고, 특이 `W`(0행·랭크-1 `[[3.7, 6.29], [3.7, 6.29]]`·`2^-60` 근특이)는 `ZeroPencilRow`/`ZeroOrUnderflowPivot`으로 거부함.
- **R8 (생산자 선행 underflow 분리)**: `M = μ`, `F = fl(μ/4) = 0.0`에서 표현된 `0.0`으로부터 원래 `μ/4`를 추정·복구하지 않음 (`producer_prior_loss`). 생산자 측 정규화 빌더 `RowScalePlan::build_prescaled_problem`을 통해 원천에서 정규화 단위로 생성할 때만 정확해 `0.25·h`를 복구함.
- **R9–R10 (독립 비판 검토 및 채택 판정)**:
  - **Candidate A (`MassSafetyMode::SafeDefault`)**: **`RESEARCH_ACCEPT_WITH_LIMITS`** — 255조건 주 행렬 거짓 성공 `34 → 0`, 기존 정확 `51/51` 비트 동일 보존, 전 C7 회귀·0-할당·Epoch v3 통과, 신규 적대 사례 거짓 성공 `0`. 단, 매 solve마다 밀집 `O(n^2)` 잔차 스캔 수행으로 `n=64`에서 `4.10x`, `n=65`에서 `2.04x`, `n=180`에서 `1.92x` 실행시간 오버헤드 존재(정상 스텝 수·할당 `0 req/0 B`은 동일).
  - **Candidate B (`mass_scaling` opt-in)**: **`RESEARCH_ACCEPT_WITH_LIMITS`** — 255/255 정확 복구(`max end/peak = 5.551e-17`, `max constraint = 8.327e-17`, 거짓 성공 `0`, `243/255` 단위 대조 비트 동일, `12/255` `Tiny(3)` 의미 정확 `max_diff = 1.033e-19`), `Problem` 전 설정 보존, 실패-안전 `RowScaledMassWorkspace`. 단, opt-in 유지(대수행 힌트 명시 필요, 행 내 극단 비율 `ADV-07`은 행 변환으로 해소 불가하므로 Candidate A가 안전 거부, 총 비용 `guard` 대비 `2.10x–4.80x`).
  - **공식 `0.3.0-exp.2` 릴리스**: **`HOLD`** 유지.

---

## 3. 실제 수정·추가 코드 목록
Epoch v3 고정 120개 파일(`solve.rs`, `rodas5p-integrators/src/lib.rs`, `problem.rs` 등)은 **단 한 바이트도 수정하지 않음**.
- `crates/rodas5p-integrators/src/client_stage.rs`: `StageLinearSystem`에 기본 no-op 훅 3개 추가 (`configure_step_scales`, `set_auxiliary_rhs_scale`, `observe_stage_rhs_assembly`).
- `crates/rodas5p-integrators/src/stage_clients/mass_dense.rs`: Candidate A(`MassSafetyMode`, `MassArithmeticDefectKind`, `MassArithmeticDefect`, `SafeDefault` 방어 18종, `safe_lu_in_place`, Higham Schur 유의성 검사, `frexp` overflow/underflow-safe Skeel 행별 잔차, 피벗 정규화 상쇄 검사, `linearize`/`factor`/잔차 실패 시 factor 무효화, 0-할당 사전할당 버퍼) 구현.
- `crates/rodas5p-integrators/src/stage_clients/mod.rs`: 신규 안전 타입 재노출.
- `crates/rodas5p-integrators/src/rodas5p_fast.rs`: `mass.is_some()` 경로에만 `rhs_abs_bound_quarter` 추적, stage RHS/계수 비유한 검사, 훅 전달 (비질량 경로 0 변경·비트 동일).
- `crates/rodas5p-integrators/src/rodas5p_fast_dense.rs`: `DenseSink::estimate` 질량 경로에 비유한 검사, `0.25`-스케일 결함 가산 상계, `|h γ|` 보조 스케일 설정 및 무조건 `1.0` 복원 추가.
- `crates/vigilode/src/mass_scaling.rs` (신규), `crates/vigilode/src/lib.rs`, `crates/vigilode/src/mass_fast.rs`: Candidate B (`MassScaleError`, `RowScalePlan`, `transform_problem`, `build_prescaled_problem`, `Rodas5p::solve_row_scaled[_with_hints]`, `VigilODE::solve_mass_fast_row_scaled[_with_hints]`, 실패-안전 `RowScaledMassWorkspace`).
- `crates/vigilode/tests/mass_safe_regression.rs` (신규): C2 red regression(수정 전 실패 증거 보존) + Candidate A/B/stale-factor 통합 회귀 테스트.

---

## 4. C2 Red Regression 및 C5 255조건 주 행렬 결과
- **C2 수정 전 `guard` (`928f9952a`) Red Regression**: `exit_code = 101` (1 pass / 3 fail: `Tiny(2)` `err=2.906e-5`, `Split(-175)` `err=2.029e-7`, `ADV-07` `err=1.526e-5`), 원시 로그 `raw/c2_red_regression/` 보존.
- **C5 85문제 × 3모드 = 255조건 × 4arm = 1020행 (`debug == measurement` 바이트 동일, 양 공개 API `Rodas5p::solve` & `VigilODE::solve_mass_fast` 1020/1020 비트 동일)**:

| Arm | 정확 (`accurate_unscaled` / `accurate_recovery`) | 거짓 성공 (`wrong_endpoint` / `wrong_dense`) | 안전 거부 (`safe_refusal`) | 단위 대조 비트 동일 | 최대 종점/dense/제약 오차 |
| --- | ---: | ---: | ---: | ---: | --- |
| `unit` (대조) | 255 | 0 | 0 | 255/255 | `5.551e-17` / `5.551e-17` / `8.327e-17` |
| `guard` (`928f9952a`) | 51 | **34** | 170 | 51/255 | (34건 거짓 성공 최대 `2.906e-5`) |
| **Candidate A** | **51** (`guard` 51건과 100% 비트 동일) | **0** | **204** | 51/255 | (정확 51건 무회귀) |
| **Candidate B** | **255** (복구) | **0** | **0** | **243/255** (+ `Tiny(3)` 12건 의미 정확) | `5.551e-17` / `5.551e-17` / `8.327e-17` |

- **비트 차이 12건 (`Tiny(3)`) 별도 검증**: `Tiny(3)` (`n ∈ {1, 64, 65, 180} × {end, off, wf}`)은 `M = 3μ = 1.5 · 2^-1073`이 `D = 2^{1073}`로 정규화되어 `M' = 1.5`, `F' = 1.5`가 되며(`unit`은 `M=1, F=1`), 부동소수점 반올림 1 ULP 차이(`max_unit_diff = 1.033e-19 <= 1e-12`)만 존재하고 12건 모두 목표 시각 도달·종점·129점 dense 오차 `<= 5.551e-17`로 의미적으로 정확함.

### 기존 거짓 성공 34건 개별 처리 표
- `Split(-175)` (`n=2, 64, 65, 180` × `end, off` = **8건**): `guard` 오차 `4.943e-7` → **Candidate A**: 8/8 `safe_refusal`, **Candidate B**: 8/8 `accurate_recovery` (`err = 1.152e-19..1.254e-19`, `unit` 비트 동일).
- `Split(-200)` (`n=2, 64, 65, 180` × `end, off` = **8건**): `guard` 오차 `4.943e-7` → **Candidate A**: 8/8 `safe_refusal`, **Candidate B**: 8/8 `accurate_recovery` (`err = 1.152e-19..1.254e-19`, `unit` 비트 동일).
- `Tiny(2)` (`n=1, 64` × `end, off, wf` = **6건**): `guard` 오차 `2.906e-5` (부호 반전) → **Candidate A**: 6/6 `safe_refusal`, **Candidate B**: 6/6 `accurate_recovery` (`err = 2.372e-19`, `unit` 비트 동일).
- `Tiny(4)` (`n=1, 64` × `end, off, wf` = **6건**): `guard` 오차 `3.441e-6` → **Candidate A**: 6/6 `safe_refusal`, **Candidate B**: 6/6 `accurate_recovery` (`err = 2.372e-19`, `unit` 비트 동일).
- `Tiny(4096)` (`n=1, 64` × `end, off, wf` = **6건**): `guard` 오차 `7.708e-9` → **Candidate A**: 6/6 `safe_refusal`, **Candidate B**: 6/6 `accurate_recovery` (`err = 2.372e-19`, `unit` 비트 동일).
- **합계**: 기존 34건 전부 Candidate A에서 **34/34 안전 거부(`0` 거짓 성공)**, Candidate B에서 **34/34 정확 복구(`0` 거짓 성공, `34/34` `unit` 비트 동일)**.

---

## 5. C6 신규 적대적 입력 (`ADV-01`..`ADV-12`, 249행, `debug == measurement` 바이트 동일)
- **Candidate A / Candidate B 거짓 성공**: **0건**.
- **신규 발견한 기존 `guard` 및 단순 행 정규화의 실패**:
  - `ADV-07` (행 내 `2^150` 상쇄): 기존 `guard` **12/12 거짓 성공** (`y_0 = 0`, 100% 운동 소실)뿐 아니라, **Candidate A 없이 행 정규화만 적용한 `naive_rows_legacy_guard`도 4/4 거짓 성공**(`n=3, 64, 65, 180`). Candidate A 및 Candidate B(내부 Candidate A 결합)는 **24/24 `safe_refusal`** (`WithinRowCancellationLoss`).
  - `ADV-08` (정상-`W` / subnormal-RHS 함정): `h=2^-39, M=1737μ` 공개 API 및 `h=2^-55, M=2μ` 직접 클라이언트에서 `guard`는 **`n=65, 180` (`faer`)까지 포함해 24/24 거짓 성공**! Candidate A는 24/24 `safe_refusal`, Candidate B는 24/24 `accurate_recovery`.
  - `ADV-09` (비-2거듭제곱 `p=-174`, `a=1.5·2^900, b=1.3·2^-174`): `guard` 8/12 거짓 성공(`end`/`off`), 4/12 `safe_refusal`(`wf`); Candidate A 12/12 `safe_refusal`; Candidate B 12/12 `accurate_recovery`.
- **기타 전수 검증 (`ADV-01..06, 10..12`)**:
  - `ADV-01` (장시간 다중스텝 비선형 DAE `t ∈ [0, 2.5]`): Candidate B `9/9` `accurate_recovery` (`accepted_steps >= 184`).
  - `ADV-02` (비대각 결합 Jacobian) & `ADV-03` (비자율 명시 `F_t`, 차분 `F_t`, FD Jacobian+차분 `F_t`): Candidate A 안전 거부, Candidate B 전건 `accurate_recovery`.
  - `ADV-04` (역방향 적분): raw `(1, 0)` 전 API `InvalidInput` + 0 callback; 직접 client `-inv_h_gamma` 정상 정확·tiny 거부; 시간역전 DAE `τ = 1-t ∈ [0, 1]` Candidate B `accurate_recovery`.
  - `ADV-05` (대수 0행): 힌트 누락 시 구성 거부(`setup_refusal`), `2μ` 대수행 Candidate A 안전 거부 / Candidate B 힌트 복구.
  - `ADV-06` (특이 `M` / 특이 `W` / 근특이 `2^-50, 2^-60`): index-1 특이 `M` 통과, 0행 `W` 및 랭크-1 `[[3.7, 6.29], [3.7, 6.29]]` 거부, 근특이 거짓 성공 0건.
  - `ADV-10` (raw Inf/NaN, 비가역 `3·2^-52`, 생산자 소실 `μ/4`, prescaled, `-0.0`): 전건 기대 분류 일치(`producer_prior_loss` 분리, `build_prescaled_problem` 정확 복구, `-0.0` 비트 보존).
  - `ADV-11` (Recoverable RHS/Jacobian 재시도) & `ADV-12` (재분해 실패, Higham 잔차 실패 `[[1, 1e18], [1, 1]]` 후 factor 무효화, `linearize` 실패, `RowScaledMassWorkspace` 8회 캐시 히트·실패 후 복구): 전건 통과.

---

## 6. C7 회귀·기능 행렬·포맷·Clippy (`raw/c7_regression_summary.json`)
- `cargo fmt --all --check`: `exit 0` (차이 0).
- `dev` 프로필: `vigilode` 7개 통합 스위트 **64 pass / 0 fail**, `mass_scaling::tests` **5 pass / 0 fail** (69 filtered), `rodas5p-integrators` 4개 통합 스위트 **13 pass / 0 fail / 1 ignored** (`af5a_record_pre_edit_baseline`), `stage_clients::mass_dense::tests` **3 pass / 0 fail** (156 filtered).
- `measurement` 프로필: `vigilode` **64 pass / 0 fail**, `rodas5p-integrators` **13 pass / 0 fail / 1 ignored**.
- 핵심 정상 계약 100% 통과: `mass_range_regression`, `mass_fast_contracts`, `epoch_v3_mass_default_witness`, `default_path_golden` (11/11), `mass_dense_alloc_contracts` (0 req/0 B & `faer_factor_bits` 비트 동일), `epoch_v3_source_baseline_contracts` (Epoch v3 120개 파일 및 AST 매니페스트 불변), `mass_banded_sparse_client_contracts`.
- 기능 행렬 (`--no-default-features`, `--features research-gates`, 기본 `vigilode`, `--features polynomial-events,structured`): 4/4 `exit 0`.
- `cargo clippy`: `exit 0`, **수정·신규 코드 경고 0건** (기존 미수정 코드 경고 84건은 기존 상태 유지).

---

## 7. C8 비용·할당·메모리 계측 (`COST_SUMMARY.json`, `raw/cost-measurement.jsonl.gz`)
`--profile measurement`, 단일 스레드, `taskset -c 0` CPU0 고정, 12블록 균형 라틴 방진(144행), `band_as_dense` 제외, 정상 반응확산 DAE `t ∈ [0, 0.25]` (`wf` 모드, 전 arm 최종 상태 비트 동일, `rhs_calls`/`jacobian_builds`/`rejected_steps` 완전 동일):

| `n` | Arm | `factor` 중앙값 (대 `guard`) | `8-stage solve` 중앙값 (대 `guard`) | 전체 solve 중앙값 (대 `guard`, IQR) | 직/정상루프 할당 | 전체 할당 중앙값 | Peak RSS 중앙값 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | `unchanged_control` | 7.78 µs (`0.977x`) | 5.99 µs (`1.006x`) | 0.349 ms (`0.994x`, 0.110) | `0 / 0 B` | 84 / 270 KB | 5,102 KB |
| 64 | `guard` (`928f9952a`) | 7.94 µs (`1.000x`) | 5.98 µs (`1.000x`) | 0.342 ms (`1.000x`, 0.000) | `0 / 0 B` | 84 / 270 KB | 5,180 KB |
| 64 | `candidate_a` | 16.91 µs (`2.099x`) | 42.44 µs (`7.118x`) | 1.431 ms (`4.103x`, 0.527) | `0 / 0 B` | 91 / 306 KB | 5,300 KB |
| 64 | `candidate_b` | 17.07 µs (`2.109x`) | 42.12 µs (`7.029x`) | 1.669 ms (`4.803x`, 0.460) | `0 / 0 B` | 98 / 345 KB | 5,484 KB |
| 65 | `unchanged_control` | 26.98 µs (`1.000x`) | 21.78 µs (`0.994x`) | 0.851 ms (`0.988x`, 0.367) | `0 / 0 B` | 86 / 281 KB | 5,488 KB |
| 65 | `guard` (`928f9952a`) | 27.41 µs (`1.000x`) | 21.55 µs (`1.000x`) | 0.904 ms (`1.000x`, 0.000) | `0 / 0 B` | 86 / 281 KB | 5,500 KB |
| 65 | `candidate_a` | 36.01 µs (`1.308x`) | 59.66 µs (`2.703x`) | 1.808 ms (`2.040x`, 0.250) | `0 / 0 B` | 92 / 318 KB | 5,648 KB |
| 65 | `candidate_b` | 36.48 µs (`1.337x`) | 59.70 µs (`2.741x`) | 2.032 ms (`2.255x`, 0.375) | `0 / 0 B` | 99 / 357 KB | 5,832 KB |
| 180 | `unchanged_control` | 235.6 µs (`1.005x`) | 81.1 µs (`0.988x`) | 8.010 ms (`0.985x`, 0.043) | `0 / 0 B` | 93 / 1,641 KB | 7,270 KB |
| 180 | `guard` (`928f9952a`) | 235.3 µs (`1.000x`) | 81.4 µs (`1.000x`) | 8.107 ms (`1.000x`, 0.000) | `0 / 0 B` | 93 / 1,641 KB | 7,304 KB |
| 180 | `candidate_a` | 305.0 µs (`1.291x`) | 315.9 µs (`3.819x`) | 15.924 ms (`1.923x`, 0.140) | `0 / 0 B` | 99 / 1,907 KB | 7,902 KB |
| 180 | `candidate_b` | 299.2 µs (`1.274x`) | 309.6 µs (`3.823x`) | 17.000 ms (`2.100x`, 0.149) | `0 / 0 B` | 106 / 2,183 KB | 9,214 KB |

- **원인 및 통계적 한계**: 정상 루프 힙 할당은 전 차원 `0 req / 0 B`이나, 매 stage solve(8회+W-filter 1회)마다 밀집 `n × n` `w_assembled` 행렬-벡터 잔차 스캔을 수행하므로 `n=64` zero-skipping 경로에서는 `4.10x`, `n=65`에서는 `2.04x`, `n=180`에서는 `1.92x`의 실질 시간 비용이 발생함(`ws_cached` Candidate B는 `n=180`에서 `16.629 ms`, `2.013x`). 공용 워크스테이션 배경 부하(`/proc/loadavg`)가 블록별 기록되었으며, IQR 미만 차이는 유의한 속도 변화로 해석하지 않음.

---

## 8. C9 증거 하네스 검증 및 음성 대조
- `verify_safe_mass.py`: 외부 `PREREGISTRATION.json` 1020셀 비공집합·중복 배제·엄격 `bool` vs `int`/`float`·정렬된 `t_bits`/`y_bits` 및 차원 `n`·`driver_id`/`entry_point`·목표 시각 도달·비트/의미 동일성 분리·`fixtures/rodas5p_coefficients_snapshot.json` 및 빌드/바이너리/실행 SHA 바인딩을 전수 검증.
- `evidence_controls_safe_mass.py` & `test_verify_safe_mass.py`: 기존 `20261212_rc_rows`의 5개 음성 대조를 모두 유지·통과하고, `verify_safe_mass.py` 자체를 깨뜨리는 9개 신규 음성 대조(`bool` 위장, 중복 셀, 누락 셀, 비정렬 `t_bits`, 차원 불일치, `driver_id` 불일치, 목표 미도달 성공, 동일 최대오차·상이 궤적 비트 위조, 스냅샷 SHA 변조)를 모두 거부함을 확인함.

---

## 9. 남은 릴리스 Blocker 및 소유자 결정 필요 사항
1. **공식 `0.3.0-exp.2` 릴리스 (`HOLD`)**: 본 연구는 개발·안전성 검증 단위이며 공식 태그·배포 권한 없음.
2. **Candidate A 기본 경로 비용 최적화 검토**: 현재 `O(n^2)` 매-solve 밀집 잔차 스캔의 `1.9x–4.1x` 오버헤드를 row-extent/희소 인지 스캔으로 줄일지, 또는 현재 비용을 수용하고 승격할지 소유자 결정 필요.
3. **Candidate B API 범위 및 승격 여부**: 대수행 힌트 API 계약 유지 및 opt-in 유지 여부 결정.
4. **기존 미해결 릴리스 과제 보존**:
   - `r=1` MOL 기존 실패 (삭제·재분류 금지).
   - `band_as_dense` band scratch 최적화 (독립 후속 단위).
   - **OQ-6 (`G-E3-6` 확인 캠페인)**: 소유자 검토 및 명시 승인 전까지 확인 corpus/holdout 생성·열람·실행 금지.
