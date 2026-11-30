# Theory record: unified-combination referee run, 2026-12-01

Source: `research/v0.3-frg-plan-20261130` at `f16a45f7`. Branch of this run:
`research/unified-combination-referee-20261201`. Ten stages in the order of the research harness
(contract, evidence, claim audit, hypothesis space, adversarial review, validation, verification design,
decision gate, formalization, closeout). Every numerical statement names its file under `results/`.

Status words used below. **Proved**: a derivation in this file, checked numerically by a script that is
named. **Measured**: a count or a time produced by a native executable of this repository on this host.
**Emulated**: produced by the Python laboratory `scripts/rowlab.py`; a prediction, never evidence about
the library. **Inferred**: a conclusion drawn from measured numbers by arithmetic that is shown.
**Cited**: taken from a source that is linked. Wall times on this host carry no authority (repository
rule); they are diagnostics.

The decisions of section 8 were written by the producer of the candidates. The harness asks for a
reviewer who did not produce them. No such review was run in this session, so every decision is
provisional and none of them promotes anything to a default.

---

## 1. Contract

**Question.** Starting from the motivation of the project (RODAS5P takes fewer steps than BDF on stiff
problems and still loses in time, because each step pays eight sequential stage solves, one Jacobian and
one factorization), which of the mathematical devices that the repository already contains, alone or in
combination, gives a measurable advantage over the protected method and over other solver families,
and how should the surviving devices be reached through one front end.

**Sub-questions.**

1. Q1. Can the factorization of a previous step serve the exact RODAS5P stage equations of the current
   step, whatever the two step sizes are? (The lagged-LU node B1 failed its gate; ledger L-0141.)
2. Q2. If the count of factorizations falls, does the cost fall? Under which ratio of kernel costs?
3. Q3. Do the frozen W5 tables of VR3 keep the step count of RODAS5P when the Jacobian is frozen?
4. Q4. Which stage linear algebra is missing for non-separable problems in two and three dimensions?
5. Q5. Which entry points are not reachable through the method registry, and can they be made
   reachable without changing a default?

**Scope.** Identity mass, index-0 problems, double precision, one thread unless a count says otherwise.
DAE routes, adjoints and the FRG observation layer are audited (`REPORT_KO.md`) and not extended.

**Evidence standard.** Counts from native executables decide a gate. A gate that this run evaluates is
fixed in `PREREGISTRATION.md` and committed before the executable is run with the candidate. Emulations
may open or close a hypothesis for planning; they never decide a gate. Timing is reported with the
kernel counts that explain it.

**Completion bar.** Each sub-question ends in one of: proved or measured answer; refuted with numbers;
open, with the smallest test that would decide it and its kill criterion in `NEXT_PLAN.json`.

**Not allowed.** Changing a constant after seeing a gate result; reporting an emulation as a library
result; changing a default route, the ledger, the frozen v0.3 graph or the root `SSOT` files.

---

## 2. Evidence

### 2.1 Literature (cited)

| # | Source | What it establishes for this run |
|---|---|---|
| S1 | G. Steinebach, *Construction of Rosenbrock-Wanner method Rodas5P and numerical benchmarks within the Julia Differential Equations package*, BIT 63:27 (2023), <https://link.springer.com/article/10.1007/s10543-023-00967-x> | Origin of the tableau. States that a Rosenbrock-Wanner method needs the Jacobian in every step, and that W methods do not. |
| S2 | G. Steinebach, *Rodas6P and Tsit5DA*, arXiv:2511.21252, <https://arxiv.org/abs/2511.21252> | A sixth-order member exists in OrdinaryDiffEqRosenbrock; high-order W methods need many more order conditions (a third-order W method for DAEs with seven stages is quoted). |
| S3 | J. G. Verwer, S. Scholz, *Rosenbrock methods and time-lagged Jacobian matrices*, CWI report NW 82/80 (1980), <https://ir.cwi.nl/pub/8986/8986D.pdf>; Verwer, Scholz, Blom, Louter-Nool, NW 125/82, <https://ir.cwi.nl/pub/8943/8943D.pdf> | Time-lagged Jacobians in Rosenbrock methods are a 1980 subject, treated by order conditions. The cost motive is the one of this project. |
| S4 | SUNDIALS documentation, ARKODE linear solver interface, <https://sundials.readthedocs.io/en/latest/sunlinsol/SUNLinSol_package_links.html>; CVODE mathematics, <https://sundials.readthedocs.io/en/latest/cvode/Mathematics_link.html>; IDAS mathematics | A solve with a matrix built for an older `gamma` is scaled by `2/(1 + gamma/gamma_old)`, chosen to minimize the spectral radius of the error matrix for spectra spread over the left half-plane. The matrix is rebuilt when the ratio leaves a band (30 percent in CVODE, 3/5 to 5/3 in IDA) or after 20 steps. |
| S5 | SciML/OrdinaryDiffEq.jl pull request 3075, *Add Jacobian reuse for Rosenbrock-W methods*, <https://github.com/SciML/OrdinaryDiffEq.jl/pull/3075> | Jacobian reuse (CVODE-like rules) was added for W methods; strict Rosenbrock methods keep one Jacobian per step. |
| S6 | P. J. van der Houwen, J. J. B. de Swart, *Triangularly implicit iteration methods for ODE-IVP solvers*, SIAM J. Sci. Comput. 18 (1997) 41-55, <https://ir.cwi.nl/pub/2191>; *Parallel linear system solvers for Runge-Kutta methods*, <https://ir.cwi.nl/pub/1349/1349D.pdf>; J. J. B. de Swart, *A simple ODE solver based on 2-stage Radau IIA*, <https://ir.cwi.nl/pub/122/0122D.pdf>; L. Brugnano, C. Magherini et al., *Efficient implementation of Radau collocation methods*, arXiv:1302.1037 | Implicit Runge-Kutta stage systems solved with real factorizations only, by an inner iteration whose contraction is analysed over the left half-plane. |
| S7 | B. A. Schmitt, R. Weiner, *Parallel two-step W-methods with peer variables*, SIAM J. Numer. Anal. 42 (2004) 265-282; H. Podhaisky, R. Weiner, B. A. Schmitt, *Rosenbrock-type 'Peer' two-step methods*, Appl. Numer. Math. 53 (2005) 409-420; J. Lang, *Rosenbrock-Wanner Methods: Construction and Mission*, arXiv:2002.12028 | Stages that can be computed in parallel exist in the peer class; one-step Rosenbrock methods suffer order reduction on very stiff problems. |
| S8 | S. Bellavia, V. De Simone, D. di Serafino, B. Morini, *Efficient preconditioner updates for shifted linear systems*, SIAM J. Sci. Comput. (2011), <https://optimization-online.org/2010/07/2684/>; A. Carr, E. de Sturler, S. Gugercin, *Preconditioning parametrized linear systems*, SIAM J. Sci. Comput. (2021), doi:10.1137/20M1331123 | Approximate updates of a preconditioner along a sequence of shifted matrices. |
| S9 | P. Tranquilli, A. Sandu et al., *Linearly implicit Runge-Kutta-W methods*, arXiv:1611.07013 | The order theory of Rosenbrock-W methods does not cover an approximation that varies between stages. |

