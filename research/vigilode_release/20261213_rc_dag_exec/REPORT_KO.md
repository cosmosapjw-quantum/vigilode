# VIGILODE-RC-PRODUCTION-DAG 실행 보고서 (`20261213_rc_dag_exec`)

- **작성일 (KST)**: 2026-12-13
- **브랜치**: `research/vigilode-rc-dag-exec-20261213`
- **기준 시작 커밋**: `168888608966eb1bddd6c5ad11644bfd26196a7c` (`research/vigilode-rc-production-dag-20261213`)
- **정본 `DAG.json` 다이제스트**: `81805a1e38386ffaf54327467d7fbdf2ceb0eef5b371df565876ebe7d80460af`
- **외부 원장**: `/home/cosmosapjw/vigilode-preserved/20261213-production-ledger` (`19`건 기록, head `f601bb7d075f895c1f5dc7696977a03c712fa9d2e24c117c293eebacc7bc44f7`)
- **외부 보존 루트**: `/home/cosmosapjw/vigilode-preserved/20261213-dag-exec`
- **릴리스 상태**: **`0.3.0-exp.2 HOLD`**, **`OQ-6 LOCKED`**, production default 미변경, Epoch 미변경, 원 G0 기준 미완화(`original_G0_achieved = false`), `timing_authority = diagnostic_only`, 공식 태그/배포 미실행.

---

## 1. 완료 노드 및 남은 노드 (40개 정본 DAG 기준)

`H00` 소유자 승인 관문을 우회하지 않고 독립 실행 가능한 **`dev` 노드 19개 전체 (`19/19`)를 완료**하고 외부 `track.py` 원장에 기록하였다. 현재 `track.py` 상태는 `ready_development = []`, `requires_action = ["H00"]`이다.

- **완료 (`19`)**:
  - Wave 0: `S00`, `S01`, `S02`
  - Wave 1: `H40`, `M00`, `P10`, `P11`, `P12`, `Q10`, `Q30`
  - Wave 2: `P20`, `M10`
  - Wave 3: `M20`, `M21`, `M22`, `M23`
  - Wave 4: `Q20`, `M30`
  - Wave 5: `M40`
- **대기 (`21`, 소유자 관문 `H00` 이후 차단)**:
  - `H00` (`owner`), `H10`–`H30` (`dev`), `J00` (`dev`), `J10` (`review`), `J20` (`owner`), `J30` (`dev`), `J40` (`review`), `OQ6` (`owner`), `V10`–`V15` (`confirm`), `V20` (`review`), `R00` (`owner`), `R10` (`manual`), `R20` (`review`), `R30` (`manual`).
- **동결 기준 보존**: `20261213_rc_production_dag/INPUTS.sha256`의 **608개 동결 파일 전체(`crates/*/src/**/*.rs` 398개, `bdf.rs`, `radau.rs`, `Cargo.toml`, `Cargo.lock`, `AGENTS.md`, `RELEASE_SSOT.*` 포함) 0건 수정** (`bash research/vigilode_release/20261213_rc_production_dag/check.sh` 통과). `OQ-6` 보호 경로(`*holdout*`, `*confirmatory*`) 디스크상 **0개**, 열람 **0건**.

---

## 2. R1–R10 / C1–C10 대응 및 주요 수학적 유도·반례

모든 19개 노드 디렉터리(`nodes/<NODE>/`)에 `CONTRACT_AND_CLAIMS.md`(R1–R10/C1–C10 대응표 및 주장 분류표)와 서로 다른 4개 SHA-256 JSON 증거(`<artifact>.json`, `raw_manifest.json`, `validation.json`, `review.json`)를 보존하였다.

