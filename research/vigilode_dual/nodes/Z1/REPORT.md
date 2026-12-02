# VigilODE Dual-Track Node Z1 Report — Evidence Integration, Scoped Support & Finite Termination

- **DAG / Node:** `VIGILODE-DUAL-v1.0` / `Z1` (`track: join`, terminal)
- **Consumed Predecessors:** `A4` (`c8ed39374cfd243f8e2176f2f7ab86a63b049b15`) & `G4` (`f71dbeba052ab0be58f6b6881e2dca4a4e524703`)
- **Outcome:** `COMPLETED_POSITIVE_SCOPED` (`next = null`, `new_nodes_created = 0`, `official_release_authorized = false`, `default_route_changed = false`)
- **Integration Decision (`C2`/`R4`):** `SEPARATE_PRESERVED_TRACK_REFS_NO_FORCED_MERGE`
- **Timing Authority:** `diagnostic_only` (no new solver or qualification campaign run in `Z1`; `max_native_new_candidates = 0`, `max_theory_recipes = 0`)

## 1. Complete 9-Node Terminal Evidence Map (`B0`, `A1..A4`, `G1..G4`)

| Node | Track | Outcome | Branch | Published Commit | Observations |
| :--- | :--- | :--- | :--- | :--- | ---: |
| `B0` | `shared` | `COMPLETED_POSITIVE_SCOPED` | `research/vigilode-dual-b0-20261202` | `8d545385c2b9` | 171 |
| `A1` | `routing` | `COMPLETED_POSITIVE_SCOPED` | `research/vigilode-dual-a1-20261202` | `62e0b86ccf68` | 396 |
| `A2` | `routing` | `COMPLETED_POSITIVE_SCOPED` | `research/vigilode-dual-a2-20261202` | `f7a846a15cfc` | 540 |
| `A3` | `routing` | `COMPLETED_POSITIVE_SCOPED` | `research/vigilode-dual-a3-20261202` | `c1908a63551e` | 330 |
| `A4` | `routing` | `COMPLETED_POSITIVE_SCOPED` | `research/vigilode-dual-a4-20261202` | `c8ed39374cfd` | 590 |
| `G1` | `g0` | `COMPLETED_POSITIVE_SCOPED` | `research/vigilode-dual-g1-20261202` | `b625257881bf` | 195 |
| `G2` | `g0` | `COMPLETED_NEGATIVE_SCOPED` | `research/vigilode-dual-g2-20261202` | `d096e3d47bd7` | 217 |
| `G3` | `g0` | `COMPLETED_POSITIVE_SCOPED` | `research/vigilode-dual-g3-20261202` | `ee4f28b747a2` | 216 |
| `G4` | `g0` | `COMPLETED_POSITIVE_SCOPED` | `research/vigilode-dual-g4-20261202` | `f71dbeba052a` | 480 |

- **Total Replay-Verified Observations Across 9 Ledgers:** `3135` rows (`splits={'diagnostic': 72, 'historical': 520, 'holdout': 510, 'train': 2033}`, `statuses={'CENSORED': 80, 'INVALID_CONTRACT': 18, 'MATCHED': 2881, 'REFUSED': 17, 'UNMATCHED': 139}`, `non_train_eligible_learning_rows = 0` — zero holdout feedback).
- **MathHarness-VigilODE Closure:** `0.1.0` (`VERSION_MANIFEST.json` SHA-256 `2b66fe6f4fea`, upstream General `3.1.0` unmodified; `16/16` unit tests PASS).

## 2. Scientific Synthesis (`R2`, `R3`, `R5`)

### Track A (`routing`, `research/vigilode-dual-a4-20261202` @ `c8ed39374cfd`)
- **Verified Gains (`a3_cand1_static_tx`, endpoint `[t0, t1]` opt-in only, NOT G0):**
  - `16/16` `A_holdout` (warm, 15 blocks): **12.86×** geomean vs `rc2_banded` (median `10.85×`), **1.92×** vs `fixed_simple_rule`, **2.36×** vs `sparse_lu_sym_reuse`, oracle regret **1.14×** (worst `1.55×` on `A-H3@1e-07`); cold-workspace (`15/16`, `A-H8@1e-07` `NOT_RUN`): **12.93×** vs `rc2_banded`.
  - `24/24` historical `MOL`: **4.87×** vs `rc2_banded` (`1.02×` vs `fixed_simple_rule`).
  - `0`-callback pre-validation refusals verified on `A-H1` (`dense_output`, `events`, `mass`, `SeparableMode::Trusted`).
- **Where Simple/Fixed Rules Win & Open Defects:**
  - Frozen `routing_a3.rs:1397` unconditionally upgrades `P2 -> longitude_pc_reuse` on large spheres, causing a **`0.107×` (`~9.35×` slower) regression vs `fixed_simple_rule` and `0.104×` (`~9.63×` slower) vs `sparse_lu_sym_reuse`** on `UC_S1_64x128` (`0.79×` vs `rc2_banded`, `2/4` matched; `UC_S1_96x192` `0/2` unmatched due to `rtol=1e-3` over-accuracy `1.031e-8`), plus `1.54×/1.52×` oracle regret on `A-H8`.
  - On `A-H3` (periodic 2D `K=2.5`), fixed oracle `s04_dc1` beats `a3_cand1` (`sparse_lu_sym_reuse`) by `1.34×–1.55×`.

