# H30 — Mass Cost Convergence, Clean-Room Provenance, 6-Probe Replay & Hardened Verification (`mass_cost`)

## R1–R10 / C1–C10 Summary
- **Clean-Room OQ-6-Safe Build (`5faee3a90`, `crates_tree = 71a8a1c0...`)**: Built fresh `cost-measurement` binary directly from `git archive 5faee3a90 -- <1,398 non-protected paths>` (`10` `*holdout*` paths strictly excluded pre-extraction; `protected_files_in_clean_room = 0`), recording explicit `.rlib` SHA-256s for `vigilode`, `rodas5p_integrators`, `rodas5p_core`, `serde_json`, `serde`, `faer` (`MINOR-W2-H24-01` resolved).
- **Primary 4-Arm Williams 12-Block C8 Timing (`CPU 8`, `busy_pre = 4.00%`, `432` runs)**:
  - **`n = 64`: `final / guard = 1.131642`** (`< 1.20`; vs `rc_extent / guard = 2.673975`)
  - **`n = 65`: `final / guard = 1.119477`** (`< 1.20`; vs `rc_extent / guard = 1.558878`)
  - **`n = 180`: `final / guard = 1.080657`** (`< 1.20`; vs `rc_extent / guard = 1.368832`)
  - **Allocations**: `0 req / 0 B` direct & observed steady across all `432` runs; setup allocations separated (`313,134 / 324,846 / 1,927,694 B`).
  - **Witness & Counter Parity**: 100% bit-identical across all 4 arms and all 3 dimensions.
- **Boundary Sweep `(63, 64, 65, 66, 180)` & Fixed-`n=64` 4K-Offset Control**: All 5 boundary dims `< 1.20` (`1.157136 / 1.131039 / 1.128078 / 1.137425 / 1.09602`); `h10_alias_panel` confirms fixed-`n=64` mod-4096 offset & faer transpose attribution.
- **6-Probe `dev == measurement` Replay (`1,202 / 1,202` rows)**: `matrix` (765), `adv` (201), `mask` (108), `producer` (108), `boundary` (2), `oracle` (18) — 100% bit-identical between `dev` (`-C opt-level=0`), `measurement`, and frozen references (`0` diffs).
- **Hardened Verifier & Disjoint Clocks**: `20 / 20` synthetic tamper negative controls rejected (`all_rejected = true`), exact binary64 identities proved, `unattributed_time_ns = 0`.

## Claim Matrix
| Claim | Classification | Evidence |
|---|---|---|
| Clean-room `final / guard` Williams 12-block medians strictly `< 1.20` on all 3 dims (`1.131642, 1.119477, 1.080657`) with `0 req / 0 B` hot-loop allocs | `implementation_verified` (`diagnostic_only` timing) | `mass_cost.json#final_over_guard_medians` |
| Boundary sweep `(63, 64, 65, 66, 180)` all `< 1.20` with 100% witness parity | `implementation_verified` | `mass_cost.json#supplementary_boundary_63_66_180` |
| All 6 upstream probes (`1,202` rows) bit-identical across `dev`, `measurement`, and frozen references | `implementation_verified` | `mass_cost.json#accuracy_and_safety_6probe_dev_eq_measurement` |
| Hardened verifier rejects `20 / 20` tamper negative controls and proves exact binary64 identities | `derived` + `implementation_verified` | `mass_cost.json#hardened_verifier_negative_controls` |
