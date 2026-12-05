# Preregistration: node UC-C2, Cayley relaxation of the lagged-LU RODAS5P driver

Date: 2026-12-01 (Asia/Seoul). Parent source: `research/v0.3-frg-plan-20261130` at `f16a45f7`.
This file is committed before the native driver is run with the relaxation.

## Question

The lagged-LU node B1 (`docs/plan/nodes/b1-lagged.md`, ledger L-0141 for its B1c successor) failed its
kill gate. Its Richardson iteration is unrelaxed: `x <- x + P^{-1}(c - W x)`. Theory T1 of this run
(`THEORY.md`, checked by `scripts/e1_cayley_transport.py`) says that the step-ratio part of that
iteration matrix has norm up to `|1 - h_P/h|`, and that the relaxation `omega = 2h/(h + h_P)` reduces it
to `|h - h_P|/(h + h_P) < 1` for every pair of steps when the stored Jacobian is dissipative.

Does the relaxation alone, with every other constant of B1 unchanged, change the verdict of B1's own
kill gate?

## What is fixed

- Driver: `integrate_rodas5p_lagged_relaxed_observed` with `Rodas5pLaggedOptions::default()`
  (Richardson, no staleness rule). Arms `LaggedRelaxation::Unit` (the registered driver bit for bit;
  asserted by `tests/uc_lagged_cayley_contracts.rs`) and `LaggedRelaxation::Cayley`.
- Constants of B1, not changed: `theta = 0.1`, contraction refresh `q_max = 0.5`, 6 iterations, the
  stage sensitivities `RODAS5P_NONSTIFF_STAGE_SENSITIVITIES`.
- Protocol of B1, not changed: rtol `1e-6`, `atol = rtol * atol_scale` of the case, reference = the fast
  driver at rtol `1e-11`, end-point error in tolerance units, max over components.
- Gate cases of B1: HIRES (n = 8, `[0, 321.8122]`) and Brusselator 1D with 50 cells (n = 100, `[0, 10]`).
- Kill gate of B1, not changed. An arm FAILS on a case when any of these holds:
  1. factorizations per accepted step > 0.4;
  2. accepted steps > 1.05 times the fast driver's;
  3. end-point error > 1.5 times the fast driver's.
- Executable: `cargo run --locked -p rodas5p-integrators --profile measurement --example
  uc_lagged_relaxation` (toolchain stable 1.97.0 on this host; the pinned 1.94.1 cannot be downloaded
  here). Counts are deterministic. Wall time is the median of three runs and is diagnostic only.

## Decision rule

- `Cayley` passes the gate on both gate cases: the B1 negative is attributed to the missing relaxation
  for this gate; the arm stays opt-in and unqualified, and the plan node for its cost-model test
  (UC-N3, a problem where a factorization costs at least 40 triangular solves) is opened.
- `Cayley` fails on a gate case: recorded as a negative result of this run with the counts. No constant
  is changed to rescue it.
- In both outcomes the registered lagged driver and every default route are unchanged.

## Extra cases (reported, not part of the gate)

Robertson (`[0, 40]`), Brusselator 1D with 200 cells (n = 400, dense storage), and rtol `1e-4` and `1e-8`
on all four cases. They are descriptive.

## What was already seen (not blind)

- The verdict of B1 with `omega = 1` (HIRES 0.654, Brusselator failing on factorizations).
- An independent Python emulation of the lagged policy (`scripts/rowlab.py`, kinds `lagged`), run before
  this file was written. On HIRES at rtol `1e-6` it gave 104 factorizations in 202 accepted steps with
  `omega = 1` (0.515) and 78 with the Cayley relaxation (0.386). The emulation has an age cap of 50
  accepted steps that the native driver does not have, and its own stopping weights; its numbers are a
  prediction, not evidence about the native driver.
- No native run with the relaxation exists at the time of this commit.

## Scope of any claim

Counts on four visible cases on one host. No statement about wall time, about problems where the
factorization dominates, or about production qualification follows from this node. The gate is a count
proxy chosen by B1; the audit of this run records that it does not measure cost (`REPORT_KO.md`,
finding on B1).

