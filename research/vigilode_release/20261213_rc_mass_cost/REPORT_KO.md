# VIGILODE-RC-MASS-COST 연구 보고서 (2026-12-13 KST)

## 1. 요약 및 R10 판정

- **연구 단위**: `VIGILODE-RC-MASS-COST` (`MassFast` Candidate A 전체 W-filtered(`WF`) 비용 절감 단일 유한 개발 단위)
- **정본 기준**: `cosmosapjw-quantum/vigilode` `research/vigilode-rc-extent-20261213` @ `bcc65791b599f34635eb5f2356292f3ae06c9e79` (parent `safe_mass`: `da25e5cd1074b33acbf15836cc41cfa9618d7412`, 원 guard `rc_rows`: `928f9952aba9da27ef0e41bc6ecc7fecc5fb10a8`)
- **공식 0.3.0-exp.2 릴리스 상태**: **HOLD 유지** (기본 라우팅 변경, B opt-in 승격, Epoch/`G-E3-6`/원 G0/wave07/공식 태그·배포 없음, `OQ-6` 엄수)
- **최종 연구 판정**: **`RESEARCH_ONLY_COST_TARGET_MISSED`**
  - **정확성·안전성·할당 경계**: 100% 보존 (기존 255조건, `ADV-01..12`, `mask` 48조건 A 오답 성공 **0**/48 중단·B **48/48** 정확, 생산자 108행, 180차원 경계 2모드 **9회 시도**, 신규 독립 유리수/고정밀 오라클 `ORC-1..ORC-8`, `dev == measurement` 전 6종 바이트 동일, C7 Cargo **55/55** 통과, 직접·정상 구간 할당 **0 req / 0 B**, `faer` 팩터 비트 회귀 없음).
  - **C8 4-빌드 Williams 12블록(432회, 단일 CPU) 비용 결과 (`final / guard` 중앙값)**:
    - `n = 64`: **`2.2178x`** (동결 `rc_extent / guard = 2.6405x` 대비 **`0.8404x`**, `-16.0%`)
    - `n = 65`: **`1.3696x`** (동결 `rc_extent / guard = 1.5577x` 대비 **`0.8803x`**, `-12.0%`)
    - `n = 180`: **`1.3213x`** (동결 `rc_extent / guard = 1.3674x` 대비 **`0.9622x`**, `-3.8%`)
    - `final / safe_mass (da25e5cd)`: **`0.5970x` / `0.6751x` / `0.6932x`** (`-31% ~ -40%`)
  - **목표 미달 정직 보고**: 사전등록 비용 목표인 **전 차원 `< 1.20x`**를 충족하지 못했으므로 `speed_target = false`로 기록하며 승인으로 전환하지 않는다.

---

## 2. R1–R10 / C1–C10 대응 수행 결과

### R1 / C1. 기준 대조, OQ-6 격리 worktree 및 사전등록 계약
- 외부 영수증(`/home/cosmosapjw/vigilode-preserved/20261213-rc-extent/{PUBLISHED_CLOSEOUT.sha256,ARCHIVES.sha256}`), 원격 `git ls-remote`, commit/tree/crates-tree 대조 완료.
- `OQ-6` 준수 sparse worktree(`/home/cosmosapjw/worktrees/vigilode-rc-mass-cost-20261213`, 브랜치 `research/vigilode-rc-mass-cost-20261213`) 생성 — 디스크에 `*holdout*`/`*confirmatory*` 파일 **0개** 확인, `crates/rodas5p-core/tests/laguerre_adjoint_holdout.rs` (`5acf70125bd130c384044e292dd8636c63d1aa0c`)는 `git ls-tree HEAD` 메타데이터로만 검증(`pins.py` -> `PINS.json`).
- 격리 worktree에서 `bash research/vigilode_release/20261213_rc_extent/check.sh` 통과 확인 후 `CONTRACT.md` 작성·봉인(`SHA-256: 7af72c1a4d50fce799a3fa572a35c522427297ed8b0fcaa63e3c140059d00702`).

### R2 / C2. 첫 실험 — 9단계 대각 M 전체 WF 비용 분해 (`PROFILE_9STAGE.json`)
별도 계측 빌드(최종 C8 측정 빌드와 엄격 분리, 단일 논리 CPU, 21회 반복)에서 대각 M 전체 WF 적분(`t in [0, 0.25]`, `rtol=1e-6`, `atol=1e-8`, `WFilteredEnforce`)의 9개 구간별 호출 수, 논리 바이트, 중앙 시간을 측정했다.

