# `20261214_rc_post_h00` — Post-`H00` Execution & Independent `J10` Adversarial Audit Closeout

- **Campaign**: `VIGILODE-RC-PRODUCTION-DAG`
- **Branch**: `research/vigilode-rc-post-h00-20261214`
- **Base / Pre-`H00` Parent**: `168888608966eb1bddd6c5ad11644bfd26196a7c` / `eeef8f42141296a608c1843a7a0bb7646af6f7e2`
- **Nodes Covered**: `H00` (`PASS`), `H10` (`PASS`), `H20` (`PASS`), `H30` (`PASS`), `J00` (`PASS`), `J10` (`HALT`, `severity: MAJOR`)
- **External Ledger**: `/home/cosmosapjw/vigilode-preserved/20261213-production-ledger` (`25` records, `head = c7d260adac163a242ca4fcbbb3a328f85d332b8bea8a632a5d21bc520a9bdbb5`, `stopped = "OWNER_REVIEW_OR_NEW_REVISION"`)
- **Governance Posture**: `0.3.0-exp.2 HOLD`, `OQ-6 LOCKED` (`protected_on_disk == 0`), `original_G0_achieved = false`, `timing_authority = "diagnostic_only"`, `crates/vigilode/src/solve.rs` untouched (`0` diff lines), `120/120` Epoch v3 pins intact.

## Contents

- `REPORT_KO.md` — Comprehensive Korean closeout report with claim classifications, `H00–J00` evidence, `J10 HALT (MAJOR)` live reproductions, and the owner decision docket.
- `HANDOFF_PROMPT_KO.txt` — Self-contained Korean handoff prompt to resume Rev2 cleanly after owner authorization.
- `SUMMARY.json` — Machine-readable summary of all post-`H00` nodes, ledger state, C8/J00 metrics, and open findings.
- `nodes/{H00,H10,H20,H30,J00,J10}/` — Per-node contracts, artifacts, raw manifests, validations, and reviews.
- `raw/` — Compact H30 C8 timing (`432` rows), witness bits (`n=64, 65, 180`), mask (`108` rows), oracle (`18` rows), `C8_SUMMARY.json`, and `C8_BUILD_MANIFEST.json`.
- `harness/{ledger_record.py,rustc_link.sh}` — Trust-aware ledger recorder and standalone probe linker.
- `verify_post_h00.py` & `check.sh` — Offline self-verification suite (supports `--archive` for `.git`-less restored tarballs).
- `INPUTS.sha256` & `OUTPUTS.sha256` — Cryptographic manifests of untouched upstream inputs and all post-`H00` modified/added sources and packet files.

## Offline Verification

```bash
bash research/vigilode_release/20261214_rc_post_h00/check.sh
# Or inside a .git-less clean-room archive extract:
bash research/vigilode_release/20261214_rc_post_h00/check.sh --archive
```
