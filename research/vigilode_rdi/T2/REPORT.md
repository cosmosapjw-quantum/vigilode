# T2 terminal report: scoped negative, constructive balance repair

Consumed exact T1 parent and its two locked ports. No new holdout or default
route change. RDI node T2 only. The goal is uniform stiff validity and
same-attained-error economy, not just fourth classical order.

## Theory
See THEORY.md and EXACT.json. For each branch m, d=h/m, W=L, the scalar
factor is (1+x/m+(a-1)x*z/m^2)/(1-z/m), and the macro factor is the weighted
sum of its m-th powers. The two classical 4(3) candidates share the
pure-implicit factor; exact strict left-half-plane witness z=-1/1000+i
gives |R(z)|^2>1. Therefore neither is A-stable or L-stable.
For a constant split PR equilibrium g0 the exact normalized macro defect
is (1-a) z sum_m w_m/m (1-z/m)^(-m). For half the stiff limit is 1/12
(high) and -1/4 (low). Full restores exact constant balance but smooth
PR at fixed h*lambda still has first order. Exact-J, independent-W
colored-tree and ordered-word checks on the two recipes verify classical
conditions only. The nonnormal Jordan example demonstrates that eigenvalue
bounds do not imply operator norm bounds, not an instability relative to
the exact nonnormal flow. WSO and additive PR defect discussed in THEORY.md.
The manufactured boundary case has an exact semidiscrete reference.

## Native implementation and testing
The research-only example crates/vigilode/examples/rdi_t2.rs consumes
RECIPES.json and the pinned sparse backend. Ten solves and ten F calls
per macrostep, twenty L actions including ten true residual checks, all
charged. Four distinct shifts/factors cached per step size in each run.
No candidate dense extension. Both fixed-step candidate and ARK endpoints
are sampled at eleven common nodal times; sparse adaptive RODAS uses its
native interpolation for these same observations. Existing ARK43 attempt
forms the shifted displacement U_i, with fixed L implicit increment
h*L*y_n+(U_i-rhs_u)/gamma (defect correction off), and its dense
map uses theta*(d1+theta*(d2+theta*d3)) times the total stage increment.
ARK548 uses the pinned peer implementation. Sparse RODAS uses its existing
full-RHS sparse route. No claim of new production support.

388 scheduled native runs: 386 success, two typed failures (half, IMEX-6,
10 and 20 steps, nonfinite nonlinear output); no omitted rows. Failure work
counts unavailable. Rechecked 386 success norms; 110 independent scalar,
matrix and boundary modal oracles passed; max relative difference
2.134071401732405e-12. Native tests 3/3, MathHarness regression 24/24.
Caller state unchanged on tested rejected input; no blanket rollback or
full-workspace qualification claim. Analysis first failed because native
JSON serialized steps as float; exact-integrality check and conversion
repaired the analyzer, preserving the first log and original raw data.
No new simulations required for that repair.

## Work decision
IMEX-6, 256-dimensional original training IVP, H0 reference proxy
1.8562833322855963e-14; no exact manufactured IC substitution. 40 strict
match records out of 108 opportunities; same pairs may recur across targets,
near-roundoff matches retained, not independent replications. Fixed-z
experiments change the IVP and do not enter work matching.
Three error-selected pairs repeated with two warmups per arm and seven
alternating blocks on one CPU. Full/ARK43 solve counts 200/400, paired
median time ratio 0.4371463 at target 1e-4. Full/RODAS 400/112,
ratio 2.3594402 at target 1e-4; 51200/432, ratio 100.2015666 at 1e-8
(attained errors 5.7470633e-10 and 7.0042125e-10).
Setup and requested observations included in whole-call diagnostic;
shared model construction excluded; not V2 performance qualification.
See ANALYSIS.json for strict and ceiling results separately.

## Terminal decision and transfer
STIFF_TABLEAU unavailable, STABILITY_REPORT available. Keep existing
controls and routing; the a=1 balance repair is a research diagnostic.
No further corrections with extra depth or additional candidate search.
H2 must consume T2's negative result along with P2 and K2, not infer a
stiff-qualified tableau from a classical order certificate.
Actual native subagent not run; serial math/source cross-check, independent
numerical oracles, exact tests and explicit limits. No independent reviewer
approval, no observed RED-to-GREEN TDD cycle. No release, no V1/V2 execution.