1. **`S00`–`S02` (초기 재결합·권위 동결·증거 계측 교정)**:
   - 외부 영수증 `df890396...`, 원격 ref/트리, `check.sh`, `space.py` (`7a290260...`), 전체 `rerun.sh`(`RESEARCH.json`/`REFINED.json` 바이트 동일, `private_checks.rs` `5/5`) 완전 재현 (`implementation_verified`).
   - `harness/hardened_verify.py`로 기존 10종 + 신규 `audit_parent.py` 8종(`negative_position`, `cpu`, `truncated_state`, `NaN`, `finite_rewrite`, `reorder`, `duplicated_oracle`, `false_error`) + 컴파일 출처/시계 분리 2종 = **20/20 합성 음성 대조 거부** (`implementation_verified`).
   - `crates/vigilode/tests/rc_dag_s02_numerical_contracts.rs` (`4/4 PASS`)로 `2^-1022` ties-to-even(`2^-1075` 결손, `NORMAL_FAST_FLOOR = 2^-1021` 필요성), `(1+2^-52)(1-2^-52) = 1 - 2^-104`, `±2^600 × 2^500` overflow 및 `±2^512 × 2^511` 공개 `RowDenom::Scaled` 경로, `ORC-7` `EliminationMultiplierLoss`, 뒤 행 `AssemblyNonFinite` 우선순위(`n=2,64,65,180`), factor 무효화/복구 규약을 영구 고정 (`derived` + `implementation_verified`).
   - `MAJOR-S02-PREDICATE`를 소유자 검토 대기열에 유지(부모 정본 무수정).
2. **`H40` (질량·생산자 유효범위)**:
   - 동결 `255`/`ADV`/`48`/`108`/`18`/`2` 재검증(`24/24` 음성 대조) + 신규 377행 native 탐침(`false_success = 0`, `accurate_unscaled = 145`, `accurate_recovery = 113`, `safe_refusal = 88`, `producer_prior_loss = 24`, `setup_refusal = 4`, `capability_refusal = 3`) + `crates/vigilode/tests/rc_dag_h40_mass_safety_contracts.rs` **`7/7 PASS`**.
   - 다중 대수행(`2,4,8`), 미힌트 0행 거절, `M=2^-1074, F=2^-1076(=0)` 무환각 확인, 비자율 `f_t` vs FD 일관성, `dense+events` 라우팅 경계, `kappa(W)=10^4..10^16`, 대형 혼합 `n=64,65,180,256`에서 **`0 req / 0 B`** 정상 루프 할당 및 Candidate B 엄격 opt-in 검증.
   - 경계 관찰(`MINOR-H40-LINEAR-ALG-OFF`): 선형 불일치 IC는 `WFilteredEnforce`/`Enforce`에서 0스텝 거부되나 `InteriorError::Off`에서는 RODAS5P `R(∞)=0` 사영을 허용함.
3. **`P10`–`P12` & `P20` (공간 `r=1` 동결 실패 보존 및 통합 회귀)**:
   - 동결 `r=1` 실패 3건(`mol_cartesian::c1` `min_order=1.7849`, `mol_reaction::c7`, `mol_sphere::c2`) 모두 `FAIL_PRESERVED` 유지(`r=2` 대체 금지).
   - **수학적 유도 (`derived`)**: Cartesian/Reaction `r=1` Dirichlet 반사 고스트셀의 정확한 경계 절단오차 $\tau_0 = -\frac{1}{4} u''(0) + O(h^2)$ (`L_inf` $O(1)$) 및 1D Green 함수 초수렴 증명; Sphere `r=1` 극점 상쇄 법칙 $C(m) = (3^m - 1) - 2 m^2$ (`m=0,2` 2차 vs `|m|=1,3` 1차) 및 2의 거듭제곱 격자 경계 mod-6 진동 완전 유도(3배 중첩 `[18,54,162]`에서는 `l<=3` 전체 9개 조화함수 2차 수렴).
   - `P20`: `--profile measurement`에서 10개 공간/MOL 스위트 **`107/107` 활성 테스트 통과**(`mol_v2_r2_contracts 13/13`, **`spatial_adjoint_contracts 58/58`**, 외부 holdout 접근 0건). `c5` `n=400` 6/6 `COMPLETE_OK`, `n=800` `dense 1/1` vs 5개 무전처리 MF arm 전부 `GMRES_EXHAUSTED`(`t=0.4548, 0.4783, 0.0461`) 재현 및 불공정 속도 비교 거부 확인.
