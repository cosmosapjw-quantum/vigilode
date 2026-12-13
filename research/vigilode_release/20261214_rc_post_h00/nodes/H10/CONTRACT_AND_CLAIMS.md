# Node H10 — Mass 비용 원인 분리 (`alias_panel`)

- **Node ID**: `H10` (`mode: dev`, `deps: ["H00"]`, `artifact: alias_panel`, `attempt_cap: 3`)
- **Pinned Execution**: Solo `taskset -c 8`, `--profile measurement`, `threads = 1`, `crates/` untouched (`0` edits), `OQ-6` locked (`0` protected files).
- **Raw SHA-256**: `h10_alias_panel_raw.json = a0e11e02e7f3748a...`, `h10_stage_clocks_raw.json = 70442c29be716a82...`.

## R1–R10 / C1–C10 Summary

1. **Experiment A — Fixed `n=64` Controlled `mod 4096` & Row-Stride Panel** (12 Latin blocks × 3 reps, identical kernel/data/active-support SHA-256 `880d0938122192d6...`):
   - `delta_4k = 0 B`: `40.63 us` (`1.0000x`)
   - **`delta_4k = 8 B`**: **`145.77 us` (`3.5876x`, `+105.14 us`!)**
   - **`delta_4k = 16 B`**: **`142.99 us` (`3.5190x`, `+102.36 us`!)** — exact glibc 16-byte malloc header spacing between adjacent `32,768 B` (`8 × 4096 B`) `w` and `w_assembled` buffers!
   - `delta_4k in {32, 64, 256, 512, 1024, 2048} B`: `40.66–41.10 us` (`1.0008–1.0114x`)
   - `stride = 65` (`delta = 0`): `42.63 us` (`1.0491x`)
   - Naive scalar fused loop (`fused_stride64_delta{0,16,512}`): `54.76–55.71 us` (`1.348–1.371x`) — per-element branches defeat LLVM AVX2 vectorization!
2. **Experiment B — Boundary Dimension Sweep `n in {60, 63, 64, 65, 66, 128, 180}`** (full `WFilteredEnforce`, 100% bitwise identical witness & `WorkCounters` between `LegacyGuard` and `SafeDefault`):
   - `n=60` (`in_place`): `219.0 -> 377.8 us` (`1.731x`)
   - `n=63` (`in_place`): `235.5 -> 409.4 us` (`1.743x`)
   - `n=64` (`in_place`, post-fragmentation heap): `238.0 -> 417.3 us` (`1.753x`); fresh-heap `h10_stage_clocks`: `236.5 -> 537.8 us` (`2.274x`, `d_fac = +168.3 us` vs `n=63`'s `+62.3 us`!)
   - `n=65` (`faer`): `587.3 -> 763.8 us` (`1.302x`)
   - `n=66` (`faer`): `594.2 -> 778.0 us` (`1.306x`)
   - `n=128` (`faer`): `2578.8 -> 3554.7 us` (`1.377x`)
   - `n=180` (`faer`): `5492.3 -> 6934.2 us` (`1.259x`)
3. **Separate Instrumented Stage Clocks & Explicit Clock-Observation Overhead (`h10_stage_clocks_raw.json`)**:
   - Clock observation overhead (`inst - uninst` on `SafeDefault`): `n=63: 32.9 us`, `n=64: 17.2 us`, `n=65: 31.1 us`, `n=66: 17.9 us`, `n=180: 67.0 us`.
   - **`linearize()` non-vectorized `.enumerate().find(!is_finite)` penalty**: `n=63: +24.6 us`, `n=64: +26.1 us`, `n=65: +27.2 us`, `n=180: +281.5 us` (`5.6–6.1x` slower than `LegacyGuard`!).
   - **`solve_in_place()` (`check_post_solve_safety`) L1D working-set thrashing**: `n=63: +76.8 us`, `n=64: +78.9 us`, `n=65: +86.6 us`, `n=180: +337.8 us`. At `n=64`, strict `< 1.20x` permits at most `47.3 us` total overhead, proving `H20` MUST eliminate both the `32 KiB` `w_assembled` copy/aliasing AND the `66 KiB` L1D working-set thrashing in `check_post_solve_safety` (via `u_diag`, contiguous support-only `w_packed`, and pre-scaled `step_eff_base`).

## Claim Matrix

| Claim | Classification | Evidence |
|---|---|---|
| At fixed `n=64`, glibc's 16-byte malloc header spacing (`delta_4k = 8/16 B`) triggers a `3.52x-3.59x` (`+102.4..105.1 us`) 4K partial-overlap `memcpy` stall in `w_assembled.copy_from_slice(target)`. | `implementation_verified` | `alias_panel.json#exp_a_fixed_n64_mod4096_and_stride` |
| Naive per-element scalar fused assembly regresses `+35%` by preventing LLVM AVX2 vectorization; vectorized passes + integer SIMD finiteness reduction are required. | `implementation_verified` | `alias_panel.json#exp_a_fixed_n64_mod4096_and_stride` |
| Non-vectorized `.enumerate().find(!is_finite)` in `linearize()` costs `+26.1 us` (`n=64`), `+27.2 us` (`n=65`), and `+281.5 us` (`n=180`). | `implementation_verified` | `alias_panel.json#stage_clocks_and_observation_overhead` |
| Current `check_post_solve_safety` (`+78.9 us` at `n=64`) alone exceeds the `47.3 us` `< 1.20x` total budget at `n=64`, necessitating L1D-resident `u_diag` + contiguous support-packed `w_packed` + `step_eff_base` in `H20` with zero threshold weakening. | `derived` + `implementation_verified` | `alias_panel.json#four_quantified_cost_mechanisms` |
