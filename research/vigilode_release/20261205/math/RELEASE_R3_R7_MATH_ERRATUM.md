# Release R3–R7 mathematical erratum and conditional lemmas — final complementary review

## Authority and status

Review date: 2026-12-05, Asia/Seoul. Audited source head: `f02d91fdcac409914fcef4bf66651e83559d8b45`, branch `research/vigilode-coevolution-20261204-wave06`, repository `/home/cosmosapjw/worktrees/vigilode-coevolution-20261204`. This report is additive: it does not alter frozen W1–W6 records, original G0, production defaults, or release authority. Root owns integration and the release decision.

This is one complementary R2/R3/R6 review of mathematical claims and their native consumers. Existing native tests and historical benchmark results were inspected, not rerun. Two finite exact-rational checks were executed: the preserved resolvent witness and the Mathbox v2 C3 stage-sensitivity witness identified below. No new native build, benchmark, repository edit, commit, or push occurred in this review.

### Release consequence

Retain the experimental, opt-in scope of W6-C1/C2/C3. Before release documentation repeats either a universal C2 stiff-order preservation theorem or a general certified C3 nonlinear stage-error envelope, supersede those claims with the conditional statements below. These findings do not establish a failure of an accepted native trajectory. A full dense-solution envelope remains unresolved. Original G0 remains unpassed, as the frozen final report already records.

## R3: separate the claims

1. **C2 finite evidence:** `wave06/theory/run_w6_r5_r7_checks.py:264–391` evaluates one noncommuting 2×2 manufactured PR2 family at three step sizes, with `L=[[-1e5,50],[0,-2e5]]`, exact manufactured initial data, and four interior sample locations. The stored slopes and gains are numerical observations. They do not establish uniform order over operators with slow/null modes, arbitrary nonlinearities, or all interior times. This review did not rerun that script.
2. **C2 false sufficient condition:** `wave06/theory/R3_ASSUMPTION_SEPARATION.md:4` claims a full-space resolvent difference of order `s ||J_N|| / |s lambda|^2` and consequent stiff local order preservation from `||J_N||=O(1)<<||L||`. That condition alone is insufficient. The exact counterexample below disproves this resolvent implication, not the complete dense algorithm order.
3. **C3 finite evidence:** W5's `run_w5_r5_r7_checks.py:630–750` computes a nonlinear diffusion–reaction example, its Krylov work, endpoint difference, and positive `B_dual`. Its `passed` predicate checks `b_dual>0`, not endpoint-error enclosure by `B_dual`. Its finite result therefore is not a proof of the claimed general residual-transport certificate.
4. **C3 algebraic lift bound:** the two-solve perturbation formula can be proved conditionally for a fixed operator, fixed polynomial data, and valid residual/resolvent bounds. It is distinct from a certificate for the whole nonlinear stage calculation or for the exact ODE solution.
5. **Historical order separation:** C2 retains the recorded RL-02 classical order 3 and specialized pure-L/order-5 or PR witnesses; these scopes cannot be merged into a universal fifth-order method claim. The quintic polynomial degree does not establish fifth-order accuracy. The recorded nonstiff dense order 4 remains an original-G0 blocker.

## R4–R5: split-resolvent identity and corrected norm lemma

Let `s=h gamma>0`, `J=L+N`, `R_J=(I-sJ)^(-1)`, and `R_L=(I-sL)^(-1)`. Work in the same finite-dimensional Euclidean state norm. Matrices `L,J,N` have dimensions inverse time; `sJ` and both resolvents are dimensionless. The exact identity is

    R_J - R_L = s R_J N R_L.

It follows immediately by multiplying `R_J[(I-sL)-(I-sJ)]R_L`. No commutativity assumption is needed.

Suppose the Euclidean logarithmic norms obey `mu_2(L)<=-alpha_L` and `mu_2(J)<=-alpha_J`, where `1+s alpha_L>0` and `1+s alpha_J>0`. For either `A=L,J`, Cauchy–Schwarz and the symmetric-part bound give

    ||(I-sA)x|| ||x|| >= <x,(I-sA)x>
                         >= (1+s alpha_A)||x||^2.

