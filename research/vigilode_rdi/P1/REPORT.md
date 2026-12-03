# P1 terminal report: partition contract and scoped-negative selector result

## Derivation and provenance
Consumes H1 exact parent and both H1 ports. R1–R10/C1–C10 only.
See THEORY.md, EXACT.json and PARTITION_CONTRACT.json. For f=F+G,
A=J_F, B=J_G, transfer H with C=J_H gives [A-C,B+C]=[A,B]+[A+B,C].
A scalar transfer changes partition stiffness/cancellation without changing
the commutator. Affine PR has zero matrix commutator but nonzero field bracket;
exact T1 half-stage equilibrium defect at z=-10 is -14996875/1044449406.
A 3x3 nonnormal witness shows one zero sample can coexist with arbitrary
commutator norm. No universal impossibility theorem for mixed methods.
The first exact script accidentally used a Python float coefficient; its
failure is retained in EXACT_INITIAL.log; exact rational replacement passed.
Reviewed existing pencil router and fixed-L adapters; historical large
sphere/3D wins and losses remain separate. No hidden assembly or new route.

## Native experiment
The research-only probe uses analytic J_F action and the existing declared
linear backend. One sample costs 1 F, 2 J_F and 3 L actions including G(y).
Three samples cost 1 F, 6 J_F and 7 L actions. Tests first failed 3/4, then
passed 4/4 after implementation (RED/GREEN logs); final focused tests 4/4,
MathHarness regression 24/24. This is a local stamp and permission check;
no guarantee of hidden callback purity and no cached stale result.
12 cases (all ten original IMEX/adversarial examples, manufactured scalar
PR and 12x10x8 periodic 3D diffusion), 24 snapshots (initial and one
WRMS-accepted native ARK43 trial), four h values each: 96 trial rows,
all native calls returned finite trial states; 50 had WRMS>1.
All raw rows preserved. 24/24 action audits pass after a focused independent
Burgers stencil verification. Initially 22/24 passed the FD commutator
criterion; IMEX-5 at both epochs exceeded 1e-6 due to FD cancellation.
Original FD maxima 1.9483e-6 retained. Independent stencil A v =
-D_c(y v)+(1-2y)v and L v = diffusion centered difference verifies the
same six commutator actions, max scaled discrepancy 6.477e-12.
Both probe metrics and snapshot scalars reproduced exactly. This resolves
the finite arithmetic check, not a proof of all callback implementations.
Max original full/split RHS identity 2.561e-14; Jacobian action identity
1.334e-16; L oracle 4.089e-13; FD J_F 6.937e-10. Time derivative 7.391e-9
and weighted diffusion balance 6.024e-14 on the applicable subset.
Sphere uses area weights, not unweighted mass; total reaction/diffusion
invariant not asserted.

## Predictive test and cost
Endpoint label uses target 1e-6, empirical d<=1e-8, E+d<=target (safe),
E-d>target (unsafe); 48 safe, 31 unsafe, 17 unresolved reference.
2 H0 independent Radau/BDF reference uses, 8 analytic PR references,
86 ARK548 refined 8/16/32 references (same split, not independent full-RHS;
empirical d is not a certified bound). WRMS is a separate label.
Frozen one-direction rule: 10 false-safe endpoint labels; 3-direction:
10 false-safe; combined beta/eta rule: 2 false-safe, 2 unresolved predicted
safe, 26 false-unsafe. PR zero commutator falsely predicts all eight safe;
combined rule detects all eight. Remaining false-safe ADV-2 has attained
relative endpoint errors about 3.78e-6 and WRMS>3. The combined rule also
predicts safe for two ADV-2 rows with unresolved references and WRMS>645.
Of 79 resolved endpoints, Spearman correlation C1=.279, C3=.058, eta=.876;
not a causal or heldout prediction claim. 7 paired blocks each 20 calls;
median probe-only / native trial time across 96 rows: .3633 (1 direction),
.7736 (3 directions). Model/setup and full trajectory economics not included.
No evidence for promotion or new routing. Existing declared split is retained.
No extra probes/candidates after the finite decision; diagnostic outputs
are available to P2/H2, not certified error budgets. No production, release,
V1/V2 or holdout execution. Native subagent unavailable; serial source/math
verification plus independent numerical and exact checks. Existing warnings
retained; no full-workspace release certification.

## Provenance
Primary source/binary pinned in RUN_RECEIPT.json; focused stencil source and
binary distinct in SOURCE_PINS.json. Original raw data and first analysis
untouched; final analysis uses independently checked same-snapshot stencil
only on IMEX-5. No threshold relaxation or posthoc shadow-rule tuning.
