# Finite independent mathematical witness: release R2/R3/R6

Date: 2026-12-05 (Asia/Seoul).
Audited repository head: f02d91fdcac409914fcef4bf66651e83559d8b45.
Read-only repository: /home/cosmosapjw/worktrees/vigilode-coevolution-20261204.

Scope: test the full-space split-resolvent asymptotic claim in wave06/theory/R3_ASSUMPTION_SEPARATION.md item 2, not native solver performance or the complete local dense error order.

Let s = 1/10, L_M = diag(-M, 0), N = [[0, 1], [0, -1]]. Use Python standard-library fractions only to compute exact rational inverses, verify the resolvent identity, check noncommutation and dissipativity, and show the (2,2) resolvent difference stays -1/11 as M increases. All file writes remain in this new scratch directory. No project imports, native build, benchmark, package installation, or repository writes.

Frozen command before execution:

    python3 /workspace/scratch/bf62c9d24eb3/release_math_review/resolvent_witness.py

Acceptance: exact inverse and resolvent-identity equality for M=100,10000,1000000; negative-definite symmetric part of L_M+N; constant (2,2) difference; scaled O(M^-2) comparison diverges. This disproves the stated general norm implication. It does not establish a counterexample to a specified complete dense algorithm or conditional fast-subspace theorem.

Output: resolvent_witness.json with exact rational values and self-hash. A possible corrected bound is ||R_J-R_L||_2 <= s ||N||_2 / ((1+s alpha_J)(1+s alpha_L)) under Euclidean logarithmic-norm assumptions mu_2(J)<=-alpha_J and mu_2(L)<=-alpha_L; an O(M^-2) stiff claim needs appropriate uniform positive coercivity on the relevant space.