### 2.2 Repository evidence

- Ledger: 262 rows, 170 PASS, 70 FAIL, 15 INCONCLUSIVE, 7 INVALID (`NEGATIVE_INDEX.json` lists the 92
  rows that are not PASS). Rows used here: L-0141 (lagged LU with a staleness rule fails on HIRES),
  L-0316 (speculative Jacobian), L-0315 (shared Krylov basis), L-0331 (parallel finite-difference
  Jacobian), L-0089 (lane batch), L-0046 to L-0058 (GCRO-DR), L-0319 and L-0326 (level tableaux).
- Inventory (`results/MODULE_INVENTORY.json`, static, name level): 361 modules, 266,708 lines; 184
  reached from the facade, 138 reached only inside their library crate, 39 isolated.
- In-repository precedents of a shift change without a new factorization:
  `rodas5p-core/src/shared_shift_jet.rs` (a jet around a shared center, rate `|gamma - gamma0|/gamma0`),
  `rodas5p-core/src/shared_shift_policy.rs` (comparison of shifted-family solvers, isolated),
  `rodas5p-core/src/invariant_module.rs` (a spectral chart for shifted solves, isolated),
  `rodas5p-integrators/src/stage_target_policy.rs` (`StageBoundCalculus::DissipativeCayley`, a stage
  error bound). None of them is used by the lagged driver.
- `rodas5p-core/src/sparse_direct.rs` wraps faer's sparse LU and is used by tests only;
  `rodas5p-integrators/src/stage_clients/sparse_lu.rs` was one line: "Reserved".

### 2.3 Measurements and emulations of this run

| Id | File under `results/` | Kind | Content |
|---|---|---|---|
| E1 | `E1_RESULTS.json` | check of a proof | 240 matrix cases for theorem T1 |
| UC-C2 | `UC_C2_NATIVE.jsonl` | measured, preregistered | Cayley relaxation of the lagged driver |
| UC-C3 | `UC_C3_NATIVE.jsonl` | measured, preregistered | transported preconditioner |
| UC-N3-local | `UC_N3_LOCAL_n300.jsonl`, `UC_N3_LOCAL_n600.jsonl` | measured, preregistered | full Jacobian, wall time |
| K1 | `UC_K1_KERNEL_RATES.jsonl` | measured | rates of elimination, solve and product |
| K2 | `UC_K2_SPARSE_RATES_2D.jsonl`, `UC_K2_SPARSE_RATES_3D.jsonl` | measured | sparse LU against its solve |
| K2b | `UC_K2_SPARSE_RATES_SMALL.jsonl`, `UC_K2B_LU_PATHS_2D.jsonl`, `UC_K2B_LU_PATHS_3D.jsonl`, `UC_REGIME_THRESHOLDS.json` | measured; the last file is a model evaluated on measured ratios | the two numeric paths of the sparse LU, the library's selection between them, and what the regime inequality gives on each (Addendum A) |
| UC-C6 | `UC_C6_SPARSE_PATHS.jsonl`, `UC_C6_SUMMARY.json` | measured | the sparse client on the library's selection and on the supernodal path (Addendum A) |
| UC-C5 | `UC_C5_ROUTES_2D.jsonl`, `UC_C5_ROUTES_3D.jsonl` | measured | stage linear algebra routes on a grid |
| E3 | `E3_RESULTS.json`, `E3_SUMMARY.json` | emulated | factor-reuse policies, eight problems, matched error |
| E4 | `E4_HELD_STEP.json` | emulated | W5 tables, frozen Jacobian, held step |
| E5 | `E5_DRIFT_RANK.json` | emulated | norm and rank of what a stale factor misses |
| E6 | `E6_REFRESH_POLICY.json` | emulated | refresh rules that count solves |
| E7 | `E7_STALE_SCALED_W.json` | emulated | W-method with a stale-step factor and no transport |

---

## 3. Claim audit

| # | Claim found in the repository or made in this run | Verdict | Basis |
|---|---|---|---|
| A1 | "RODAS5P needs fewer steps than BDF on stiff problems." | Supported at matched end-point error on the emulated set: 4.8 times fewer than BDF on Robertson and 3.3 times on HIRES at error 1e-6 (E3). Emulated, SciPy's BDF. These two numbers are ratios at an error ceiling; interpolated in the error they are 5.7 and 2.9 (Addendum B). | `E3_SUMMARY.json`, `MATCHED_ERROR_SUMMARY.json` |
| A2 | "The eight sequential stages are what makes it slow." | Not supported as stated. At matched error RODAS5P and BDF need about the same number of factorizations (102 against 92 on Robertson, 208 against 147 on HIRES at 1e-6) and RODAS5P needs 6 to 10 times more Jacobians. Interpolated in the error (Addendum B): 83 against 90 and 175 against 117 factorizations; 8.1 and 5.1 times more Jacobians. On the direct routes the eight solves cost less than the factorization from a few hundred unknowns upward (K1, UC-N3-local). | E3 |
| A3 | B1's gate "at most 0.4 factorizations per accepted step" measures the benefit of lagging. | Refuted as a cost statement. The arms that pass the gate are 2.2 to 2.8 times slower in wall time on a full matrix of order 600 and 8 to 14 times slower on the gate cases; every lagged arm is at least 1.7 times slower on every measured case. | UC-C3, UC-N3-local |
| A4 | "A factorization costs about `n/3` solves, so lagging pays for dense `n` above a few hundred." (made in this run before measuring) | Refuted on this host. The ratio of times is 34 at `n = 600` where the operation count gives 200: elimination is blocked, a solve streams the whole factor. | UC-N3-local, K1 |
| A5 | "Sparse direct factorization in three dimensions is the regime where reuse pays." (made in this run before measuring) | Not supported up to 32^3 on this host: the ratio is 47 to 49, against a break-even of 53 to 96. | K2 |
| A6 | "The W5 tables of VR3 remove the need for a fresh Jacobian." | Supported for the order (5 with an arbitrary matrix, emulated). Not supported for efficiency on stiff nonlinear problems: with an exact Jacobian the RADAU table needs 2.8 times the steps of RODAS5P on HIRES and 6 times on Robertson at error 1e-6 (E3). Interpolated in the error (Addendum B): 1.8 and 4.2 at 1e-6, 4.4 and 23 at 1e-8; the growth with the accuracy is the mark of the lost order. | E3, E4 |
| A7 | "The matrix-free route is the route for problems on grids." | Refuted for a non-separable problem in two dimensions: the sparse direct route added in this run is 3 times faster than the best matrix-free policy at 2304 unknowns and the shipped policy rejects steps at 9216. | UC-C5 |
| A8 | The step-ratio scaling of T1 is new. | Refuted: it is the scaling of DASSL, VODE, CVODE and ARKODE (S4). What T1 adds is in section 6.4. | S4 |
| A10 | "No measured configuration reaches a threshold of the regime inequality" (section 9.1 as first committed), and the verdict on A5 above. | Wrong as stated. With the counts of rtol 1e-8 the Cayley arm's threshold is 38 to 46 (177 with Robertson's counts), not 53. The sparse ratio is 38 to 88 in 2D between 576 and 6400 unknowns on the library's selection of the LU path, and 36 to 55 in 3D from 20^3. The model puts the Cayley arm at 0.64 to 1.41 on the first band and at 0.81 to 1.64 in 3D. Neither changes a decision: on the first band the supernodal path costs 0.30 to 0.74 of the library's selection (measured), and in 3D the matrix-free policy P2 costs 0.18 to 0.65 of the sparse route (measured). | K2b, UC-C6, `UC_REGIME_THRESHOLDS.json`, Addendum A |
| A9 | "The sparse direct client is the fastest route on grids in two and three dimensions." (written in a draft of this run before the 3D runs finished) | Half refuted. True in 2D at every size measured. In 3D the matrix-free policy P2 is 1.5 to 5.5 times faster from 12^3 to 24^3. | UC-C5 |

