# VigilODE referee loop 2026-12-07 — theory steps T1–T10

Base: `a14de2aa` (`research/vigilode-adversarial-bench-20261206`). Branch:
`research/vigilode-referee-loop-20261207`. Evidence: the frozen raw runs
(`research/vigilode_release/20261206_adversarial_bench/raw_evidence/RAW_RUNS.jsonl.xz`),
the follow-up runner (`benchmarks/referee_20261207/runner`), `data/` and
`mathharness/` in this directory.

Claim status: **D** derived here; **I** imported from the literature or from
the FRG manuscript; **A** assumed; **T** tested numerically here; **N**
negative result; **P** planned, not done; **C** conjecture; **O** open.
Timing statements are diagnostic (`timing_authority = diagnostic_only`):
the host ran other jobs during this loop, so only same-process ratios are
quoted as measurements.

Notation. RODAS5P in the transformed variables of the fast driver:
`W = M/(h γ) − J`, and for `i = 1..8`

    W u_i = f(t + c_i h, y + Σ_{j<i} a_ij u_j) + M Σ_{j<i} (c_ij/h) u_j + h γ_i f_t,
    y_new = y + Σ_j b_j u_j,      err = u_8.

`M = I` except in T2. `e_ij := a_ij/γ + c_ij`.

---

## T1. What the benchmark measured: cost identifiability

1. **[T] The frozen `linear_solves` column counts every direct solve twice.**
   `work_from_stats` adds `direct_solve_calls` and `linear_solves`; the fast
   drivers charge both for the same solve. The dense route's 18 per attempt
   are 9 solves (8 stages and the interior estimate). The statement
   "E1: 1.49× the linear solves" in the 2026-12-06 report rests on this sum.
2. **[T] The mass-matrix losses (E1–E3) are a driver effect, not a method
   effect.** The mass arm ran `rodas5p-sequential-dense-v2`. On the same
   problems the fast client driver with the mass-form stage operator takes
   the same accepted steps on all 17 rungs and the same rejected steps on 16
   (E3 at `1e-8`: 155 against 156), returns the same grid error (largest
   relative difference 1.4%), and is 8.2–9.1× (E1),
   6.4–7.1× (E2) and 6.1–6.9× (E3) faster in same-process runs over
   `rtol = 1e-4 … 1e-9` (`data/e_mass_interleaved_owner_host.tsv`). The "2.2×
   unexplained overhead" was the sequential research driver's allocating
   step.
3. **[T] C1/C2 carry a model-cost confound.** The Rust model recomputes two
   sines and a cosine per grid point in every right-hand side and Jacobian;
   the Julia and Fortran models of the same campaign compute those
   coefficients once. A profile of the frozen banded arm attributes 31% to
   `sin`, 12% to `cos` and 12% to the remaining right-hand side. The same
   route on a hoisted model returns bitwise identical states with the same
   steps and is 2.0× (container) and 2.2–2.3× (owner host) faster
   (`banded_hoisted`, `data/followup_abab_owner_host.tsv`). With that factor
   the frozen lens-B ratios of C1/C2 (2.20–2.89) become an estimated
   0.97–1.30.
4. **[T] The matrix-free losses decompose into three separable factors**
   (case D7, `rtol = 1e-6`): the shipped stage-solve policy runs every
   GMRES cycle to the restart length (40 columns per solve against 15 with
   the column test); the routed inner tolerance is `1e-10` whatever `rtol`
   is; and 54% + 14% of a column-tested run is the strict-order
   Gram–Schmidt kernel and the scaled norm (20% is the operator).
5. **[T] "6T scaling 1.00–1.02×" is the absence of threads**, not a failed
   parallelization: CPU/wall is 0.96 at one and at six threads in
   `SCALING_6T_SUMMARY.json`.
6. **[T] The polynomial-event path is slow because of exact rationals**:
   about 77% of its run is `num_bigint` arithmetic, most of it GCD
   normalization (profile of E4).

Consequence for the verdict: of the listed losses, E1–E3 and C3-grid are
route gaps closed here by opt-in entries; C1/C2 are half confound; the
matrix-free and event losses have a located cause each; C4–C6 (reuse) and
A10 (high-order explicit) are method-class gaps (T3, T7).

## T2. Mass-form RODAS5P on the fast driver

