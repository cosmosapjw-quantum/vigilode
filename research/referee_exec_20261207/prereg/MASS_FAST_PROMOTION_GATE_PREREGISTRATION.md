# Pre-registration (FROZEN): promotion gate for the fast mass route

- **Id:** `PREREG-RL-N11-MASS-FAST-DEFAULT-20261207`
- **Status:** `FROZEN` (Node `RL-N18`, frozen in successor unit `VIGILODE-REFEREE-EXEC-20261207`; historical draft in `research/referee_loop_20261207/prereg/` left byte-identical and read-only).
- **Machine-readable twin:** `research/referee_exec_20261207/prereg/MASS_FAST_PROMOTION_GATE.json`
- **Owner Authority:**
  - `OD-R3` (`2026-12-07`, verbatim): `"사전 등록"` (`research/referee_loop_20261207/OWNER_DECISIONS_20261207.json`). Pre-registration only; not a promotion decision.
  - `Q4–Q6` (`2026-12-07T18:19:43+09:00`, verbatim): `"(open question은 전부 proposal 승인)"` (`research/referee_exec_20261207/OWNER_OPEN_QUESTIONS_20261207.json`).
- **Governance (unchanged):**
  `official_release = "HOLD"`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = "diagnostic_only"`, `external_wins_substitute_for_G0 = false`.

## 1. Candidate change the gate informs

Today `Rodas5p::solve` (`crates/vigilode/src/solve.rs`, pinned) sends every problem with a mass matrix to the sequential research driver (`rodas5p-sequential-dense-v2`). The candidate change under evaluation is: for a problem with a constant mass matrix admitted by `VigilODE::solve_mass_fast` (explicit or finite-difference Jacobian, no events, and for dense output `InteriorError::WFilteredEnforce` or `InteriorError::Off`), `Rodas5p::solve` runs the fast client driver with `MassDenseLuClient`; every other request is unchanged.

A `PASS` does **not** change `solve.rs` or production defaults. Changing defaults requires a subsequent owner decision and a new Epoch whose scope includes `crates/vigilode/src/solve.rs`; neither is authorized by `OD-R3`.

## 2. Calibration data (excluded from the verdict)

Per `docs/HOLDOUT_HYGIENE.md` rule 4, the following prior calibration runs shaped the route and this specification and decide nothing in the confirmatory verdict:
- `E1_robertson_dae`, `E2_akzo_nobel_dae`, `E3_transistor_amplifier_dae` at `rtol = 1e-4 .. 1e-9` (`research/referee_loop_20261207/data/e_mass_interleaved_owner_host.tsv`).
- The unit contract problems in `crates/rodas5p-integrators/tests/mass_fast_client_contracts.rs` and `crates/vigilode/tests/mass_fast_contracts.rs`.

## 3. Frozen confirmatory corpus (Q4 approved)

Generated deterministically by `research/referee_exec_20261207/prereg/generate_confirmatory_corpus.py` (`seed = 20261207`) and referenced by `research/referee_exec_20261207/prereg/generate_references.py` (none run on the fast route prior to this freeze):

| id | problem | mass matrix | n | reference method |
|---|---|---|---|---|
| `CM1_pendulum_idx1` | Index-1 Cartesian pendulum (multiplier from acceleration constraint) | `diag(1, 1, 1, 1, 0)` | 5 | Reduced angular ODE solved by two independent external solvers (`SciPy DOP853` + `Radau`) |
| `CM2_linear_semiexplicit_s1` | Linear stiff semi-explicit DAE `M y' = A y + b(t)`, reduced spectrum in `[-1e4, -1e-1]`, seeded | `diag(I_16, 0_8)` | 24 | Exact closed form via reduced matrix exponential |
| `CM3_left_transformed_s1` | `CM2` left-multiplied by a seeded nonsingular dense matrix `P` (T2.1 invariance) | Dense singular `P M` | 24 | Exact `CM2` closed form |
| `CM4a_rd_dirichlet_alg_n64` | 1D reaction–diffusion with both time-dependent Dirichlet boundary rows kept as algebraic equations | `diag(0, 1, ..., 1, 0)` | 64 | Substituted interior ODE by two independent external solvers (`SciPy Radau` + `BDF`) |
| `CM4b_rd_dirichlet_alg_n256` | Same as `CM4a` at `n = 256` | `diag(0, 1, ..., 1, 0)` | 256 | Substituted interior ODE by two independent external solvers (`SciPy Radau` + `BDF`) |
| `CM5a_p1fem_heat_mode1_n63` | 1D heat equation, P1 finite elements, consistent tridiagonal SPD mass stored dense, single-mode forcing | Tridiagonal SPD (dense) | 63 | Exact generalized eigen-decomposition |
| `CM5b_p1fem_heat_multimode_n63` | Same P1 FEM heat equation with multi-mode smooth forcing | Tridiagonal SPD (dense) | 63 | Exact generalized eigen-decomposition |
| `CM6_vdp_reduced_prefold` | Reduced van der Pol DAE on stable slow branch, stopped at `t = 0.70 < t* ≈ 0.80685` | `diag(0, 1)` | 2 | Reduced scalar ODE on branch by two independent external solvers (`SciPy DOP853` + `Radau`) |
| `CM6I_vdp_reduced_impasse` | Same reduced van der Pol integrated past fold to `t = 2.0` (`G-MF-8` impasse check) | `diag(0, 1)` | 2 | None: both routes must report failure |

