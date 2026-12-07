# VALIDATION_MATRIX — handoff revision 2

Status: DONE = executed in this revision, evidence named; NOT_RUN = for the coding session.
Kinds: SW software, SCI scientific, NUM numerical, REP reproducibility. Suite runs use the
unit discipline: rustc/cargo 1.94.1, `--locked`, `CARGO_BUILD_JOBS=2`, `RUST_TEST_THREADS=1`,
`RAYON_NUM_THREADS=1`.

## A. This revision (evidence for the handoff itself)

| id | kind | check | command or artefact | criterion | status |
|---|---|---|---|---|---|
| R2-01 | REP | run verifier, revision-2 checks included | `python3 research/referee_loop_20261207/verify_run.py` | status PASS | DONE — 132 checks, container and owner host |
| R2-02 | REP | the probe reproduces the VR1-B record | `data/vr1b_lineage_probe.jsonl`; VR1-B report | S and P1 totals: 790,640 / 124,506 columns, 830,174 / 164,026 JVPs | DONE |
| R2-03 | NUM | source check of every case | probe `source` rows | `f(y0)` and `J(y0) d` within 1e-12 of the record | DONE (largest 5.6e-16) |
| R2-04 | SCI | coupled entry, strict kernels, routed tolerance equals P1 | `data/vr1b_lineage_probe_routed_kernels.jsonl` | errors, JVPs, attempts identical on 32 cells | DONE |
| R2-05 | SCI | 1.5× dense-twin rule and 3× P1 rule, factor 0.01 | `data/vr1b_lineage_probe.jsonl` | no cell beyond P1's two | DONE — **fails**: 8 cells, 2 above 3× P1 (defect D-R2-1) |
| R2-06 | SCI | the same rules, P1 with reassociated kernels at the routed tolerance | routed-kernels file | no cell beyond P1's two; none above 3× P1 | DONE — holds |
| R2-07 | NUM | D7 decomposition | `data/d7_matrix_free_decomposition_container.jsonl` | two passes agree within 5% on every minimum | DONE (3.6%) |
| R2-08 | SW | pins and frozen tree | `verify_immutable_pins.py`; `git diff b49d3ef3 -- crates/` empty | 60/60; no solver source changed | DONE |
| R2-09 | SW | probe binary on the pinned toolchain | `cargo build --locked --profile measurement --offline --bin vr1b_lineage_probe` (1.94.1, owner host) and a rerun | same rows as the committed data apart from wall time | DONE — 232 and 136 rows, 0 differ |
| R2-10 | REP | independent review of this revision | a reviewer that did not write it | findings recorded | DONE — `RL-N14/R2_INDEPENDENT_REVIEW.json` (`NEEDS_REVISION`: 1 BLOCKER, 5 MAJOR, 7 MINOR, 1 NOTE recorded; governance & numeric controls verified) |

## B. Workstream A — registration (RL-N2)

| id | kind | check | criterion | source of the criterion | status |
|---|---|---|---|---|---|
| A-01 | SW | `MfCoupledOptions::default()` | inner tolerance equals the routed one at every `rtol`; a test says so | D-R2-1; R2-05 | DONE — `f64::MIN_POSITIVE` clamps to `1e-10` at every `rtol` (`0.0` remains `InvalidInput`); `a01_mf_coupled_default_uses_routed_inner_tolerance_at_every_rtol` & `mf_coupled_contracts` PASS |
| A-02 | SW | explicit only (C1) | each variant refused under a ranking with the reason the sparse-direct variant uses; reachable by explicit request | precedent: `FacadeRoute::SparseDirect` | DONE — `Rodas5pOptInRoute::{MassFast, SparseDirectDense, MatrixFreeRegistered}` refused under `General`/`Auto` with `ExplicitChoiceOnly`, admitted under `Explicit("rodas5p")` (`ImplementedUnqualified`); `a02_c1_c7_explicit_only_and_catalog_envelope` PASS |
| A-03 | SW | defaults untouched (C2) | `default_path_golden` and every existing plan test unchanged, apart from the label list | I2 | DONE — `default_path_golden` 11/11, `capabilities_contracts` 1/1, `registry_contracts` 5/5, `unified_frontend_contracts` 31/31 (label list updated), `uc_*` 20/20 PASS |
| A-04 | SW | truthful catalog (C3) | property test: executed route's flags cover the features used, over the catalog corpus | I3 | DONE — `executed_facade_route(&s.stats)` + `SolutionView::{executed_entry_point, executed_stage_client}` verified in `a04_c3_truthful_catalog_and_run_record_identities` PASS |
| A-05 | SW | typed fallback (C4) | each `MassFastRefusal` and `Unsupported` path returns its reason or records it on fallback | failure semantics | DONE — `MethodRefusalReason::MassFast`, `OptInFallbackReason`, `MethodSolution::opt_in_fallback_reason` verified in `a05_c4_typed_refusals_and_fallback_to_shipped` PASS |
| A-06 | NUM | adapter parity (C5) | states and counters bit-identical to the direct entries | I4 | DONE — bit-for-bit parity with `solve_mass_fast`, `solve_sparse_dense`, `solve_matrix_free_coupled` verified in `a06_c5_adapter_parity_bit_for_bit` PASS |
| A-07 | SCI | registered matrix-free configuration on VR1-B (C6) | cells above 1.5× twin ⊆ P1's two; none above 3× P1 | L-0090 rule; VR2-A rule | DONE — `RL-N2/VR1B_REGISTERED_MF_SUMMARY.json`: 32/32 ok, same 2 cells > 1.5× twin (`nonnormal@1e-9` 2.18×, `stiff@1e-9` 24.79×), 0 > 3× P1 (`max=1.130`), 163,999 JVPs (P1: 164,026), 124,479 cols (P1: 124,506) |
| A-08 | SW | no pinned file edited | 60/60 and 3/3 | I8 | DONE — `verify_immutable_pins.py` 60/60, `epoch_v2_source_baseline_contracts` 3/3, `verify_run.py` 120+1 Epoch-v2 SHA-256 PASS |
| A-09 | SW | lint and format of the facade | `cargo clippy --locked -p vigilode --all-targets --release --no-deps -- -D warnings`; `cargo fmt -p vigilode -- --check` | CLAUDE.md | DONE — 0 clippy warnings, `cargo fmt --check` PASS |

