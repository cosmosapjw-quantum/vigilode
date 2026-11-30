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
