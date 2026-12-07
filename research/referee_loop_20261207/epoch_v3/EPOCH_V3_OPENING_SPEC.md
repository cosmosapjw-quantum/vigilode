# Epoch v3 — opening specification (prepared; not opened)

- **Authority:** owner decision OD-R2 of 2026-12-07, in the owner's words "새 epoch 개시"
  (`../OWNER_DECISIONS_20261207.json`). Formal id for the epoch unit:
  `OD-REL-EPOCH-V3-20261207`.
- **Precedent, followed step for step:**
  `research/vigilode_release/20261206_owner_decisions/source_pins/EPOCH_V2_DERIVATION_AND_GATES_KO.md`
  (`OD-REL-EPOCH-V2-20261206`, `DUAL_EPOCH_V2_OPTION_A`), its decision file
  `OWNER_DECISION_G_E2_1.json` and its gate script `verify_epoch_v2_gates.py`.
- **State today:** nothing is opened. No file of this specification is a cutover artefact.
  `verify_run.py` checks that none exists.

A hash pin identifies a source representation. It certifies neither mathematical nor cost,
memory or API equivalence. Epoch v3 therefore claims none of them.

## 1. When the epoch is opened

Only for a concrete driver delta:

1. RL-N16 returned `DELTA_REQUIRED` with an itemized list of changes that no existing
   configuration of the driver can express.
2. RL-N5 implemented exactly that list on a candidate branch and met its acceptance.
3. With every new option off, the shipped policy is bit-identical on the VR1-B corpus
   (32 cells) and on `mf_adaptive_shipped_bits`.

If RL-N16 returns `NO_DELTA`, or RL-N5 meets its kill criterion, the epoch is not opened
and the owner's authorization is recorded as unused.

## 2. Scope

| id | file | condition |
|---|---|---|
| S1 | `crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs` | the delta of RL-N5 |
| S2 | `crates/rodas5p-integrators/src/lib.rs` | only for a public symbol the delta cannot do without; the symbol-export manifest then changes by exactly the declared items |

Every other file of the Epoch-v2 baseline (16 lineage files, 104 `crates/**` delta files)
and every one of the 38 immutable files stays byte-identical. A wider scope — for example
`crates/vigilode/src/solve.rs` for a promotion of the mass route — needs a new owner
decision before Commit 1 (question Q3).

## 3. What is never touched

- `ppsw1_6b_contracts::g3_protected_sources_are_byte_identical`,
  `ptsw2b_contracts::h2_protected_sources_are_byte_identical`, their embedded digests, the
  four-block allowlist, the frozen 2026-12-05 reproductions and the legacy blob archives.
- `SELECTED_EPOCH_V2_BASELINE.json`, `LIB_RS_SYMBOL_EXPORT_MANIFEST.json`,
  `OWNER_DECISION_G_E2_1.json`, `epoch_v2_source_baseline_contracts.rs`,
  `epoch_v2_constructor_delta_contracts.rs`, `BASELINE_IDENTITY.json` and
  `scripts/verify_immutable_pins.py` of the 2026-12-06 unit.
- The frozen benchmark trees.

No edit, overwrite, re-pin, `#[ignore]`, `#[cfg]`, rename or deletion. The successor checks
are new files of a new unit directory.

## 4. Reporting after the cutover

| check | reported as |
|---|---|
| g3, h2 | `HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206` (unchanged) |
| `epoch_v2_source_baseline_contracts` (fails on S1, and on S2 if changed) | `HISTORICAL_EPOCH_V2_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V3_20261207` |
| `verify_immutable_pins.py` of the 2026-12-06 unit (mismatch on S1) | the same label, for the mismatching entries only |
| `research/referee_loop_20261207/verify_run.py`, check "immutable pins" | superseded by the verifier of the Epoch-v3 unit; reported as historical |
| the three method-of-lines r = 1 contracts | `MOL_R1_OPEN` (unchanged; `mol_r1_closed_by_epoch_v3 = false`) |

None of these is ever reported as PASS. On the candidate branch, before the cutover, the
same mismatches are reported as `EXPECTED_RED_PENDING_EPOCH_V3_CUTOVER`; a mismatch on any
other file is a defect of the change and is reverted.

## 5. Declarations of the decision file

`semantic_equivalence_claimed = false`, `cost_memory_api_equivalence_claimed = false`,
`original_G0_achieved = false`, `g0_requalified = false`,
`production_default_changed = false`, `official_tag_or_release_created = false`,
`release_posture = "HOLD"`, `vr2a_no_repin_preserved = true`,
`legacy_g3_h2_modified = false`, `epoch_v2_artifacts_modified = false`,
`mol_r1_closed_by_epoch_v3 = false`, `coverage_closed_by_epoch_v3 = false`.