- **8회 묶음 비등가성 실증**:
  - `n = 64, 65`: `direct_factorizations = 14`, `direct_solve_calls = 126 != 8 * 14 = 112` (14회 WF 내부 보간 보조 풀이 포함).
  - `n = 180`: `direct_factorizations = 21`, `direct_solve_calls = 187 != 8 * 21 = 168` (2회 스텝 기각 + 19회 WF 내부 보간 보조 풀이 포함).
  - 또한 `cost.rs`의 직접 8회 마이크로벤치마크는 `configure_step_scales`와 `observe_stage_rhs_assembly`를 호출하지 않아, 실제 전체 적분에서 지배적인 `residual_cancel`(행당 최대 12회 `frexp_pos` 호출 × 126/187회)이 숨겨져 있었다.

| 차원 `n` | `fac / sol` | 기준 전체 초과(`SafeDefault - LegacyGuard`) | `H1`: `residual` (`eta + cancel`) | `H0`: `w_copy + row_span_and_norm` | `nonfinite_check` | `pivot_lu` |
|---:|---:|---:|---:|---:|---:|---:|
| 64 | 14 / 126 | `419.8 µs` | **`185.8 µs` (44.3%)** (`67.1 + 118.4`) | `141.7 µs` (33.8%) (`115.6 + 26.1`) | `55.5 µs` (13.2%) | `8.3 µs` (2.0%) |
| 65 | 14 / 126 | `302.4 µs` | **`193.2 µs` (63.9%)** (`70.2 + 119.9`) | `76.8 µs` (25.4%) (`32.0 + 44.8`) | `27.1 µs` (9.0%) | `21.8 µs` (7.2%) |
| 180 | 21 / 187 | `1979.5 µs` | `776.0 µs` (39.2%) (`295.4 + 492.9`) | **`872.2 µs` (44.1%)** (`465.3 + 406.9`) | `292.7 µs` (14.8%) | `293.5 µs` (14.8%) |

- **사전등록 지배 위치 선정 규칙 적용**: 3개 차원 중앙 초과 점유율에서 **`H1_residual_solve_in_place` (`44.3%`) > `H0_fused_w_factor` (`33.8%`)** 이므로, 본 단위 `final` 후보에서는 **`H1` 단일 위치만** 최적화하고 `H0`는 별도 절제(`fused_w.patch.gz`)로만 보존했다. (`n=64`에서 `w_copy`가 `115.6 µs`로 `n=65`의 `32.0 µs`보다 큰 이유는 `64*64*8 = 32768 B`가 x86 4K 캐시 세트 에일리어싱 배수이기 때문이다.)

### R3 / C3. 독립 유리수·고정밀 오라클 및 경계 반례 (`oracle.py` -> `ORACLE.json`, `oracle_probe.rs`, `mass_cost_contracts.rs`)
순수 Python `fractions.Fraction` + 80자리 `decimal.Decimal`(`fixtures/rodas5p_coefficients_snapshot.json` 직접 판독) 오라클과 Rust 프로브/계약 테스트로 다음 8개 계열(`ORC-1..ORC-8`)을 전부 검증했다.

