# W4 R1 — Problem, Domain, Units, and Comparison Contract

- **Wave**: `W4` (`SOURCE_SPATIAL`, `CAUSAL_CHART`, `SHIFTED_STRUCTURE`)
- **Purpose**: Integrate source-aware temporal/spatial charts across ODE, Cartesian1D/2D/3D and sphere with separate spatial error.
- **Lineage HEAD**: `d6ff7b533e06b78e2a6fcd924126f2768e2090c0` (`82/82` `PREFLIGHT_VERIFIED`)
- **Implementation Cap**: `<= 3` native candidates out of `12` active proposals (`0` discarded aliases)
- **Comparison Contract**: Strict matched-error (`max_requested_relative_l2`, ratio `<= 1.25`, targets `1e-4, 1e-6, 1e-8`) with error-only `rtol` selection on `train` split (`NC2, NL2, PR2, IMEX-5, IMEX-6`), separate `fresh` vs `reuse` lifecycles, `15` alternating `AB/BA` blocks after `3` warmups, `10,000`-draw bootstrap (`seed=20261204`), `"timing_authority": "diagnostic_only"`, and `hot_loop_allocations == 0`.
- **Spatial/Chart Honesty**: Spatial discretization error (`O(dx^2)` Cartesian 1D/2D/3D and interior sphere band; `O(dtheta)` on the two polar cap rings for nonzonal `Y_1^1`) is strictly separated from temporal integration error at fixed grid. Periodic Fourier admission is never transported to a sphere.