---

## 4. Hypothesis space

Each family has a mechanism, a prediction, a discriminator and the observation that would end it.

| Id | Hypothesis | Mechanism | Discriminating test | Fatal observation |
|---|---|---|---|---|
| H1 | Relaxed stale factor: the stage equations of step `h` can be iterated with the factor of step `h_p` at a rate that does not depend on the stiffness. | Theorem T1. | UC-C2 on B1's gate. | The rate degrades with stiffness, or the gate still fails. |
| H2 | Transported factor: a short series in the stored factor reproduces the solve at the new step. | Series of T1, truncation bound `kappa^(m+1)`. | UC-C3 on B1's gate. | Refreshes stay above 0.4 per accepted step. |
| H3 | A lower factorization count is a lower cost when one factorization costs at least 100 solves. | Section 6.6. | UC-N3-local, K1, K2. | No kernel configuration on the host reaches the ratio. |
| H4 | W5 tables with a frozen Jacobian keep the step count of RODAS5P. | Order 5 for any matrix. | E3, E4. | Step ratio above 1.5 at matched error on stiff nonlinear problems. |
| H5 | A W-method needs no transport: a stale-step factor is an exact W-stage solve for the scaled matrix. | Section 6.7. | E7. | Step ratio above 1.5 on the parabolic problem, or instability. |
| H6 | What a stale factor misses is of low rank, so one Krylov space shared by the eight stages removes it. | Drift of the Jacobian between two states. | E5. | The deviation has full rank above the stage tolerance. |
| H7 | A refresh rule that counts solves finds an optimum between "every step" and B1's rule. | Trade of factorizations against iterations. | E6 with the measured kernel ratios. | The predicted cost ratio stays at or above 1 for every rule. |
| H8 | A sparse direct stage client is the missing route for non-separable grids. | Coloured JVP assembly, sparse LU with one symbolic analysis. | UC-C5. | Slower than the banded or the matrix-free route at every size. |
| H9 | With explicit inverses on a GPU the ratio of factorization to product is in the thousands, so H1 and H2 pay there. | Products are parallel, triangular solves are not. | A node on the owner's hardware. | Not tested here. |
| H10 | One front end can reach every stage linear algebra without changing a default. | Method parameters carried by the route plan. | Contract tests against the direct entry points. | A default changes a bit, or a refusal enters user code. |

---

## 5. Adversarial review (by the producer; not independent)

- **H1, H2: is the gate a fair target?** No. B1's gate counts factorizations and nothing else. Passing
  it says that fewer factorizations were needed, not that less work was done. The run reports the gate
  result because B1 was closed on it, and reports the cost separately (H3).
- **H1, H2: is the rate claim stronger than the proof?** The proof needs a dissipative Jacobian in some
  inner product. Robertson and OREGO are not dissipative at every state; E5 shows deviations with norm
  far above 1 there, and the driver refreshes. The claim is restricted accordingly in section 6.
- **H2: the transport multiplies the stored-factor solves.** Yes, by `m + 1`. This is why H2 loses to H1
  in every cost model of E6 unless a product by the Jacobian is much more expensive than a solve.
- **H3: was the kernel ratio measured on the kernels the driver uses?** UC-N3-local times the drivers
  themselves. K1 times reference kernels written for the diagnostic; its elimination is slower than the
  library's (faer), so K1 is used only for the relative cost of the two forms of a row sum.
- **H3: one host, two cores, no BLAS threads.** A threaded elimination widens the gap in the same
  direction (a triangular solve parallelizes worse). The refutation is stated for this host; the plan
  keeps one owner-host node open.
- **H4: is the comparison fair to W methods?** The emulation gives the W tables an exact Jacobian in the
  arm `fresh`; they still need more steps on the stiff nonlinear problems. The frozen arms are compared
  at matched end-point error, cheapest run under each ceiling, no interpolation.
- **H8: is the reference independent?** The contract test compares the sparse client with the dense
  driver (another elimination, the same Jacobian by `n` products). The large runs use the sparse client
  at a tight tolerance as reference; the four arms take the same steps and report the same error to
  three digits at the sizes where all of them finish, which is the cross-check.
- **Novelty.** Nothing in T1 is new mathematics. The scaling is in production codes since the 1980s
  (S4), the contraction of a Cayley transform is the factor of an alternating-direction iteration, and
  real-factor iterations for complex stage systems have their own literature (S6). The run claims a
  statement that fits Rosenbrock stage equations (which have no Newton iteration to absorb a stale
  step), its a priori bound, and the measured answer to whether it pays.

---

## 6. Validation: statements and proofs

Notation: `J` real `n x n`, `z = 1/(h gamma) > 0` the shift of the current attempt, `z_p = 1/(h_p gamma)`
the shift of the stored factor, `W(z) = z I - J`, `P = W(z_p)`.

### 6.1 Theorem T1 (transport identity)

