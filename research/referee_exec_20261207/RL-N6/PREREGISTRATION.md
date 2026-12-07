# RL-N6 Preregistration — Events: Interval Filter, Dyadic Exact Fallback, Certified Near-Tangency

- **Unit**: `VIGILODE-REFEREE-EXEC-20261207`
- **Node**: `RL-N6` (`order_index: 12` in `PLAN.json["order"]`)
- **Governance**: `official_release = "HOLD"`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = "diagnostic_only"`, `external_wins_substitute_for_G0 = false`.

## 1. Lineage Scan & Prior Verdicts
- **`L-0175` (`PASS`)**: `R2_R4_supporting_exact_rational_no_native_timing` — Registered exact-rational cubic identities, minimum dyadic grid 512-to-256 fixture, invariant-ball and branch/residence controls pass; no compiled enclosure, native performance or general branch theorem.
- **`L-0195` (`PASS`)**: `WP7_frozen_WP2_768_panel_rational_degree_elevation_HOLD` — Degree elevation 9 to 12 rigorously preserves exact original polynomial and weakly decreases Bernstein absolute residual upper; 768/768 frozen WP2 source panels non-increase and 764 strict, tests 8/8. No native solver/speed/production/DAG promotion.
- **Prior benchmark runs (`20261206-adversarial-bench/raw_runs/RAW_RUNS.jsonl`)**:
  - `E4_high_freq_oscillator_events`: both `vigilode_rodas5p_events` and `vigilode_poly_events` find all 9 crossings; `vigilode_poly_events` constructs exact `BigRational` polynomials on every step before checking sign exclusion.
  - `E5_grazing_double_root_events`: `vigilode_poly_events` finds all 4 substep double crossings for `event_b` (`y[0] - 0.9999`) across `rtol in {1e-5, 1e-6, 1e-7, 1e-8}`, whereas sampled `vigilode_rodas5p_events` misses them at `1e-5..1e-7`. Neither arm detects `event_a` (`(y[0] - 1.0)^2`) because numerical damping leaves `y_rep(theta_max) < 1.0` with zero exact real roots.

## 2. Scope & Invariants
- **Unpinned files only**:
  - `crates/rodas5p-integrators/src/retro_event_poly.rs`
  - `crates/vigilode/src/polynomial_events.rs`
- **Opt-in & Default-Off Bit-Identity (`I1`)**:
  - `PolynomialEventPolicy::default()` keeps `interval_filter: false` and `touch_tolerance: None`. With default options, outputs and root reports remain bit-for-bit identical to baseline.
- **Soundness**:
  - `fast_interval_excludes_band` uses outward-rounded binary64 `Interval` arithmetic (`rodas5p_core::directed`) to build the exact-real quartic component polynomials directly from `FastDenseSegments` without `BigRational`, composes the declared event polynomial, converts to outward Bernstein coefficients on `[0, 1]`, and excludes a step ONLY when every Bernstein coefficient (on `[0, 1]` or on every de Casteljau bisected subinterval up to depth 2) lies strictly outside `[-half_width, +half_width]`. Any nonfinite/arithmetic failure falls back conservatively to exact rational isolation (`Ok(false)`).
  - Certified near-tangency (`touch_tolerance: Some(band)`) isolates exact roots of `P'(theta)` in `(0, 1]` and certifies `RootKind::Touch` (`Direction::Touch`) when an isolated interior stationary point has no overlapping exact root, outward-rounded `|P([theta_lo, theta_hi])| <= band`, and bends away from zero (local extremum grazing zero without crossing).

## 3. Arms & Corpus
- **Corpus**: `E4_high_freq_oscillator_events` (`t in [0, 20]`, `y0 = [1, 0]`, `g = y[0] - 0.25`, 9 crossings) and `E5_grazing_double_root_events` (`t in [0, 10]`, `y0 = [0, 1]`, `event_a = (y[0] - 1.0)^2`, `event_b = y[0] - 0.9999`, 4 crossings + 2 grazing peaks at `pi/2` and `5*pi/2`), evaluated at `rtol in {1e-5, 1e-6, 1e-7, 1e-8}`, `atol = max(0.01 * rtol, 1e-12)`.
- **Arms**:
  1. `vigilode_rodas5p_events` (sampled Illinois locator)
  2. `poly_events_default` (`PolynomialEventPolicy::default()`)
  3. `poly_events_fast_filter` (`PolynomialEventPolicy { interval_filter: true, ..Default::default() }`, plus `touch_tolerance: Some(1e-6)` on `E5 event_a`, and separately verified on linear grazing `y[0] - 1.0` with `touch_tolerance: Some(1e-3)`).

## 4. Thresholds & Classification (`PLAN.json` Revision 2)
- `E4/E5` polynomial path wall time within `3x` of sampled locator with identical crossings: **`UNGROUNDED`** (`Q9` — report exact measured ratios under `timing_authority = "diagnostic_only"`, never claim `PASS` on this provisional threshold).
- Kill criterion: filter decides `< 90%` of steps on `E4`: **`UNGROUNDED`** (`Q9` — if triggered, close as `KILLED_NEGATIVE` (`N`); otherwise report `NUMBERS_REPORTED_PROVISIONAL_THRESHOLD`).
- Functional contracts (exact same roots on `E4`, all 4 double crossings on `E5 event_b`, certified `Touch` events on `E5 event_a` with declared `touch_tolerance = 1e-6`, default-off bit-identity `I1`): deterministic mathematical checks.