---

# Preregistration addendum: node UC-C3, transported preconditioner

Date: 2026-12-01 (Asia/Seoul). Committed after the native UC-C2 run and before any native run of
`LaggedRelaxation::CayleyTransport`.

## Result of UC-C2 that this node starts from (already seen)

`results/UC_C2_NATIVE.jsonl`, gate cases at rtol `1e-6`: factorizations per accepted step are 0.654
(unit) and 0.525 (Cayley) on HIRES, 0.854 and 0.561 on Brusselator n = 100. Both arms FAIL criterion 1
of the gate on both cases. The Cayley arm removes the unit arm's failure of criterion 3 on HIRES (error
ratio 1.59 to 1.13). In both arms most refreshes are budget refreshes (a stage needing a seventh
iteration): 126 of 134 and 99 of 107 on HIRES. UC-C2 is a negative result under the B1 gate and is
recorded as such; nothing below changes it.

## Question

Theory T1 gives the transported solve `omega sum_{k<=m} (-kappa C)^k P^{-1} v`, equal to
`(I/(h gamma) - J_P)^{-1} v` up to the relative error `|kappa|^(m+1)`, with no product by a Jacobian.
Used as the Richardson preconditioner it leaves only the Jacobian drift `J_0 - J_P` in the iteration
matrix (T2). Do the budget refreshes then disappear to the extent that the same gate passes?

## What is fixed

Everything of the UC-C2 preregistration above (driver options, B1 constants, protocol, gate cases, kill
gate, executable, host). New arms: `LaggedRelaxation::CayleyTransport { terms: 2 }` (primary) and
`{ terms: 1 }` (secondary, descriptive). The term counts are not tuned after the run.

## Decision rule

- The primary arm passes the three criteria on both gate cases: recorded as PASS of B1's gate for this
  arm. The arm stays opt-in and unqualified. The count gate is a proxy: a stored-factor application is
  charged `terms + 1` times, so the cost statement is the one of T3 (`THEORY.md`), tested by the plan
  node UC-N3 on the owner host, not by this node.
- The primary arm fails a criterion on a gate case: recorded as a negative result with the counts.
- No default route changes in either outcome.

## What was already seen (not blind)

- The UC-C2 native counts above.
- The Python emulation of a Jacobian-free variant with two transport terms
  (`rodas5p/jf-lagged-transport2` in `scripts/e3_frozen_factor.py`): 45 refreshes in 201 accepted steps
  on HIRES at rtol `1e-6` (0.224). It differs from the native driver (age cap, directional differences,
  stopping weights); it is a prediction.

---

# Preregistration addendum: node UC-N3-local, dense cost diagnostic

Date: 2026-12-01 (Asia/Seoul). Committed after the native UC-C3 run and before any native run of
`examples/uc_dense_cost_model.rs`.

## Result of UC-C3 that this node starts from (already seen)

`results/UC_C3_NATIVE.jsonl`. At rtol `1e-6` the transport arms pass the three criteria of B1's gate on
both gate cases: factorizations per accepted step 0.325 (one extra term) and 0.300 (two) on HIRES, 0.232
and 0.193 on Brusselator n = 100; accepted-step ratios 0.995 to 1.012; end-point error ratios 0.75 to
0.98. UC-C3 is recorded as PASS of the count gate for both arms.

The same file shows that the count gate is not a cost statement. Wall time (median of three, diagnostic)
of the transport arms is 8 to 11 times the fast driver's on the two gate cases and 3.6 to 9 times on
Brusselator n = 400, where the fast driver's elimination skips the zeros outside the band. Per attempt
on HIRES at rtol `1e-6` the arms use: Cayley 32.5 stored-factor solves, 24.0 products by the fresh
Jacobian, 0.51 factorizations; one extra term 68.6, 26.9, 0.316; two extra terms 102.8, 27.1, 0.292.
The fast driver uses 8 solves and one factorization.

## Question