Let `omega = 2 z_p / (z + z_p)`, `kappa = (z - z_p) / (z + z_p)` and
`C = (z_p I - J)^{-1} (z_p I + J) = 2 z_p P^{-1} - I`. Then

    I - omega P^{-1} W(z) = -kappa C.

*Proof.* `W(z) = P + (z - z_p) I`, hence `P^{-1} W(z) = I + (z - z_p) P^{-1}` and
`I - omega P^{-1} W(z) = (1 - omega) I - omega (z - z_p) P^{-1}`. Since `1 - omega = kappa` and
`omega (z - z_p) = 2 z_p kappa`, the right side is `kappa (I - 2 z_p P^{-1}) = -kappa C`. ∎

In step sizes: `omega = 2h / (h + h_p)` and `kappa = (h_p - h) / (h_p + h)`; `gamma` cancels.

### 6.2 Contraction

If `Re <J x, x> <= 0` for every `x` in some inner product, then `||C|| <= 1` in its norm, so

    || I - omega P^{-1} W(z) || <= |kappa| = |h - h_p| / (h + h_p) < 1

for every pair of positive steps and every such `J`, however stiff.

*Proof.* `||(z_p I + J) x||^2 - ||(z_p I - J) x||^2 = 4 z_p Re <J x, x> <= 0`. The two factors of `C`
commute, so `C y = (z_p I + J) x` with `y = (z_p I - J) x`, and `||C y|| <= ||y||`. ∎

Without the relaxation, `I - P^{-1} W(z) = -(z - z_p) P^{-1}`, whose norm reaches `|h_p/h - 1|` on the
components with `|lambda| << z_p`: about twice the relaxed value for a small change of step, and at
least 1 as soon as the step is halved. Measured on HIRES at rtol 1e-6: 126 of the 134 refreshes of the
registered arm are spent because a stage needs a seventh iteration; the relaxation removes 27 of
them and two transport terms 66 (`results/UC_C3_NATIVE.jsonl`).

### 6.3 Series and truncation

`W(z)^{-1} = omega (I + kappa C)^{-1} P^{-1} = omega sum_{k >= 0} (-kappa C)^k P^{-1}`.
With `x = W(z)^{-1} b` and `x_m` the sum up to `k = m`,

    x - x_m = (-kappa C)^{m+1} x,        || x - x_m || <= |kappa|^{m+1} || x ||.

*Proof.* `(I + kappa C) x = omega P^{-1} b`, so `x_m = sum_{k<=m} (-kappa C)^k (I + kappa C) x`, which
telescopes to `(I - (-kappa C)^{m+1}) x`. ∎

Each term costs one application of the stored factor and no product by a Jacobian
(`C v = 2 z_p P^{-1} v - v`). The kernel is `rodas5p_core::resolvent_transport::CayleyTransport`.

### 6.4 What is known and what is added

`omega` minimizes `max |1 - omega mu|` over the interval between `1` and `z/z_p`, which is where
`(z - lambda)/(z_p - lambda)` lies for `lambda <= 0`. This is the scaling `2/(1 + gamma/gamma_old)` of S4,
derived there for a spectrum on the negative real axis. T1 gives the same constant as an operator
identity, so (a) the bound holds in norm for any dissipative `J`, normal or not; (b) the remainder is an
explicit power of a contraction, which turns the scaling into a solver with a stated accuracy and no
dead band on the step ratio; (c) it extends to a complex target shift (6.5). For multistep codes the
Newton iteration absorbs what the scaling leaves. A Rosenbrock stage has no such iteration, which is why
existing Rosenbrock codes factor at every step (S1, S5).

### 6.5 Complex target shift from a real factor

For `z` complex with `Re z > 0` and real `z_p > 0` the identity of 6.1 holds verbatim with complex
`omega` and `kappa`, and `|kappa| < 1`. The minimum over `z_p` is at `z_p = |z|`, where
`|kappa| = tan(|arg z| / 2)`. For the complex pair of Radau IIA(3), `2.6811 +- 3.0504 i` in units of
`1/h`, this is 0.4525. Iterations of this kind for implicit Runge-Kutta stage systems are established
(S6); the run claims nothing new here and did not build it.

### 6.6 Jacobian drift and the cost inequality

If the stored factor belongs to `J_P` and the stage matrix to `J = J_P + dJ`,

    I - omega P^{-1} W(z) = -kappa C_P + omega P^{-1} dJ,   norm <= |kappa| + omega || P^{-1} dJ ||.

The first term is removed by transport (to `kappa^{m+1}`); the second is not, and needs an iteration with
products by the current Jacobian.

Cost per attempt, with `F` one factorization, `S` one stored-factor solve, `M` one product by the
Jacobian: the protected method spends `F + 8 S`. A device that spends `phi F + s S + m M` is cheaper when

    F / S > (s - 8 + m M/S) / (1 - phi).

The Jacobian evaluation and the right-hand sides are the same on both sides for the lagged driver.

### 6.7 W-methods need no transport

A W-method keeps its order for any matrix `T` in `z I - T`. The stored factor of `z_p I - T` is `1/c`
times the factor of `z I - c T`, `c = z / z_p = h_p / h`. One stored solve scaled by `z_p / z` is
therefore an exact stage solve of the W-method with the matrix `c T`. No factorization and no additional
solve is needed when the step changes; what changes is the matrix, by the factor `c`. The same argument
shows why a truncated transport inside RODAS5P is not harmless: RODAS5P has W-order 2 (measured with
`T = 0` and with a random `T` in `scripts/rowlab.py`), so any fixed linear replacement of the stage
solve is a W-step with a perturbed matrix and loses order unless the perturbation is small.

### 6.8 Numerical check of 6.1 to 6.6

`scripts/e1_cayley_transport.py`, 240 cases (symmetric, skew plus damping, strongly nonnormal,
advection-diffusion; `n` 6 and 40; three stored shifts; step ratios 0.05 to 20), `E1_RESULTS.json`:
the rational identity holds symbolically; the largest ratio of the relaxed norm to `|kappa|` is
1.00000006; the largest norm of `C` is 1 + 5e-13; the unrelaxed norm exceeds 1 in 35 cases and the
relaxed one in none; the transport error divided by `kappa^{m+1}` is at most 1.0000013; the optimal
`omega` found by search equals the formula; the complex-shift and the drift bounds hold in every case.
The kernel has eight contract tests (`rodas5p-core/tests/resolvent_transport_contracts.rs`); a mutation
that swaps the two shifts in `omega` makes four of them fail.

---

## 7. Verification design and results

Each test was chosen as the smallest one that could end its hypothesis. Preregistered tests are marked
P; their protocol is in `PREREGISTRATION.md`.