## C. Workstream B — stage solve and epoch (RL-N16, RL-N5, RL-N17, RL-N4)

| id | kind | check | criterion | source | status |
|---|---|---|---|---|---|
| B-01 | REP | lineage scan and PREREGISTRATION.md of RL-N16 | prior verdicts cited; arms, corpora and rules fixed before the first run | PLAN constraints | DONE — `RL-N16/PREREGISTRATION.md` cites `L-0090..0097, L-0106, L-0209, L-0315, L-0318, L-0325, L-0335, VR1-B, VR2-A, V03-N11/N13` prior to measurement |
| B-02 | NUM | corpus reproduction | S and P1 totals as R2-02; cusp1d S/P1/P2 = 11/11/13 budget-exhausted solves | VR1-B report | DONE — `RL-N16/STAGE_EVAL_SUMMARY.json`: `b02_ok=true` (VR1-B S `790,640/830,174`, P1 `124,506/164,026`; `cusp1d` `11/11/13` exact) |
| B-03 | SCI | table of existing opt-ins | per arm and corpus: cells above 1.5× twin, above 3× P1, attempts ratio, budget-exhausted solves, JVP and column totals against the registered configuration | registered rules | DONE — `RL-N16/STAGE_EVAL_TABLE.md` & `STAGE_EVAL_SUMMARY.json` (15 arms × VR1-B 32 cells + `cusp1d` + `D7/D6` + `alg01_coupled_stage_target` 10/10 PASS + WorkModel V2 Ir) |
| B-04 | SCI | verdict | `DELTA_REQUIRED` with itemized changes, or `NO_DELTA`, each with the row it rests on | RL-N16 contract | DONE — **`NO_DELTA`**: every coupled WRMS/FRG/G3/StepTied policy fails VR1-B (`41×–439×` P1, 5–17 cells `>1.5×` twin), while existing in-driver `StageTargetPolicy::L2Coupled` (zero driver edits) passes ALL rules (`0/32 >1.5×` twin, `cusp1d` 8 exh / 1.52× fewer JVPs, `D7` 1.21× fewer JVPs, `D6` 4.09× fewer JVPs). Epoch v3 does not open (Q2). |
| B-05 | NUM | default-off bit identity of the delta | shipped policy identical on the 32 cells and on `mf_adaptive_shipped_bits` | I1; L-0335 practice | DONE (`NOT_APPLICABLE_NO_DELTA`) — `RL-N16` verdict `NO_DELTA`; `RL-N5` closed as `N` with zero edits to pinned `rodas5p_matrix_free_fast.rs` (`RL-N5/CLOSEOUT_NO_DELTA.json`) |
| B-06 | SCI | the delta under the registered rules | RL-N5 acceptance, every cell listed | PLAN RL-N5 | DONE (`NOT_APPLICABLE_NO_DELTA`) — `RL-N16` verdict `NO_DELTA`; `RL-N5` closed as `N` (`StageTargetPolicy::L2Coupled` already passes with zero driver edits) |
| B-07 | SW | pin state of the candidate branch | mismatches exactly on the scope files; reported as `EXPECTED_RED_PENDING_EPOCH_V3_CUTOVER` | epoch spec | DONE (`NOT_APPLICABLE_NO_DELTA`) — `RL-N5` closed as `N`; 0 pin mismatches (`60/60`, `3/3` Epoch-v2 intact) |
| B-08 | REP | owner acknowledgement | the owner's words recorded verbatim with date; no agent-written acknowledgement | approval boundary 1 | DONE (`NOT_APPLICABLE_NO_DELTA`) — `RL-N17` closed as `N`: Epoch v3 not opened per owner-approved `Q2` (`RL-N17/CLOSEOUT_EPOCH_V3_NOT_OPENED.json`); no agent-written acknowledgement |
| B-09 | SW | gates G-E3-1 … G-E3-6 on Commit 1 | all pass under the pinned environment | `epoch_v3/EPOCH_V3_OPENING_SPEC.md` | DONE (`NOT_APPLICABLE_NO_DELTA`) — Epoch v3 not opened per `RL-N16 = NO_DELTA` and `Q2`; Epoch v2 gates remain `60/60` and `3/3` PASS |
| B-10 | REP | cutover from a git-less archive | `epoch_v3_source_baseline_contracts` passes on a restored source archive | Epoch-v2 precedent | DONE (`NOT_APPLICABLE_NO_DELTA`) — Epoch v3 not opened; Epoch v2 remains active and byte-identical |
| B-11 | SCI | RL-N4 projection start | VR2-A admission rules on VR1-B; zero added operator applications | VR2-A pre-registration | DONE (`KILLED_NEGATIVE` / `N`) — `RL-N4/RL_N4_EVAL.json`: opt-in `W u = b - r` in unpinned `KrylovStageClient` adds 0 JVPs/stage (`17,147` inserts, `17,115` hits) and cuts VR1-B JVPs `1.726×` (`91,796` vs `158,470`), cols `1.657×` (`72,085` vs `119,478`), but reproduces VR2-A failure: **10/32 cells `> 3× P1` (max `437.0× P1`)** and `cusp1d` `12 > 11` exhausted (Ir gain `1.053×`). Closed immediately as `N` without tuning. |

