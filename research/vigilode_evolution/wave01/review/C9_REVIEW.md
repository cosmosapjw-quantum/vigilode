# VIGILODE-EVO-v1.0 Wave01 — C9 독립 적대적 감사 및 단일 수정 기록

- **독립 감사자**: `Wave01 Independent Adversarial Auditor` (`read-only`, subagent `da2b9236-cfdb-4a9d-bfdd-19e6da8f3821`)
- **최초 판정**: `CHANGES_REQUESTED` (`MAJOR` 3건, `MINOR` 3건, `NOTE` 1건)
- **단일 수정 루프 적용 여부**: 예 (재귀 리뷰 없이 1회 집중 수정 후 post-C9 테스트 및 재검증 캠페인 수행)

## 1. 최초 감사 요약

`RESIDUAL_LIFT`(`RL-02`/`RL-seed`)의 원 8-스테이지 RODAS5P 상태단위 `K` 수식·결함 부호·계수 구분·사차 dense output, `R8` 이론 반증(`TRI_GARK5` 4건·저완화 `RESIDUAL_LIFT` 2건) 및 구현 한도(3건) 준수, train-only 보정/동결·외부 16건 비교(`unsupported`/`timeout` 승리 0건, `IMEX-6` 12pt/11pt 분리, `diagnostic_only`, `actual_budgeted_choice=false`), 그리고 `EVOLUTION_SSOT.json`의 82개 seed pin과 동결 RDI/P0 무결성은 모두 통과했다.

## 2. 지적 사항 및 단일 수정 루프 해소 내역

| ID | 심각도 | 핵심 지적 | 단일 C9 수정 루프 해소 |
| :--- | :---: | :--- | :--- |
| `C9-F01` | **MAJOR** | (A) `KT-03` `TransportCarry::new`가 `GmresWorkspace::default()`를 사용해 `IMEX-6 @ 1e-6`에서 110,183회(`492.7 MB`) 핫루프 할당 발생(`VG-1` 위반 및 `KT-03` 할당 테스트 누락). (B) `KT-03` vs `KT-seed`의 `2.16x` 가속(`IMEX-6 @ 1e-6`, `mv 416K vs 412K`)은 `solve_gmres_into`(워크스페이스 재사용·사이클당 1회 LS) vs `solve_gmres`(열당 QR·554만 할당)의 구현 교란이며, 2×2(`NC2/NL2/PR2`)는 `k=n=2` 퇴화 전공간 투영임. | `GmresWorkspace::with_ls_workspace()` + 사전 `LeastSquaresWorkspace` 사이징 적용, `evo_wave01_alloc_contracts.rs`에 `KT-03` 0-할당 `VG-1` 테스트 추가, `KT-03` 판정을 **`HOLD_CONFOUNDED_NEEDS_POOLED_SEED`**로 정직하게 귀속 분리. |
| `C9-F02` | **MAJOR** | `KT-03`이 `first_after_prepare`에서 계산한 `wx0_live`를 버리고 전송 `wx0`로 `r0` 구성, `1e-9` 고정 문턱값 사용, `projection_exact_exits` 및 warm-start 반환 시 최종 실잔차 `||b - W_sigma u||_2 <= tol` 미검증. | 1스테이지 불일치 문턱값을 `(1e-9*scale).min(0.25*tol).max(64*eps*scale)`로 강화하고 `wx0_live`로 `r0` 구성; warm-start 시 `Some(&carry.x0)`를 `solve_gmres_into`에 직접 전달해 실잔차 `rhs - W_sigma x0` 및 최종 `||rhs - W_sigma u||_2 <= tol` 엄격 인증; `tol=1e-11` 단위 테스트 추가. |
| `C9-F03` | **MAJOR** | `rdi_evo_wave01_support/mod.rs`의 `callbacks` 모드에서 `kt-*` 선형 백엔드, `rl-02` JVP/`df_dt`, `rodas-mf` 전체 콜백이 미계측됨(plain wall timing·수치 동치성 무영향). | 고정 pin인 `rdi_profile/instrumentation.rs`를 건드리지 않고 `mod.rs` 내부에 `TimedKrylovTransport`, `case.df_dt`/`case.full` 래퍼, `rl-*` 결합 콜백 보고를 구현. |
| `C9-F04` | **MINOR** | `FatalCallback` 시 prefix/카운터 유실(`Err` 반환), 거절 시 `sweeps_executed` 누락, 비자율 `df_dt=None` 묵인, `sweeps=0`의 `estimator_order=3`, solver 거절 시 controller 우회, divergence guard 테스트 누락. | `FatalCallback` 시 committed prefix 및 `WorkCounters`를 보존하는 부분 `Ok` 반환(`imex_rosenbrock.rs` 일치), 모든 거절 시도 `sweeps_executed` 누적, 비자율 `df_dt=None` fail-closed 거부, `sweeps=0` `estimator_order=2`, `adaptive_next_step_after_attempt` 경유 및 `min_step` 중단 가드, 4개 계약 테스트 추가. |
| `C9-F05` | **MINOR** | `reuse` 모드에서 `KrylovTransportStats`가 `prime+measured` 누적, `WorkCounters.recycle_*` 0 고정, `C2`/`C3` 문서 오기(`attempt`, `1e-5`, `order=5`), 동결 `R7:742` 문장 오기. | `KrylovTransportImexLinear::reset_stats()` 추가 및 `execute_once` 시작 시 호출(기저 `U,V` 보존), `WorkCounters.recycle_{projection_calls,refresh_matvecs,updates}` 집계, `C2`/`C3` 정정, 동결 `R7` 무수정 유지 및 `C10` 정오표 기록. |
| `C9-F06` | **MINOR** | 워크트리 잔여 `fort.17` 및 `.mypy_cache` 디렉터리 존재. | `fort.17`, 양쪽 `.mypy_cache`, `.pyc` 완전 삭제. |
| `C9-F07` | **NOTE** | 1-decade 보정 격자에서 `RL-02 vs RL-seed`의 동일 `(cand_rtol, base_rtol)` 쌍이 여러 target에 중복 선택됨; `RL-02`는 loose `PR2` 및 `ark43-direct` 대비 패배 포함 혼합 결과. | Post-C9 재검증 및 `performance.jsonl`에서 동일 `(case, cand_arm, base_arm, cand_rtol, base_rtol)` 쌍을 중복 제거(단일 정규 target 기록)하고 혼합 결과를 투명하게 보고. |