| Test | Hypothesis | Pass | Kill | Result |
|---|---|---|---|---|
| UC-C2 (P) | H1 | B1's three criteria on HIRES and Brusselator n = 100 at rtol 1e-6 | any criterion fails | **Fails criterion 1**: 0.525 and 0.561 factorizations per accepted step (registered arm 0.654 and 0.854). Removes the registered arm's error-ratio failure on HIRES (1.59 to 1.13). |
| UC-C3 (P) | H2 | the same gate, two transport terms | any criterion fails | **Passes**: 0.300 and 0.193; step ratios 0.995 and 1.012; error ratios 0.96 and 0.93. One term: 0.325 and 0.232. At rtol 1e-8: 0.108 and 0.085. |
| UC-N3-local (P) | H3 | a counting arm below 0.9 of the protected driver's wall time at n = 600, both tolerances | no arm below 1.0 at either tolerance | **Refuted**: 1.71 to 2.81 at rtol 1e-6, 1.83 to 2.62 at 1e-8, with 0.04 to 0.10 factorizations per accepted step for two terms. |
| K1 | H3 | n/a | n/a | Time ratio of elimination to solve 20, 39, 85, 198 at n = 100, 300, 600, 1200 for the reference kernels (operation count: 33, 100, 200, 400). Eight partial sums: solve and product 1.5 to 1.8 times faster at n = 300 to 1200 and 1.15 to 1.26 times at n = 100. The library's elimination (faer) is faster again: 34 at n = 600 inside the driver. |
| K2 | H3 | n/a | n/a | Sparse LU against its solve: 16 to 20 on 2D grids of 10^4 to 9 x 10^4 unknowns, 24, 32, 49, 47 on 3D grids of 12^3 to 32^3. A product costs 1 to 13 percent of a solve. **Correction:** the 2D file also holds 69 at 2500 unknowns; this row left it out. See K2b. |
| K2b | H3 | n/a | n/a | faer takes its simplicial path up to 6400 unknowns in 2D and at 512 in 3D, its supernodal path from 9216 and from 1000. Ratio on the library's selection: 38 to 88 (2D, 576 to 6400), 77 to 91 (3D, 512). Ratio on the supernodal path: 12 to 21 (2D, 576 to 90000), 21 to 55 (3D, 512 to 13824). One factorization and eight solves cost 1.5 to 2.9 times more on the simplicial path at the sizes where the library selects it. |
| UC-C6 | n/a | n/a | n/a | Sparse client on the supernodal path against the library's selection, end to end, two runs: 1.35 to 1.49 times faster at 576 unknowns, 2.10 to 2.16 at 2304, 2.27 to 2.92 at 4096, 2.45 to 3.30 at 6400 (2D); 2.37 to 5.19 at 512 (3D). Same steps, counters and end-point error. Where the library already selects the supernodal path the arms differ by 0.81 to 1.15. |
| E3 | H1, H4 | n/a | n/a | Emulated counters of 15 arms on 8 problems at matched error; see section 3. |
| E4 | H4 | at most 0.25 factorizations and 18 solves per step, step ratio at most 1.5 on parabolic and dense problems | step ratio above 1.5 | Holds on the Brusselator at the error ceilings 1e-6 and 1e-8 (0.06 to 0.23 factorizations per step; step ratio 0.56 to 1.24); at 1e-4 the step ratio is 1.5 to 2.2. **Fails** on the dense relaxation problem (step ratio 4 to 9) and on Robertson and HIRES. |
| E5 | H6 | rank of the deviation above 1e-2 small against n | full rank | **Ruled out**: after two transport terms the deviation has a median norm of 0.0015 to 0.12 at ages 5 to 20, and its median rank above 1e-2 is 13 to 44 of 100 on the Brusselator and 0 to 40 of 300 on the dense problem, with a 90th percentile of 282. Without transport it has full rank. On Robertson and OREGO its norm is far above 1. |
| E6 | H7 | a predicted cost ratio below 1 for a rule between "every step" and B1's | none | **None** on the dense and the 2D sparse kernel ratios (1.12 to 2.0). On the 3D sparse ratio B1's own rule is the best: 0.89 to 1.01. |
| E7 | H5 | step ratio at most 1.5 on the Brusselator at error 1e-6, exactly `stages` solves per attempt | above 1.5 or unstable | **Holds**: step ratio 0.44 to 0.91, 13 or 16 solves per attempt, 0.10 to 0.29 factorizations per accepted step, 8 to 15 Jacobians per run against 116. Predicted failure on dense relaxation, HIRES, Robertson confirmed (5 to 80). These are ratios at an error ceiling. Interpolated in the error (Addendum B) the verdict is the same and the margin smaller: D6 0.60 to 0.72 at 1e-6 and 0.74 to 1.05 at 1e-8, RADAU-13 0.76 to 1.06 and 0.82 to 1.20; failures 3.4 to 54 at 1e-6. RODAS5P with the same factor mode needs 3 to 19 times the steps, as a method of W-order 2 must. |
| UC-C5 | H8 | faster than the banded and the matrix-free route at some size | slower at every size | **Holds in two dimensions, fails in three.** 2D: fastest of the four routes at every size; from 2304 unknowns 2.4 to 36 times faster than the banded driver and 1.9 to 87 times faster than the better matrix-free policy, which rejects steps from 9216 unknowns. 3D: 13 to 33 times faster than the banded driver, but the matrix-free policy P2 is 1.5 to 5.5 times faster than the sparse client at every size, and the shipped policy passes it at 24^3. Table below. |
| UC-C4 | H10 | bit identity with the direct entries, defaults unchanged | any changed bit of a default | **Holds**: 8 new and 122 regression tests. |

Route comparison (UC-C5; one problem, four ways to solve the stage systems; wall time of one run in
seconds at rtol 1e-4 and 1e-6; diagnostic):

| Grid | unknowns | sparse direct | banded | matrix-free shipped | matrix-free P2 |
|---|---:|---:|---:|---:|---:|
| 2D, 24^2 | 576 | 0.02 / 0.03 | 0.02 / 0.04 | 0.19 / 0.32 | 0.04 / 0.06 |
| 2D, 48^2 | 2304 | 0.16 / 0.31 | 0.38 / 0.76 | 1.12 / 1.87 | 0.46 / 0.58 |
| 2D, 96^2 | 9216 | 0.43 / 0.78 | 7.09 / 13.3 | 26.7 r / 12.4 | 16.4 r / 6.14 |
| 2D, 160^2 | 25600 | 1.71 / 3.19 | 60.1 / 116.1 | 170.7 r / 174.8 r | 148.8 r / 121.0 r |
| 3D, 12^3 | 1728 | 0.14 / 0.23 | 1.84 / 3.53 | 0.49 / 0.96 | 0.09 / 0.12 |
| 3D, 16^3 | 4096 | 0.56 / 1.07 | 14.8 / 28.1 | 1.43 / 2.49 | 0.33 / 0.42 |
| 3D, 20^3 | 8000 | 2.44 / 4.32 | 76.6 / 142.7 | 3.20 / 5.39 | 0.87 / 1.02 |
| 3D, 24^3 | 13824 | 6.68 / 12.1 | - / - | 6.25 / 9.96 | 1.82 / 2.22 |

