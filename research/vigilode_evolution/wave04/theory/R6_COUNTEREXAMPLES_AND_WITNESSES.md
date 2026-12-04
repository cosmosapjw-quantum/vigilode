# W4 R6 — Counterexamples, Refutations, and Geometric Witnesses

- **`W-W4-R6-01` (Stiff Hermite Chart Blowup)**: Using unfiltered `h f(t_{n+1}, y_{n+1}^{(0)})` in a cubic Hermite chart and passing `L c_n` into explicit stages amplifies stiff modes by `O(|h L|^2 / (1 - gamma h L)) > 500` at `z = -156.25`. Solved by `CC-11`'s bounded stage-state Lagrange chart + residual-implicit splitting (`R(-1e12) = 7.97e-12`).
- **`W-W4-R6-02` (`#09` 1D-Spherical Refutation & Polar Cap Witness)**: `SphereLaplacian` on nonzonal `Y_1^1` exhibits pole-ring order `0.9915` (1st order) vs interior-band order `1.9954` (2nd order) with area-weighted conservation drift `1.33e-16`. `dimension=1, geometry="spherical"` violates `SphereGrid::new(rings>=2, longitudes>=2)`.
- **`W-W4-R6-03` (`SS-04` Checked-Periodic Refusals)**: Exact TwoSum rejects `1 ULP` diagonal perturbation, damped `IMEX-6`, variable-coefficient `H09`, and `SphereLaplacian`.
- **`W-W4-R6-04` (`#05`/`#08` Serial Multi-Step Slab Refutation)** and **`W-W4-R6-05` (`#01`/`#07` Prior Wave02 Woodbury)**.
