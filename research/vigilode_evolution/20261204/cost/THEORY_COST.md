# Cost lane: exact periodic CSC lowering to the existing spectral resolvent

Base: a890b8c9f7f68765897f9856f6bcdceb74cb943e. Scope: current cost repair, not a new original-DAG node or a production selector. Theory status: **derived and finite numerically checked**. Native implementation/performance requires C5–C10 evidence.

## R1 — Calculable question and acceptance

Can an explicitly declared constant scalar periodic diffusion matrix, already supplied in canonical CSC form, be lowered to the existing separable kernel after checking *all coefficients*, removing repeated sparse LU refactorization without changing the represented semidiscrete operator? Preserve original G0, tableaux, tolerances and driver choices. The user-selected cost lane may optimize an opt-in backend; it cannot claim a new solver order or universal speedup.

Acceptance: reject every false geometry/rate/coefficient declaration before any solve; match true shifted-system residuals, requested-grid trajectory errors and scientific work contracts; audit allocations separately from plain timings; compare 3 warmups + 15 alternating paired blocks per fresh/reuse lifecycle at predeclared actual-error target 1e-6. H08 is now a targeted repair case, not an unseen holdout.

## R2 — Reused evidence and primary implementation sources

The previous profile's H08 is a 28×36 constant periodic diffusion grid, n=1008, with nonlinear central advection/reaction in F and constant diffusion in L. The profile factory nevertheless supplies SparseDirectImexLinear(...FlopThreshold). Existing outer code already retains symbolic LU, numeric scratch and solve scratch; identical shift bits already skip refactorization. Therefore adding another outer cache would duplicate existing behavior.

faer 0.24.4 supernodal numeric LU creates fresh local contribution work for each numeric factorization: src/sparse/linalg/lu.rs, function factorize_supernodal_numeric_lu, around its contrib_work construction. Its temporary vectors are not the retained outer MemBuffer. The prior 4,902 sampled-reuse allocation requests are aggregate profile observations; this source explains a concrete repeated-allocation mechanism but is not an attribution of every request.

Existing modules to reuse are DiffusionGrid, SeparableStages, DeclaredKernel/BoxKernel, SeparableImexLinear and the checked original CSC descriptor. RustFFT 6.4.1 process_with_scratch uses caller-owned scratch; its convenience process allocates scratch. The existing BoxKernel uses the former and already holds plans, buffers and mode symbols. Cargo.lock pins faer 0.24.4 and rustfft 6.4.1.

Primary references:
- https://docs.rs/rustfft/6.4.1/rustfft/trait.Fft.html (scratch contract)
- https://docs.rs/rustfft/6.4.1/rustfft/ (unnormalized transforms and 1/N forward/inverse normalization)
- https://www.cs.cmu.edu/~quake/robust.html (Shewchuk's exact expansion arithmetic and implementation; IEEE binary64 rounding assumptions)
- Local pinned faer source and repository sources, hashes in SOURCE_MAP.json and R7_CHECK.json.

## R3 — Assumptions and conventions

D=1,2,3, scalar field, cells n_a≥2, all directions periodic, x/axis0 fastest:
j = x0 + n0*x1 + n0*n1*x2.
Rates r_a=κ_a/(Δx_a)^2 have units 1/time and are finite nonnegative binary64 values. L has units 1/time, shift σ=hγ has units time, W=I−σL is dimensionless. Identity mass. No reaction, variable coefficients, spherical geometry, nonperiodic boundaries, nonsymmetric drift or multiple coupled components are admitted by this new entry.

The semantics are the exact real linear map represented by the supplied f64 coefficients, distinguished from floating evaluation of that map. The constructor validates canonical CSC first and all nonzero entries, not just selected vectors. Explicit signed zeros may be omitted or retained without changing the map.

A particularly important distinction is the diagonal: a rounded sum such as −0.6000000000000001 with rates .1,.2 is **not** exactly −2(.1+.2) when all three f64 numbers are interpreted as exact reals. Its row residual is −1/18014398509481984. The route must refuse that matrix rather than silently change its constant mode.

## R4 — Concrete competing constructions

1. Retain generic sparse LU: Wσ=I−σL, one numeric factorization for each changed shift; strong general scope, but repeated backend temporary allocations and factorization work remain.
2. Force simplicial LU: same algebraic W but a different factorization path and rounding; potential allocation reduction with uncertain runtime, not selected because a known exact structured inverse is already available.
3. Checked spectral lowering: all coefficient equality → one retained Fourier plan → pointwise inverse of the exact discrete symbol. Selected only with explicit declaration and successful constructor admission.
4. Vendor faer's temporary contribution workspace: potentially useful for generic unstructured systems, broader dependency patch and memory-retention policy; deferred from this bounded repair.

No case ID, prior timing or reference solution participates in native backend admission.

## R5 — Constructive derivation

For periodic index x,
(Lu)_x = Σ_a r_a (u_{x−e_a}−2u_x+u_{x+e_a}).
At n_a=2, the two neighbors coincide, so the stored off-diagonal is 2r_a. The checker aggregates these duplicate edges before comparing a CSC column.

Let v_k(x)=exp(2πi Σ_a k_a x_a/n_a). Then
v_k(x±e_a)=exp(±2πi k_a/n_a)v_k(x), and
λ_k=Σ_a r_a[exp(−iθ_a)−2+exp(iθ_a)]
   =−4Σ_a r_a sin²(πk_a/n_a).