With `S` the cost of one pair of triangular solves, a product by a full Jacobian costing about `S`, and
`F` the cost of one LU, the counts above give the break-even ratios `F/S` of 99 (Cayley), 128 (one
term) and 172 (two terms). For a full matrix `F/S` is about `n/3`: dense sizes near 300, 380 and 520.
Is there a dense size at which a lagged arm is faster than the fast driver on this host?

## What is fixed

- Problem: `y' = -D y + 5 tanh(G y) + 1`, `D = logspace(0, 5, n)`, `G` full with entries of variance
  `1/n` from SplitMix64 seed 7, `y(0) = linspace(-1, 1, n)`, `t` in `[0, 5]`, `atol = 1e-3 rtol`. The
  Jacobian is analytic and full.
- Sizes `n = 300` (three timed runs, median) and `n = 600` (one timed run). Tolerances `1e-6` and
  `1e-8`. Reference: the fast driver at rtol `1e-10`.
- Arms: fast; lagged unit, Cayley, one extra term, two extra terms. Driver options and B1 constants as
  in the two nodes above.
- Executable: `cargo run --locked -p rodas5p-integrators --profile measurement --example
  uc_dense_cost_model -- <n> <runs>`; nothing else runs on the two cores of the host during the timed
  runs. Toolchain stable 1.97.0.

## Prediction (from the counts on HIRES; the iteration profile of this problem is not known)

At `n = 300` no lagged arm is more than 10 percent faster than the fast driver. At `n = 600` at least
one lagged arm is faster than the fast driver.

## Decision rule

An arm counts at a size and tolerance when its accepted steps are at most 1.05 times the fast driver's
and its end-point error at most 1.5 times the fast driver's (the two criteria of B1 that are not the
count proxy).

- Supported (diagnostic): at `n = 600` some counting arm has a wall ratio below 0.9 at both tolerances.
- Refuted at this size: at `n = 600` no counting arm has a wall ratio below 1.0 at either tolerance.
  Recorded as a negative result; the cost claim for full matrices is then withdrawn up to `n = 600`, and
  the only regime left for it is sparse direct factorization in two and three dimensions, which this
  run does not test.
- Anything else: ambiguous, reported with the numbers.

## Scope

One synthetic problem, one host with two cores, timing without authority (repository rule for this
host). The plan node UC-N3 on the owner host stays the authority for any cost claim; this node only
decides whether that node is worth opening for full matrices.

## What was already seen (not blind)

- The UC-C2 and UC-C3 native files.
- `results/E3_RESULTS.json` (Python emulation) contains counters for a 300-dimensional instance of this
  family with a different random stream; the file had finished but had not been opened when this
  addendum was written.

---

# Outcomes (appended after the runs; the protocols above are unchanged)

| Node | Protocol committed in | Native file | Outcome under the decision rule |
|---|---|---|---|
| UC-C2 | `9327781a` | `results/UC_C2_NATIVE.jsonl` | Fails criterion 1 on both gate cases (0.525, 0.561). Negative result; no constant changed. |
| UC-C3 | `3ff26cec` | `results/UC_C3_NATIVE.jsonl` | Primary arm (two terms) passes the three criteria on both gate cases (0.300, 0.193; step ratios 0.995, 1.012; error ratios 0.96, 0.93). Recorded as PASS of the count gate; the arm stays opt-in and unqualified. |
| UC-N3-local | `f93e14ad` | `results/UC_N3_LOCAL_n300.jsonl`, `results/UC_N3_LOCAL_n600.jsonl` | Refuted at `n = 600`: every counting arm has a wall ratio between 1.71 and 2.81. The prediction for `n = 300` held (ratios 1.76 to 2.69, no arm faster); the prediction for `n = 600` did not. The cost claim for full matrices is withdrawn up to `n = 600`. |

The remaining regime named in the decision rule of UC-N3-local, sparse direct factorization in two and
three dimensions, was then measured at kernel level (`results/UC_K2_SPARSE_RATES_2D.jsonl`,
`results/UC_K2_SPARSE_RATES_3D.jsonl`) and by a route comparison (`results/UC_C5_SUMMARY.json`). Neither
supports the cost claim; see `THEORY.md`, sections 7 and 9.1.