## D. Workstream C — promotion gate (RL-N18, RL-N11)

| id | kind | check | criterion | source | status |
|---|---|---|---|---|---|
| C-01 | REP | freeze | no TBD; generator and verdict-script hashes in the text; the confirmatory directory absent at the freeze commit | HOLDOUT_HYGIENE 1, 2 | DONE — `research/referee_exec_20261207/prereg/MASS_FAST_PROMOTION_GATE.{md,json}` status=`FROZEN`, 0 TBD, 4 script SHA-256 hashes recorded, 9 declared mass keys listed, `prereg/confirmatory/` absent (`RL-N18`; `referee_loop_20261207/prereg/` draft left untouched) |
| C-02 | NUM | references | two independent determinations per case; dispute within the frozen rule | frozen protocol manifest | DONE — `prereg/confirmatory/references.json`: 8/8 pre-fold instances verified by closed-form or dual SciPy (`DOP853/Radau/BDF`); max dispute `6.41e-12 <= 1e-11` target cap (`<< 1e-9` abs cap); `REF-DISPUTE = PASS` |
| C-03 | SCI | G-MF-1 … G-MF-10 | as frozen | pre-registration | DONE — `prereg/VERDICT.json` (computed unread via frozen `verdict_mass_gate.py`, `overall_verdict = "FAIL"`): `G-MF-1` PASS (48/48), `G-MF-2` PASS (`max_err_ratio=1.0077 <= 1.25`), `G-MF-3` PASS (`max_attempts_ratio=1.0 <= 1.2`), `G-MF-4` INCONCLUSIVE (`Hold` registry + busy host; diag median speedup `3.03x`, WorkModel V2 Ir `1.007x`), **`G-MF-5` FAIL** (`0 req/0 B` on 7/7 instances `n<=64`, `7 req / 1,579,048 B` per step on `CM4b n=256 > 64` via faer LU), `G-MF-6` PASS (9/9 declared mass keys `0.99991..1.00000`), `G-MF-7` PASS (3/3 refusals bit-identical), `G-MF-8` PASS (6/6 `CM6I` impasse fail both), `G-MF-9` PASS, `G-MF-10` PASS (4/4 SHA-256) |
| C-04 | SCI | power | both mutations detected by the verdict script | G-MF-9 | DONE — `stage_mass_term_removed` (8/8 cells fail G-MF-2) and `interior_mass_defect_removed` (8/8 cells fail, max mutant WRMS `1.17e9`) both caught by `verdict_mass_gate.py`; `G-MF-9 = PASS` |
| C-05 | SW | no default changed | `production_default_changed = false`; `solve.rs` byte-identical | governance | DONE — `git diff` on `crates/vigilode/src/solve.rs` empty (byte-identical), `default_path_golden` 11/11 PASS, `production_default_changed = false`, `60/60` pins & `3/3` Epoch-v2 PASS |

