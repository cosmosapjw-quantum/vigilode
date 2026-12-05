# VigilODE 0.3.0-exp.2 — experimental source candidate

This candidate consolidates the completed finite W1–W6 research program and the
2026-12-05 release-preparation repairs. It remains opt-in. Original G0 is
unachieved, and general production qualification is HOLD. No automatic route
selection or protected solver coefficients change. The earlier exp.1 notes are
preserved under archive/0.3.0-exp.1/.

## Included research paths

- W6-C1: checked periodic Fourier 1D/2D/3D shifted structure with the causal
  affine IMEX chart. Its derivative permission is forbidden; geometry and
  fixed-operator declarations are checked.
- W6-C2: two-sweep residual lift with a requested-interior double-resolvent
  quintic correction. It requires fixed L and a declared nonlinear JVP.
  The correction degree and special PR observations do not establish a
  general fifth-order method.
- W6-C3: full-JVP RODAS5P with stage-budget allocation and requested-interior
  quintic correction. Explicit Jacobian construction remains absent in this
  path. Its frozen-J B_dual budget is a model-conditional diagnostic; it is
  not a general nonlinear stage-error certificate or exact-solution enclosure.
- Earlier opt-in W1–W5 components remain available with their original domains
  and failure records. Their historical measurements are not newly requalified.

## Release-preparation repair scope

The current contract covers exact requested-time classification, represented
maximum-step policy, backend preparation on workspace reuse, refusal of
time-dependent L in fixed-L APIs, and large-epoch cofactor calibration. Actual
RED/GREEN results are recorded in the release report and native logs. Users
must inspect completion/partial status and charged work for every run.

The additive mathematical erratum replaces the overbroad split-resolvent
claim with a coercivity-dependent norm bound and separates solve-residual
bounds from full dense-solution accuracy. It provides exact-rational witnesses
for both the slow-mode counterexample and nonlinear stage-transport limitation.

## Evidence limits

The W6 performance ledger contains 62 historical summary-only rows: two
separate medians were stored as one pair. The original 15 AB/BA observations
cannot be recovered from that ledger. These rows are quarantined from release
learning/promotion, with original bytes retained. New bounded comparisons
preserve every raw pair, source/binary/reference identities and replayable
bootstrap calculations. Shared-host timing authority remains diagnostic_only.

The external 16-job archive verifies 14 successful jobs, one unsupported case,
and one timeout; five jobs achieved the 1e-6 target. Different errors below a
common target are not a same-error speed comparison. Post-freeze FC01–FC06
confirmation is distinct from a randomly generated blind holdout.

## Distribution and remaining release gates

This is a whole-workspace source archive with Cargo.lock and the pinned Rust
1.94.1 toolchain declaration. Registry dependencies and toolchain binaries are
not bundled. Path dependencies have no registry publication contract; no
crates.io package is claimed.

The external artifact receipt binds archive hash, manifest hash, exact Git
commit/tree and payload hashes. The release report distinguishes focused local
tests and archive restoration from the full production CI gate. Official
tag/release and any general solver promotion remain separate decisions.