**Proposition T2.1 [D].** Let `P` be nonsingular. The stage vectors `u_i`
of the mass-form scheme for `(M, f)` and for `(P M, P f)` coincide in exact
arithmetic.
*Proof.* `W' = P W`, and every right-hand side is multiplied by `P`:
`f' = P f`, `M' Σ (c_ij/h) u_j = P M Σ (c_ij/h) u_j`, `f'_t = P f_t`.
Induction on `i`. ∎
For nonsingular `M` the scheme is therefore RODAS5P on `y' = M⁻¹ f`
[T: `nonsingular_{diagonal,dense}_mass_matches_the_equivalent_ode`, agreement
`≤ 1e-9` relative].

**T2.2 [I, T].** For singular `M` of index 1 the mass form is the
`ε → 0` limit of the singular perturbation embedding; RODAS5P is stiffly
accurate, so the limit scheme is consistent of the same order on index-1
problems (Hairer–Wanner, IV.7 and VI.4; Steinebach 2023 for RODAS5P). Tested
on two index-1 problems with exact solutions (diagonal and dense singular
`M`, autonomous and not) and on the Robertson DAE against the sequential
route.

**T2.3 [D] W-filtered interior estimate in mass form.** With the dense
output polynomial `P`, the midpoint defect of `M y' = f` is
`d = M P'(t_m) − f(t_m, P(t_m))`, and one implicit Euler step of the error
equation `M e' = J e + d` over the filter length `h γ` gives
`(M − h γ J) e = (h/2) d`, i.e. `e = (1/(h γ)) W⁻¹ (h/2) d`: one right-hand
side and one back-solve with the step's own factors. For an algebraic row
the defect is the constraint residual at the midpoint. This is the
sequential route's estimator (`dense_output_v2.rs`), now on the fast driver.

**T2.4 [T] Impasse points are reported, not integrated through.** A test
DAE whose pencil `M/(hγ) − J` becomes singular on the trajectory
(`1 + 2 y_1 = 0`) ends with a failed status on the fast route.

## T3. Rosenbrock against BDF under factorization reuse (C4–C6)

**[D] Cost model.** Per unit of integration, with `c_F` a numeric
factorization, `c_S` a pair of triangular solves and `c_f` a right-hand
side: Rosenbrock `N_R (c_J + c_F + 8 c_S + 8 c_f)`; BDF with Newton reuse
`N_fac (c_J + c_F) + N_B k (c_S + c_f)`. A Rosenbrock method refactors every
step by construction, so with `c_F ≫ c_S` it loses whenever
`N_R > N_fac + N_B k c_S / c_F`.
**[T]** In the frozen reuse runs the BDF arms factor 12–37 times in total;
VigilODE factors once per attempt and spends 406 µs, 2.43 ms and 5.38 ms per
factorization-step at `n = 512, 2048, 4096` (Julia Rodas5P+KLU: 189 µs,
1.74 ms, 4.77 ms). A profile of C4 puts about 60% of the run in the sparse
numeric factorization and about 9% in the solves.
**[I, N]** Lagging the factorization inside RODAS5P is not available: its
W-order is 2 (ledger L-0141 FAIL on HIRES; run of 2026-12-01).
**[P]** The reuse lens therefore needs another method class behind the same
frontend: a Rosenbrock-W method of W-order ≥ 3 with stiff accuracy (Rang's
ROS34PRW/ROS3PRL2 family) or the existing BDF/Radau legs with Newton reuse,
selected when the declared structure says `c_F ≫ c_S` (plan node RL-N3).

## T4. All-shift closure and what the eight stage systems share

**[I]** FRG Prop. VIII.1: the resolvent family of one operator is closed
under products and divided differences, so any stage of a method with one
shift lies in the span of `W⁻ᵏ` applied to the data.
**[D, MathHarness]** *Stage-2 identity.* `e_21 = a_21/γ + c_21 = 0` in
RODAS5P (`a_21 = 3`, `c_21 = −3/γ`). Hence for autonomous `f`

    u_2 = (1 − a_21) u_1 + W⁻¹ R_2,   R_2 = f(y + a_21 u_1) − f(y) − a_21 J u_1,

so stage 2 is exact from stage 1 up to the quadratic remainder (scalar
identity: claim `C568a82cc9d`, `PROVED_EXACT_CERTIFICATE`).
**[D]** *General stage shift.* With `v_i = Σ_j a_ij u_j`,

    W (u_i + v_i − u_1) = R_i + (1/h) Σ_{j<i} e_ij u_j

