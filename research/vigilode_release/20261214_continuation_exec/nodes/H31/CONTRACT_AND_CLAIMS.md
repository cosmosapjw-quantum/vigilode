# H31 — 4-Arm Ablation Re-Aggregation, Second-CPU (`CPU 9`) & Clean-Rebuild Sensitivity (`cost`)

## R1–R10 / C1–C10 Summary
- **Panel 1 — `guard / frozen_h1 / client_only / final` on `CPU 8` (12-block Williams, `432` runs)**:
  - `final / guard`: **`64: 1.135758`, `65: 1.122283`, `180: 1.093356`** (all `< 1.20`; `client_only`: `{'64': 1.113169, '65': 1.108983, '180': 1.074183}`; `frozen_h1`: `{'64': 2.242948, '65': 1.363577, '180': 1.336149}`).
- **Panel 2 — Second-CPU Sensitivity on `CPU 9` (12-block Williams, `432` runs)**:
  - `final / guard`: **`64: 1.132086`, `65: 1.119521`, `180: 1.084309`** (all `< 1.20`, confirming zero single-core artifact!).
- **Panel 3 — Clean-Rebuild Sensitivity (`final` vs `final_rebuild2` on `CPU 8`, `324` runs)**:
  - Two independent OQ-6-safe clean-room builds from `git archive 5faee3a90` produced **bit-for-bit identical ELF binaries** (`85eff9e4b8a1beb37d4a1c3090a19e21ec474210b509e8ffd446219f6ac6a360`).
  - `rebuild2 / final`: `64: 1.005885`, `65: 1.00323`, `180: 1.013374`; `rebuild2 / guard`: `64: 1.148542`, `65: 1.132217`, `180: 1.103213` (all `< 1.20`).
- **Accounting & Invariants**: `unattributed_time_ns = 0` (`sum(disjoint_phases_ns) == total_ns`), `0 req / 0 B` direct & steady allocs, and 100% witness & counter parity across all `1,188` H31 runs.

## Claim Matrix
| Claim | Classification | Evidence |
|---|---|---|
| `final / guard < 1.20` on all 3 dims across both `CPU 8` (`1.135758/1.122283/1.093356`) and `CPU 9` (`1.132086/1.119521/1.084309`) | `implementation_verified` (`diagnostic_only` timing) | `cost.json#panel_1`, `#panel_2` |
| Independent clean-room rebuild is bit-for-bit identical (`85eff9e4b8a1beb3...`) and `< 1.20` across all 3 dims | `implementation_verified` | `cost.json#panel_3` |
| `unattributed_time_ns = 0`, `0/0` hot-loop allocs, 100% witness parity across all `1,188` runs | `implementation_verified` | `cost.json#allocations_and_witnesses` |