4. **`Q10` & `Q20` & `Q30` (외부 기준해 조정·공정 실측 조건·회귀 실행기)**:
   - **`Q10` E3 `2.720e-8` 분쟁 원인 규명 (`derived` + `numerically_checked`)**: 과거 `ida_dense@1e-11` 실패 후 동일 계열 `radau5@1e-11` vs `julia_radauiia5@1e-11`의 3차 collocation dense 보간이 내부 시점 `t=1/11`에서 비선형 대수 다양체 `g3(y)=0`을 이탈한 것이 주원인(>98%; 종점 `t=0.2`에서는 `3.170e-11`로 858배 축소). 독립 2계열 exact-manifold 합의(`SciPy Radau@1e-13 vs BDF@1e-13`)는 `4.476e-11`이며 과거 `vigilode_rodas5p_mass@1e-10` 참오차는 `1.941e-11`이었다. 오라클 합의 예산 및 분쟁 셀 격리 정책 동결.
   - **중대 발견 에스컬레이션 (`MAJOR-Q10-SAFE-MASS-COUPLED-DAE`)**: 현 RC `MassSafetyMode::SafeDefault`(및 위 Candidate B)가 비대각 결합 커패시터 블록(`[-C,C;C,-C]`) 특이질량 DAE인 `E3_transistor_amplifier_dae`에서 `eta_1 = 1.08e-12..8.32e-12 > 1.023e-12`로 `ComponentwiseResidualExceeded`를 오탐하여 `rtol=1e-6, 1e-10..1e-12`에서 `LinearSolveFailed { min_step: 1e-14 }`로 실패하고 `rtol=1e-8`에서 59,183회 거절(5.0배 스텝 폭증)을 유발함을 실증(반면 `LegacyGuard` 및 순차 `Enforce`는 0실패 통과). `J00`/`H00` 전 소유자 판정 대기열에 즉시 상정.
   - **`Q20`**: `rodas5p-fair-ab` 자립 9개 바이너리 **`59/59 PASS`**(`r2_timing_authority_contracts 5/5`, `r4_statistics_contracts 5/5`), 컴파일된 레지스트리 `L-0007`/`L-0010`/`L-0025` 전부 `Hold`(`0 Admissible`), 호스트 부하(`loadavg 12.12`) 및 `taskset -c 8` 확인, 10개 외부 어댑터 공정성 기준 점검, `timing_authority = diagnostic_only` 유지.
   - **`Q30`**: 5개 normal + 7개 ignored 크레이트 `4,146` 소스 테스트 / `4,250` 컴파일 인스턴스 전수 매핑, `173/173` ignored 일치, `--exact` 누락 시 접두사 충돌 2건(`export_base`, `export_runs`) 검출 → `--exact` 하 충돌 0건, CI 음성 대조 2종(`prothero_robinson_wfiltered_enforce_kill_gate`, `merged_hook_solution_meets_the_protected_threshold`) 원 서명 재현, `69`개 `post_oq6_only` 격리, `4,263`-shard 재개 가능 계획 생성.

---

## 3. 전수 모듈 조합 포괄률 및 실제 Native 실행 수 (`M00`–`M30`)

- **398/398 Rust 소스 매핑 (`M00`)**: `raw/sources.jsonl.gz`와 100% SHA-256/git blob 일치 (`ACTIVE_RUNTIME_CONSUMER: 282`, `EXPORT_OR_TEST_ONLY: 54`, `BUILDING_BLOCK_UNBOUND: 62`, 10/10 live smoke PASS).
- **7,315/7,315 모듈 마스크 결산 (`M10`→`M20..M23`→`M30`, `325/325` 쌍, `PENDING = 0`)**:
  - `NATIVE_TESTED = 103` (`M20: 17`, `M21: 16`, `M22: 66`, `M23: 4`; 19개 `missing_bridge` 중 **5개 신규 native 구현·검증**: `[M13,M14]`, `[M15,M19]`, `[M15,M20]`, `[M15,M21]`, `[M14,M24]`)
  - `TYPE_REJECTED = 518` (6개 `missing_bridge` 포함, 수학적 비호환성 반례/증명 고정)
  - `UNBOUND = 6,694` (8개 `missing_bridge` 포함, 미구현 소비자 정직 보존)