Skeleton of `OWNER_DECISION_G_E3_1.json` (the agent fills the disclosures from the actual
diff; the acknowledgement fields are the owner's):

```json
{
  "schema": "vigilode.owner-decision.epoch-v3.v1",
  "owner_decision_id": "OD-REL-EPOCH-V3-20261207",
  "decision_date": "2026-12-07",
  "timezone": "Asia/Seoul",
  "opening_utterance_verbatim": "새 epoch 개시",
  "selected_option": "NONDESTRUCTIVE_SUCCESSOR_EPOCH_V3",
  "supersedes_epoch": "OD-REL-EPOCH-V2-20261206",
  "scope": ["crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs"],
  "acknowledged_non_equivalences": [
    {
      "path": "crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs",
      "drift_class": "<from the diff>",
      "v2_sha256": "<Epoch-v2 pin>",
      "current_sha256": "<Commit 1>",
      "diff_summary": "<lines, commits>",
      "disclosures": ["<one sentence per behavioural, cost, memory or API difference, including with every option off>"],
      "acknowledged": false,
      "owner_acknowledgement_verbatim": null,
      "owner_acknowledgement_date": null
    }
  ],
  "two_commit_separation_protocol": {"mandatory": true},
  "required_precutover_gates": ["G-E3-1", "G-E3-2", "G-E3-3", "G-E3-4", "G-E3-5", "G-E3-6"]
}
```

## 6. Protocol

**Candidate.** Code, tests, a native witness test for whatever the delta changes when it is
off (allocations at construction, workspace size, counters), and the decision file with the
disclosures and `acknowledged` false. Pushed on a research branch.

**Stop.** The agent presents the diff summary and the disclosures to the owner and waits.
The owner's acknowledgement is given in the conversation; the agent records the words and
the date in the decision file. An agent never sets the acknowledgement on its own, and a
flag, an environment variable or an earlier general statement is not an acknowledgement.

**Commit 1 — `CODE_AND_GATES_BASELINE_COMMIT`.** Code, tests, the acknowledged decision
file, the gate script, raw receipts. It contains no cutover file
(`SELECTED_EPOCH_V3_BASELINE.json`, a v3 symbol-export manifest,
`epoch_v3_source_baseline_contracts.rs`).

**Gates on Commit 1**, fail-closed, under rustc/cargo 1.94.1, `--locked`,
`CARGO_NET_OFFLINE=true`, `CARGO_BUILD_JOBS=2`, `RUST_TEST_THREADS=1`,
`RAYON_NUM_THREADS=1`:

| gate | checks |
|---|---|
| G-E3-1 | decision file present with the id above; every changed pinned file listed and acknowledged with the owner's words; no cutover file in Commit 1 |
| G-E3-2 | linear ancestry from the Epoch-v2 baseline commit `dc938dd74c22eb995dab5eafa1d4df2baf833a08` to Commit 1; every Epoch-v2-pinned file outside the scope byte-identical to its pin; g3/h2 originals and snapshots intact |
| G-E3-3 | the 22 consumer and parity binaries of G-E2-3, the matrix-free contracts (`mf_adaptive_shipped_bits`, `mf_adaptive_contracts`, `current_w_projection_contracts`, `current_w_v2_contracts`, `alg01_coupled_stage_target`, `alg04_alg06`) and the new witness, each with the features it needs: all exit 0, no new `#[ignore]`; the only expected red is `epoch_v2_source_baseline_contracts`, on the scope files |
| G-E3-4 | the five feature combinations of `rodas5p-integrators` and `vigilode --all-targets` build; the symbol-export extractor's self-test passes; if S2 changed, the manifest differs by exactly the declared items |
| G-E3-5 | the declarations of section 5, all as written |
| G-E3-6 | default-off witness: the shipped policy is bit-identical before and after on the 32 VR1-B cells (states and counters) and on `mf_adaptive_shipped_bits` |

**Commit 2 — `EPOCH_V3_CUTOVER_COMMIT`.** Materialized by the gate script on a clean
`HEAD` equal to Commit 1, after all six gates pass: the Epoch-v3 baseline (question Q3:
the Epoch-v2 lists with the scope entries replaced), the manifest if S2 changed, and
`epoch_v3_source_baseline_contracts.rs`, which runs from the file system without git and
passes from a restored source archive.

## 7. What the coding agent does not do

Set an acknowledgement. Cut over with a gate red. Widen the scope. Edit an Epoch-v1 or
Epoch-v2 artefact. Report a superseded check as PASS. Merge the candidate branch anywhere
before Commit 2.