1. **`ORC-1`**: `r = 51 / 52` Schur-complement 경계(`r=51` `factor` 차단 `True` -> `r=52` 통과 `False`) 및 0-상태 열 불변성(`r in {0, 51, 52, 100}`에서 정확 유리수 해 100% 불변, `y_end[2] == 0`, 16자리 스냅샷 테이블 갭 `9.1705e-20`, 직접 LU 성분별 잔차 `eta_comp = 1.0` vs 구 혼합 분모 `7.89e-31`).
2. **`ORC-2`**: 비항등 순환 피벗 순열(`perm[k] != k`, `n in {4, 64, 65, 180}`)에서 정확한 역행렬 해와 실패 시 `orig_row` 귀속.
3. **`ORC-3`**: `M`, `J`, `W`, `b`, `RowScalePlan`의 부호 있는 영(`±0`) 불변성.
4. **`ORC-4`**: 동일 `MassDenseLuClient` 재분해 시 5종 행 지지집합 변화(`n in {4, 64, 65, 180}`).
5. **`ORC-5`**: 지수 극단(`M/(h*gamma)` overflow, subnormal 질량, 곱 overflow 행, 저스케일 `u_kk*eff = 2^-1100` `frexp_pos` 폴백) 및 **1-ULP 경계 걸침**(`WithinRow` `2^50` vs `next_up(2^50)`, `StageRhs` `2^49` vs `next_up(2^49)`).
6. **`ORC-6`**: 다수 단일 대수행(`n - 2`개 행, `n in {6, 64, 65, 180}`)에서 양 API(`Rodas5p::solve`, `VigilODE::solve_mass_fast`) 비트 동일 통과 및 129점 dense 제약 오차 `<= 1e-10`(종점 `<= 1e-13`).
7. **`ORC-7`**: 연립 대수행, 비대각 순열 단일행, 미분(`m_ii != 0`) 행에서 단일 대수행 예외 오적용 **0건** + 실패 직후 팩터 무효화 확인.
8. **`ORC-8`**: `RowScaledMassWorkspace` 힌트 캐시 전이 양방향(`None -> Some([]) -> None` 및 역순 `Some([]) -> None -> Some([])`).

### R4–R5 / C4. 단일 지배 위치(`H1`) 구현 및 수학적 등가성
오직 `crates/rodas5p-integrators/src/stage_clients/mass_dense.rs`의 `solve_in_place` 후처리(`check_post_solve_safety`)만 수정했다(구조체 필드 추가 0, `factor`/`validate_assembled_rows`/`safe_lu_in_place`/`FaerInPlaceLu`/`mass_scaling.rs`/driver 파일 무수정).

1. **정규 구간 무지수 취소 고속 검사 (`normal_cancellation_passes`)**:
   - `CANCELLATION_TOL = 0.25 = 2^-2`, `U_MACH = 2^-53`이므로, `den_comp`에는 `4 * U_MACH = 2^-51`, `rhs_abs_bound_quarter`에는 `16 * U_MACH = 2^-49`라는 **정확한 2의 거듭제곱**이 곱해진다.
   - `NORMAL_FAST_FLOOR = 2.0 * f64::MIN_POSITIVE = 2^-1021`을 하한으로 두어, 비정규수(`subnormal`)가 `2^-1022`로 올림되어 `frexp_pos` 정규화 곱과 0.5 ULP 어긋날 수 있는 경계까지 원천 배제했다.
   - `s1 = step_base[k] * aux`, `s2 = rtol * |b[k]|`가 유한이고 `eff = max(s1, s2) >= 2^-1021`, `rhs_prod = u_kk * eff`가 유한 `>= 2^-1021`이며 `lhs = scale_pow2 * bound >= 2^-1021`일 때, IEEE-754 정규 구간 곱셈의 정확성으로 `lhs <= rhs_prod`는 `cancellation_exceeds(...) == None`과 **비트 단위 동치**다. 경계·비정규·비유한·초과 시에는 예외 없이 `#[cold] check_cancellation_slow`로 빠져 기존 `effective_scale_frexp` + `cancellation_exceeds`를 그대로 실행한다.
2. **성분별 잔차 고속 통과 (`row_componentwise_residual_fast`)**:
   - `w_row`·`x`·`bi`가 이미 유한 검증된 상태에서 내적 루프를 무분기화하고, `den_comp >= MIN_SAFE_SCALE`일 때 보수적 마진 `(bi - sum).abs() <= (0.5 * eta_tol) * den_comp`을 만족하면 `f64` 나눗셈과 `frexp_pos(den_comp)`를 생략한다(`eta_tol` 임계치 약화 **0 ULP**: `0.5 * eta_tol` 초과 행은 모두 정확한 `res / den_comp`로 원래 `eta > eta_tol` 판정을 수행).
   - `den_comp < MIN_SAFE_SCALE`일 때만 `any_nonzero_pair`와 `#[cold] row_componentwise_residual_scaled`를 호출한다.
3. **루프 불변량 호이스팅 및 `singleton_accurate` `x_max` 캐싱**:
   - `in_place` / `faer` 분기를 `for k in 0..n` 밖으로 이동하고, 다수 단일 대수행에서 `x_max`를 `solve_in_place`당 최대 1회(`Option<f64>`)만 스캔하도록 하여 `O(m n) -> O(n)`으로 축소했다.

