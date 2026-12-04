# W4 C3 — Error Budget and Charged Cost Model

1. **Temporal Discretization & Dense Error**:
   - `SP-seed`, `SP-03`, `SS-seed`, `SS-04`, `CC-seed`, `CC-11` all evaluate the exact requested-time trajectory `max_requested_relative_l2` (`floor = 1e-30`) against frozen independent references (`H2/REFERENCES.json`, `H0/REFERENCES.json`, `V2/REFERENCES.json`).
   - `SP-03` preserves nonstiff order 4 / embedded order 3 while suppressing order-2 stiff Prothero–Robinson time-slope splitting error.
   - `CC-11` preserves nonstiff order 4 (main & interior dense) and L-stability (`R(inf)=0`) while suppressing stiff stage splitting error via the residual-implicit degree-3 Lagrange chart.
2. **Spatial Discretization Error Separation**:
   - Semi-discrete PDE error is split cleanly into fixed-grid temporal error (`||u_{h,N} - u_{ref,N}||`, decaying as `O(h^4)`) and fixed-small-`h` spatial error (`||u_{h,N} - u_exact||`, decaying as `O(dx^2)` on Cartesian 1D/2D/3D and interior sphere band, and `O(dtheta)` on the two polar cap rings for nonzonal `Y_1^1`).
3. **Roundoff & Transformation Bounds**:
   - `SS-04` enforces exact TwoSum diagonal balance at admission; FFT solves retain binary64 floating rounding (`~1e-14`) without overclaiming a residual certificate.
   - `CC-11` encloses physical reconstruction `y(theta) = c_n(theta) + z_n(theta)` via `rodas5p_core::directed::{Interval, add_up, mul_up}` and tracks `max_physical_reconstruction_roundoff_bound`.
4. **Full Charged Cost Model**:
   - Every run charges setup (included in `fresh`, primed separately in `reuse`), probe evaluations (`SP-03` cold/post-reject `phi_1` probe), all Pass 0 + Pass 1 evaluations (`CC-11`), rejected attempts, rollback, and output sampling into `WorkCounters` and wall time (`"timing_authority": "diagnostic_only"`).
   - Hot-loop heap allocations are audited separately (`rdi_evo_wave04_alloc`) and must equal `(0, 0)`.
