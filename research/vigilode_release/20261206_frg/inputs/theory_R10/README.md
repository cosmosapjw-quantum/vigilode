# FRG_HoTT / VigilODE: completed ten-stage theory study

Date: 2026-12-06, Asia/Seoul. This packet records one completed R1–R10 research unit with ten primary cross-field mutations and one supplemental nonflat-specialization leaf. It does not close the whole FRG_HoTT program or qualify the current numerical solver for release.

## Read first

- `FRG_HoTT_VigilODE_Research_Synthesis_KO_20261206.md`: self-contained Korean explanation and results.
- `report/FRG_HoTT_VigilODE_Theory_Report_20261206.pdf`: 37-page explanatory REVTeX paper with full proofs and references.
- `theory/DECISIONS.md`: final adoption and claim status.
- `theory/IMPLEMENTATION_CONTRACTS.md`: concrete boundaries for applying the theory to current VigilODE.
- `REPRODUCE.md`: exact calculations, report build, historical restore and native-fixture boundary.

## Evidence and provenance

The source authority is VigilODE HEAD `472004029d72fbf2b9d6fd2f0ff73c1b5ec2ea7a`, tree `1015e5da26fd36482c3652116914604f81968de7`; the final source check remained identical and clean. The actual existing release gate remains `FAIL_NOT_QUALIFIED`. The source inventory, finite calculations, native C2 fixture, one independent R6 proof review, documented repairs, literal source manifests and recovered antecedents are retained in their named subdirectories.

R10 restored 220 files from the R9 checkpoint in two independent locations and reproduced all three existing finite calculation outputs with identical hashes in the research environment. See `reproduction/`. The report also rebuilt from a standalone relocated copy with identical extracted text. These checks establish the specific recorded reproduction claims, not a new mathematical peer review or a solver speedup.

## Archive layout

`stages/R01.md` through `stages/R10.md` record the research sequence. The final source package includes all ten local/workstation verification receipts and a cumulative R10 checkpoint capable of restoring every stage. Older redundant ZIP containers are pruned only after verifying historical object coverage; distinct historical source bytes remain in the content-addressed cumulative archive.

The primary new project results are a source-compatible continuous polynomial/Metzler certificate, replay-aware prefix information bounds, exact adaptive-decision and cost compatibility conditions, and a scoped algebraic-specialization connection between missing observations and conditioning. Established mathematical machinery is cited as established; broad publication novelty, unexecuted implementation benefits and new proof-assistant verification are explicitly unresolved.