### R6 / C5–C7. 절제(`H0` `fused_w`), 전체 정확성 재현 및 Cargo 회귀
- **비선택 단일 위치 절제 (`H0` `fused_w`, `fused_w.patch.gz`, `raw/ablation-fused-w.json`)**:
  - `bcc65791b`에서 `solve_in_place`를 건드리지 않고 `factor`의 대각 M 원본 `W` 조립·비유한·`[lo, hi)` 구간·`row_max_w`/`row_max_op`만 단일 패스로 융합해 격리 검증했다.
  - `mask` 108행(A 오답 성공 0, B 48/48 정확) 및 `boundary` 2행(9회 시도)이 동결 `RC-EXTENT`와 **바이트 동일**, 직접/정상 구간 할당 **0 req / 0 B**. 진단 중앙값은 `64: 922 µs`, `65: 1619 µs`, `180: 12.89 ms` (단일 CPU, 비페어 진단). `final`에는 병합하지 않았다.
- **전체 정확성 재현 (`measurement` vs `dev` 바이트 동일, `VALIDATION.json`)**:
  - `matrix` (765행 + frozen guard 255 = 1020행), `adv` (201행 + frozen guard 48 = 249행), `mask` (108행: A 48 중단 / 0 오답 성공, B 48 정확), `producer` (108행, `dev` 6분할 150초 내 실행), `boundary` (2행, 양 모드 `t=0.5`, 9회 시도), `oracle` (18행, `ORC-2..ORC-8`) **전 6종 `dev == measurement` 바이트 동일** 및 상위 5종 동결 `RC-EXTENT`와 **100% 바이트 동일**.
- **C7 Cargo 회귀 (`55/55` 통과, 실패 0)**:
  - `apis` 29 passed (`epoch_v3_mass_default_witness` [180차원], `mass_fast_contracts`, `mass_range_regression` [24차원 `singular_mol_rd_dae` 포함], `mass_residual_extent`, `mass_safe_regression`, `mass_cost_contracts`), `core` 5 passed / 1 ignored (`mass_dense_alloc_contracts` [`faer_factor_bits` 비트 동일 포함], `mass_banded_sparse_client_contracts`), `libtest_vigilode` 5 passed, `libtest_mass_dense` 4 passed (exhaustive `normal_cancellation_fast_path_never_disagrees_with_frexp` 포함), `golden` 11 passed, `ast` 1 passed.
  - `cargo fmt --all -- --check` 통과(rc=0), `cargo clippy --locked --offline -p vigilode -p rodas5p-integrators --lib` 통과(수정 파일 경고 **0건**, 기존 미수정 파일 경고 84건 변동 없음), `pins.py` 119 바이트 검증 + 1 holdout `git ls-tree HEAD` 메타데이터 검증 완료.

### R8 / C8. 4-빌드 Williams 12블록(432회) 정식 비용 패널 및 최적화 후 9단계 프로파일

단일 논리 CPU(`cpu=8`)에서 비계측 `--profile measurement` 4개 빌드(`guard`, `safe_mass`, `rc_extent`, `final`)를 Williams 4주기 12블록 × 차원 순환 `[64, 65, 180]` × 셀별 3회 = **432회** 실행했다. 모든 432회 실행에서 궤적·129점 dense witness SHA-256, `counters`, `attempts`가 4개 빌드 간 **100% 비트 동일**했다.

| 차원 `n` | `guard` 중앙(µs) | `safe_mass` 중앙(µs) | `rc_extent` 중앙(µs) | `final` 중앙(µs) | `rc_extent / guard` | **`final / guard`** | **`final / rc_extent`** | `final / safe_mass` | `< 1.20` 목표 |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|:---:|
| **64** | 261.4 | 967.6 | 692.0 | **579.6** | 2.6405x | **2.2178x** `[1.779, 2.496]` | **0.8404x** (`-16.0%`) | 0.5970x | **미달** |
| **65** | 602.9 | 1249.8 | 942.2 | **822.9** | 1.5577x | **1.3696x** `[1.287, 1.450]` | **0.8803x** (`-12.0%`) | 0.6751x | **미달** |
| **180** | 5753.8 | 10911.4 | 7811.7 | **7507.3** | 1.3674x | **1.3213x** `[0.817, 1.596]` | **0.9622x** (`-3.8%`) | 0.6932x | **미달** |

