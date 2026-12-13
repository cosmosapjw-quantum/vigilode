# Node S01 — 주장·권위 동결 (Authority, G0 Scope, Timing Authority & Historical Failure Lock)

- **Node ID**: `S01` (`mode: dev`, `deps: ["S00"]`, `artifact: authority`, `attempt_cap: 3`)
- **Release Posture**: `0.3.0-exp.2 HOLD`, `OQ-6 LOCKED`, production defaults UNCHANGED, Epoch UNCHANGED.

## R1–R10 / C1–C10 Contract Correspondence

| Stage | Scope in `S01` | Evidence / Verification |
|---|---|---|
| R1–R2 | Lock all governance documents (`AGENTS.md`, `RELEASE_SSOT.*`, `EVOLUTION_SSOT.md`, `ORIGINAL_G0_SCOPE_LOCK_KO.md`, `OWNER_DECISION_G_E3_1.json`, `SELECTED_EPOCH_V3_BASELINE.json`). | `authority.json` (17 SHA-256 hashes) |
| R3–R6 | Map exact historical failure IDs (`c1`, `c7`, `c2`, `g3`, `h2`, `c5 n=800`, `E3 2.720e-8`, `RC-MASS-COST <1.20 miss`, `B1..B7`) and compiled `timing_authority.rs` verdicts (`L-0007`, `L-0010`, `L-0025`). | `authority.json` |
| R7–R10 | Lock OQ-6 metadata-only rule (`git ls-tree` count only, 0 opened, 0 on disk), frozen `bdf.rs`/`radau.rs` comparator hashes, and 5-item `OWNER_REVIEW_QUEUE`. | `authority.json`, `validation.json` |
| C1–C7 | Execute `build_authority.py` deterministically against the clean worktree and assert all 17 authority hashes + 0 protected files on disk. | `raw_manifest.json` |
| C8–C10 | N/A for non-timing governance node (zero timing claims made); self-review, commit, record `S01 PASS` in external ledger. | `review.json`, ledger `00001.json` |

## Claim Matrix

| Claim | Classification | Evidence |
|---|---|---|
| All 17 authoritative governance, comparator, and baseline receipts hashed & unchanged. | `implementation_verified` | `authority.json` |
| `OQ-6` locked with 0 protected files checked out or opened. | `implementation_verified` | `build_authority.py` |
| `timing_authority.rs` has 0 `Admissible` studies (`L-0007`, `L-0010`, `L-0025` all `Hold`); all local timing is `diagnostic_only`. | `implementation_verified` | `crates/rodas5p-fair-ab/src/timing_authority.rs` |
| Original G0 8 quantitative gates remain unrelaxed; `original_G0_achieved = false`. | `implementation_verified` | `ORIGINAL_G0_SCOPE_LOCK_KO.md`, `RELEASE_SSOT.json` |
| Frozen `r=1` MOL failures (`c1`, `c7`, `c2`) and legacy `g3`/`h2` pins remain preserved untouched. | `implementation_verified` | `20261206_owner_decisions/RESULT.json` |
| `E3_transistor_amplifier_dae` (`2.720e-8`) remains disputed until `Q10`. | `unresolved` | `MASS_DAE_CROSS_SOLVER_DETERMINISTIC.md` |
| `H00`, `MAJOR-S02-PREDICATE`, `J20`, `OQ6`, `R00` remain explicitly queued for owner decision. | `blocked` | `authority.json#owner_review_queue` |
