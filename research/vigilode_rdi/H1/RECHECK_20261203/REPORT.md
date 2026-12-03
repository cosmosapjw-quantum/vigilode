# H1 current-request reproduction and closeout — 2026-12-03 KST

## Outcome and provenance

H1 remains **COMPLETED_POSITIVE_SCOPED**, at science commit
cd5b293330b238322ab49acca40497a537f6d3e7. This request arrived after H1 had
already been implemented, tested and published and after T1 had also finished.
The current work reused the completed R1–R10/C1–C10 evidence, performed a
separate bounded source review and actually replayed the documented scientific
commands. It did not recreate the method or advance another node.

Authority is the coordinator branch research/vigilode-rdi-20261203, observed
at 4b8ac817f2887cedb64bebb3b4fc93e5606020ab. The historical execution-state
file in the H1 evidence ancestry is not the current coordinator state.

## Actual execution in this request

Thirteen documented scientific/test commands succeeded. All eleven scientific
JSON outputs reproduced the original H1 files byte-for-byte. Both native
executables matched their published SHA-256 before use. The existing artifact
manifest matched all 52 source/evidence files; 62 relevant input files were
unchanged across the final replay.

- Fifteen original comparisons: DOPRI5/RODAS5P/ARK43 × five fixtures.
- Native control maximum absolute channel errors: DOPRI5 4.440892098500626e-16,
  RODAS5P 5.237228429795862e-15, ARK43 4.440892098500626e-16.
- Independent 80-decimal oracle maximum absolute error: 3.3306690738754696e-15.
- Off-axis/nonlinear/zero probes, partition-limit replay and exact coefficient
  transformations reproduced.
- Four changed mutation recipes: scalar/main-only probes detected zero;
  noncommuting stages, embedded and dense probes detected all four.
- Oracle input tests 4/4; MathHarness tests 24/24.
- Three altered-tableau native interval-verifier errors remain explicitly
  recorded as errors. Their separate exact leading coefficients are retained.

The replay used the original byte-identical executables, not a fresh Rust
compilation. Original Rust contract logs (4 interval/ARK and 5 IMEX tests) were
read and retained. Timing was not repeated; original timing remains a
single-host, 2D diagnostic. Each process was limited to 120 seconds, 8 GiB
address space, one selected CPU and one thread for numerical libraries.
The short replay recorder's log/result classification was repaired once;
METADATA_REPAIR.json distinguishes this metadata issue from the successful
scientific computations.

COMPUTATION_MANIFEST.json records the final run, actual argv, environment and
input/output hashes. The Mathbox v2 validator was executed with --root.
SUMMARY.json and outputs/ contain the current-request evidence.

## Algebra and implementation conclusion

For regular identity-mass y' = sum_q f_q(t,y), state increments satisfy

    X_i^q = y_n + sum_(r,j) alpha_ij^(qr) K_j^r
    (I - h Gamma_ii^(qq) W_q) K_i^q
      = h f_q(t_i^q, X_i^q) + h W_q sum'_(r,j) Gamma_ij^(qr) K_j^r.

Current-stage cross-partition edges require an ordering or a block solve.
The typed baseline evaluator preserves three different operations: explicit,
Rosenbrock and additive-linear stages. The implementation is
crates/vigilode/examples/rdi_h1/algebra.rs, with the runnable entry point
crates/vigilode/examples/rdi_h1.rs.

For raw RODAS stages, S = I/gamma - C_U, Gamma = S^-1 and U = Gamma K give
alpha = A_U Gamma, b^T = b_code^T Gamma, signed defect row e_8^T Gamma and
dense rows H Gamma. With RHS-minus-LHS residuals, r_U = gamma r_K for
matched exact stage coordinates.

For the ARK shared-state stage, Y_i = P_i + a_ii^I K_i^I and
K_i^I = h(L_i Y_i + r_i) give
(I - h a_ii^I L_i)Y_i = P_i + h a_ii^I r_i.
The native H1 example implements fixed homogeneous G(y)=Ly. General nonlinear
implicit G still requires its own nonlinear stage solver.

Setting W=0 does not identify RODAS with DOPRI. It yields the explicit
companion of the chosen RODAS coefficients; the recorded cubic coefficient
0.12305527569942785 differs from 1/6. Exact-J and independent-W order claims
remain distinct. Main, embedded, signed defect and dense outputs are distinct.

## Claim boundary and separate review

The research evaluator is autonomous and two-dimensional, with identity mass
and a declared linear homogeneous implicit partition. Nonautonomous and
nonidentity-mass native inputs are rejected. Time augmentation is derived and
checked by exact arithmetic; it is not a claimed general native implementation.
The three baseline graph variants do not yet constitute an arbitrary mixed-node
production integrator. H1 supplies the algebra and actual baseline maps for
later nodes. It does not establish a new arbitrary-W order theorem, a G0
speedup, or release qualification.

