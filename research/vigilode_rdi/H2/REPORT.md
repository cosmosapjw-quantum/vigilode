# H2 terminal report: mixed graph constructed and tested; narrower freeze

Join exact T2/P2/K2 published commits in PLAN.json; consume all available
and unavailable ports without promotion. No DAG change. No default route,
release or holdout execution. H2 native mixed graph is an actual shared-start
additive Richardson construction, not merely a switching wrapper.
Two candidate readouts Rich5 and Fine4; fixed L, no DC, native stage
tolerance, current live residual checks. See THEORY.md for derivation and
P2 residual feedthrough. 17 RHS and 15 shifted solves per complete graph,
shifted critical depth 10 theoretically, actual execution serialized.
Dense piecewise cubic with endpoint correction, not order5 dense.
Adaptive defect (S-C)/15 scales O(h^5) under smooth fixed-IVP asymptotics.

## Theory and validation
EXACT.json: ideal base and Fine scalar A/L stable, poles positive, imaginary
gap y^6(9y^4-64y^2+512) nonnegative by negative discriminant.
Rich scalar |R(-.001+10i)|^2=1.07547194455781>1, exact
rational strict left half plane witness, no general stiff promotion.
Classical order by smooth composition, not uniform stiff order.
Independent reference ladder on three synthetic training cases, NC2 exact
expm and tightened Radau/BDF; NL2/PR2 nonlinear nonautonomous with nonzero
IC deviation; exact manufactured tracking only fixed-step controls.
Historical H0 references for IMEX5/6. ORACLE.json 80-digit independent
state-form stage reconstruction of three cases, 24 readouts,
45 independent current residuals below original tolerance, max readout
difference 3.94568e-16.
All 36 fixed-step runs complete. NC2/NL2 Rich endpoint approx order5 before
roundoff, Fine approx order4; local off-grid approx h^4, PR2 order reduction
in tested stiff regime, no uniform convergence claim. All ladder data
preserved, including roundoff nonmonotonicity.

## Native verification and economics
222 adaptive runs, 214 success, 8 censored comparator rows: IMEX6
DOPRI5 six tolerance settings, ARK43/K1 at 1e-9; all at 10000 attempts.
Both new arms 30/30 adaptive success plus 18/18 fixed cases each.
Adaptive live residual checks Rich 95430, Fine 95655; zero refusals;
191085 total. Actual charged solves, RHS, factor and operator work.
214 independent trajectory metric rechecks max disagreement
1.38778e-17. 26/162 strict matches; error-only
pair selection, best-under-ceiling separate (15/15 fastest single sample
existing controls). Repeated 2 warmups/7 alternating blocks:
- IMEX-6 fine/rodas, target 1e-06: time ratio 76.647729, attained E ratio 1.20956874, solves 42135/216.
- PR2 fine/rodas, target 0.0001: time ratio 2.647415, attained E ratio 1.03572320, solves 2100/88.
- IMEX-5 fine/ark43, target 1e-06: time ratio 1.137043, attained E ratio 1.19151579, solves 180/95.
Native tests 4/4 and MathHarness 24/24; actual bad residual refusal,
transaction rollback, endpoint and midpoint continuity, no stale FSAL,
explicit native caller fallback on unsupported interface and fatal prefix.
Tests after implementation, no RED/GREEN. Initial exact script overly
strong coefficientwise positivity check repaired with discriminant;
first build WorkRecord conversion, oracle coefficient field key repaired.
Original failure logs retained. Later test-only addition unchanged
non-test bytes and measured executable hash. No whole workspace release
qualification. Native subagent not run, serial review and independent oracle.

## Decision
COMPLETED_NEGATIVE_SCOPED. RDI_NATIVE_SOLVER unavailable. FROZEN_CANDIDATE
available only for narrower K1 fixed-L ARK43+Transport research validation:
all twelve H2 historical K1 deterministic rows exactly match K1. Freeze
source/config at original measured H2 source. The mixed graphs are not
selected; K2 kernels not selected. K1 is an existing method with backend
reuse, not a novel integrated method. V1 and V2 may independently evaluate
this exact narrower candidate; preserve unsupported and censored rows
and original G0 separate. No holdout tuning or automatic execution.
