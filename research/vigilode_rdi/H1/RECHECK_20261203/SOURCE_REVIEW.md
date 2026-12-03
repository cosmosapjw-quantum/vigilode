# H1 scoped source review

Reviewer task: /root/h1_math_review (native child, read-only).
Reviewed science commit: cd5b293330b238322ab49acca40497a537f6d3e7.
Verdict: no BLOCK_NOW finding for the published H1 scope.

This is a distinct agent's source-level mathematical/implementation check, not a
distinct human author, independent publication, or a new native execution.
The parent separately executed the current-request numerical replay.

## Actual reviewed sources

AGENTS.md, the H1 node contract, UNIFIED_STAGE_ALGEBRA.md, LIMIT_MAP.json,
RESULT.json, REPORT.md, crates/vigilode/examples/rdi_h1/algebra.rs,
theory_exact.py, independent_oracle.py, CLI_CHECK.json, C9_PROBE.json,
NATIVE.json, NATIVE_CONTROL_COMPARISON.json, INDEPENDENT_ORACLE.json,
and original core/IMEX/oracle/MathHarness logs at the exact commit.

## Checked mathematical correspondence

1. K-stage increments carry state units; hW is dimensionless. The collected
   diagonal Rosenbrock solve and the treatment of current-stage coupling are
   consistent.
2. S=I/gamma-C_U, Gamma=S^-1, U=Gamma K imply alpha=A_U Gamma,
   b^T=b_code^T Gamma, defect e_8^T Gamma and dense H Gamma.
   Matched RHS-minus-LHS residuals obey r_U=gamma r_K.
3. ARK linear G elimination is exact under the stated linear/affine assumptions.
   In the native displacement convention, recovered implicit increment minus
   hLY equals -rho/gamma for rho=R-(I-h gamma L)U.
4. A nonlinear implicit stage is not one Rosenbrock linearization. The saved
   backward-Euler versus frozen-linearization example is a valid discriminator.
5. W=0 does not turn the pinned RODAS tuple into DOPRI; exact-J and arbitrary-W
   order statements remain distinct.
6. Native time-dependent and nonidentity-mass inputs are explicitly rejected.
   The clock augmentation derivation is separate from native implementation.
7. Main, embedded, signed error and dense values remain separate. DOPRI defect
   coefficient rounding follows the native control.
8. The 80-decimal oracle uses an independent coefficient path and monolithic
   stage systems; it checks shape, finite values, fixture coverage and ICs.
9. The H0 eigenvector initial condition's limited discriminatory power was
   already addressed by stored off-axis, nonlinear, zero and split-reallocation
   probes. It is not reopened as an unresolved blocker.

## Exact scope retained

The StageKind applies to three baseline graph variants. H1 does not yet provide
an arbitrary mixed-node public executor. The example is autonomous, 2D,
identity-mass, with a homogeneous linear implicit partition. The prevalidated
graph convention is internal to this research example; a future public API
would require explicit validation ownership.

The published rational ARK and compiled binary64 tableau have distinct formal
stiff limits. The three changed-tableau interval serialization errors remain
verifier errors. Neither these limits nor small-2D timing imply a practical
high-stiffness or G0 performance conclusion.

The child did not edit files, run new solvers, mutate state, push, delete or
spawn another reviewer. The review is one bounded pass.

## Skill context actually applied

PhysMath Research Loop 1.3.0, POLICY_INTEGRATION.md, THEORY_LOOP.md R6 and
CODING_LOOP.md C9, accessed through the same plugin's cloud package when the
executor alias was unavailable. Typed identities and the finite review boundary
were applied to the actual source.

A second read-only child, /root/h1_preservation, verified original H1/H0 bundles,
the 52-file artifact manifest, original binary identities, remote refs and four
remote key-file bytes. Its current-task preservation check found no blocker.
Its cleanup check found two old absent /tmp worktrees whose detached HEADs have
no other refs. Those unrelated registrations were retained; no blanket prune
was performed.