A separate read-only child reviewed actual H1 equations, implementation,
independent oracle and logs. It found no current H1 blocker. Its concrete
checks covered raw-U scaling, ARK residual sign, clock/mass scope, output
separation, coefficient rounding and off-axis witnesses. This was a separate
agent source review, not a separate human author or a fresh native run.
See SOURCE_REVIEW.md.

## Original stage contracts and reuse

The original RESULT.json retains all twenty stage contracts and exact evidence.
This supplemental record does not rewrite that historical result.

| Contract group | Evidence reused or executed now |
|---|---|
| R1–R3 | Current SSOT/node contract, source pins, primary-source identity, algebra scope |
| R4–R5 | Existing derivation and counterexample, reread and checked |
| R6–R7 | Separate source review and actual exact/oracle/limit replay |
| R8–R10 | Typed baseline conclusion and two unchanged public ports |
| C1–C5 | Existing coefficient imports, typed evaluator and native control implementation |
| C6–C8 | Current native/oracle/mutation/test replay; original Rust build and timing evidence reused |
| C9 | One separate source review, explicit scope and preserved verifier errors |
| C10 | New bounded replay record, normal branch publication, remote readback, backup and cleanup |

## Next executable frontier

At the current coordinator snapshot H0, H1 and T1 are terminal scoped-positive.
The executable frontier is **T2, P1, K1**. The original static wave immediately
after H1 was T1/P1/K1; T1 is now already completed.

- T2 consumes T1 commit 46bc0a79124d2f74de37118da254cb48cf047823.
  Assess stiff stability and order reduction. T1's selected extrapolation 4(3)
  tableau has 20 colored nodes and 10 shifted solves and an exact imaginary-axis
  counterexample to A-stability. This is an input to T2, not a new H1 finding.
- P1 consumes H1 commit cd5b293330b238322ab49acca40497a537f6d3e7.
  Develop partition geometry and noncommuting-operator witnesses.
- K1 consumes the same H1 commit. Develop shared resolvents and the physical
  stage-space/cache contract.

T2 has a six-hour cap; P1 and K1 each have five hours. Each has at most sixteen
math recipes and two native candidates. Use separate branches, worktrees and
targets; serialize timing windows. All three can touch imex_rosenbrock.rs, so
joining patches remains a coordinator operation. P1->P2 and K1->K2 must finish
before H2 consumes T2/P2/K2. No downstream node was executed here.

## Preservation

The original H1 bundle, both stored executable copies, H0 prerequisite bundle
and H1 manifest were checked again. The old H1 and T1 worktrees were already
absent. This supplemental branch is additional evidence and must not replace
the pinned H1/T1 source commits.

New delivery/restore and cleanup receipts are stored beside the supplemental
incremental bundle at:
    /home/cosmosapjw/vigilode-preserved/20261203-rdi-h1-recheck/

Restoration requires the exact H1 science commit and then the supplemental
incremental bundle. Existing RESTORE.md in the original H1 backup gives the
base -> H0 -> H1 chain. No old backup or unrelated branch was deleted.

## Sources

The source-specific mathematical detail remains in the original H1
UNIFIED_STAGE_ALGEBRA.md and LIMIT_MAP.json at cd5b2933. This request also
reopened the primary metadata for Sandu–Günther–Roberts, arXiv:2008.01612v2,
and Kennedy–Carpenter NASA/TM-2001-211038.

- https://arxiv.org/abs/2008.01612v2
- https://ntrs.nasa.gov/citations/20010075154
- https://github.com/cosmosapjw-quantum/vigilode/tree/cd5b293330b238322ab49acca40497a537f6d3e7/research/vigilode_rdi/H1
- https://github.com/cosmosapjw-quantum/vigilode/tree/46bc0a79124d2f74de37118da254cb48cf047823/research/vigilode_rdi/T1

## Reproduce this supplemental check

The recorder deliberately requires HEAD at the unchanged H1 science commit.
Create an isolated worktree at cd5b293330b238322ab49acca40497a537f6d3e7 and
copy this supplemental directory's reproduce.py into
research/vigilode_rdi/H1/RECHECK_20261203/reproduce.py there. Use the pinned
native binaries or rebuild them using the original H1 REPRODUCE.md first.
Set H1_BINARY_DIR only when their verified binaries are located elsewhere.
Run the recorder from that checkout. It creates its own output directory and
checks exact identities before execution; it does not modify the coordinator.
