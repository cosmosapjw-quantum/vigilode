# Node S00 — 초기 재결합 (Initial Rebinding & Replay Verification)

- **Node ID**: `S00` (`mode: dev`, `deps: []`, `artifact: snapshot`, `attempt_cap: 3`)
- **Base Commit**: `168888608966eb1bddd6c5ad11644bfd26196a7c` (`research/vigilode-rc-production-dag-20261213`)
- **Parent Commit**: `033b0dd8c36e747c05ae2dcc43429e09ceedf8ac`
- **External Receipt**: `/home/cosmosapjw/vigilode-preserved/20261213-rc-production-dag/PUBLISHED_CLOSEOUT.json` (`df890396c0eaa77ad7cc5c0ccfe9c02b586f6a916c2fadb3f82128b3725ac041`)
- **Canonical DAG Digest**: `81805a1e38386ffaf54327467d7fbdf2ceb0eef5b371df565876ebe7d80460af`
- **Release Posture**: `0.3.0-exp.2 HOLD`, `OQ-6 LOCKED`, production defaults UNCHANGED, Epoch UNCHANGED.

## R1–R10 / C1–C10 Contract Correspondence

| Stage | Scope in `S00` | Evidence / Verification |
|---|---|---|
| R1–R2 | Lock canonical source identity, remote ref, tree hashes, external receipt SHA-256, and OQ-6 exclusion boundaries. | `snapshot.json`, `raw_manifest.json` |
| R3–R6 | Exact bit/hash oracle for external archives (`PUBLISHED_CLOSEOUT.sha256`, `ARCHIVES.sha256`), `INPUTS.sha256` (608 pinned files), and `RESEARCH.json`/`REFINED.json` bit-replay. | `s00_check.log`, `s00_rerun.log` |
| R7–R10 | Define zero-pollution sparse worktree rule (non-cone, `!**/*holdout*`, `!**/*confirmatory*`), external ledger outside repo, and zero mutation of frozen 608 files. | `validation.json` |
| C1–C5 | Create branch `research/vigilode-rc-dag-exec-20261213` and sparse worktree `/home/cosmosapjw/worktrees/vigilode-rc-dag-exec-20261213`; verify `protected_files_on_disk == 0`. | `snapshot.json` |
| C6–C8 | Run `check.sh`, `track.py --list`, `track.py`, `space.py`, and full `rerun.sh` into external dir `/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/s00_rerun`. | `s00_rerun.log` |
| C9–C10 | Independent checklist audit, commit on research branch, record `S00 PASS` in external `track.py` ledger. | `review.json`, ledger `00000.json` |

## Claim Matrix

| Claim | Classification | Evidence |
|---|---|---|
| External receipt & archive checksums match canonical SHA-256 (`df890396...`). | `implementation_verified` | `sha256sum -c` exit 0 |
| Remote ref, local commit, parent, root/crates/packet trees match verbatim. | `implementation_verified` | `git ls-remote` & `git rev-parse` |
| Sparse worktree has 0 holdout/confirmatory files on disk (`OQ-6` preserved). | `implementation_verified` | `find ... == 0` |
| Frozen `check.sh`, `track.py`, `space.py`, and full `rerun.sh` (incl. `private_checks.rs` 5/5 & exact `RESEARCH/REFINED` byte replay) pass without modifying frozen inputs. | `implementation_verified` | `s00_check.log`, `s00_rerun.log` |
| Official `0.3.0-exp.2` release remains `HOLD`. | `blocked` | Awaits downstream DAG & owner gates (`H00`, `J20`, `OQ6`, `R00`) |