Consequently

    ||(I-sA)^(-1)|| <= 1/(1+s alpha_A),
    ||R_J-R_L|| <= s ||N|| / [(1+s alpha_J)(1+s alpha_L)].

This is a direct derivation. An `O(s ||N||/(sM)^2)` full-space stiff estimate requires both coercivity scales to grow proportionally to `M` in the stated limit, or an equivalent uniform resolvent estimate. The much weaker `||N||<<||L||` is not sufficient. A claim restricted to a fast subspace additionally needs invariance/controlled coupling for both resolvents; projecting only `L` while allowing `N` to couple slow and fast modes does not supply that assumption. If `h` also varies, the order of limits and a uniform domain such as `sM>=z_min` must be stated. A bound containing `1/(h M^2)` alone does not establish a uniform fifth-order local truncation estimate as `h` tends to zero.

### Exact R6 counterexample

For `s=1/10`, `M>1/4`, set

    L_M = [[-M,0],[0,0]],  N = [[0,1],[0,-1]].

Here `||L_M||_2=M`, `||N||_2=sqrt(2)`, and `[L_M,N]!=0`. The symmetric part of `J=L_M+N` is `[[-M,1/2],[1/2,-1]]`, negative definite because its leading entry is negative and determinant is `M-1/4>0`. Thus the counterexample does not depend on an unstable full Jacobian.

Direct inversion yields

    R_J-R_L = [[0, s/((1+sM)(1+s))], [0,-s/(1+s)]].

The `(2,2)` entry remains `-1/11`, so the norm is at least `1/11` for all `M`. This contradicts an `O(M^-2)` full-space norm claim. The corrected lemma permits this behavior because `alpha_L=0`; a norm dominated by a stiff eigenvalue does not remove the slow mode.

### Native C2 impact

`crates/vigilode/src/evo_wave06.rs:14–18` declares C2 opt-in, uses `W_0` double solves and `interior_control="off"`. In `ComposedResidualQuinticWorkspace::integrate_sampled_into`, endpoint acceptance begins at line 1132 (`err<=1`); the lazy midpoint defect and two solves occur around lines 1133–1210, followed by finite-output and outward polynomial evaluation checks. The code does not evaluate the erroneous asymptotic resolvent bound or use it to guarantee acceptance. Therefore this is a **P1 release-theorem/claim defect**, not a demonstrated accepted-step correctness failure. The correct immediate remedy is an additive erratum and scope correction, not an unmotivated solver mutation.

## R4–R5: corrected nonlinear stage-transport majorant for C3

Use the native raw-U stage equation, with `s=h gamma` and frozen `W=I-sJ0`:

    W U_i = s f(t_i, y_n + sum_{j<i} a_ij U_j)
            + gamma sum_{j<i} C_ij U_j + h^2 gamma gamma_i f_t0.

This is the equation implemented by `assemble_stage_rhs` in `crates/vigilode/src/evo_wave06.rs:1791–1844`. Compare exact stage solves for this fixed numerical method with inexact solves using the same initial data, Jacobian, and explicit-time derivative. Let `r_i` be the signed linear residual contribution and `delta U_i` the stage difference. The mean-value Jacobian along the segment between the exact and perturbed stage states is

    Jbar_i = integral_0^1 D_y f(t_i, Y_i + theta delta Y_i) dtheta.

Whenever this segment remains in a differentiability domain,

    delta U_i = R r_i + sum_{j<i} [s R Jbar_i a_ij + gamma R C_ij] delta U_j.

Let valid bounds satisfy

    ||R|| <= kappa,
    ||R-I|| = ||s R J0|| <= chi,
    ||Jbar_i-J0|| <= m_i.

Then a sufficient nonnegative coupling majorant is

    T_ij = |a_ij| (chi + s kappa m_i) + kappa |gamma C_ij|,
    ||delta U_i|| <= kappa ||r_i|| + sum_{j<i} T_ij ||delta U_j||.

With only `||R||<=kappa`, use `chi<=kappa+1`. If `mu_2(J0)<=0`, resolvent firm nonexpansiveness gives `chi<=1`: writing `v=Rx`, one has `<v,x-v>=-s<v,J0v>>=0`, and hence `||x-v||^2<=||x||^2`. The assumption `||R||<=1` alone is not equivalent to dissipativity and does not imply this sharper bound.