**Correction (appended).** The addendum for UC-N3-local quotes wall-time ratios of the transport arms
as "8 to 11 times" on the two gate cases and "3.6 to 9 times" on Brusselator n = 400. Computed from
`results/UC_C3_NATIVE.jsonl` they are 7.8 to 14.3 on the gate cases at rtol `1e-6` (the 14.3 is one
slow median, one transport term, Brusselator n = 100) and 7.6 to 8.9 on Brusselator n = 400. Over
every lagged arm and every measured case the range is 1.7 to 14.3. These numbers are diagnostics; no
gate, prediction or decision rule of this file depends on them.

**Correction (appended, second).** The outcome paragraph above says that neither the kernel
measurement nor the route comparison supports the cost claim in the sparse regime. That is too
strong. The committed 2D kernel file held a ratio of 69 at 2500 unknowns, which the summary left out.
On the numeric path that the sparse LU library selects below about 10^4 unknowns in two dimensions the
ratio is 38 to 88, and the regime inequality is reached there by the Cayley arm and the unrelaxed arm,
and at the top of the measured range in three dimensions (36 to 55) by the same two arms. The model
then gives a cost ratio as low as 0.64 and 0.81 (`results/UC_REGIME_THRESHOLDS.json`; counts from
problems that are not grid problems). In both places a cheaper remedy is measured: the supernodal path
of the LU in two dimensions (node UC-C6, 0.30 to 0.74 of the library's selection) and the matrix-free
policy P2 in three (0.18 to 0.65 of the sparse route). No lagged sparse driver was run; the decision
rule of UC-N3-local concerned the full matrix only and its outcome (refuted at n = 600) is unchanged.
See `THEORY.md`, Addendum A.

---

# Preregistration addendum: node UC-P2, right-preconditioned matrix-free stage solves

Date: 2026-12-01 (Asia/Seoul). Committed together with the code of the slot and of the operators and
before any native run of a preconditioned stage solve, unit tests included: at this commit the code has
been compiled and nothing that uses the new entry points has been executed. The owner approved running
the node after this commit (2026-12-01: "사전등록 커밋 이후 다음 노드 연속 실행 승인").

## Question

Does a right preconditioner that is the exact separable solver of the declared constant-coefficient part
remove the grid dependence of the matrix-free route, so that (a) it rejects no step the sparse route does
not reject, (b) its Jacobian products fall by the planned factor in 2D, and (c) it is faster than the
policy P2 without a preconditioner in 3D?

## A correction of the plan's premise, made before the run

The plan names `SeparableStages::as_preconditioner`. The separable solver of the facade is the one of a
*periodic* box (or of a sphere). The UC-C5 problem has homogeneous *Dirichlet* walls, so the periodic
solver is not an exact solver of its constant-coefficient part. Two arms are therefore implemented:

- **primary**: `SeparablePreconditioner::dirichlet_box`, sine transforms on every axis but the last and
  one Thomas solve per mode on the last axis: the exact solver the plan's reason asks for;
- **secondary, descriptive**: `SeparableStages::as_preconditioner` of the periodic box, as the plan's
  step names it. It decides nothing.

The gate below is the plan's gate and is applied to the primary arm only.

## What is fixed

- Problem: UC-C5 (`tests/uc_grid_problems`, `D = 0.3`, `rho = 4`, span `[0, 0.5]`, `h0 = 1e-6`,
  `atol = 1e-3 rtol`). Sizes 2D `m = 48, 96, 160`; 3D `m = 16, 24`. Tolerances `1e-4` and `1e-6`. The plan
  names no tolerance, so every criterion must hold at **both**.
- Declared coefficient: `D` times the arithmetic mean of `a` over the cells. Declared rate:
  `rho (1 - 2 mean(y0))`. Neither is tuned or updated during a run.
- Stage solves: the router's linear configuration (GMRES, rtol `1e-10`, atol `1e-14`, restart 40, budget
  200, zero start) and the policy P2 (`ColumnTestedDoubling`), for both preconditioned arms and for the
  arm without a preconditioner. Stage acceptance is the true residual with the problem's own JVP.