(scalar form: claim `C01f5bcf92c`). The pencil
`(I/γ − C) − z (I + A)` of the linear test equation has the single
eigenvalue `z = 1/γ` with geometric multiplicity 2 [T: numerical rank].
**[T]** *Projection start (Fischer 1998).* Since `W u_j = b_j` is known for
earlier stages, `x_0 = Σ θ_j u_j` with `θ = argmin ‖b_i − Σ θ_j b_j‖` costs
no operator application. On one D7 step the initial residual of stages 2–8
drops to 0–13% of `‖b_i‖` and the Arnoldi columns of the step fall from
41→26, 74→53 and 175→139 at `h = 0.002, 0.01, 0.05` (−37%, −28%, −21%).
This is the size of gain the ledger found for shared bases (L-0315: 1.12–
1.78×); a start vector alone cannot beat GMRES's linear rate.
**[P]** RL-N4: projection start in the Krylov crate, keyed on "same `W`".

## T5. How tight must a Rosenbrock stage solve be

**[D]** A Rosenbrock step has no Newton iteration, so a stage residual
`r_i` enters the step as `δu_i = W⁻¹ (r_i + Σ_{j<i} (c_ij/h + a_ij J) δu_j)`
(first order), and `δy = Σ b_i δu_i`. The embedded estimate `u_8` is
polluted by `δu_8` in the same way: beyond a threshold the controller
reacts to algebraic noise. The quantity to bound is `‖W⁻¹ r_i‖` in the
controller's weighted norm, i.e. the residual transported to the output
(FRG LIV.D, eqs. 608–616 [I]); a relative residual `‖r_i‖ ≤ ε ‖b_i‖`
bounds it only through `κ(W)`.
**[D, MathHarness]** *Guard.* If the transported error obeys
`e ≤ ρ + κ (e + ε)` with `0 ≤ κ < 1` then `e ≤ (ρ + κ ε)/(1 − κ)`: the
numerator identity `ρ + κ ε − e (1 − κ) = (ρ + κ (e + ε)) − e` is claim
`Cb8262783ad` (`PROVED_EXACT_CERTIFICATE`); the conditional inequality
itself has ledger status `TESTED` (claim `C13934ded5f`: no counterexample,
proof search open), and follows from the identity by dividing by
`1 − κ > 0`.
**[T]** *Sweep* (`data/inner_tolerance_sweep.jsonl`; 7 cases × 3 tolerances
× 4 factors, inner `= factor·rtol`, routed `= 1e-10`): factor 0.01 keeps
the end-point error within 1.18× (`rtol ≤ 1e-6`) and 2.68× (`1e-4`) of the
routed run with a median 20–24% fewer columns; 0.1 moves it by up to 6.6×
and saves 29–33%; 1 moves it by up to 35×. On D7 alone the error and the
step sequence are flat up to inner `= rtol` and degrade from `10 rtol`.
**[D]** The spread across cases is the missing `κ(W)`: problems whose
achieved error is far below `rtol` (A2, A7 at `1e-4`) see the algebraic
error first.
**[P]** RL-N5: stop on the left-preconditioned residual in the WRMS norm
(`frg_inner_budget.rs` already holds the budget algebra); the relative
factor is the interim, conservative control.

## T6. Events: grazing and the cost of exactness

**[T]** E5: the sampled locator misses the four sub-step double crossings
that the polynomial path and Julia find; no arm of any code reports the
tangential event. The polynomial path costs 105–128 ms against 0.13–0.33
ms because every coefficient operation normalizes a big rational by GCD.
**[D]** The coefficients are binary floating-point numbers, hence dyadic
rationals: sums and products stay dyadic, and a GCD is never needed
(normalization is a shift). Exactness is needed only where a
floating-point enclosure cannot decide a sign.
**[D]** A tangency is not a root-counting question in floating point: the
computed extension has either two close roots or none. The decidable
statement is "the step contains an extremum of `g` with `|g| ≤ τ`", a
sign change of `g'` together with an enclosure of `g` at the critical
point.
**[P]** RL-N6: interval filter → dyadic exact fallback; touch events as
certified near-tangencies with a declared `τ`.

## T7. Explicit order (A10)

**[T]** A10 is non-stiff and smooth; DOPRI5 needs 3,869 steps at
`rtol = 1e-9`. The best external arms are order 7–8 codes (3.75× at the
`1e-8` target). The loss grows with the target accuracy (1.91×, 2.25×, 3.75× at `1e-4`,
`1e-6`, `1e-8`), which is the signature of an order gap: **[I]** steps
scale as `tol^{-1/p}`, so at stringent tolerances an order-8 pair with 12
evaluations per step overtakes an order-5 pair with 6.
**[P]** RL-N7: DOP853 (12 stages, 7th-order extension) as a registry
method with the existing explicit API; not implemented in this run.