### Track G (`g0`, `research/vigilode-dual-g4-20261202` @ `f71dbeba052a`)
- **Original 2026-08-11 G0 Status:** **`NOT_REQUALIFIED_ORIGINAL_COHORT_ISOLATED`** (original external cohort untouched per `HOLDOUT_HYGIENE`; new 36 rows cannot substitute).
- **Verified Gains (strict JVP-only: `explicit_jacobian == 0`, `newton_iterations == 0`):**
  - Companion single-method **`g3_cand1_current_w_poly`** outperformed frozen primary `g3_cand2_composite_fastlane` on `G_holdout` (`uniform11`, 36 rows): **`26/36`** matched, **10.35×** median (`11.27×` geomean) vs `protected_jf` and **1.23×** (`1.16×` geomean) vs `p2_reuse` (cold `4/6`: `7.35×` vs `protected_jf`; `35/36` analytic `2.51×`; `12/12` internal `G3` `2.32×`).
  - Frozen primary `g3_cand2_composite_fastlane`: `23/36` matched, `9.17×` (`9.39×` geomean) vs `protected_jf` and `1.22×` (`1.02×` geomean) vs `p2_reuse`; head-to-head `cand2 vs cand1` (`27/36`): median `1.00×`, **geomean `0.92×`, min `0.47×`**.
  - `G2` constructive negative preserved (`COMPLETED_NEGATIVE_SCOPED`: proved real single-pole depth floor `d=5`; `g2_cand1_row54s6_d5` loses `0.72×–0.78×` on diffusion/linear cohorts against RODAS5P's `O(z^7)` linear superconvergence).
- **Open Original-G0 Metrics & Defects:**
  - `shared_phi` (`cand2`) regresses in wall time on every matched autonomous `n >= 128` row (`0.62×` vs `p2_reuse`, `0.67×` vs `cand1`, cold `0.86×` vs `p2_reuse`, up to `76.7%` matched fallback and `184,962` whole-solve allocs), while rescuing `1e-8` reachability on `G-H4`/`G-H6` (`8/12` vs `6/12` for `cand1`, `12/12` for `protected_jf`/`p2_reuse`).
  - `G0-4` (`depth_p95 <= 6`) MISS (`8`); `G0-5` `non_phi = 1.000` & `cand2` `switch_fb max = 0.767`; `G0-8` per-row max step ratio `2.31` (`> 1.20` on 3 rows); `C7` order ladders are endpoint-only `n <= 64`.

### Patch Compatibility (`C2`) & Non-Multiplicativity (`R5`)
- **Exact Source Overlap (`B0..A4` vs `B0..G4`):** `22` Track A files and `16` Track G files intersect on exactly **2 files** (`crates/rodas5p-integrators/src/lib.rs` and `crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs`, `21` vs `22` hunks; `git merge-tree` reports content conflicts in both). Force-merging inside `Z1` is refused (`SEPARATE_PRESERVED_TRACK_REFS_NO_FORCED_MERGE`).
- **SymPy Non-Multiplicativity Proof:** On `A_holdout`, `12/16` (`75%`) rows route to non-`P2` backends (`0` overlap with unpreconditioned Krylov), and on the `4/16` (`25%`) `P2` rows Track A uses a stage preconditioner where `G3` already measured `CurrentW+poly` at `0.891×` vs `G1` direct. Exact joint-to-Track-A geometric ratio is `S_G_on_P2**p`, strictly non-multiplicative (`S_A * S_G` invalid).

## 3. Verification (`C6`), Terminal Closure (`R8`/`R10`) & C9 Review

- **Structural & Harness Checks:** `vigilode_dual.py validate --check-sources --check-initial-harness` PASS; `tools/tests/*dual*.py` `2/2` PASS; `tools/mathharness_vigilode/tests` `16/16` PASS; native Rust rebuild `NOT_RUN` (zero crate files edited in `Z1`; `A4` `7/7` and `G4` `7/7` contract test receipts preserved).
- **Protected Refs Unchanged:** `main` (`8d0c79184e09`), `v0.2.0-scoped-rc2` (`efcad405a62f`), `v0.3.0-exp.1` (`63012de3c23f`).
- **Finite Termination:** `next = null`. No official release, no default route promotion, no PR, no new DAG node or automatic follow-up cycle.
- **Independent C9 Review:** Independent read-only C9 terminal audit PASSED (0 blockers, 0 majors, 4 minor text/hygiene polishes applied). Confirmed zero edits outside research/vigilode_dual/nodes/Z1/, exact numerical parity with published A4 (c8ed39374cfd) and G4 (f71dbeba052a) Git blobs, valid SEPARATE_PRESERVED_TRACK_REFS_NO_FORCED_MERGE decision backed by 2-file git merge-tree conflict, SymPy non-multiplicativity proof, 3,135-row 9-ledger MathHarness replay (0/1,102 non-train learning rows), untouched protected refs, no official release / no default change, and clean vigilode_dual.apply_result CLOSED transition.