- Arms: sparse client on the supernodal path; shipped matrix-free; P2; P2 with the Dirichlet
  preconditioner; P2 with the periodic preconditioner.
- Executable: `cargo run --locked -p vigilode --profile measurement --example uc_mf_preconditioner --
  <dim> <m> <runs>`, pinned toolchain 1.94.1, one process pinned to one core with `taskset`. `runs` is 1
  in 2D and 5 in 3D (arms interleaved, median). Counts are deterministic and the example asserts it.
- Host: 24 threads, without timing authority; wall time is diagnostic. A 3D timing run counts only when
  the one-minute load average before it is below 2; otherwise it is repeated.

## Gate (primary arm)

Acceptance, each at both tolerances:

- **A1**, all five sizes: rejected steps at most the sparse arm's, and no linear-solve failure.
- **A2**, 2D `m = 96`: JVP calls per accepted step at most 1/5 of the shipped matrix-free arm's.
- **A3**, 3D `m = 24`: median wall time at most 0.7 of the P2 arm's without a preconditioner.

Kill, at either tolerance:

- **K1**: Arnoldi columns per completed stage solve at 2D `m = 96` above 1.5 times those at `m = 48`.
- **K2**: JVP calls per accepted step of the shipped arm at 2D `m = 96` below 3 times the primary arm's.

Reported, not gated: end-point error in tolerance units, accepted steps, wall time of every arm, and the
ratio to the sparse arm.

## Decision rule

- A1, A2, A3 hold and neither K1 nor K2 fires: **PASS**. The route stays opt-in (`MethodChoice::Explicit`)
  and `ImplementedUnqualified`.
- K1 or K2 fires: **FAIL**, the preconditioner line is closed as negative, and UC-N4 becomes open
  (conditional node of the plan).
- No kill, but A1, A2 or A3 fails: **FAIL** with the numbers; the line is not closed; the owner is asked.
- No constant of this section changes after a run. A defect in the code found by the contract tests may
  be fixed before the gate runs; it is listed in the node's NOTES.

## What was already seen (not blind)

- `results/UC_C5_SUMMARY.json`: the counts and times of the sparse, banded, shipped and P2 arms on this
  problem at these sizes (other host for the times). The shipped and the P2 arms reject steps in 2D from
  9216 unknowns.
- A NumPy emulation of one stage system at `t = 0` (`nodes/UC-P2/scripts/emulation_2d.py`,
  `nodes/UC-P2/EMULATION_2D.txt`; GMRES to `1e-10`): iterations with the Dirichlet preconditioner 5 to 8
  (`m = 24`), 7 to 9 (48), 8 to 9 (96) for `h` from 1e-3 to 0.05; periodic 7 to 17, 9 to 24, 13 to 31; none
  9 to 45, 15 to 87, 28 to 168. It chose the primary arm. It says nothing about 3D or about time.
- UC-P1 ran the sparse arms of this problem on this host.

---

# Outcome: node UC-P2 (appended after the run; the addendum above is unchanged)

Protocol committed in `9f61412c`; gate binary of `5636b908`; record in `nodes/UC-P2/`.
A1 holds (no rejected step in any of ten cases). A2 holds (0.052 and 0.119 of the shipped policy's
products). A3 fails at rtol 1e-6: median wall time 0.862 of P2 (bound 0.7), and 0.585 at 1e-4. K1
(1.05) and K2 (8.4 to 19.1) do not fire. Verdict **FAIL** without a kill: no constant was changed, the
preconditioner line is not closed, UC-N4 is not opened, and the owner is asked.

---

# Preregistration addendum: node UC-W1, native frozen-matrix W-method driver

Written and committed before any run of the gate executable at a gate size. Owner approval to run the
node: 2026-12-01 ("진행").

## Question

On the UC-C5 problem at the accuracy RODAS5P reaches at rtol 1e-6, is the D6 W-method with a frozen
matrix and a stale-step factor faster than the fastest existing RODAS5P route, without more than 1.3
times its accepted steps?

