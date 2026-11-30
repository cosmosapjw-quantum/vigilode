# V03-N05 연구 결과

**판정:** completed / qualified_limited. 선언된 N03 affine 및 scalar quadratic 모델의 fixed attempt, main/embedded scalar goal. 기존 solver나 inner forcing 정책 변경 없음.

Bhat_ii=D, Bhat_ij=-h(alpha_ij Japp_i+Gamma_ij L). d=k-khat, r=RHS-LHS, Bhat d=r+nu. g=C^T ell, s=g-Bhat^T psi이면 g^T d=psi^T r+psi^T nu+s^T d. zeta_i=h(eps_J,i R_i+H_i R_i^2/2)와 weighted dual L1, outward pairing interval을 사용한다. SignedReadout은 실제 N03 enclosure를 borrow하고 goal을 보존한다. Original rational nonlinear center 6558947/73156608000, correction 98022917/142216445952000, actual 367103311/4063327027200. Fraction independent full block oracle 85 assertions, 4 cases; Wolfram 두 identity True (서비스 warning 보존). Same-row numerical-stage 오차이지 global flow/LTE 또는 rounded output assembly 오차가 아니다.

| 사례 | Forward | Signed |
|---|---:|---:|
| affine h=1/4, main | 5.518167456713859 | 0.08471101701280753 |
| affine h=1/4, embedded | 2.906576561902246 | 0.008323581399217347 |
| conditioning kappa=16, main | 684782.6747389748 | 5.39404962336531 |
| quadratic main | 0.004186978358937488 | 0.00009034573820913617 |
| quadratic embedded | 0.004749624008864778 | 0.0047263577697855405 |
| quadratic main, Japp shift 1/8 | 0.004186978358937488 | 0.0001487349612305207 |

Affine ell=(1,-1/2), quadratic ell=1. Nonlinear main signed interval은 목표 2e-4를 만족, forward는 인증하지 못한다. Embedded 개선은 작다. Nonnegative majorant 0.0038881305398226914는 signed magnitude 9.03457e-5와 다르다. Two goals budget 0.001 each, forward uniform target 0.0009364305015061993, signed-derived 0.0009493652560466362. Original candidate 모두 reject, exact stage의 rounded candidate를 N03에서 다시 enclose해 모두 recheck admit. 최적 allocation이나 native tolerance reduction이 아니다.

실제 native protected GMRES scalar affine step h=1/8, main goal budget 1e-10. 동일 candidate의 forward 1.280032335533895e-15, signed 7.109102106775125e-16 모두 budget 만족. Native RHS=15, ft=1, JVP=59, linear solves=16, iterations=7, rejected attempts=0. N03 공통 8 interval RHS, 8 derivatives, 7 L applications, 8 witness calls, 28 beta blocks. Signed 추가 one dense transpose LU/setup/workspace, 28 offdiag transpose products, 8 transpose solves, 36 residual block products, 8 pairing terms, 28 budget edges; additional JVP=0, iterative dual iterations=0. Fixture setup 이후 N03 enclosure 0 alloc, forward 0 alloc, generated dual+evaluation 9 allocations. Supplied dual evaluation 0 allocations. 이 경우 forward-only 채택. 전체 native solve zero-allocation이나 wall-time speedup은 아니다. 실제 tolerance policy 변경과 primal iteration savings 검증은 미수행.

최종 fixed source Rust/Cargo 1.94.1: N05 10/10, N03 14/14, N04 14/14, input hashes unchanged. Exact 85/85. Native subagent unavailable; direct review plus separate exact oracle/CAS. 초기 9 tests 이후 typed result, arithmetic recheck 및 native comparator 추가. No independent model review or separate red-before-green build.

출력: signed_output_enclosure, residual_budget_candidate, policy_choice. 다음 V03-N06 typed P/U mass connection과 physical output: P state map과 U equation map을 분리하고 actual shift nonsingularity, off-image RHS, full residual과 physical output mismatch를 검증한다. N06은 이번에 실행하지 않음.