The sparse client needs 7 JVPs per linearization in 2D and 12 in 3D, whatever the size.
An entry marked `r` had steps rejected for a linear-solve failure.

---

## 8. Decision gate (provisional; producer's decisions)

Separate dimensions, no aggregate score.

| Hypothesis | Evidence | Validity | Novelty | Testability | Risk | Decision |
|---|---|---|---|---|---|---|
| H1 relaxed stale factor | proved, measured | holds for dissipative J | none (S4) | done | none | **HOLD** as a kernel; **REJECT** as an accelerator on dense storage |
| H2 transported factor | proved, measured | as H1 | low: a series with a bound around a known scaling | done | multiplies solves | **REJECT** as an accelerator on dense storage; kernel kept, opt-in |
| H3 count implies cost | measured | refuted on this host | n/a | done | n/a | **REJECT**. The one regime left open by the kernel ratios, a sparse factor in 3D, is dominated by the matrix-free policy P2 (UC-C5), so no test is left that could change the verdict while that policy converges. Addendum A corrects the basis: the inequality is reached in two more places, both on the slower path of the sparse LU, and the path is the remedy there |
| H4 frozen W5 keeps the step count | emulated | only on mildly stiff parabolic problems | tables are VR3's | native node needed | order reduction | **HOLD**, scoped to parabolic problems, with a refusal elsewhere |
| H5 W-method with a stale-step factor | proved (6.7), emulated | as H4 | low: a remark on W-methods | native node UC-W1 | stability for large step ratios (bounded at 3) | **PROMOTE to a preregistered native node** (not to a route) |
| H6 low-rank remainder | emulated | refuted | n/a | done | n/a | **REJECT** |
| H7 cost-aware refresh | emulated | refuted | n/a | done | n/a | **REJECT** |
| H8 sparse direct client | measured | holds in 2D; in 3D second to the matrix-free policy P2 | none: standard technique, missing here | done | pattern must be declared correctly | **PROMOTE to facade wiring** (UC-P1) as the route for two dimensions, opt-in, unqualified |
| H9 GPU inverses | none | unknown | unknown | owner hardware | high | **HOLD**, untested |
| H10 one front end | measured (tests) | holds | n/a | done | none | **PROMOTE** (done on the research branch) |

"Promote" never means a default route or a release. Both need the owner and an independent review.

---

## 9. Formalization of the survivors

**9.1 Regime inequality.** A device that replaces `F + 8 S` per attempt by `phi F + s S + m M` is cheaper
exactly when `F/S > (s - 8 + m M/S) / (1 - phi)`. With the measured counts of the lagged arms this
threshold is 50 to 53 (Cayley), 69 (one transport term) and 96 (two) when a product is free, and 99 to
172 when a product costs a solve. Measured ratios `F/S` on this host: 34 (full matrix, n = 600, inside
the driver), 16 to 20 (sparse, 2D), 24 to 49 (sparse, 3D up to 32^3). No measured configuration reaches
a threshold.

**Correction (Addendum A).** The last two sentences are wrong as written. The thresholds quoted are
those of single cases (the full-matrix problem and HIRES at rtol 1e-6); over all lagged runs they
spread from 38 to 177 for the Cayley arm. The 2D ratio of 16 to 20 holds on the supernodal path of the
sparse LU only; on the path the library selects below about 10^4 unknowns it is 38 to 88. The
inequality is reached there, and at the top of the 3D range, by the Cayley and the unrelaxed arm.

**9.2 What reuse does pay.** A W-method spends `stages` solves per attempt and nothing else, so with a
stored factor the inequality reads `F/S > (stages - 8) / (1 - phi)`: 5.6 to 7.1 for 13 stages and 8.9 to
11.4 for 16 stages at `phi` between 0.1 and 0.3. Every measured ratio is above it. The price is the step count,
which stays near RODAS5P's on parabolic problems and explodes on stiff nonlinear kinetics.

**9.3 Route rule that follows (for the plan, not for a default).**

| Declared structure | Stage linear algebra | Method |
|---|---|---|
| constant-coefficient operator on a grid or the sphere | separable transform solver | RODAS5P |
| general sparse pattern, two dimensions | sparse direct client | RODAS5P; W5-D6 with a frozen factor if UC-W1 passes |
| general sparse pattern, three dimensions | GMRES with the column-tested policy P2 (with a preconditioner if UC-P2 passes); the sparse client where GMRES fails | RODAS5P |
| narrow band | banded kernels | RODAS5P |
| small or full matrix | dense LU | RODAS5P |
| JVP only, no pattern | GMRES; with the separable operator as preconditioner if UC-P2 passes | RODAS5P |
| stiff nonlinear kinetics | dense LU | RODAS5P; never a frozen-matrix method |

**9.4 Keeping each idea alive in each solver family.**

| Idea | RODAS5P | W and peer methods | BDF and Radau | Exponential |
|---|---|---|---|---|
| reuse of a factorization across steps | exact stages by iteration over a stale factor: proved, count gain, cost loss | free: a stale-step factor is an exact W-stage solve (6.7) | native to the Newton iteration; scaling of S4; a real factor for the complex Radau pair (6.5, S6) | rational Krylov space on a stored shifted factor |
| fewer Jacobians | not possible without leaving the method (W-order 2) | frozen matrix, refreshed on rejection or by age | native | none needed for the linear part |
| structure-exact stage solves | separable, banded, sparse, Schur clients behind one trait | the same clients, and the separable operator may be the matrix itself | the same clients for the Newton matrix | the separable transform gives phi functions exactly |
| stage parallelism | not available: eight causal levels | D6 has widths 1, 3, 3, 3, 3, 3; peer stages are independent; block solves | none | Krylov basis shared by the phi functions |
| certification and guards | FRG guard and stage enclosures exist | stopping rule of an inexact stage solve | Newton residual | defect certificate exists (PEXPRB) |
| typed fallback | registry ranking with `NextAdmitted` | must stop with a typed reason on order reduction | exists | exists |

