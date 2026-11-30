# V03-N04 연구 결과

**판정:** completed / qualified_limited. 실제 protected sequential matrix-free observed driver의 endpoint-dependent WRMS와 현재 선택 action을 다룬다. 다른 solver/route나 모든 controller 내부 분기·미래 grid equivalence·전역오차까지 보장하지 않는다.

유도: s_i=atol_i+rtol max(|y0_i|,|y1_i|)의 변동을 포함하면 (I+Delta)(q-qhat)=z-Delta qhat이다. shat>0, kappa_s<1이면 |epsilon-epsilonhat|<= (rho+kappa_s epsilonhat)/(1-kappa_s). 원래 rational 반례에서 embedded error 9/10은 동일하지만 endpoint 2→3/2, scale 1→3/4, WRMS 9/10→6/5이므로 accept→reject가 된다. B=3/10은 실제 차이와 같다. Python Fraction 22 checks와 Wolfram 결과를 보존했다. 자세한 유도는 THEORY.md.

N03의 actual row, current candidate 및 context를 검증하고 exact same-row interval과 actual ordered binary64 replay interval을 구분한다. Direct assembly discrepancy가 포함된다. Positive bound의 중심은 exact norm of represented observed e and scale이지 rounded norm과 같다고 가정하지 않는다. Zero scale의 exact zero/nonzero 및 NaN 실제 규칙, overflow, threshold equality, nextafter strict sides와 overlap을 검증했다. N03 입력이 없는 evaluate_boxes는 conditional 진단이다. BoundGuard가 enclosure/current report를 borrow하고 실제 trace report와 연결된 selected_action을 따로 제공한다. 실제 callback 동일성을 자동 인증하지 않는다.

실제 scalar N03→N04 fixture: observed WRMS 0.00012433548389724247; exact reference [0.000124335483435936,0.00012433548437241283], machine replay [0.00012433548344666494,0.00012433548435475197]; PreservedAccept. 실제 traced report에서 AcceptUnclipped가 보존됐지만 next_h_if_same_inputs=None이다. 같은 error=.5, trial=.1에서 이전 PI error .01과 .9의 next h는 0.06860988775597131, 0.0983390728914561이다.

실제 LGMRES protected trace는 31 attempts(29 accepted,2 rejected)였다. Before/after controller와 cache, 물리상태 및 cursor를 비교하고 실제 controller replay를 확인했다. 거절된 시도만 RHS 16, JVP 86, 선형 solve 16회를 소비했고 복원 후에도 작업량은 보존됐다. 전체 RHS 262, JVP 1438, linear solve 264회이며 관찰 여부에 따른 실제 solver counters와 결과/diagnostics는 일치했다. Trace capture는 31 report와 62 snapshot을 보유하므로 별도 heap/time 비용이 있으며 이를 실측하지 않았다. Recoverable 및 terminal failure, trace cap, epoch 선언 presence와 추가 callback read 없음도 테스트했다. 외부 epoch 값은 미관측이다.

최종 고정 소스 Rust/Cargo 1.94.1: N04 14/14, N03 회귀 14/14 통과. attempt01 12 N04 및 14 N03 통과 이후 typed result 및 explicit clipping/trace binding을 추가해 attempt02를 실제 실행했다. 새 구현에 대한 별도 red-before-green build는 수행하지 않았다. Native subagent 도구 부재로 serial fallback과 same-context review; exact oracle/CAS는 별도. 독립 모델 C9 리뷰를 주장하지 않는다.

출력: WRMS_GUARD_INTERVAL.json, SELECTED_BRANCH.json, ATTEMPT_TRACE_RECEIPT.json. Actual trace states는 runtime in-memory이며 durable evidence는 code/실행 로그와 요약이다. 원래 RC2/역사적 spatial failures/G0와 고정 14-node DAG를 유지했다.

다음: V03-N05 (V2 signed stage adjoint와 잔차 예산). N03 actual residual, stage radii와 actual C row에서 Bhat_ii=D, Bhat_ij=-h(alpha_ij Japp_i+Gamma_ij L), s=C*ell-Bhat*psi를 구현한다. Center=Σ psi_i*r_i; radius는 Σ(||psi_i|| zeta_i+||s_i|| a_i) 및 pairing evaluation enclosure. zeta_i=h(epsilon_J_i R_i+H_i R_i^2/2). Affine exact/perturbed dual과 첨부 nonlinear 3-stage fixture의 center 6558947/73156608000 및 correction을 검증한다. Hessian, dual residual, pairing error를 빼지 말고, tolerance allocation 후 같은 candidate를 재검증한다. Forward fallback과 all-in work 비교; speedup 없는 강제 signed mode 금지. N04 결과는 이후 N08의 decision dependency이며 grid equivalence로 승격하지 않는다. 이번에는 N05를 실행하지 않았다.
