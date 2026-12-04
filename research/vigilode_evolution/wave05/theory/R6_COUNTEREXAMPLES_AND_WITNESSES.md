# W5 R6 Counterexamples and Pre-Implementation Witnesses

- **W-W5-R6-01** (`CC-02 naive L*z_i + r_i cancellation`): |R(-1e12)| = 4.578e-05 (naive) vs 9.333e-12 (scaled increment 4*(z_i-prev_sum)) -> Scaled-increment H_gz[i] = 4*(z_i - prev_sum) is mandatory for L-stability and subnormal safety.
- **W-W5-R6-02** (`Proposal #01 (DENSE_DEFECT degree=3)`): Local dense order drops to 4.077 (global order 3) vs 4.964 (global order 4). -> Refuted prior to implementation.
- **W-W5-R6-03** (`DD-04 Midpoint-Bubble Order-5 Obstruction`): b(theta)=theta^2(1-theta)^2 has b'(1/2)=0.0 and ratios [0.5625, 1.0, 0.5625]. -> DD-04 honestly claims stiff dense order lift 3->4 and nonstiff order 4 (never order 5), motivating W6 multi-node degree-5 composition.
- **W-W5-R6-04** (`Proposal #09 (declared-linear-observable, dual_budget=off)`): Unweighted local |c^T e| = 0.0 while propagated |c^T dy(T)| = 0.9516, exactly matched by adjoint z^T e = 0.9516. -> Observable-only step control without discrete adjoint transport fails on coupled modes.
- **W-W5-R6-05** (`Proposal #05 (CAUSAL_CHART oscillatory)`): Tolerance inflation sqrt(2)*max(1,gamma+omega) = 15.56x at gamma=1, omega=10; dissipative PDE/PR corpus lacks declared (x,v) chirp pairs. -> Refuted prior to implementation.
- **W-W5-R6-06** (`Proposal #12 (GOAL_CONSTRAINT nonlinear-slab)`): retro_nonlinear hard-capped at MAX_N=32 (< 256..1024 PDE dimensions) with O(n) full-state slab dual scaling. -> Refuted prior to implementation.
