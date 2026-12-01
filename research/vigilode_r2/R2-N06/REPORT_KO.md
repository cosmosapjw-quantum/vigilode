# R2-N06 결과: qualified_limited / NO_ELIGIBLE_RELEASE_CANDIDATE

고정한 UC-S1 전체 구면 cohort 4개만 후보 적용 가능; 70개 qualification 분모는 유지(66개 NO_FROZEN_CANDIDATE, 4개 UNMATCHED_OR_INCOMPLETE_COMPARISON), fine diagnostic 21개 별도. 후보 sparse-old(기존 greedy coloring + FlopThreshold), 기준 RC2 release endpoint와 current P1(ColumnTested). 원래 stencil, solver, DAG, validation lock, policy를 수정하지 않았다. 46a1e69a와 5caefed7 사전 freeze 후 데이터 생성.

## 실제 실행
RC2/current 별도 fresh worktree/target Rust 1.94.1 measurement 빌드; native 4개 artifact가 양쪽에서 재컴파일됨. RC2 패키지와 tag 소비 파일 11개 byte 동일. 실제 테스트 RC2 5, current 71, 모두 통과(UC-P3 adapter bitwise contract 및 14개 pre-callback refusal 포함). 전체 workspace/release profile은 아니다.

28회 호출: source 4, nominal calibration 12, allocation 4, warm factor 2(shift별 총 6 counterexample), reference 6. 16 RETURNED, 2 TIMEOUT, 10 PROCESS_FAILURE. Calibration sparse는 모두 endpoint 도달, accepted 10/15/10/15, rejected 0, JVP 80/120/70/105. 64x128 tight RC2와 P1은 bitwise endpoint/work 동일, accepted 211, rejected 204, linear failures 204, RHS 1868, JVP 226861. Sparse tight RHS/JVP 120/120. Native sparse calibration wall 169.823407,211.553567,417.557649,744.261857 ms. 두 64 loose 비교군은 exit124, 네 96 비교군은 cap 근처 SIGKILL(-9; 직접 원인 미확정). Resource-inconclusive, 수치 실패나 speedup 증거 아님.

## Reference refusal와 원인 진단
여섯 독립 reference 호출 모두 source-check assertion에서 거부, solve_ivp 시간적분 미실행. 64의 JVP 상대 불일치 9.0673e-11 >5e-12, 96의 RHS 8.7913e-10 >5e-10 및 JVP 4.3647e-10 >5e-12. 동일 face coefficients의 difference-first flux 진단에서 RHS 1.0722e-14/2.0626e-14, 최대 JVP 4.6030e-16/1.7103e-16, matrix action backward-scaled JVP 최대 1.4469e-16/1.1850e-16. 극 인접 큰 행렬항의 상쇄에 민감한 checker 설계 한계를 지지하며 새로운 endpoint reference를 확립하지 않는다. 원래 gate와 refusal 유지; source parity RC2/current 초기상태, area, RHS, 4개 JVP 방향 일치. 실제 achieved error와 reference proxy 모두 미확정. 0/4 matched 각 comparator, paired/warmup timing 0, scope CI 없음. 같은 요청 tolerance 또는 timeout으로 speedup을 주장하지 않는다.

## 독립적인 필수 조건 위반
이미 준비한 sparse client warm numeric factor에서 64: 2866 alloc/dealloc, 4625754 bytes; 96: 6475 alloc/dealloc, 13013652 bytes. 두 grid에서 h=1e-6,.01,1e-6 반복 모두 동일, realloc 및 live delta 0. Warm factor는 필수 full attempt의 부분집합이므로 zero allocation 반례. Full-call allocation 관측은 return까지(해제 제외). exact allocation callsite 및 두 큰 grid 실제 선택 LU branch는 미계측; vendor local contribution workspace는 source-level 설명이지 정확한 귀속 증명 아님.

## 종결
독립 Fraction/identity audit 2678 assertions PASS_SCOPED_AUDIT; reference 부재의 분류 검증이며 actual achieved-error certificate 아님. 별도 native reviewer 없음. 14개 기존 spatial source hash 유지; 원래 C1/C2/C7 최소차수 1.7849483342823311/1.489466984922203/1.3328077123911466 <1.9 FAIL. 8 sequential stages 구조적 depth 8, 새 depth distribution 및 temporal order ladder 없음. G0 NOT_REQUALIFIED, production HOLD, 0/70 qualified. 20개 R/C stage ledger; C7 NOT_RUN_NO_MATCHED_ROWS, C8 CENSORED; MathHarness q/Beta 변경 없음. N07만 ready: NO_RELEASE 종결, RC2/연구 snapshot 보존. 새 solver, tuning, release/tag/main/crates.io 변경 및 N07 실행 없음.

제약: nominal 한 번씩만 실행, tolerance search/retune 없음; predeclared reference의 상쇄 민감성을 사후 수정하지 않음. 측정 프로파일과 scope 제한, full workspace/release profile/독립 native reviewer 없음. 최초 archive suffix lookup의 Cargo.toml 중복은 정확한 archive prefix로 해결, 11개 파일 byte equal 확인. Reference refusal와 SIGKILL은 별개의 미확정 사항이며 warm allocation 반례는 실제 확인된 release blocker이다.
