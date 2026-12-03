# K2 terminal report: native kernel ablations and scoped-negative promotion

Consumed K1 exact parent 8385a8ac26143b13b7f7be6299196b1351f7f6e3, both ports checked. Fixed DAG.
Two new candidates only: Adaptive retained physical projection and exact
declared CSC tridiagonal/cyclic BorderedImexLinear. Existing K1 Transport,
reset GMRES, sparse direct and legal spectral are controls. Existing native
ARK43 driver, F+G, error controller and dense readout unchanged. No new
default/routing/release/holdout. Both new candidates opt-in.

## Theory and module consumption
THEORY.md derives cost inequality, complement screen and rank-2 Woodbury/
augmented Schur identities. EXACT.json proves asymmetric cyclic inverse and
augmented restriction in rational arithmetic; wrong corner, singular Schur,
nonnormal amplification and poor inherited projection witnesses.
Polynomial action/declared polynomial resolvent/invariant modules read
and deliberately not activated (wrong target or missing truthful full-space
relation/chart). Actual LowRankBorderedPreconditioner refactor/apply reused,
spectral declared zero-drift periodic line control, sparse symbolic
reuse and existing Current-W complement guard. No hidden assembly.
Bordered owns immutable CSC, rejects off-band nonzero, same-shift reuse,
current full-space residual before output commit; on factor/solve refusal
lazy same-W original sparse direct, residual verified again or typed failure.
Adaptive retains 2 columns, first RHS complement/live residual guard;
periodic rebase/refresh/reset and original native tolerance retained.

## Verification
Exact rational script passed. Native build succeeded. Four bordered tests
(asymmetric cyclic, zero RHS, wrong structure/stale shift, poor dominance
fallback, singular shift) and four projection tests passed. One adaptive
test passed after fixing test-only unsigned negation compile error; initial
log retained, execution source/binary unchanged. MathHarness 24/24 passed.
Tests after implementation, not RED/GREEN. Native subagent unavailable,
serial source review and independent exact/CSR verification. No whole
workspace release qualification. K1_REGRESSION.json checks 54 common
baseline/transport/direct deterministic process rows including actual
states, work and telemetry against immutable K1 data.

## Native shifted and full IVP ablations
33 sequence processes, 3300/3300 independent strict original-residual
checks, max residual/tol 0.999930851, max relative solution error
2.45461e-10; independent CSR discrepancy 2.48154e-24.
Six families and 600 solves per primary arm; spectral only three legal
families, 300 solves. JVP totals baseline 24478, K1 transport 10517,
adaptive 18685. Adaptive reduces work vs baseline but loses K1: 16969
Arnoldi iterations vs 9193, half as many refresh actions but substantially
more iterations. Bordered 600/600 structured passes, 102 factor attempts,
600 residual applications, no fallback. Fixed L identity PC on GMRES;
zero actual PC calls, bordered uses factors as direct inverse, not PC
iteration. Original sparse direct and spectral counters do not require
additional true residual check. Same native contracts, not guard-equalized
kernel microbenchmark.
66 full native IVP rows, 61 success, 5 IMEX6 rtol=1e-9 incomplete at 10000
attempts (9997 accepted, 3 rejected per arm); no widening. 61 independent
metric rechecks, max discrepancy 2.16840e-19.
Bordered 18381 factor attempts, 91905 direct passes and residual checks
including the incomplete run, no fallback. Contract tests do exercise
fallback. Peak memory VmHWM pre-stdout whole process, not kernel-only
allocator accounting. 36/42 strict attained-error comparisons, best
under ceiling separate. Four error-selected repeat pairs with 2 warmups,
7 alternating blocks. No V2 qualification.
- IMEX-6 bordered/direct: time ratio 1.060917, solve ratio 1.071343, attained E ratio 1.000000052, peak RSS median KiB 24588/24540.
- IMEX-5 bordered/spectral: time ratio 1.143390, solve ratio 1.797812, attained E ratio 1.000010102, peak RSS median KiB 8640/8848.
- IMEX-5 adaptive/transport: time ratio 0.953827, solve ratio 0.951095, attained E ratio 1.000011673, peak RSS median KiB 8836/8660.
- IMEX-6 adaptive/transport: time ratio 1.345408, solve ratio 1.349474, attained E ratio 1.000000411, peak RSS median KiB 24388/24568.

## Decision
COMPLETED_NEGATIVE_SCOPED; KERNEL_CANDIDATE unavailable, MODULE_ABLATIONS
available. No new kernel beats the strongest applicable control consistently
or at repeated same-error comparison. Adaptive is slightly faster than K1
on IMEX5 but worse on IMEX6; bordered is correct and fast vs Krylov but
not faster than strongest native direct/spectral in repeated tests.
Keep opt-in code and K1 scoped result, no activation. H2 may consume
constructive algebra and negative evidence. No automatic H2 execution.
