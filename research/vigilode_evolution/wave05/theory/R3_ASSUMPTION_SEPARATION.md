# W5 R3 Assumption Separation

1. **Exact vs rounded coefficient authority**: `RODAS5P` exact snapshot (`fixtures/rodas5p_coefficients_snapshot.json`) and `ARK4(3)6L[2]SA` exact rational/bit-pinned constants remain strictly distinct from derived `S_4(theta)`, `Q_stiff(theta)`, and `omega_i`/`eta_i`, which are certified via `rodas5p_core::directed::Interval`.
2. **Endpoint vs embedded vs dense separation**:
   - `CC-02`: endpoint `b`, embedded `b - b_hat` (drift cancels identically), cubic dense `d1..d3` + affine lift `y_n + theta dv` are separate maps.
   - `DD-04`: endpoint `b_code`, embedded `U_7`, base quartic `dense_h`, and lazy quintic correction `(Q_stiff, B_5)` are strictly distinct; endpoints `p_5(0)=y_0, p_5(1)=y_1` are invariant bit-for-bit.
   - `GC-06`: raw-`U` endpoint `b_code`, embedded `U_7`, and continuous quartic `dense_h` are unchanged; only per-stage GMRES residual budgets `tau_i` are allocated by discrete-stage adjoint weights `omega_i` with certified outward residual transport `B_dual`.
3. **Noncommuting & nonautonomous generality**: No `[J_N, L] = 0` or autonomous assumption is made; all proofs and tests include noncommuting `L, J_N` and explicit `t`-dependent forcing (`NL2`, `PR2`, `IMEX-5`, `IMEX-6`).
4. **Constraint & observable separation**: `#03` (`declared-invariant`) and `#09` (`declared-linear-observable`, `dual_budget=off`) do not share the unconstrained full-state `GC-seed` contract and are kept cleanly separated from `performance.jsonl`.