- **2,823/2,823 문법 조합 + 별도 스트림 결산 (`PENDING = 0`, 중복계상 0)**:
  - `NATIVE_TESTED_ROUTER_DIRECT = 2,628` (`G1: 9`, `G3: 12`, `A1: 12`, `A2: 2`, `ROS-IMEX: 1`, `FrgCurrentW: 2,592 [1,440 projected]`)
  - `NATIVE_TESTED_PRIMITIVE_ONLY_ROUTER_UNBOUND = 95` (`A2: 14`, `FrgImexPencilTx: 81` — `M21`에서 pencil/IMEX native 실행 완료, `M23` `routing_a3.rs` 하드코딩은 정직하게 미연결 분류)
  - `UNBOUND_NO_CONSUMER = 100` (`G1: 15`, `G3: 84`, `ROS-IMEX: 1`)
  - `G2` **186/186 `NUMERICAL_FAILURE`** (기존 보류 3건 `A[7][6]`을 비선형 5차 트리 `t5_7` 및 index-1 DAE Roche 조건으로 완전 반증)
  - `RDI` 4개 맹점 반례 + `H2` stiff 실패 + `PTSW2B`(2차 대조, G0 승격 영구 금지) + `raw-U <-> K` 등가성(`D_Gamma = 0`)을 `crates/vigilode/tests/rc_dag_m20_order_contracts.rs` (**`6/6 PASS`**)로 영구 고정
  - 순차 `{D,R,A}^3` **27개 전체 × 7 격자 × 4 문제 = 756셀** 완료: 기존 미실행이던 **`RRD`가 `stiff@64`를 통과(`9.246e-8 <= 1e-7`, 선형풀이 1024회로 `RRR` 1536회 대비 33% 절감)**함을 발견하여 기존 다양성 전용 예산-6 선택기의 편향을 실증.
- **`M22` 구조 도메인 14/14 (`M05..M16, M18..M21`)**: 전 도메인 native consumer + 독립 Python 오라클 + 고장 주입 + 제거 대조 완료.
- **`M23` 출력·사건·트랜잭션·하이브리드**: `WFilteredEnforce`가 `Off` 대비 중간점 오차 5,824배 감소, 종점 보존 밀집출력 변조 음성 대조 거부, `transactional_q1_q2` 롤백/유보, `vigilode-hybrid` 직접 `rustc 1.94.1` 컴파일로 16/16 live `[M14,M24]` 브리지 검증(`Cargo.toml` `rust-version=1.99.0` 주의사항 보존).

---

## 4. 후보 `002a8c19...` 반증(`M21`), 공진화 4셀(`M30`) 및 G0 개발 리허설(`M40`)

1. **후보 `002a8c19885fa278c9704eef67e836e16d5e2f89a4609cd4f12e1861c5f94fed` (`M21`) — 범용 기본 후보 반증 (`REJECT_AS_GENERAL_DEFAULT`)**:
   - 12축 적대적 반증 중 **7개 축**(비정규 대류-확산 64, 진동 강성 32, 급변 `A(t)`, Brusselator 32, van der Pol 24, Robertson 24, 재시작 스트레스 64)에서 JVP와 PC 호출 모두 대조군에 엄격 열위.
   - `n=24→256` 차원 증가 시 `frg_default` 대비 PC/JVP 손익분기비 $\alpha^*$가 `0.896 → 0.151`로 붕괴.
   - 직렬 `CPU 8` Williams 실측: 값싼 PC 정규 문제에서는 `0.809x–0.852x` 빠르나, 비싼 PC(`extra_pc_work=10`)에서는 `pc_off` 대비 **`1.565x` (`n=64`) / `1.698x` (`n=128`) 느림**(`0/6` 블록).
   - 반면 **`CurrentWProjection` (`projection_dim > 0`)**은 12/12 전 축에서 `projection_off`를 엄격 지배.
2. **공진화 평가기 2-커밋 분리 및 4셀 × 12지표 (`M30`)**:
   - 평가기 커밋(`afba3cf4c`, `coevolution_evaluator.py`, 6/6 자체 음성 대조 통과)과 4셀 평가 커밋(`68f803b8e`)을 엄격 분리.
   - `NewEvaluator`(`DDD/RRR/AAA` 3/6 예약 + Pareto/다양성 3/6 + PC-비용 인지 + 미선택 비실패)가 `0 FP / 0 FN`, `0` 비활성 모듈 가산, CPU-8 교정 MAE 최대 3.21배 감소를 달성하고 평가기 개선과 솔버 개선을 완전 분리.
