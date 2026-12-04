# W5 R4 Proposal Equations (All 12 Active Proposals)

### #01 `DENSE_DEFECT` (`2381d90923e521e9...`)
- **Parameters**: `{"probe_nodes": ["1/2"], "filter": "W", "storage": "requested", "degree": 3}`
- **Equation**: Degree-3 Hermite continuous extension over RODAS5P step: drops nonstiff dense order from 4 to 3 and inflates d(1/2) to O(h^3).

### #02 `CAUSAL_CHART` (`0924d3512ed0ee1e...`)
- **Parameters**: `{"chart": "affine", "window": 1, "degree": 3}`
- **Equation**: Step-local causal affine chart y(t_n+tau)=P(tau)z(tau)+y_n+tau v_n, (I-h gamma L)dv=h(L y_n+N_0)+gamma h^2 sigma_1, cancellation-free H_gz[i]=4(z_i-prev_sum) (2 apply_l/step).

### #03 `GOAL_CONSTRAINT` (`0debf296704006c4...`)
- **Parameters**: `{"goal": "full-state", "dual_budget": "off", "constraint": "declared-invariant"}`
- **Equation**: Full-state ODE + declared-invariant projection/certification via InvariantModulePlan; requires invariant conservation law and fails closed on forced PR2/IMEX-6.

### #04 `DENSE_DEFECT` (`2a805cae622a1b15...`)
- **Parameters**: `{"probe_nodes": ["1/2"], "filter": "W", "storage": "requested", "degree": 5}`
- **Equation**: Requested-only lazy double-resolvent quintic lift p_5(theta)=p_4(theta)+2*gamma*Q_stiff(theta)*(E_{1/2}-E_{1/2}^{(2)})-B_5(theta)*E_{1/2}^{(2)}, lifting stiff dense local order O(h^4)->O(h^5).

### #05 `CAUSAL_CHART` (`d5e7d9e24136b968...`)
- **Parameters**: `{"chart": "oscillatory", "window": 1, "degree": 3}`
- **Equation**: Oscillatory chirp chart y=exp(alpha t + i omega t) z via ExponentialChirpChart: requires declared 2nd-order (x,v) oscillator pairs and inflates tol by sqrt(2)*max(1,gamma+omega).

### #06 `GOAL_CONSTRAINT` (`d64002899c49e129...`)
- **Parameters**: `{"goal": "full-state", "dual_budget": "discrete-stage", "constraint": "none"}`
- **Equation**: Matrix-free JVP-only raw-U RODAS5P with 8x8 discrete-stage adjoint weights omega_i and Lagrange-optimal per-stage inner GMRES thresholds tau_i via allocate_transpose_stage_tolerances + certified outward B_dual=sum omega_i ||r_i||_2.

### #07 `DENSE_DEFECT` (`b765201056667122...`)
- **Parameters**: `{"probe_nodes": ["1/3", "2/3"], "filter": "W", "storage": "requested", "degree": 4}`
- **Equation**: Two-node W-filtered quartic dense defect probes at {1/3, 2/3}; identical recipe_id to already-built wave03::DD-08.

### #08 `CAUSAL_CHART` (`0fe944775e9014bf...`)
- **Parameters**: `{"chart": "identity", "window": 1, "degree": 5}`
- **Equation**: Identity chart (P=I, c=0) with degree-5 interpolation over order-4 ARK4(3)6L[2]SA endpoint: no coordinate transport and endpoint order-4 ceiling.

### #09 `GOAL_CONSTRAINT` (`a0f4f150d62246ed...`)
- **Parameters**: `{"goal": "declared-linear-observable", "dual_budget": "off", "constraint": "none"}`
- **Equation**: Declared linear observable c^T y with dual_budget=off: ker(c^T) is (n-1)-dimensional so hidden coupled modes corrupt c^T y(t_f) without discrete adjoint transport.

### #10 `DENSE_DEFECT` (`0cc0cc57265b61a3...`)
- **Parameters**: `{"probe_nodes": ["1/2"], "filter": "dual-weighted", "storage": "requested", "degree": 4}`
- **Equation**: Dual-weighted filter on single midpoint probe at degree 4: identical to refuted wave03 #05 ((n-1)-D nullspace or O(n) transpose solves).

### #11 `CAUSAL_CHART` (`61a893501583b576...`)
- **Parameters**: `{"chart": "identity", "window": 1, "degree": 4}`
- **Equation**: Identity chart (P=I, c=0) with degree-4 interpolation: no coordinate transport over CC-seed.

### #12 `GOAL_CONSTRAINT` (`ff32c9bf75c095ba...`)
- **Parameters**: `{"goal": "full-state", "dual_budget": "nonlinear-slab", "constraint": "none"}`
- **Equation**: Full-state nonlinear-slab dual budget: retro_nonlinear hard-capped at MAX_N=32 and O(n) backward slab dual solves.