The unitary tensor Fourier matrix Q therefore obeys L=Q* diag(λ_k) Q.

For finite σ≥0, the exact represented matrix has
Wσ=Q* diag(1−σλ_k) Q,
x=Q* diag(1/(1−σλ_k)) Q b.
All denominators are ≥1. Thus Wσ is positive definite, ||Wσ^−1||2≤1, and κ2(Wσ)≤1+4σΣ_a r_a. At σ=0 return b exactly. At k=0, λ0=0, so the inverse preserves the constant mode and total mass in exact arithmetic. For residual ρ=b−Wσ x_tilde, ||x_tilde−x||2≤||ρ||2. This is an algebraic stability bound, not a certified floating FFT error estimate.

The existing kernel implements (zI−L)x=zb with z=1/σ and manually normalizes forward/inverse FFT by 1/N. The native method rejects a positive subnormal shift whose reciprocal is not finite, per its existing supported binary64 range. Mode symbols, divisions, FFTs and output arithmetic still round; actual original-CSC residuals are required in native tests.

Admission of exact diagonal balance uses TwoSum growth of a nonoverlapping expansion. For a,b, s=fl(a+b), b_v=fl(s−a), a_v=fl(s−b_v), e=fl((a−a_v)+(b−b_v)); under binary64 round-to-nearest without reassociation and no intermediate overflow, s+e=a+b exactly. Grow the expansion across [diagonal,r0,r0,...] and remove zero components. An empty expansion proves exact zero. Nonfinite intermediate values conservatively refuse admission. Only setup executes this check.

## R6 — Independent checks and limits

Parent independently checked the Fourier sign, nonnegative denominator, inverse norm and duplicated n_a=2 neighbors before coding authorization. The source's represented-row convention distinguishes exact real edge rates from rounded RHS evaluation. Python Fraction provides an independent rational check of the proposed expansion predicate.

No continuum-error, nonlinear order, tolerance-to-global-error, new method, fastest-solver or certified interval conclusion follows. The existing IMEX method still uses its own requested-output interpolation and adaptive local estimator. Error/source permissions remain unchanged.

## R7 — Actual bounded calculations

r7_cost_check.py uses Python standard library only, a 512 MiB address-space cap and 20 CPU-second cap. R7_CHECK.json records 78 Fourier eigen/resolvent checks across six 1D/2D/3D shapes, including H08, and 2,048 seeded exact expansion comparisons against Fraction. All final checks completed.

The first check used unnecessarily large phase arguments for H08's (35,27) Fourier mode, obtaining 4.426353373200118e−12 against the fixed 2e−12 bound. R7_CHECK_001_FAILURE.json and source001 preserve it. Replacing the phase by exact integer-modulo equivalent per-axis phases fixed reference angle-reduction error; bounds and selected modes did not change. This was a lightweight verification implementation issue, not a spectral-method counterexample.

## R8 — Scientific decision

Adopt the checked spectral lowering for native implementation as an explicit, conservative constructor. Retain sparse LU as the generic baseline and caller choice. Expected asymptotic work: one admission O(nnz+ND) at setup, retained plan setup, per changed shift O(1) preparation for a nonnegative diffusion spectrum, and per solve O(NΣ_a log n_a) Fourier work plus O(N) division. No assumption that asymptotic work is measured speed. Numeric factorization counters on the old generic route and prepare counters on the spectral route retain their native meanings.

## R9 — Computational contract

Proposed public signature, within existing SeparableImexLinear:
from_checked_sparse_periodic_diffusion(
    linear_part: &SparseLinearPart,
    cells: &[usize],
    rates: &[f64],
    rows: SpatialRows,
) -> Result<Self,SolveError>.

Admit only D=1..3, matching array lengths and product dimension, finite nonnegative rates, canonical matrix, all exact off-diagonal coefficient/structure equalities and exact diagonal balance. Refuse incorrect layout, a changed coefficient (including 1 ULP), extra nonzero, wrong BC, malformed CSC, invalid shape/rate and exact-balance counterexample. Construct unit-cell computational grid with lengths=cells and diffusivities=rates so the stored rates are unchanged; physical rates were already supplied by the caller. This is an index-coordinate representation of the same semidiscrete map, not a change in physical problem.

Files: crates/vigilode/src/imex_spatial.rs; new crates/vigilode/tests/checked_periodic_imex_contracts.rs; new cost profiling examples and cost campaign scripts. Existing fixture/model source files remain untouched; a new example may include the frozen model file read-only.

C tests: admission positives 1D/2D/3D and degenerate two-cell axes; negative declarations; finite original-CSC residual + direct-LU comparison over shifts; σ=0; repeated/changed shifts; mass/constant mode; guarded allocator count in apply/prepare/solve after setup. Finite campaign: H08 q12, rtol1e−8, atol1e−10, Off interior, fixed reference and 1e−6 actual-error admission, fresh/reuse separately, plain paired timing and separate allocator audit.

## R10 — Checkpoint

The selected R1–R10 cost theory unit is complete with the explicit finite scope above. C1–C10 may now implement and test the route; no runtime or speed claim is made at this checkpoint. Long-term mutation should consume this route by operator capabilities and measure true residual/cost ablations, preserving this refusal and exact-operator contract.