## E. Workstream D — new runner (RL-N12, RL-N1)

| id | kind | check | criterion | source | status |
|---|---|---|---|---|---|
| D-01 | SW | frozen trees | byte-identical before and after (three paths) | B2 | DONE — `SELFTEST_RECEIPT_R2.json` & independent Gate 1/2 SHA-256 verification: `adversarial_v03_exp2` (44), `20261206_adversarial_bench` (28), `crates/vigilode-bench` (46) byte-identical |
| D-02 | NUM | frozen arms rerun | states equal the frozen states to 1e-12 | frozen parity tolerance | DONE — 8/8 representative frozen arms across Suites A–E (`A1, A2, B1, C1, C3, C4, D7, E1` at `1e-6`) match frozen `RAW_RUNS.jsonl` with 0.0 <= 1e-12 diff |
| D-03 | NUM | model values | `f(y0)`, `J(y0)` across ecosystems to 1e-12 | frozen protocol | DONE — `MODEL_PARITY_R2.json`: 34/34 concrete cases × 5 ecosystems (`136/136 ok=true`), `max_f_y0=2.60e-14`, `max_f_probe=2.82e-14`, `max_jv_probe=5.31e-16` (`<= 1e-12`, fail-closed) |
| D-04 | NUM | model cost table | ns per right-hand side and per Jacobian or JVP, per case and ecosystem; bound 1.25x (`ANALOGY_PROVISIONAL_Q7C`) | Q7(c) | DONE — `MODEL_COST_TABLE.json`: 34/34 cases × 5 ecosystems (`C1` hoist 12.42×, `C2` 8.74× with native AVX2 Rust), BOTH RHS & matched-`jac_kind` Jac evaluated, 34/34 conservatively flagged & excluded by `summarize_league_r2.py` (no speed PASS claimed) |
| D-05 | SW | counters | `linear_solves` equals the driver's solve count on every direct arm | AUDIT RL-A1 | DONE — `work_from_stats` uses single `c.linear_solves`; exact 0.5× vs frozen on 7/7 direct arms & 1.0× on MF; 5-ecosystem counter mapping table in `PROTOCOL_MANIFEST_R2.json` |
| D-06 | SW | allocation mode | the prepared sparse arm runs | status block of 2026-12-06 | DONE — `rust_bench_alloc --mode alloc` on `C4_brusselator_2d_sparse_n512` `COMPLETE_OK` (`setup=12737/143.3MB`, `hotloop=3560/3.4MB`, alloc-positive control 1/1024B & neg 0/0) |
| D-07 | REP | host record | load, pinned core, SMT sibling state with every block | Q8 | DONE — `host_state.py` records `/proc/loadavg`, `cpu2` busy-%, `cpu14` SMT sibling busy-% across every block (`quiet=false` honestly disclosed on busy host) |
| D-08 | REP | audit gates | pre-campaign and post-campaign review by a reviewer that did not write the runner | frozen unit, gate 1 and gate 2 | DONE — `audit/GATE1_AUDIT_R2.json` (`PASS_WITH_NOTES`, `gate1_clearance=true`) & `audit/GATE2_AUDIT_R2.json` (`PASS_WITH_NOTES`, `gate2_clearance=true`) by independent read-only subagents after remediating F-01..F-08 / G2-01..G2-08 |

## F. Hygiene (RL-N14)

| id | kind | check | criterion | status |
|---|---|---|---|---|
| F-01 | SW | `cargo clippy --locked -p rodas5p-krylov --all-targets --release --no-deps -- -D warnings` | clean on 1.94.1 | DONE — exit 0, 0 warnings (`#[allow(clippy::large_enum_variant)]` on `ProjectionBuffer`, preserving zero-alloc stack buffer); `cargo fmt -p rodas5p-krylov -- --check` PASS |
| F-02 | SW | suite command under the unit discipline | expected-red list exactly: g3, h2 (historical label); mol_cartesian c1, mol_reaction c7, mol_sphere c2 (`MOL_R1_OPEN`) | DONE — `run_labeled_suite.py` PASS (`RL-N14/SUITE_RECEIPT.json`: krylov 40/0 [188 passed], vigilode 145/0 [861 passed], integrators 337/5 [1818 passed, exact 5 official-label expected reds, 0 unexpected]) |
