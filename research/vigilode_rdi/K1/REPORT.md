# K1 terminal report: shared physical stage space and scoped-positive reuse

Exact H1 parent cd5b293330b238322ab49acca40497a537f6d3e7, both H1 ports checked. No P/T branch consumption.
Fixed DAG unchanged. Two opt-in variants (live Refresh, affine Transport)
in actual MatrixFreeKrylovImexLinear and CurrentWProjection. Baseline
still resets each prepare. No main/default/routing/release change.
THEORY.md covers resolvent identities, physical basis/image distinction,
variable right-PC counterexample, nonnormal and singular cases, Cayley
factor comparison. Exact witness script initially chose a PC whose span
accidentally coincided; corrected finite witness, preserved failure note.

## Implementation and verification
Use old physical V and current image: C_s=(1-s/t)V+(s/t)C_t for immutable
fixed J, then reorthogonalize (V,C) jointly. Live refresh alternative
charges every W application. Only current true residual gives exact
exit/warm start, native GMRES remains final authority. Retain first four
rank columns, cap eight, ratio [1/4,4], periodic reset16, changed-shift
live refresh at age multiple of 8 in transport. Explicit invalidate
on any changed model/metric/coordinates; no automatic epoch detection.
Identity right PC only, no new preconditioner or hidden assembly.
No extra vector buffers, existing scratch reused. Existing
SharedBasis and CayleyTransport remain unchanged; actual consumers traced.
RED stub tests 0/2 then GREEN 2/2 using same native command.
Final projection suite 4/4, example tests 3/3 (permission, invalidation,
stale image mutation, zero RHS, bad shift ratio), MathHarness 24/24.
Other warnings preexisting; initial example import failure repaired.
No full workspace qualification. Native subagent not available; serial
source review plus independently implemented exact and CSR checks.

## Actual shifted-system experiment
Six families, twenty shift preparations, five RHS per shift, four arms:
2400/2400 successful and independently strict residual <= original tol.
Maximum residual/target 0.999930851, max relative solution error 2.45461e-10,
max independent CSR-vs-native row residual disagreement 2.48154e-24.
Total JVP baseline 24478, live refresh 10829,
transport 10517. Refresh actions 336 vs 24;
transported columns 312, same shift retained columns 72. Both variants
9193 Arnoldi iterations vs 22638 baseline. All six cases lower JVP and
single-sample kernel time vs baseline; actual PC calls zero. Retained
projection and GMRES vector bytes exactly same per case as baseline.
No end-to-end claim from correlated sequence alone.

## Adaptive IVP
Original IMEX5/6 RHS and independent H0 reference, same native ARK43
with original tolerances, 11 common dense outputs and endpoint.
48 runs, 44 success, four IMEX6 rtol=1e-9 incomplete at 10000 attempts
(9997 accepted, 3 rejected per arm). All failures retained; no widening.
44/44 independent relative L2 metric rechecks, max discrepancy
1.08420e-19. Strict proxy-based same attained
error 20/24 comparisons. IMEX6 transport JVP reduced across all five
completed nominal tolerance rows; IMEX5 can lose. Strict pairing chosen
by attained errors only; best-under-ceiling kept separately.
Three paired comparisons, 2 warmups and 7 alternating blocks:
- IMEX-6 transport/baseline, target 1e-06: time ratio 0.632164, solve ratio 0.630673, JVP 225120/326950, attained E ratio 1.00000042.
- IMEX-5 transport/baseline, target 1e-06: time ratio 1.051899, solve ratio 1.061003, JVP 4526/4389, attained E ratio 1.00003145.
- IMEX-6 transport/direct, target 1e-06: time ratio 5.000209, solve ratio 5.222012, JVP 225120/0, attained E ratio 1.00000049.

## Decision
COMPLETED_POSITIVE_SCOPED: both ports available for fixed-L K2 research.
Do not enable by default. Transport improves actual JVP economy on IMEX6
vs existing GMRES but is slower than sparse direct; IMEX5 is adverse.
No general solver improvement, G0 or V2 qualification. Only this
finite K1 node; no K2 or heldout execution.