## Interpretations of the plan, made before the run

- **Monitor.** The plan asks for a stop when the accepted steps of a window exceed 3 times "the estimate
  of RODAS5P from the embedded error constants". The constants alone give a fixed ratio that cannot see
  the problem, so the estimate is the embedded error of one RODAS5P trial step: at accepted steps 16, 32,
  64, ..., followed by a window of 16 steps (`w5_frozen.rs`, module documentation). Its work (one
  linearization, one factorization, eight solves, and the new matrix the W-method keeps) is charged and
  is inside the timed run of the gate arm.
- **Estimate.** The contract tests found a defect of the table's embedded difference: it reads the fourth
  sweep only, and on the 1D Brusselator at rtol 1e-4 an attempt whose fifth sweep exploded (new state of
  order 1e44) passed with an estimate of 1e-25. The driver controls the step with the larger of the
  fourth and the fifth sweep's weighted correction. The emulation E7 has no such guard.
- **Sparse arms.** All on the supernodal path, as the plan says, not on the OD-7 threshold path; at the
  gate sizes both select the same elimination in 2D and 3D.
- **Reuse.** `f(y)` of a state is evaluated once, as in the protected driver.

## What is fixed

- Problem, span, `h0`, `atol = 1e-3 rtol`: as in UC-P2. Sizes 2D `m = 96, 160`; 3D `m = 20, 24`.
- Driver constants: age 50, `kappa_max` 0.5, monitor window 16 and ratio 3. Controller and error scale are
  the protected driver's.
- Baseline at a size: `rodas5p-sparse` (supernodal) in 2D, `rodas5p-p2` in 3D. Candidate (gate arm): `w5`
  with the monitor. `w5-no-monitor` is descriptive.
- Ladder `10^-4, 10^-4.5, ..., 10^-8` for every arm. Error: largest component of
  `|y - y_ref| / (1e-3 + |y_ref|)` at the end point; reference `rodas5p-sparse` at rtol 1e-10.
- Target error of a size: the baseline's error at rtol 1e-6. The candidate is interpolated log-log (accepted
  steps, wall time, counts) between two adjacent tolerances whose errors bracket the target; of several
  bracketing pairs the one with the tightest tolerances is used. At the target the baseline is its own
  rtol 1e-6 run, so its interpolation is that run.
- Executable `uc_w5_frozen <dim> <m> <runs>`, profile `measurement`, toolchain 1.94.1, pinned to one core;
  5 runs in 2D, 3 in 3D, arms interleaved, median. A size starts only when the one-minute load is below 2.
  Host without timing authority: wall times are diagnostic. Evaluation by
  `nodes/UC-W1/scripts/summarize.py`.

## Gate

- **A0**: the target is bracketed at all four sizes.
- **A1**: wall ratio (candidate over baseline) at most 0.8 at 2D `m = 96` **and** `m = 160`.
- **A2**: accepted-step ratio at most 1.3 at all four sizes.
- **K1**: wall ratio at or above 1.0 at 2D `m = 96` **and** `m = 160`.
- **K2**: accepted-step ratio above 1.5 at any of the four sizes.

PASS: A0, A1, A2 and neither K1 nor K2. Otherwise FAIL with the numbers; K1 or K2 closes the line as
negative; without a kill the owner is asked. The wall ratio in 3D is reported and decides nothing. The
descriptive comparison at the errors 1e-6 and 1e-8 of E7 is reported. No constant changes after a run.

## What was already seen (not blind)

- E7 and Addendum B (emulation on 1D problems), UC-C5, UC-C6 and UC-P2 on this problem (the baseline takes
  46 and 50 steps at rtol 1e-6 in 2D).
- The contract tests (smooth problem of order 3, Brusselator n = 100, HIRES, Robertson, grids of 64 and 125
  unknowns) and one smoke run of the gate executable at 2D `m = 12` (not a gate size): accepted steps at
  rtol 1e-6 34 (w5), 43 (w5-no-monitor), 29 (RODAS5P); errors 1.6e-7, 2.9e-7, 2.2e-7. No constant was
  changed after it.

