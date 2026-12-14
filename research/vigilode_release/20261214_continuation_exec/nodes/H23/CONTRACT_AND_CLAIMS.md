# H23 — E3 30-Cell Public API Verification, Dual-Family Oracles & Full H40/Upstream Replay (`dae`)

## R1–R10 / C1–C10 Mapping
- **R1–R3 (Independent Oracles)**: Constructed exact 5D reduced-manifold E3 transistor amplifier bijections integrated independently with SciPy `Radau@1e-13` and `BDF@1e-13` (`atol = 1e-15`) at both `amp = 0.1` (`max_rel_diff = 4.476e-11`, `end_rel_diff = 7.343e-13`, `max_alg_V = 2.722e-15 V`) and `amp = 0.4` (`max_rel_diff = 1.031e-10`, `end_rel_diff = 2.623e-12`, `max_alg_V = 1.952e-15 V`), eliminating common-mode Rust errors.
- **C1–C6 (30 Public API Cells + 20 Comparators + Full Upstream Replay)**:
  - **30 Public API cells**: `amp ∈ {0.1, 0.4}` × `rtol ∈ {1e-6, 1e-8, 1e-10, 1e-11, 1e-12}` (`atol = rtol * 1e-2`) × `{Rodas5p::solve, VigilODE::solve_mass_fast, Rodas5p::solve_row_scaled}`.
  - **20 Comparator cells**: `LegacyGuard` (`MassSafetyMode::LegacyGuard`) and `SequentialEnforce` (`InteriorError::Enforce`) on identical 10 `(amp, rtol)` cells.
  - **Results**:
    - `false_successes = 0` across all 50 cells!
    - `rodas_vs_mass_fast_bit_mismatches = 0` (`10/10` exact bit-for-bit parity).
    - `legacy_accurate_regressions = 0` (`0` cells where `LegacyGuard` succeeded and `Rodas5p::solve` failed).
    - `rtol ∈ {1e-6, 1e-8, 1e-10}` (**18/18 public cells**): ALL `ACCURATE_SUCCESS` matching both `Radau@1e-13` and `BDF@1e-13` (down to `2.9e-11` at `rtol=1e-10`, `<= 1.2e-9 V` algebraic constraint residual across all 12 `t_eval` dense points). At `amp=0.4, rtol=1e-10`, opt-in `Rodas5p::solve_row_scaled` reduces `linear_solve_failures` from `33564` to `183` and wall time from `527.8 ms` to `253.8 ms`.
    - `rtol ∈ {1e-11, 1e-12}` (**12/12 public cells**): ALL 5 solvers (`Rodas5p::solve`, `VigilODE::solve_mass_fast`, `Rodas5p::solve_row_scaled`, `LegacyGuard`, `SequentialEnforce`) safely stop/refuse (`StepSizeTooSmall` in `SequentialEnforce`/`LegacyGuard`, typed `LinearSolveFailed` in `H22` certified `MassDenseLuClient`) due to binary64 `cond(W) * u` rounding floor (~`1e-12..1e-11`).
    - `post_failure_factor_invalidation_verified = true` on E3 `MassDenseLuClient`.
  - **H40 Replay**: `377/377` rows verified, `false_successes = 0`, `4/4` H40 negative controls rejected, `steady_alloc_zero_verified = true`.
  - **Upstream 6 Frozen Probes**: `1,202/1,202` rows (`matrix` 765, `adv` 201, `mask` 108, `producer` 108, `boundary` 2, `oracle` 18) **100% bit-identical (`0` diffs)** to frozen `RC-EXTENT` / `RC-MASS-COST`.

## Claim Matrix
| Claim | Classification | Evidence |
|---|---|---|
| All 18 valid E3 API cells (`rtol ∈ {1e-6, 1e-8, 1e-10}`) recover accurate dense & endpoint states matching dual SciPy oracles | `numerically_checked` | `H23/dae.json` (`max_rel_diff <= 1.98e-7` at `1e-6`, `<= 3.45e-11` at `1e-10`) |
| All 12 tight E3 API cells (`rtol ∈ {1e-11, 1e-12}`) hit binary64 pencil conditioning floor across all 5 solvers including `LegacyGuard` & `SequentialEnforce`; `0` false successes | `numerically_checked` | `H23/dae.json` (`legacy_accurate_regressions = 0`, `false_successes = 0`) |
| `Rodas5p::solve` and `VigilODE::solve_mass_fast` remain bit-identical across all 10 E3 cells | `implementation_verified` | `H23/dae.json` (`rodas_vs_mass_fast_bit_mismatches = 0`) |
| Full H40 (`377` rows) + 6 upstream probes (`1,202` rows) non-regressed & bit-identical | `implementation_verified` | `H23/dae.json` (`diffs = 0` on all 6 upstream probes) |
