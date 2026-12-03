# P2 terminal report: scoped-negative controller economy, constructive residual algebra

Consumed exact P1 parent and both ports. Original H1 stage map retained.
No production source modified, no release/default/routing change, no holdout.
The previous plan commit 0b666011 is consumed rather than overwritten.
The node executes two native research variants, uniform and weighted;
baseline original ARK43 with Current-W GMRES, and sparse direct reference arm.
DC sweep disabled because it changes equations. Actual adaptive native
driver, including accepted/rejected steps and dense interpolation, reused.

## Theory and independent check
THEORY.md derives native displacement residual feedthrough:
delta I=h L delta U+r/gamma. T delta U=M r, output=B T^-1 M r+C r.
Goal dual is T^T z=B^T ell; signed pairing includes z^T M r+ell^T C r.
No goal-only substitute for full-state error. Real arithmetic affine
majorant uses k>=||R||2, d>=||R-I||2, a>=||A||2 and backward q recurrence.
Dissipative L yields k<=1,d<=1; small nonnormal uses directed
ResidualGainWitness gain converted to L2. Reuses actual
allocate_transpose_stage_tolerances for four distinct readout weights,
including polynomial dense envelope. Existing RODAS heuristic eta weights,
sealed FRG witness/goal contexts, and inner budget native fallback traced.
Neither sampled commutator nor stale witness is accepted as authority.
ORACLE.json independent exact dyadic 10x10 block algebra on actual native
stage traces and deliberately injected residual. 28 readouts from
four traces, exact goal pairings; maximum disagreement in reconstructed
readout 9.43387e-16, native
main/dense max 1.76408e-15.
Direct recovery term is required. Exact witness R=[[1/2,25],[0,1/2]]
illustrates nonnormal amplification; zero scalar goal can hide state error.

## Implementation and tests
Research example crates/vigilode/examples/rdi_p2.rs wraps existing
ImexStiffLinear only for the declared affine training models, calls native
MatrixFreeKrylovImexLinear at capped absolute tolerances, recomputes true
residual with current L (charged), and rejects if residual or total
budget exceeds threshold. On missing bound, original backend/tolerance.
No extra correction sweep. Stamp from stage-zero current application and
prepare_shifted; no cached gain across attempts. No arbitrary nonlinear or
time-dependent split. Ordinary binary64 residual and majorant, margin,
not a complete directed interval enclosure. The shifted 2x2 witness itself
uses existing directed arithmetic. The source is a research example,
not exposed as a production API.
Focused tests 6/6 (zero sensitivity, invalid tolerance, stale stamp/epoch,
fallback, rejected trial input unchanged and subsequent clean attempt),
MathHarness regression 24/24. Tests were written with implementation,
not observed RED->GREEN; no full workspace qualification. Existing
library warnings retained. Native subagent not available, serial
source review and independent exact reconstruction.

## Actual full-IVP results
144 runs, 140 success, 4 incomplete. All four incomplete are historical
IMEX-6 at rtol 1e-9, all arms reach predeclared-in-code max attempts
10000 (9997 accepted, 3 rejected); censored, no candidate-only failure.
48/48 supported candidate runs, 22 completed historical fallback rows,
fallback values match original baseline at same tolerance. 140/140
reference norm rechecks, max metric discrepancy 1.13645e-18.
Original H0 empirical reference proxy for IMEX5/6, exact manufactured
g(t) for affine/diffusion, 11 native dense observations, endpoint separate.
Uniform and weighted each 4989 budget attempts, 24945 current residual
checks, zero residual-check rejections. Max partial budget ratio
0.916175 and
0.877839.
Tightened stages 12980 and
11236. No iterations or matvec
decrease in any 24 same-nominal supported comparison per arm.
Strict match 68/72 overall, 48/48 supported; 20 fallback matches do not
establish new candidate benefit. Strict selected by error only; best
under ceiling separate. Work includes new L actions and native GMRES
counters; witness setup flops separately recorded.
Three error-selected diagnostic paired timing comparisons, two warmups
per arm and seven alternating blocks; no V2 performance claim:
- diffusion256 weighted / baseline, target 1e-06: median ratio 1.024857, attained E ratio 1.000002.
- diffusion256 weighted / direct, target 1e-06: median ratio 3.229512, attained E ratio 1.000002.
- nonnormal2 weighted / baseline, target 1e-06: median ratio 1.895750, attained E ratio 1.000000.

## Decision
DEFECT_CONTROLLER unavailable; ERROR_BUDGET available. No measured
economic support for either new controller at this scope. The conservative
absolute budget and no-relaxation design are intentional; this is not a
general theorem that output-sensitive budgets cannot improve economics.
Retain existing valid tolerance policy. The exact algebra and reusable
budget evidence are delivered to H2; no automatic new correction.
No K1/K2/H2/V1/V2 execution. All raw failures preserved.