---

# Outcome: node UC-W1 (appended after the run; the addendum above is unchanged)

Protocol and code committed in `359fbc36`; the gate ran that binary once; record in `nodes/UC-W1/`.
A0 holds. A1 fails: wall ratio 1.450 (2D `m = 96`) and 1.743 (2D `m = 160`), bound 0.8. A2 fails:
accepted-step ratio 1.666, 1.973 (2D) and 1.452, 1.694 (3D), bound 1.3. **K1 fires** (both 2D wall ratios
at or above 1.0) and **K2 fires** (three of four step ratios above 1.5). Verdict **FAIL, killed**: the line
of a native D6 W-method with a frozen matrix and a stale-step factor is closed as negative. No constant was
changed.

---

# Preregistration addendum: node UC-W2, emulation step only

Written and committed before the candidate is emulated. Owner decision of 2026-12-01 ("추천대로 진행"): only
the emulation step of UC-W2 runs; the native step needs a new owner decision. UC-N5 and UC-N6 are on hold.

## Question

Does the D6 W-method with the separable matrix `T = mean(a) D Laplacian + rho (1 - 2 mean(y_n))` need at
most 1.5 times the accepted steps of RODAS5P at matched end-point error, at coefficient contrast 3?

## What is fixed

- Script `nodes/UC-W2/scripts/e8_separable_w.py`, evaluation `summarize.py`. Problem UC-C5 with the
  coefficient rescaled affinely to max/min = K. (The plan says contrast 3; UC-C5's own coefficient reaches
  only 1.28 at 2D `m = 24`, so it is a separate, descriptive case.) The walls are Dirichlet and the transform is
  the exact Dirichlet solver.
- The rate of `T` is taken at every attempt: the transform takes any shift at no cost.
- Gate cases: K = 3 at 2D `m = 48` and 3D `m = 16`. Descriptive: K = 1.5, 2, 5 and the unscaled coefficient at
  the same sizes. Ladder `10^-4 ... 10^-8` in half decades; error, target (RODAS5P at rtol 1e-6), bracketing
  rule (tightest pair) and interpolation as in UC-W1; reference RODAS5P at 1e-10. At most 3000 attempts.
- Gate arm `d6-mean`: D6 with the two-sweep estimate of the native UC-W1 driver. Descriptive arms: `d6-max`
  (Laplacian level `max(a)`), `d6-mean-table-estimate`, `radau13-mean`. They cannot rescue the gate arm.

## Gate

- Accept (plan): step ratio at most 1.5 at both gate cases.
- Kill (plan): step ratio above 2 at either; a gate case without a bracketing pair of completed runs counts as
  above 2.
- Neither: the owner is asked. Accept opens nothing by itself: the native step is a new decision.

## What was already seen (not blind)

UC-W1's native result (killed). The RODAS5P arm of this script on the unscaled 2D `m = 24` case (19 and 35
steps at 1e-4 and 1e-6, the native counts). A residual check of the transform at tiny sizes. From the VR3
record: with `T = theta J` the stiff limit of D6 is `-1.42` at `theta = 0.8` and `0.67` at 1.2; with a mean level at
K = 3 the local `theta` runs from about 0.67 to 2.

Note, added before this addendum was committed: the first attempt to commit it failed (wrong working
directory) and the emulation was started in the same command. It was stopped, its partial output was moved
out of the repository unread, and it was started again after the commit. Nothing in the addendum was changed
in between.

---

# Outcome: node UC-W2, emulation step (appended after the run; the addendum above is unchanged)

Protocol committed in `e87d2d96`; record in `nodes/UC-W2/`. Step ratio of the gate arm at K = 3: 4.17 (2D
`m = 48`) and 3.22 (3D `m = 16`); the kill bound is 2. Verdict **FAIL, killed**: the W-method with the separable
matrix is closed as negative in the plan's form, and the native step is not opened. Emulation only; not a
library result. No constant was changed.
