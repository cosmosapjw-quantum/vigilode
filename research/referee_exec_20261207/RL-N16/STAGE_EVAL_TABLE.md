# RL-N16 Stage-Target & Projection Evaluation Table — Verdict: `NO_DELTA`

- **Node:** `RL-N16` (rows `B-01..B-04`, zero solver edits under `crates/`)
- **Data source:** `research/referee_exec_20261207/RL-N16/STAGE_EVAL_SUMMARY.json`
- **Binary:** `benchmarks/adversarial_r2/rust_runner/src/bin/rl_n16_stage_eval.rs` (`cargo clippy -- -D warnings`: 0 warnings)
- **ALG01 suite status:** `cargo test --locked -p rodas5p-integrators --release --test alg01_coupled_stage_target` built & ran cleanly (`10 passed, 0 failed, 4 ignored` export hooks; prior recorded verdict `L-0090`/`L-0093` `FAIL` in `research/alg01_coupled_stage_target_20261008/RESULTS.json`).
- **Governance (unchanged):** `official_release = "HOLD"`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = "diagnostic_only"`, `external_wins_substitute_for_G0 = false`.

## 1. Corpus Reproduction Verification (`B-02` = PASS)

| Check | Expected (VR1-B / R2-02) | Observed | Match |
|---|---|---|---|
| VR1-B `S` columns / JVPs | `790,640` / `830,174` | `790,640` / `830,174` | EXACT |
| VR1-B `P1` columns / JVPs | `124,506` / `164,026` | `124,506` / `164,026` | EXACT |
| `cusp1d(400)` budget-exhausted solves `S / P1 / P2` | `11 / 11 / 13` | `11 / 11 / 13` | EXACT |

## 2. Full 15-Arm Evaluation Table (`B-03`, incl. WorkModel V2 Ir per `R2-REV-05`)

| Arm | VR1-B ok | >1.5× twin (⊂P1?) | >3× P1 (max) | max att/P1 | VR1-B JVP (/Reg) | VR1-B Cols | VR1-B WorkV2 Ir | `cusp1d` ok / exh / JVP | `D7` JVP (/Reg) | `D7` WorkV2 Ir | `D6` JVP | Passes ALL Rules? |
|---|---:|---|---:|---:|---:|---:|---:|---|---:|---:|---:|---|
| `S` | 32/32 | 0 (Y) | 0 (1.01×) | 1.006 | 830,174 (5.06×) | 790,640 | 2.047e10 | Y / 11 / 336,478 | 10,875 (2.21×) | 7.140e9 | 340,547 | YES (base) |
| `P1` | 32/32 | 2 (Y) | 0 (1.00×) | 1.000 | 164,026 (1.00×) | 124,506 | 8.495e8 | Y / 11 / 161,462 | 4,922 (1.00×) | 1.642e9 | 290,407 | YES |
| `P2` | 32/32 | 2 (Y) | 0 (1.00×) | 1.000 | 167,275 (1.02×) | 126,264 | 7.813e8 | Y / **13** / 171,342 | 5,224 (1.06×) | 9.453e8 | 347,734 | NO (`cusp1d` 13>11) |
| `RL_N2_REG` | 32/32 | 2 (Y) | 0 (1.13×) | 1.000 | 163,999 (1.00×) | 124,479 | 8.491e8 | N (att=2, fatal cb)* | 4,922 (1.00×) | 1.641e9 | 290,539 | VR1-B/D7/D6 Y |
| `ProjL2` | 32/32 | 2 (Y) | 0 (1.09×) | 1.000 | 144,260 (0.88×) | 124,500 | 8.396e8 | Y / 11 / 154,712 | 4,666 (0.95×) | 1.641e9 | 288,350 | YES |
| **`L2Coupled`** | **32/32** | **0 (Y)** | **0 (1.004×)** | **1.006** | **150,985 (0.92×)** | **131,221** | **8.793e8** | **Y / 8 / 106,075** | **4,077 (0.83×)** | **1.270e9** | **70,957** | **YES (in driver!)** |
| `Coupled` | 32/32 | **9 (N)** | **3 (73.59×)** | 1.006 | 146,784 (0.90×) | 126,997 | 8.143e8 | Y / 8 / 107,923 | 3,015 (0.61×) | 6.242e8 | 134,319 | NO |
| `CoupledGuarded` | 32/32 | **9 (N)** | **3 (73.59×)** | 1.006 | 147,404 (0.90×) | 127,618 | 8.185e8 | Y / **12** / 107,453 | 3,016 (0.61×) | 6.253e8 | 145,010 | NO |
| `CoupledGuarded2` | 32/32 | **9 (N)** | **3 (73.59×)** | 1.006 | 147,404 (0.90×) | 127,618 | 8.185e8 | Y / **12** / 107,453 | 3,016 (0.61×) | 6.253e8 | 145,010 | NO |
| `CoupledGuarded2_ALG06` | 32/32 | **9 (N)** | **3 (91.37×)** | 1.006 | 147,294 (0.90×) | 127,528 | 8.182e8 | Y / 0 / 108,613 | 3,016 (0.61×) | 6.253e8 | 117,159 | NO |
| `DupFix` | 32/32 | 0 (Y) | 0 (1.01×) | 1.006 | 810,406 (4.94×) | 790,640 | 2.046e10 | Y / 11 / 329,722 | 10,619 (2.16×) | 7.140e9 | 337,553 | YES (slow) |
| `FRG_CurrentW` | 32/32 | **5 (N)** | **4 (41.42×)** | 1.006 | 134,839 (0.82×) | 83,374 | 6.395e8 | Y / **12** / 147,806 | 4,507 (0.92×) | 1.334e9 | 48,602 | NO |
| `G3_CurrentW` | 32/32 | **10 (N)** | **10 (439.18×)** | 1.012 | 127,040 (0.77×) | 75,556 | 5.804e8 | Y / **12** / 147,739 | 4,507 (0.92×) | 1.334e9 | 48,602 | NO |
| `StepTied_Client` | 32/32 | **17 (N)** | **7 (28.05×)** | 1.000 | 126,465 (0.77×) | 106,714 | 7.562e8 | Y / 2 / 68,055 | 3,061 (0.62×) | 7.766e8 | 31,401 | NO |
| `P1_plus_CoupledGuarded2` | 0/32 | — | — | — | refused | — | — | refused** | refused | — | refused | REFUSED |

\* `RL_N2_REG` on `cusp1d(400)`: returned `"fatal callback; accepted prefix retained"` at attempt 2 via the facade `fd::Guard` when non-finite/large trial state was probed under `FastKernels`; on VR1-B (32/32), D7 (2/2), and D6 (2/2) it succeeded cleanly matching `P1`.
\** `P1_plus_CoupledGuarded2` refusal message: `"invalid numerical input: the adaptive stage-solve policies need GMRES into and the Legacy stage target"`.

## 3. Verdict (`B-04`): **`NO_DELTA`**

No edit to the pinned matrix-free driver (`crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs`) is warranted and **Epoch v3 does not open** (owner decision `OD-R2` + `Q2`):

1. **Every coupled WRMS / transported / projection / step-tied policy violates the registered VR1-B accuracy rules by 1–2.5 orders of magnitude:**
   - `Coupled`, `CoupledGuarded`, `CoupledGuarded2`, `CoupledGuarded2_ALG06`: **9/32 cells `> 1.5×` dense twin** and **3/32 cells `> 3× P1`** (`stiff@1e-3`: `73.59×–91.37×`, `stiff@1e-5`: `22.84×`, `stiff@1e-7`: `17.29×`). Because `StageTargetPolicy` already uses in-cycle projected exit (`solve_staged_gmres`), combining `CoupledGuarded2` with `ColumnTested` would not cure this target-induced accuracy loss.
   - `FRG_CurrentW`: **5/32 cells `> 1.5×` twin**, **4/32 `> 3× P1`** (`nonnormal@1e-9`: `41.42×`), and `cusp1d` budget exhaustion **12 > 11**.
   - `G3_CurrentW`: **10/32 cells `> 1.5×` twin**, **10/32 `> 3× P1`** (`nonnormal@1e-9`: `439.18×`, `osc@1e-9`: `348.61×`), and `cusp1d` **12 > 11**.
   - `StepTied_Client`: **17/32 cells `> 1.5×` twin**, **7/32 `> 3× P1`** (`box2@1e-3`: `28.05×`, `box2@1e-5`: `15.46×`).
2. **An existing in-driver policy (`StageTargetPolicy::L2Coupled`, zero driver edits) ALREADY passes every registered accuracy and budget rule while reducing JVPs and WorkModel V2 Ir:**
   - VR1-B: **32/32 ok, 0/32 cells `> 1.5×` twin** (strictly improving on `P1`'s 2 cells), **0/32 `> 3× P1`** (`max = 1.0037×`), `max_attempts / P1 = 1.006 <= 1.2`.
   - `cusp1d(400)`: **8 budget-exhausted solves (`<= 11`)**, `106,075` JVPs (**`1.52×` fewer** than `P1`), `1.158e10` WorkModel V2 Ir (**`1.74×` less** than `P1`).
   - `D7`: `4,077` JVPs vs `RL_N2_REG`'s `4,922` (**`1.21×` fewer**, `>= 1.15×`), `1.270e9` Ir (**`1.29×` less**).
   - `D6`: `70,957` JVPs vs `290,539` (**`4.09×` fewer**).

**Consequence under `Q2`:** `RL-N5` and `RL-N17` will close as `N` (`CLOSED_NEGATIVE_NO_DELTA`, Epoch v3 unopened); `RL-N4` remains strictly in unpinned files (`current_w_projection.rs` / `stage_clients/krylov.rs`).
