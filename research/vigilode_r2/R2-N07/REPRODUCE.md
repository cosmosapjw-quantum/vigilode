# R2-N07 reproducibility and decision boundary

The unchanged R2-N06 research base is 6dc321626720806ff659edc54bd583ee52dae460.
The independent audit is 3f274dca11fa2766595ce6e15fe2fd120d7c7fc1.
The separately versioned preview source is 63012de3c23fa190d3e5c3c4b1797bac2c614ee0.
All exact source/tree/array identities are recorded in SOURCE_AND_AUDIT.json
and the preview source's fixtures/r2_preview/REFERENCE_IDENTITY.json.

Use a clean worktree of the candidate commit, the unchanged prior verified
RC2 vendor tree, the builder/verifier here and the exact overlay files.
BUILD_1.json and BUILD_2.json specify the resulting archive and manifest hashes.
The deterministic build was executed twice into separate absent filenames;
the archives agreed byte for byte. The three integrity-negative tests were
performed only against the owned extracted copy and immediately restored.

Verify and extract the archive according to the overlay REPRODUCE.md.
Use Rust 1.94.1 and a separate absent Cargo target. The actual offline run is
described by PROTOCOL.json and overlay/run_offline.py; raw stdout/stderr and
the exact commands and exits are kept in offline01/. This is a bounded
release-profile contract/regression test episode, not a benchmark campaign.
The original N14 test contract is reused and affected contracts are selected
explicitly in overlay/TEST_INVENTORY.json.

The new sphere regression reuses stored external-audit CVODE/Radau arrays,
does not recompute their integrations, and treats their disagreement as an
empirical reference proxy, not a rigorous enclosure. A successful sparse
endpoint does not validate a false pattern/JVP or establish a continuum
accuracy claim. No new same-error speedup, stable release, RC2 replacement,
or global G0 qualification is asserted. The archived RC2 remains unchanged.

For the existing research-graph disposition use the canonical R2 branch,
not the preview source branch; no additional research node is created.
The effective policy is the additive N07 amendment; the original graph,
N01–N06 evidence, and historical weights are not edited.
Publication of the exact preview remains a separate owner decision.