- **Tolerance ladder:** `rtol ∈ {1e-4, 1e-5, 1e-6, 1e-7, 1e-8, 1e-9}` (8 pre-fold instances × 6 tolerances = **48 pre-fold cells**, plus 6 `CM6I` impasse cells = 54 total runs).
- **Atol rule:** `atol = max(1e-12, 1e-2 * rtol)` matching the frozen DAE E-suite rule.
- **Output / interior control:** uniform output grid per case with `dense_output = true`, `interior_error = InteriorError::WFilteredEnforce`.
- **Reference dispute rule:** frozen protocol rule (`abs_cap = 1e-9`, `target_ratio = 0.01`). Any dispute exceeding the rule turns the overall verdict to `INCONCLUSIVE`.

## 4. Frozen gate items (`G-MF-1` .. `G-MF-10`)

| id | quantity | criterion | class | source |
|---|---|---|---|---|
| `G-MF-1` | terminal status parity (both directions) | 48/48 cells match `seq_ok == fast_ok`; no refusal becomes an acceptance | `DESIGN_RULE` | — |
| `G-MF-2` | fast / sequential campaign error ratio on case grid | `max(fast_err, 1e-15) / max(seq_err, 1e-15) <= 1.25` on every cell where both succeed (rounding floor `1e-15` disclosed here prior to any confirmatory run to prevent `0/0` noise amplification on machine-exact linear cells) | `REPO_PRECEDENT` | frozen protocol `lens_a_max_err_ratio` |
| `G-MF-3` | attempts ratio | `fast_attempts / max(1, seq_attempts) <= 1.2` on every cell | `REPO_PRECEDENT` | original G0; VR2-A preregistration |
| `G-MF-4` | cost (`Q5` approved) | lower 95% bootstrap confidence limit of corpus wall speed-up `>= 1.15` **only** when `crates/rodas5p-fair-ab/src/timing_authority.rs` compiles an `Admissible` timing design AND the host is quiet-admissible; otherwise **`INCONCLUSIVE`** (never `PASS`). WorkModel V2 instruction/work ratios and diagnostic wall-clock ratios are recorded alongside. **Pre-run disclosure (`R2-REV-03`):** `timing_authority_registry()` currently compiles 0 `Admissible` entries (all 3 are `Hold`: `L-0007`, `L-0010`, `L-0025`), so under frozen Q5, `G-MF-4` and therefore overall `RL-N11` are expected to return `INCONCLUSIVE` unless/until an admitted timing authority exists. | `REPO_PRECEDENT` | `docs/TIMING_DESIGN_CONTRACT.md` (Q5) |
| `G-MF-5` | prewarmed hot-loop heap allocations (`Q6` approved strict) | `0` requests, `0` bytes | `REPO_PRECEDENT` | `epoch_v2_constructor_delta_contracts.rs`; `AGENTS.md` VG1 (Q6) |
| `G-MF-6` | default-path golden oracle under candidate | Evaluated via an opt-in shadow harness calling `VigilODE::solve_mass` (leaving pinned `crates/vigilode/src/solve.rs` byte-identical): every key outside the 9-key declared mass set below is bit-identical, no key added or removed, and all 9 declared mass keys obey `G-MF-2` (`<= 1.25`) against external/high-precision references. | `REPO_PRECEDENT` | `default_path_golden.rs`; `L-0313` |
| `G-MF-7` | refused requests (events, `InteriorError::Enforce`, JVP-only Jacobian) | bit-identical to base sequential route with typed `MassFastRefusal` recorded | `DESIGN_RULE` | — |
| `G-MF-8` | impasse points (`CM6I`) | both routes report failure; neither integrates through | `DESIGN_RULE` | `THEORY.md` T2.4 |
| `G-MF-9` | gate power (two isolated test-only mutations: `stage_mass_term_removed`, `interior_mass_defect_removed`) | each mutation breaks `G-MF-2` on `>= 1` confirmatory cell; otherwise `INCONCLUSIVE` | `DESIGN_RULE` | R1/R2 mutation check |
| `G-MF-10` | verdict integrity & holdout hygiene | verdict computed solely by the committed `verdict_mass_gate.py` matching its frozen SHA-256 below, executed immediately before any inspection of confirmatory rows | `REPO_PRECEDENT` | `docs/HOLDOUT_HYGIENE.md` rules 1, 2, 4 |