## T8. The eight sequential stages

**Proposition T8.1 [D].** The stage coupling of a Rosenbrock method with
one `γ` cannot be decoupled by a change of stage variables unless it is
already decoupled. *Proof.* A decoupling `T` would diagonalize the
lower-triangular pencil `(I/γ − C) − z (I + A)`, whose only eigenvalue is
`1/γ`; a diagonalizable matrix pencil with one eigenvalue is a multiple of
the identity pencil, i.e. `C + A/γ = 0`. ∎ For RODAS5P `C + A/γ ≠ 0` and
both `A` and `C` are full strictly lower triangles [T], so the dependency
depth is 8. The Butcher transformation that makes Radau stages parallel
has no analogue here.

**[T] Where the stages cost.** Direct routes: the eight back-solves are
24–26% of a banded run (C1/C2) and about a tenth of a sparse one (C4);
the factorization and the model dominate. Stage concurrency cannot exceed
`1/(1 − p)` with those `p` (≤ 1.35× banded, ≤ 1.11× sparse). Matrix-free
routes: the stage solves are the run.

**[D] What can run wide.**
(a) *Inside a stage*: the Arnoldi step (dot products, updates) and the
operator; this run's kernels are the single-thread version of that width
(1.4–1.9× on D7, container, minimum of seven repeats).
(b) *Across stages, same `W`*: projection starts and recycling (T4).
(c) *Across stages, by prediction*: evaluate `f(Y_i)` at predicted stage
values concurrently and correct (the stage-lattice result of 2026-11-24,
`FixedWidth2`); the correction sweep is what keeps the order.
(d) *Another method*: peer or parallel-Rosenbrock methods with a
diagonalizable coupling (`selection/peer.rs`); a different method, not
RODAS5P.
**[D]** For linear autonomous problems stage 2 needs no solve at all
(T4), a 1/8 saving that every Krylov route can take as a start vector.

## T9. The original ideas across solver families

See `IDEA_SOLVER_MATRIX.json`. The rule of thumb that the matrix encodes
[D]: an idea survives in a family when it is restated in that family's
*linear-algebra contract* — Rosenbrock (one `W` per step, eight solves),
BDF/Radau (Newton with a lagged `W`), explicit (no `W`), exponential/IMEX
(a fixed linear part), matrix-free (an operator and a transported
residual).

## T10. Sphere, 2D and 3D

**[T] Across-pole stencils keep the order.** On a cell-centred
latitude–longitude grid the ring across the pole is the ring itself
shifted by `π` in longitude. A fourth-order Laplacian with two such ghost
rings has truncation order 4.00 in `L2` and in the maximum norm on `Y_10`,
`Y_22`, `Y_32` (grids 16×32 … 96×192); a second-order closure in the two
rings next to each pole gives order 3 (`L2`) and 2 (max) and `L2` errors
20–100× larger at 24×48. This is a finite-difference model of the polar transition
ring, not the frozen FV operator.
**[D]** With that closure the sphere operator stays block-circulant in
longitude: a DFT in `φ` leaves one pentadiagonal system in `θ` per mode,
so the diffusion stage matrix has a direct `O(n log n)` solve (the `r = 2`
analogue of `SeparableStages`).
**[D]** On Cartesian SBP grids the boundary closures break the DFT but not
the tensor structure `A = A_x ⊗ I + I ⊗ A_y (+ …)`: fast diagonalization
with the 1D eigen-decompositions solves `(I/(hγ) − A) u = b` exactly in
`O(n^{1+1/d})`.
**[P]** RL-N8 (across-pole FV4 operator and its separable client), RL-N9
(tensor fast-diagonalization client for SBP4). **[O]** Whether the
D2/D3 "bilinear interpolation parity bias" is entirely in the benchmark's
reference projection (`mol_suite.rs`) was not re-derived here.

---

## Addendum, revision 2 (2026-12-07): prior results on T4 and T5, a probe, a correction

Data: `data/vr1b_lineage_probe.jsonl`, `data/vr1b_lineage_probe_routed_kernels.jsonl`,
`data/d7_matrix_free_decomposition_container.jsonl`. Numbers are recomputed by
`verify_run.py` (`RUN.json`, `revision_2.headline`). Container, stable toolchain; the two
probe files are identical, wall time apart, on the owner host with the pinned 1.94.1.