For a readout `ell`, perform the finite backward recurrence

    q_j = |ell_j| + sum_{i>j} q_i T_ij,
    |readout perturbation| <= kappa sum_i q_i ||r_i||.

For separate endpoint/dense and embedded readouts, compute two `q` vectors and use their componentwise maximum in the nonnegative residual sum. The present allocator implements this recurrence once valid inputs are supplied: `crates/rodas5p-core/src/frg_imex_algebra.rs:515–605`. It is the transpose recurrence of a scalar majorant system, not in general the exact adjoint of the nonlinear numerical map.

### Missing assumptions in the current certificate

Current C3 construction at `evo_wave06.rs:1709–1736` uses `beta_ij=|a_ij|*a_kappa_scale+|gamma C_ij|` and omits `s m_i`. For `kappa=1`, it implicitly uses `chi<=1`; for `kappa>1` its factor corresponds to `chi<=kappa+1`. These are valid frozen-linear formulas under their respective assumptions, but neither the stage Jacobian variation nor nonlinear finite perturbations are bounded by the stated `resolvent_kappa` alone. The native code actively uses `B_dual` to allocate/fallback stage solves (`evo_wave06.rs:1995–2069`). An inflated or insufficient certificate can still be useful as a heuristic; its mathematical status must match its inputs.

An elementary discriminating witness is the smooth scalar dissipative nonautonomous equation `f(t,y)=-K t y`, started at `t0=0`. Frozen `J0=0` gives `R=I`, `kappa=1`. Yet for stage 1,

    d U_1 / d U_0 = -h^2 gamma K c_1 a_10 + gamma C_10,

which grows without bound with `K`, whereas current `beta_10=|a_10|+|gamma C_10|` is fixed. From the pinned coefficient fixture, `a_10=3`, `c_1=0.6358126895828704`, and `gamma=0.21193756319429014`. This directly disproves sufficiency of the frozen-J hypothesis for the stagewise majorant. It has been derived and checked against the stage equation. The bounded exact-rational residual-injection calculation below now verifies the failure at a finite parameter choice and verifies the corrected majorant for that same calculation. **No native run, actual GMRES residual generation, or accepted-trajectory failure is asserted.**

The minimal immediate release remedy is to describe current `B_dual` as a frozen-linear/model-conditional diagnostic unless an explicit admissible problem class guarantees the missing bounds. A later implementation can accept a certified `m_i`/Lipschitz envelope and recompute conservative sensitivities. For a fully rigorous floating-point certificate, beta/readout inputs and residual norms must themselves be outward bounds; outward arithmetic applied after unbounded model errors does not establish a certificate.

## Conditional C3 double-solve lift lemma

Keep the quartic polynomial, its midpoint defect, and `R` fixed. For exact versus inexact solves, write `delta E1=R r1` and `delta E2=R^2 r1+R r2`, up to a consistent residual sign convention. With `A(theta)=2 gamma Q_stiff(theta)` and `B(theta)=B5(theta)`, the correction is `A(E1-E2)-B E2`. If valid bounds are `|A|<=cQ`, `|B|<=cB`, and `||R||<=kappa`, then

    ||delta lift|| <= [cQ kappa + (cQ+cB) kappa^2] ||r1||
                      + (cQ+cB) kappa ||r2||.

This supports the algebraic structure of `outward_krylov_lift_majorant` and the frozen R7 calculation. It only covers the two added solve residuals for fixed input data. It does not cover previous-stage errors, split-J mismatch, truncation error, reference-proxy error, or accumulated integration error. Bounds for polynomial evaluation widths likewise concern the represented polynomial; they must not be advertised as enclosures of the exact ODE solution without the missing analysis.

## R7 bounded evidence and stop decision

Executed command, frozen beforehand in `CONTRACT.md`:

    python3 /workspace/scratch/bf62c9d24eb3/release_math_review/resolvent_witness.py

Result: exit 0, exact Fraction checks for `M=100,10000,1000000`; both inverse identities and resolvent identity hold; commutator is nonzero; full-J symmetric part is negative definite; `delta R_22=-1/11` for all cases. This exact-rational witness is sufficient to reject the stated general resolvent implication. It is not evidence against every restricted C2 dense-order claim.

