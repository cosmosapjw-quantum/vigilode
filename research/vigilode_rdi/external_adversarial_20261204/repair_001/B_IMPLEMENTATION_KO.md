# B: Python / Julia 외부 계측 계약 수정

## 구현

- RDI-external-measurement-v2; cold_wall_seconds=null; first_solve_wall_seconds, warmup_wall_seconds를 분리했다. Warmup은 컴파일을 포함할 수 있는 준비 solve이며 순수 JIT 비용이나 fresh-process cold latency로 주장하지 않는다.
- Solver setup, integration, physical requested output를 하나의 timer로 계측한다. Process startup/import, case/callback 구성, warmup, validation, serialization은 범위 밖이다. Julia FFT의 physical inverse transform도 timer 안으로 이동했다.
- Julia CapGuard의 첫 callback 시계 재설정을 제거했고 완료 뒤 elapsed cap을 재검사한다. 각 solve는8초, 명시 warmup은60초, 별도 supervisor process는 각 active phase deadline과 process180초/전체900초를 제한한다.
- SciPy tracemalloc은 별도 audit invocation에서만 실행하며 peak_traced_bytes로 기록한다. Julia의 선택적 @allocated는 cumulative GC heap bytes다. 두 allocation scope는 실제 포함되는 measurement wrapper를 명시한다. 미계측 allocation은null이다.
- st.nsolve는 linear_solves; 실제 GMRES iteration 계측이 없는 경우 linear_iters=null이다.
- Primary의12개 실제 시각과 물리상태를 보존한다. Primary와 모든 timed repeat의 status/시계/finite/initial-state를 검사한다. Byte hash 차이만으로 실패시키지 않고 다른 trajectory를 trajectory_variants에 보존한다. 행의 dense/interior/endpoint 오차는 primary와 모든 유효 timed repeat의 최댓값이며 primary 오차는 별도필드다. 실패 repeat은 시간분포를 fail-closed 처리한다.
- --repo-root, --reference-dir, --fixtures(JSON fixtures), 반복가능 --case/--arm/--rtol, --repeats, --wall-cap, --warmup-cap, --watchdog-state, 선택적 --alloc-audit를 지원한다. Julia fixed-step 선택은 --steps다. 기존 원본 results 경로와 기존 output 덮어쓰기를 거절한다.

## 실제 검증

최종 네 selected raw는 validation/python_julia_final/에 모았다. B_FINAL_VALIDATION.json이 최종 source hash 및 파일별결과의 정본이다.

| Case / arm | rtol | 물리 max-error envelope | 공식 달성 target |
|---|---:|---:|---|
| H01 / scipy_dop853 | 1e-6 | 2.242400410842426e-07 | 1e-04, 1e-06 |
| H07 / diffrax_kencarp4_fft_jit | 1e-6 | 7.752845478772165e-08 | 1e-04, 1e-06 |
| H01 / julia_tsit5 | 1e-6 | 5.232868220742494e-08 | 1e-04, 1e-06 |
| H07 / julia_kencarp47_fft | 1e-6 | 0.0006119963323087995 | 없음 |

네 canonical trajectory hash와 primary error는 기존 동결 결과의 동일 case/arm/rtol 행과 정확히 일치한다. 측정·보존 계약을 바꿨으며 이 네 대표 경우에서 solver의 수치 결과는 유지됐다.

Python8개 fault injection은 정상경로, 유한 roundoff variant, 초기값 오류, nonfinite, clock 오류, solver 실패 status, repeat 예외, allocation audit 예외 및 trace/timing 분리를 검사했다. Julia6개는 첫 callback에서 deadline을 재설정하지 않음, finite variant 허용, 초기값/비유한/시계/status gate를 검사했다. 외부 watchdog 고장주입은 실제 stalled child를 약0.183초에SIGTERM으로 종료했다. 단일스레드 대표4개 smoke를 각1개 검증 repeat로 실행했다. 검증 실행 누계는 약8분으로15분 한도 안이다. 대규모 campaign은 실행하지 않았다.

개발 중 test module 등록 누락과 NumPy bool JSON 직렬화 오류를 찾아 수정했다. 최초 실패 로그/결과를 남겼고 최종 source에서 재실행했다. 중간 B_VALIDATION.json의 실패를 최종 성공으로 덮어쓰지 않았다.

## 남은 정확도 문제

JuliaFFT H07은 rtol1e-6에서 물리오차6.119963e-4이므로 공식 세 target을 모두 달성하지 못한다. Functional/integration success를 accuracy success로 해석하지 않는다. Runtime diagnostic에서 해당 case의 W는 Diagonal{ComplexF64,Vector{ComplexF64}}, 실제 LinearSolve 선택은 DiagonalFactorization이었다. 따라서 이 case의 정확도 저하를 명시적 DiagonalFactorization 누락으로 설명할 수 없다. 큰 IMEX case까지 원인 일반화하거나 미확정 알고리즘을 변경하지 않았다.

원본 results/REPORT/SUMMARY, production crates/default, DAG는 변경하지 않았다. Commit/push는 root가 수행한다.