- **할당 분리 보고 (전 432회 검증)**:
  - **직접 호출 (`direct_alloc`) & 관측 정상 구간 (`steady_max_alloc`)**: 모든 빌드·모든 차원에서 **`0 req / 0 B`** (할당 회귀 0).
  - **전체 설정 포함 할당 (`full_alloc`, setup + solve)**:
    - `n = 64`: `guard` `84 req / 270,374 B` vs `rc_extent` = `final` **`92 req / 307,478 B`** (`+0 req / +0 B` vs `rc_extent`)
    - `n = 65`: `guard` `86 req / 280,902 B` vs `rc_extent` = `final` **`93 req / 318,582 B`** (`+0 req / +0 B` vs `rc_extent`)
    - `n = 180`: `guard` `93 req / 1,640,870 B` vs `rc_extent` = `final` **`100 req / 1,910,390 B`** (`+0 req / +0 B` vs `rc_extent`)
- **최적화 전후 9단계 프로파일 비교 (`PROFILE_9STAGE.json`)**:
  - `H1` (`residual`): `n=64` `185.8 -> 85.2 µs` (**2.18x**), `n=65` `193.2 -> 90.5 µs` (**2.13x**), `n=180` `776.0 -> 402.1 µs` (**1.93x**).
  - **구조적 한계 규명**: `n = 64`에서 `LegacyGuard` 전체 시간이 `261 µs`이므로 `< 1.20x`는 전체 9개 구간 합계 초과 시간이 **`< 52 µs`**일 것을 요구한다. `H1` 절감 후 잔여 초과 `302.7 µs`는 `H0 (w_copy + row_span_and_norm) = 135.6 µs (44.8%)`, `H1 (residual 잔여) = 85.2 µs (28.1%)`, `nonfinite_check = ~55 µs (18%)`, `pivot_lu = ~8 µs`로 분산되어 있어, **어느 단일 위치 최적화만으로는 `n = 64`의 `< 1.20x`에 도달할 수 없음**이 정량적으로 입증되었다.

### R7, R9 / C9. 검증기 음성 대조(10종) 및 독립 검토
- `verify.py`는 매 실행마다 10개 독립 합성 변조(`NC01` 중복 셀, `NC02` 누락 셀, `NC03` `bool`을 `int`로 위장, `NC04` witness 절단, `NC05` 종점 동일·내부 궤적 1비트 변조, `NC06` 카운터 불일치, `NC07` 오답 성공의 `stopped` 위장, `NC08` 비영 정상 구간 할당, `NC09` Williams 라틴 방진 arm 스왑, `NC10` `>= 1.20x` 미달의 `speed_target=True` 위장)를 자동 주입하여 10/10 거부를 확인한다.
- R9 독립 diff/수학 검토 결과: 검사 약화 없음, 전역 혼합 분모 회귀 없음, 매 재분해 원본 행 지지집합 재산출 유지, Epoch v3 핀 120개 불변, MAJOR/BLOCKER 코드 결함 없음.

---

## 3. 남은 릴리스 Blocker 및 소유자 결정 사항

1. **공식 `0.3.0-exp.2` 릴리스**: **HOLD 유지** (`final/guard = 2.2178x / 1.3696x / 1.3213x`, `< 1.20x` 미달).
2. **소유자 결정 요청 (확인 자료 접근 전)**:
   - **(옵션 1 — 복합 2위치 최적화 단위 승인)**: `H1` 위에 이제 새로운 #1 지배 위치(중앙 초과 점유율 `43.2%`)가 된 `H0` (`fused_w` + `n=64` 4K 에일리어싱 회피 행 패딩 또는 `w_assembled` 지연 복사)와 `nonfinite_check` 융합을 허용하는 후속 비용 연구 단위를 열 것인지 여부.
   - **(옵션 2 — 차원별/안전성 비용 기준 재확정)**: `n=64`의 절대 실행시간(`261 µs` 기준 `52 µs` 예산) 특성을 고려해 `< 1.20x` 목표를 유지할지, 또는 `n >= 65` 기준과 분리된 `n <= 64` 안전 가드 허용비를 재설정할지 여부.
   - **`OQ-6` 유지**: 위 결정 전까지 확인용 corpus 및 holdout 자료에는 접근하지 않는다.