### Declared mass set for `G-MF-6` (exact 9 keys)

Generated deterministically by `research/referee_exec_20261207/prereg/list_declared_mass_golden_keys.py` from `crates/vigilode/tests/golden/default_path/*.json`:
1. `rodas5p_brusselator.json` :: `brusselator-n64/fd-banded/mass-identity/rtol=1e-4`
2. `rodas5p_brusselator.json` :: `brusselator-n64/fd-banded/mass-identity/rtol=1e-6`
3. `rodas5p_brusselator.json` :: `brusselator-n64/fd-banded/mass-identity/rtol=1e-8`
4. `rodas5p_robertson.json` :: `robertson/mass-dae/dense-output/rtol=1e-4`
5. `rodas5p_robertson.json` :: `robertson/mass-dae/dense-output/rtol=1e-6`
6. `rodas5p_robertson.json` :: `robertson/mass-dae/dense-output/rtol=1e-8`
7. `rodas5p_robertson.json` :: `robertson/mass-dae/rtol=1e-4`
8. `rodas5p_robertson.json` :: `robertson/mass-dae/rtol=1e-6`
9. `rodas5p_robertson.json` :: `robertson/mass-dae/rtol=1e-8`

## 5. Verdict rule

- **`PASS`**: every item (`G-MF-1` .. `G-MF-10` and `REF-DISPUTE`) is `PASS`.
- **`FAIL`**: any of `G-MF-1`, `G-MF-2`, `G-MF-3`, `G-MF-5`, `G-MF-6`, `G-MF-7`, `G-MF-8`, `G-MF-10` is `FAIL`, or `G-MF-4` is `FAIL` under an admitted timing design + quiet host.
- **`INCONCLUSIVE`**: no `FAIL`, and at least one of `G-MF-4` (no admitted timing design or non-quiet host), `G-MF-9` (corpus lacks power), or `REF-DISPUTE` (reference dispute exceeds frozen rule) is `INCONCLUSIVE`.

No item is dropped, reweighted, or re-thresholded after the first confirmatory run.

## 6. Frozen script SHA-256 hashes (at `RL-N18` freeze commit)

| role | path | sha256 |
|---|---|---|
| Corpus generator | `research/referee_exec_20261207/prereg/generate_confirmatory_corpus.py` | `fda4697ba176c2571625d5c80a3542d26bfb442435312a3e619cd81b307f7844` |
| Reference generator | `research/referee_exec_20261207/prereg/generate_references.py` | `21ce5dfa2b201c6ce58857e9af82ae04e91537dd28109ac607ed564dc8714472` |
| Verdict script | `research/referee_exec_20261207/prereg/verdict_mass_gate.py` | `c01ccd1b08cd476b8cbc0d43d3ebf76625d4448adb4fd974d38b2331b39a10b5` |
| Declared mass keys script | `research/referee_exec_20261207/prereg/list_declared_mass_golden_keys.py` | `3c224988e4bcd14a229858f0b341b6540bb45f0343793e9e5cef9d367b00b120` |

## 7. Pre-freeze holdout verification (`C-01`)

At this freeze commit (`RL-N18`), `research/referee_exec_20261207/prereg/confirmatory/` does **not** exist and no confirmatory run on `CM1`–`CM6` / `CM6I` has been executed.
