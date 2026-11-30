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