**9.5 Application to grids and the sphere.** For a constant-coefficient operator the transform solver is
exact at any shift, so no factor is stored and nothing is reused: RODAS5P with that client is the
route. For a variable coefficient the operator is no longer diagonalized. In two dimensions the sparse
client applies unchanged (pattern of the 5-point stencil, or of the latitude-longitude stencil with its
periodic closure) and was the fastest route measured. In three dimensions the matrix-free policy P2 was
faster at every size measured, and its iteration count grows with the grid, so there the
constant-coefficient solver is needed as a preconditioner (UC-P2) or as the matrix of a W-method
(UC-W2).

---

## 10. Closeout

**Confirmed.** Theorem T1 with its corollaries (6.1 to 6.6) and its numerical check. The transported
preconditioner meets B1's count gate. The sparse direct client reproduces the dense driver step for
step and is the fastest stage linear algebra measured on a non-separable grid in two dimensions. The
registry reaches every stage policy without changing a default.

**Rejected.** A lower factorization count as a statement of cost (H3). Lagging on dense storage as an
accelerator (H1, H2). A low-rank remainder behind a stale factor (H6). A cost-aware refresh rule (H7).
The predictions of this run that a full matrix of order 600 and a sparse factor in three dimensions
would reach the break-even ratio, and its expectation that the sparse client would also lead in three
dimensions (the matrix-free policy P2 is 1.5 to 5.5 times faster there).

**Uncertain.** Whether the W5-D6 table with a frozen factor beats RODAS5P in wall time on a sparse
factor (emulated counts say yes on parabolic problems; no native driver exists). Whether the
matrix-free route keeps its lead in three dimensions as the grid and the stiffness grow without a
preconditioner. Whether anything here distinguishes the solver
from CVODE, RADAU5 or Rodas5P in OrdinaryDiffEq: no external baseline was run on this host.

**Negative results preserved.** UC-C2 (count gate failed), UC-N3-local (refuted), E5, E6, the two
refuted predictions, and the wall times of the arms that pass the count gate. `NEGATIVE_RECYCLE.json`
lists them with the older ones.

**Next smallest actions.** `NEXT_PLAN.json`: UC-P1 (sparse route in the facade), UC-P2 (preconditioner
slot), UC-W1 (native W5-D6 with a preregistered cost gate).

---

## Addendum A. Finding K2b and node UC-C6 (written after the closeout)

**What was wrong in this record.** Section 9.1 said that no measured configuration reaches a threshold
of the regime inequality and quoted 16 to 20 for the sparse factor in two dimensions.
`UC_K2_SPARSE_RATES_2D.jsonl` already held 69 at 2500 unknowns. The text left that row out, and the
row is not noise. Section 9.1 also quoted the thresholds of single cases as if they were the range.

**Cause of the row.** `SparseDirectSolver` passes the library's default symbolic parameters. faer
0.24.4 then takes its supernodal numeric path only when its estimate of flops per stored entry of the
factors exceeds a constant (`factorize_symbolic_lu`: `flops / nnz > 40`) and its simplicial path
otherwise. For the stage matrix of the grid problem the estimate crosses the constant between 6400 and
9216 unknowns in two dimensions and between 512 and 1000 in three.

**Measured (K2b).** Two runs; best of 3 factorizations and of 7 solves; `F/S` is one numeric
factorization over one solve.

| Grid | library's selection | `F/S` on it | `F/S`, simplicial forced | `F/S`, supernodal forced |
|---|---|---:|---:|---:|
| 2D, 576 to 6400 unknowns | simplicial | 38 to 88 | 37 to 82 | 13 to 20 |
| 2D, 9216 to 90000 | supernodal | 11 to 20 | 96 to 171 | 12 to 21 |
| 3D, 512 | simplicial | 77 to 91 | 54 to 102 | 21 to 25 |
| 3D, 1000 to 32768 | supernodal | 24 to 49 | 137 to 591 (to 13824) | 26 to 55 (to 13824) |

One factorization and eight solves cost 1.5 to 1.9 times more on the simplicial path at 576 and 900
unknowns, 2.0 to 2.5 times from 1600 to 3600 and 2.8 to 2.9 times at 4900 and 6400 (2D), and 2.6 to
3.6 times at 512 (3D). The supernodal path was the faster one at every size measured. With the
library's selection one factorization at 6400 unknowns takes longer than one at 10000 (26 to 29 ms
against 11 to 12 ms).

**Node UC-C6.** `SparseLuPath { LibraryDefault, Simplicial, Supernodal }`,
`SparseDirectSolver::try_new_symbolic_with_path` and `SparseLuStageClient::with_path`. The existing
constructors delegate with `LibraryDefault` and are unchanged bit for bit (tested). End to end on the
problem of UC-C5 (`UC_C6_SPARSE_PATHS.jsonl`; two runs, one timing per arm):

| Grid | unknowns | library's selection / supernodal, wall time |
|---|---:|---:|
| 2D, 24^2 | 576 | 1.35 to 1.49 |
| 2D, 48^2 | 2304 | 2.10 to 2.16 |
| 2D, 64^2 | 4096 | 2.27 to 2.92 |
| 2D, 80^2 | 6400 | 2.45 to 3.30 |
| 2D, 96^2 and 160^2 (control: same path) | 9216, 25600 | 0.87 to 1.15 |
| 3D, 8^3 | 512 | 2.37 to 5.19 |
| 3D, 12^3 and 16^3 (control: same path) | 1728, 4096 | 0.81 to 1.03 |

Accepted and rejected steps, every counter and the end-point error are the same in both arms at
every size. The controls give the noise of the host: about 20 percent. With the library's selection
the run at 6400 unknowns takes longer than the run at 9216 (1.54 to 1.55 s against 0.82 to 0.94 s at
rtol 1e-6).

**Thresholds, restated** (`UC_REGIME_THRESHOLDS.json`, from every lagged run of this record; product
free):

| Arm | rtol 1e-4 | rtol 1e-6 | rtol 1e-8 |
|---|---:|---:|---:|
| unrelaxed (registered) | 93 to 199 | 58 to 175 | 41 to 139 |
| Cayley | 51 to 168 | 48 to 121 | 38 to 177 |
| one transport term | 82 to 94 | 69 to 90 | 66 to 82 |
| two transport terms | 116 to 150 | 96 to 134 | 96 to 128 |

The upper ends of the Cayley row are Robertson's counts; without them the Cayley arm has 48 to 53 at
rtol 1e-6 and 38 to 46 at 1e-8.

**What the inequality gives on the measured ratios.** Predicted cost per attempt relative to the
fresh-factor method, over the cases and over the measured ranges of `F/S` and `M/S`. The counts come
from problems that are not grid problems, so every entry is a prediction conditional on the counts
transferring; no lagged sparse driver exists.