Files: `CONTRACT.md`, `resolvent_witness.py`, `resolvent_witness.json`. Script SHA-256: `79b8f58006fab71bf7e3083d5cc267bb817c145395d43d8e1bebbffb3d545718`. Contract SHA-256: `f60720bda69d23912fa55d494f0216ad8068ceb0df54e1d1c95440197596cf85`.

### Mathbox v2 finite C3 residual-transport witness

Frozen contract: `c3_stage_sensitivity_contract.json`. Executable: `c3_stage_sensitivity_witness.py`. Full coefficient input: `rodas5p_coefficients_snapshot.json`, byte-identical SHA-256 `211255f6125b648c6955833c3da537d9c031ec78168b2918563c29fa88c8bce6` to the inspected source fixture. All `gamma,A,C,c,b_code,H` values are present; each decimal is parsed to binary64 and then represented exactly as a rational for all subsequent assertions. `h=1/10`, `K=10000`, `r0=10^-12`, all other residuals zero. The time-derivative terms in the fixed raw-U map are held equal and cancel from its perturbation equation.

Executed using Mathbox 4.0.0 bounded `run_experiment.py`, Python 3.12.16. The command was preserved before execution in `C3_RUN_COMMAND.md`. Caps: 30 s wall, 10 s CPU, 256 MiB address space, one core, one conventional library thread, 1 MiB logs. Actual recorded runtime: 0.065776 s. Manifest schema 2 has status `completed`, exit 0, unchanged before/after hashes, and all declared results present. `validate_manifest.py --root ...` returned exit 0 and a valid evidence record. The manifest records the new scratch directory as Git commit unavailable/dirty; this describes scratch, not the clean audited remote worktree, whose source HEAD is explicitly pinned in the contract and result.

Finite results (numbers below are display approximations; the evidence file retains exact fractions):

| Quantity | Value | Interpretation |
|---|---:|---|
| Stage-1 exact sensitivity | -43.42577762346035 | From the actual raw-U perturbation equation |
| Old frozen `beta_10` | 6.0 | Too small by a factor about 7.23763 |
| Corrected `T_10` | 46.42577762346035 | Encloses the absolute sensitivity |
| Exact endpoint perturbation magnitude | 1.47304411147701e-4 | Fixed numerical-map error due to declared residual |
| Exact embedded `U7` perturbation magnitude | 1.540216946602987e-4 | Same residual injection |
| Old `B_dual` | 3.2388978598575506e-7 | Fails to enclose either above readout |
| Corrected `B_dual` | 1.664228155090954e-3 | Encloses all specified readouts |

All eight stage perturbations are enclosed by the corrected forward majorant. The program also verifies exactly that (i) the computed perturbations reconstruct the injected signed residual, (ii) each corrected coupling bounds the exact coefficient, and (iii) forward propagation and backward transpose evaluation give identical readout bounds. These checks use the complete finite stage iterator, with no random sampling or case filtering. The result is a counterexample to the general frozen-beta certificate under the stated input class, plus finite verification of the corrected certificate for this case. It remains distinct from an actual native adaptive acceptance failure.

Evidence: `computations/c3-stage-sensitivity-001/evidence.json`; manifest: `computations/c3-stage-sensitivity-001/manifest.json`; raw stdout and stderr are preserved beside them. Script SHA-256 `669116641d86210a535e0b4634179e1607ccc4deeca37ba785f658d72f941fe2`; result SHA-256 `77eeaf7ef7fb674af21a6d011460b4b248bd1c5a9bfc34c4d4097ff0dbb6c463`.

No broader native campaign is necessary to establish this erratum. Any later solver-level order or acceptance experiment is a separate contract with its own exact source, fixed input, tolerances, and claim boundary. Scope closure for this review: **P1 C2 theorem defect proven; P1 C3 general certificate false on the stated class by direct stage sensitivity derivation and a finite exact-rational witness; conditional resolvent and double-solve lemmas derived; complete dense-envelope guarantee unresolved; actual accepted native failure not established**.
