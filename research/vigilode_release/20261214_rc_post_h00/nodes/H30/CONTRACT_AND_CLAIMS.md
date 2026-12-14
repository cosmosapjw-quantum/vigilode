# H30 Contract, C8 Benchmark Receipt, and Claim Matrix

## Scope & Gate
- **Node**: `H30` (`mode: dev`, `artifact: mass_cost`, depends on `H20`, authorized under `H00`).
- **Gate**: `전 n 대응비 <1.20, 직접·정상 0 B와 0 요청, 설정비 별도`.
- **Governance**: `0.3.0-exp.2` = `HOLD`, `OQ-6` = `LOCKED`, `timing_authority = diagnostic_only`, `original_G0_achieved = false`.

## Official 432-Run Williams 12-Block C8 Results (Solo CPU 8, Un-Instrumented)
| Dimension | `guard` (us) | `safe_mass` (us) | `rc_extent` (us) | `final` (us) | `final / guard` | `final / rc_extent` | Direct / Steady Alloc | Full Setup Alloc (`final`) | Witness Bit-Identical |
|---:|---:|---:|---:|---:|---:|---:|:---:|:---:|:---:|
| `n = 64` | 246.57 | 941.93 | 664.21 | 273.14 | **`1.1074x`** (`< 1.20`) | `0.4127x` | `0 req / 0 B` | `86 req / 313,134 B` | `True` |
| `n = 65` | 584.66 | 1180.85 | 902.02 | 654.07 | **`1.1119x`** (`< 1.20`) | `0.7275x` | `0 req / 0 B` | `91 req / 324,846 B` | `True` |
| `n = 180` | 5391.35 | 10229.89 | 7430.60 | 5741.21 | **`1.0627x`** (`< 1.20`) | `0.7737x` | `0 req / 0 B` | `98 req / 1,927,694 B` | `True` |

## Supplementary Boundary Panel (`n in {63, 64, 65, 66, 180}`, 6 blocks × 3 reps, CPU 8)
- `n = 63`: `1.0972x` (`h1 = 1.7968x`)
- `n = 64`: `1.0916x` (`h1 = 2.2694x`)
- `n = 65`: `1.1154x` (`h1 = 1.3701x`)
- `n = 66`: `1.1208x` (`h1 = 1.3880x`)
- `n = 180`: `1.0635x` (`h1 = 1.3081x`)

## Replay, Oracle, and Hardened Verifier (`implementation_verified` / `numerically_checked`)
- All 6 full replay probes passed `dev == measurement` byte-identity and exact frozen reference match (`matrix`: 765 rows, `adv`: 201 rows, `mask`: 108 rows [`A_stopped=48`, `B_accurate=48`, `0` false success], `producer`: 108 rows, `boundary`: 2 rows [9 attempts], `oracle`: 18 rows [`ORC-2..8`]).
- `hardened_verify.py` verified all `432/432` C8 rows, frozen witness bits, compile provenance (`Cargo.toml`, `Cargo.lock`, `fixtures/rodas5p_coefficients_snapshot.json`), separate phase clocks, exact IEEE-754 rational identities, and **`20/20` negative controls** (`10` historical + `8` S02 tamper + `2` extra).