| Regime | `F/S` | unrelaxed | Cayley | one term | two terms |
|---|---:|---:|---:|---:|---:|
| full matrix, n = 600 (measured wall ratio, not the model) | 34 | 1.71 to 1.82 | 1.84 to 2.13 | 2.15 to 2.36 | 2.62 to 2.81 |
| 2D sparse, supernodal path, any size | 12 to 21 | 1.22 to 2.32 | 1.41 to 2.41 | 2.12 to 4.26 | 2.87 to 6.19 |
| 2D sparse, library's selection, 576 to 6400 | 38 to 88 | 0.71 to 1.36 | 0.64 to 1.41 | 0.82 to 1.88 | 1.10 to 2.69 |
| 3D sparse, supernodal path, 512 to 13824 | 21 to 55 | 0.86 to 1.68 | 0.81 to 1.64 | 1.17 to 2.77 | 1.57 to 4.05 |

So the inequality is reached in two places. On the 2D band of the library's selection the model puts
the Cayley arm as low as 0.64 (HIRES counts at rtol 1e-8, upper end of the band) and one transport
term as low as 0.82. In 3D on the supernodal path it puts the Cayley arm as low as 0.81 at the top of
the measured range of `F/S`.

**Why no decision changes.** On the 2D band the supernodal path costs 0.30 to 0.48 of the library's
selection from 2304 to 6400 unknowns and 0.67 to 0.74 at 576 (measured, UC-C6), and after the change of
path the model gives every lagged arm at least 1.22. In 3D the matrix-free policy P2 costs 0.18 to 0.65
of the fresh sparse route from 12^3 to 24^3 (measured, UC-C5), which no predicted value of a lagged arm
approaches. The decision on H3 and the default of owner decision OD-5 stand. Their basis is now: a
lagged arm reaches its threshold only where a cheaper remedy is already measured.

**Consequence for the route table of UC-C5.** The sparse column at 576 and 2304 unknowns in two
dimensions was measured on the simplicial path. On the supernodal path the client is 1.35 to 2.16 times
faster there, so the lead of the sparse route in two dimensions is larger than that table shows at
those two sizes. The rows from 9216 unknowns in 2D and all 3D rows were already on the supernodal path.
The order of the routes changes in neither dimension.

**Not established.** Whether the supernodal path is also the faster one on patterns that are not
grids (kinetics, a narrow band, a random pattern). The client's default therefore stays the library's
selection; fixing a rule for the default is a step of UC-P1 and owner decision OD-7.

---

## Addendum B. Emulation ratios at matched error by interpolation (written after the closeout)

**What was imprecise.** The summaries of E3, E4 and E7 compare arms at an *error ceiling*: for each arm
the cheapest run of the decade grid of tolerances whose end-point error is at most the ceiling
(`scripts/e3_analyze.py` states the rule). Two qualifying runs can differ by up to a decade in error,
which is a factor of about 1.6 in steps for a method of order 5, and the rule favours the arm that
happens to land closer to the ceiling. This record quoted those ratios as ratios "at matched error".

**Restated.** `scripts/matched_error.py` interpolates every counter log-log in the end-point error
between the two runs that bracket the target (`results/MATCHED_ERROR_SUMMARY.json`). Emulation;
SciPy's BDF; predictions for planning.

RODAS5P against BDF at error 1e-6 (BDF does not reach 1e-8 on the grid of tolerances):

| Problem | BDF steps / RODAS5P steps | BDF factorizations / RODAS5P | RODAS5P Jacobians / BDF |
|---|---:|---:|---:|
| Robertson | 5.7 | 1.09 | 8.1 |
| HIRES | 2.9 | 0.67 | 5.1 |
| OREGO | 4.7 | 0.97 | 3.9 |
| Brusselator, n = 100 and 400 | 3.2 | 0.54 | 42 |
| dense relaxation, n = 300 | 7.0 | 1.19 | 67 |

The audit of the motivating statement (A1, A2) stands and is sharper: RODAS5P needs 2.9 to 7.0 times
fewer steps than BDF, BDF needs 0.54 to 1.19 times RODAS5P's factorizations, and RODAS5P evaluates 3.9
to 67 times more Jacobians.

W5 tables against RODAS5P, accepted steps:

| Arm | Problem | error 1e-6 | error 1e-8 |
|---|---|---:|---:|
| RADAU-13, exact Jacobian (E3) | Robertson, HIRES, OREGO | 4.2, 1.8, 3.5 | 23, 4.4, 4.6 |
| RADAU-13, exact Jacobian (E3) | Brusselator | 0.66 to 0.67 | 0.67 to 0.68 |
| D6, held step, refactor or transport (E4) | Brusselator | 0.90 to 0.91 | 0.70 to 0.87 |
| D6, stale-step factor (E7) | Brusselator | 0.60 to 0.72 | 0.74 to 1.05 |
| RADAU-13, stale-step factor (E7) | Brusselator | 0.76 to 1.06 | 0.82 to 1.20 |
| D6 and RADAU-13, stale-step factor (E7) | dense relaxation, HIRES, Robertson | 3.4 to 54 | 5.8 to 39 |

For the D6 table with a stale-step factor on the Brusselator the other counters are 0.15 to 0.28
factorizations per accepted step and 8 to 12 Jacobians per run against 84 at error 1e-6, and 0.08 to
0.12 and 14 to 16 against 202 to 204 at 1e-8, with 16 solves per attempt.

**What changes.** The ranges quoted before (0.44 to 0.81 or 0.91 for the stale-step W-method; 2.8 to
22 for the exact-Jacobian RADAU table; 5 to 80 for the failures) were ceiling ratios and overstate
the margin of the W5 candidate. Hypothesis H5 keeps its decision (a preregistered native node,
UC-W1): at 1e-6 the D6 table needs fewer steps than RODAS5P, at 1e-8 about as many, with a tenth to
a quarter of the factorizations and a tenth of the Jacobians. Combined with the measured kernel ratio of the
sparse factor on the supernodal path (`F/S` 12 to 21; Addendum A), 16 solves and 0.08 to 0.28
factorizations per attempt cost 0.61 to 0.97 of RODAS5P's `F + 8 S`. Times the step ratio this gives a
predicted cost of 0.40 to 0.70 at error 1e-6 and 0.45 to 0.92 at 1e-8, counting factorizations and
solves only: the right-hand sides (16 against 8 per attempt) count against the W-method and the
Jacobian assembly (every step for RODAS5P) for it, and neither is in the figure. At error 1e-6 the
predicted range lies below the 0.8 of the gate of UC-W1; at 1e-8 it straddles it. The margin is
smaller than the first numbers suggested.