3. **범용 G0 개발 리허설 (`M40`, 직렬 `CPU 8`, 6,336회 실측, `original_G0_achieved = false`)**:
   - 3개 정규 체제(stiff, oscillatory, nonnormal) × `n={24,64,128}` + 비싼 PC 스트레스(`n={64,128}`), 이중 계열 기준해(`Radau IIA3` vs `Dense LU RODAS5P`, 불일치 `<= 6.89e-14`), 0개 미매칭 코어 곡선.
   - **개발 리허설 통과 (`G1..G7`, 단 모두 depth=8이므로 별도 선호목표 `P95 <= 6` 미달)**:
     - 1위 범용: `frg_current_w_projection_only_poly1` (`14.52x` 중위 / `8.68x` 최악블록, 스텝비 `1.17x`, 차수 `5.00`)
     - 2위 범용(합성 포트폴리오+유보): `composite_portfolio_abstention` (`14.98x` / `7.73x`, 비정규 9/9 전 셀 1위; 단 고강성 비싼 PC 과유보 한계 공개)
     - 3위 범용: `g3_composite_proj8_poly1` (`11.49x` / `7.04x`, 스텝비 `1.00x`, 진동 `1e-8` 잔차 바닥 없음)
     - 4위 범용: `frg_default` (`14.97x` / `8.50x`)
     - 무전처리 공정 대조(0 PC): `frg_current_w_projection_only_poly1_no_pc` (`9.19x` / `3.16x`, 스텝비 `1.16x`)
   - **탈락/특화 분리**: `low_depth_row_row54s6d5`는 유일하게 `depth = 5` (`P95 <= 6`)를 달성했으나 `accepted_steps = 3.10x > 1.20x`로 G7 탈락(**영역 특화 후보**로 분리); `frg_current_w_002a8c19`는 M21/M30에서 범용 기본 후보로 이미 반증(진단 코너 유지).
   - **핵심 결론**: 현 코드베이스에서 **필수 G0 7개 조건과 선호 `depth < 8 / P95 <= 6`를 동시에 만족하는 단일 후보는 존재하지 않음**. `bdf.rs`/`radau.rs` 해시 완전 불변.

---

## 5. 소유자 결정 요청 목록 (`OWNER_REVIEW_QUEUE`)

`H10`–`H30`, `J00` 이후 및 `OQ6` 확인 개방 전에 아래 최소 소유자 결정이 필요하다.

1. **`H00` (`owner` 관문 — 현재 유일한 차단 지점)**:
   - `MassDenseLuClient`의 `H0+nonfinite` 조립 융합 변경 허용 범위 및 `C8` 비용 목표(원 guard 대비 strict `<1.20` 유지 vs 역사 목표 병기 후 재등록) 승인 여부.
2. **`MAJOR-Q10-SAFE-MASS-COUPLED-DAE` (`Q10` 신규 발견 중대 결함)**:
   - 비대각 결합 커패시터 블록(`[-C,C;C,-C]`) 특이질량 DAE(`E3`)에서 `MassSafetyMode::SafeDefault`가 오탐(`ComponentwiseResidualExceeded` → `LinearSolveFailed` / 59,183회 거절)하는 문제를 `H10..H30` 또는 별도 MassSafety 수정 범위에 포함할지 결정(미해결 시 production 승격 불가).
3. **`MAJOR-S02-PREDICATE` (`S02` 부모 검증기 8종 맹점)**:
   - 기존 `20261213_rc_mass_cost/verify.py`의 개별 술어 8종 맹점(신규 `hardened_verify.py` 20/20 NC로 완화 완료, 부모 파일 불변)에 대한 `OQ6` 이전 소유자 확인.
4. *(후속 관문, 현 시점 미도달)*: `J20`(최종 RC 범위·라우팅·`r=1` MOL `c1/c7/c2` 및 `c5 n=800` 지원 범위·`L-0025` timing authority 독립 심사), `OQ6`(확인 자료 접근 승인), `R00`(공식 출시 승인).