**A1 [I] T4 was not new, and its precedent is negative.** VR2-A
(`docs/vigilode_vr2a_current_w_projection_20261129`) built a start vector from completed
stage solutions and their images under the current `W`, with every extra image and guard
charged. Against P1 on the eight VR1-B problems it cut Arnoldi columns by 39.3% at about
equal JVP totals, and it was rejected: same-tolerance errors reached 438–702 times P1's,
on the nonnormal block and on the damped oscillators at `rtol = 1e-9`, with every local
residual test passed. Its closing note asks that later work take the images from
`W u = b − r`. The ledger rows on shared bases and current-W recycling (L-0106, L-0209,
L-0315) are FAIL under their frozen rules; revision 1 cited L-0315's range without its
verdict. T4's own evidence is a column count on one step; no global error was measured.
Status of the projection start: **N** in the form VR2-A tested; **C** in the form of
RL-N4 (images from the residual identity, under an admissible stop).

**A2 [I] T5 restates a budget the repository already carries.** The matrix-free driver
holds coupled WRMS stage targets with stage transfer constants and a nonnormality guard
(`StageTargetPolicy`, ALG01–ALG06), and FRG transpose-weighted stage tolerances
(`set_frg_current_w`, `frg_inner_budget.rs`, V03-N05/N11). Verdicts: `CoupledGuarded`
within 1.5 times the dense twin on 29 of 31 cells, 37.1 and 4.4 times on vig1b-k20
(L-0090, L-0093, FAIL); `CoupledGuarded2` 30 of 31, 4.18 times on one (L-0094, FAIL);
V03-N11, 108 runs: baseline retained, no frozen performance candidate. The derivation of
T5 stands [D]; what it does not have is a stopping rule that passes those cells.

**A3 [T] The relative-factor control of revision 1 fails the registered rule.** On the
VR1-B corpus (8 cases, 4 tolerances; end-state metric; dense twin with the Jacobian
assembled from the JVP):

| arm | cells above 1.5× twin | cells above 3× P1 | largest error/rtol | JVP total |
|---|---:|---:|---:|---:|
| S | 0 | 0 | 0.582 | 830,174 |
| P1 | 2 | 0 | 0.582 | 164,026 |
| factor 0.01 | 8 | 2 | 0.583 | 150,073 |
| factor 0.1 | 16 | 8 | 0.629 | 145,880 |
| factor 1 | 20 | 19 | 1.70 | 144,798 |

S and P1 reproduce the VR1-B record (790,640 / 124,506 columns). P1's two cells are the
known ones (stiff 22.3 and nonnormal 2.18 at 1e-9). Factor 0.01 adds six — the stiff
diagonal case at 1e-3, 1e-5, 1e-7 (56.1, 5.67, 2.56), box2 at 1e-3 and 1e-5, allen at
1e-3 — for 8.5% fewer JVPs in total. All of its errors are below `rtol`: the rule it
breaks compares with the twin, and the stiff diagonal case is where the twin is far more
accurate than asked (T5's remark on the missing `κ(W)`, now with the case that shows it).
At the routed inner tolerance the coupled entry with strict kernels is P1 bit for bit on
the 32 cells, and with reassociated kernels it exceeds 1.5 on the same two cells only
(largest error ratio to P1: 1.13).

**A4 [T] Where the D7 factor comes from** (`rtol = 1e-6`, container, minimum of 14
samples): column test 4.65; reassociated kernels 1.55; loosened tolerance (0.01) 1.35.
Column test and kernels at the routed tolerance: 7.24 over the shipped policy; with the
loosening 9.80. The part that passes the registered rules no worse than P1 is the first
two factors.

**A5 [correction] The sweep's reference arm.** In T5, "routed = 1e-10" is wrong for the
`rtol = 1e-4` rows: the reference arm `mfc=0.0001` ran `1e-8` there (clamp
`[1e-10, 1e-3]`). The ratios quoted at 1e-4 (2.68, 6.60, 35.3) are against `1e-8`. The
numbers in `RUN.json` are unchanged; their description was wrong.

**Consequence.** The registered matrix-free variant is P1 with reassociated kernels at the
routed tolerance (RL-N2). Whether any coupling of the inner tolerance can be admitted is
the question of RL-N16, asked on the corpus where the earlier attempts failed.
