# VIGILODE-EVO-v1.0 Wave 05 (`W5`) 독립 적대적 감사 보고서 (`C9`)

- **감사 대상 커밋 (`EXEC_SHA`)**: `4a70413c67ee0307bf26ce18054b2149a09cf274`
- **독립 감사자**: `Wave05 Independent Adversarial Auditor` (읽기 전용·오프라인 서브에이전트 `edc5852d-4b62-4cbf-8db8-a6fe36960b12`)
- **초기 판정**: **`CONDITIONAL_PASS_SINGLE_FIX_PASS`** (`2 BLOCKER`, `5 MAJOR`, `6 MINOR`, `6 INFO`; 거버넌스·해시·권한·홀드아웃 위반 `0`건)
- **단일 수정 패스 후 최종 판정**: **`RESOLVED_FOR_C10_AFTER_SINGLE_FIX_PASS`**

---

## 1. BLOCKER 해결 내역 (`2/2` 해결)

1. **`C9-W5-BLOCKER-01` (`GC-06` `B_dual` 단일 스테이지 폴백 불일치)**:
   - **원인**: `b_dual > majorant_limit` 시 `worst_stage` 한 스테이지만 재풀이하고 후속 스테이지 `k = worst_stage+1..7`을 갱신하지 않아 강성 문제에서 오차가 최대 `5,418x–6,207x` 악화될 수 있었으며, 폴백 실패 또는 초과 잔존 시에도 수락될 위험이 있었습니다(`C8` 전 실행에서는 `dual_fallback_tightens == 0`이어서 `C8` 수치에는 무영향).
   - **수정 및 검증**: `worst_stage..RODAS_STAGES` 전 하류 스테이지를 인과적으로 재풀이하고, 재풀이 실패·비유한·`b_dual > majorant_limit` 잔존 시 즉시 `StepAttemptError::Retryable(LinearSolve)`로 거절하도록 수정. `c9_regression_blockers_majors_and_minors`에서 강성 48차원 PDE 강제 폴백(`dual_fallback_tightens >= 1`) 시 참조 대비 `< 1e-4` 일치 검증.
2. **`C9-W5-BLOCKER-02` (`VG-1` 재시도 가능 GMRES/`NonFinite` 경로 핫 루프 `String` 할당)**:
   - **원인**: 핫 루프 내부에서 `Err(CoreError::{LinearSolve,NonFinite}("...".into()))` 생성 시 실패 1건당 `46B` 힙 할당이 발생(`C8` `IMEX-5 gc-06` `4`건 `184B`, `gc-seed` `5`건 `230B`, `IMEX-6 gc-06` `224`건).
   - **수정 및 검증**: 무할당 내부 열거형 `StepAttemptError { Retryable(AdaptiveFailureKind), FatalCallback, Fatal(CoreError) }` 도입. `vg1_c9_b2_gmres_and_nonfinite_rejection_zero_alloc`에서 실제 GMRES 거절 및 내부 `NonFinite` 오버플로 시 `(0, 0)` 할당 검증, 재빌드한 `rdi_evo_wave05_alloc`에서 `IMEX-5 gc-06` (`linear_solve_failures = 4`) `4 allocs / 184B -> 0 allocs / 0B`, `IMEX-5 gc-seed` (`linear_solve_failures = 5`) `5 allocs / 230B -> 0 allocs / 0B` 실측 확인.

## 2. MAJOR (`5/5`) 및 MINOR (`6/6`) 해결 요약

- **`MAJOR-01`**: `DD-04` 지연 `e_half_2` 풀이 및 `CC-02`/`DD-04`/`GC-06` 밀집 샘플 방출을 2단계 원자적 트랜잭션으로 전환하여 상태/통계 오염 방지 및 `LinearSolve`/`NonFinite` 재시도 라우팅.
- **`MAJOR-02`**: `CC-02` `ExponentialCofactor` `c_prime_0` 보정을 적응형 브래킷 `dp = p1 - p0`, `actual_dt = t_probe - t0`로 수정하여 `t0 = 0.5 > initial_time = 0.0` (`< 1e-6`), 강성 `rate = 1e6, coupling = 1e6` (`< 1e-4`), 대형 에폭 모두 통과.
- **`MAJOR-03`**: 조기 종료 시 `DriverPartial.y`에 물리 좌표 `w(t) + C(t) e_k` 기록 및 `new()`에서 `cofactor.is_some() != cofactor_component.is_some()` 즉시 거절.
- **`MAJOR-04`**: `d_inf_iv: [Interval; 3]`, `outward_theta_interval`, 전체 `Interval` 기반 `p5_iv`, `directed::sub_up` 및 `CC-02` cofactor 원시함수 항 포함.
- **`MAJOR-05`**: `enable_quintic_lift == true`일 때 `(probe_weight - 0.5).abs() <= 1e-12` 강제(위반 시 `InvalidInput`).
- **`MINOR-01..06`**: 비유한 WRMS `NonFinite` 분류, 초단구간 `endpoint_match_tol` `0.25 * span` 상한, `FatalCallback` 정상 `DriverPartial` 반환, `kappa > 1` `(1 + 1/kappa)` 스케일링 및 선형화 상계 명시, `max_attempts = 20_000` 베이스라인 관대 상한 주석 명시(`rdi_evo_wave05_support/mod.rs:709`), cofactor 활성 시 물리 크기 기반 오차 스케일링.

## 3. 수정 후 회귀 테스트 및 `EXEC_SHA` 동치성 검증

- `rustfmt --edition 2024 --check` 통과, `wave05` `clippy` 진단 **`0`건**.
- `evo_wave05_contracts`: **`7/7` 통과**, `evo_wave05_alloc_contracts -- --test-threads=1`: **`4/4` 통과 (`(0, 0)`)**.
- 재빌드 측정 바이너리(`rdi_evo_wave05_alloc`) 6개 핵심 셀(`PR2 cc-02`, `IMEX-6 cc-02/dd-04`, `IMEX-5 gc-06/gc-seed`, `H08 gc-06`) 검증 결과 **`EXEC_SHA` 대비 핵심 `WorkCounters` 100% 일치 및 궤적 오차 비트 단위 동치(`rel_err_diff = 0.0`)**를 확인했습니다.
