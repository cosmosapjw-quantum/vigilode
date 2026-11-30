# VigilODE current-source mapping for the FRG application cycle

2026-11-30, Asia/Seoul. Scope: R2/R3/R9 source and consumer mapping for one VigilODE-only theory cycle. `skill_context_used`: PhysMath Research Loop 1.3.0, actually read `SKILL.md`, `references/THEORY_LOOP.md`, `references/POLICY_INTEGRATION.md` from `/home/agent/.codex/plugins/cache/created-by-me-remote/physmath-research-loop/1.3.0/skills/physmath-research-loop/`; parent `WORK_SCOPE.md`; D8 source report and selected immutable snapshots. No recursive delegation. No repository mutation, build, solver execution, numerical experiment, or performance measurement.

## 1. Current source boundary

Both remote refs were re-resolved through GitHub GET on this date:

| Role | Remote ref | Exact commit |
|---|---|---|
| Public default baseline | `main` | `8d0c79184e09efb5bdadc24a6315c60a71a44264` |
| Actual advanced-module consumer inspected here | `research/switcher-v2-20261103` | `933922495045796c99c530b0f1f1efd8fec83ed0` |

These equal the D8 source boundaries. Eleven relevant immutable D8 snapshots were reused after checking their SHA-256 against the earlier source manifest. Four additional complete source files were fetched by exact commit and checked against their returned Git blob hashes. The new bundle's `evidence/current_sources/SOURCE_MANIFEST.json` records 15 files (439,824 bytes); `main_ref.json` and `research_ref.json` preserve actual current ref responses. This is **BYTE_IDENTITY** evidence for the source inputs, not proof of solver correctness.

The user's local checkout, uncommitted work, and other development branches were not inspected. Statements below concern the pinned research commit. Research `AGENTS.md` returned 404. `CLAUDE.md`, blob `3160d57819329cb1f514889056944104af6fa0a1`, concerns coding-agent task gates and append-only project ledgers. No gate or ledger mutation was invoked because this task constructs an external theory handoff. No blanket permission or policy override is inferred from that file.

One attempted recursive tree fetch failed with transport closure. A smaller source-directory GET succeeded and supplied the additional module paths. That transport failure has no scientific consequence; it does mean no exhaustive repository inventory is claimed.

Base URL for every source below:

`https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/`

## 2. Existing mathematical contracts that the new work should reuse

### 2.1 The concrete adaptive stage consumer

`crates/rodas5p-integrators/src/integrate.rs`, blob `02282136fb16376406a92de360596a36a965d6ce`, function `sequential_matrix_free_adaptive_inner`, is the primary target. It calls `sequential_matrix_free_step_with_inner_forcing_and_residual_accounting`, passes the live Krylov state and outer tolerance parameters, and tests the returned endpoint/error report.

At each attempt it clones a Krylov snapshot. On a retryable failure or ordinary rejection it restores that snapshot. The physical pair `(t,y)` also remains at its accepted start. In contrast, counters, diagnostics, controller rejection history and proposed next step evolve. Therefore a rejected attempt is **not** the identity on full solver state, even though it does not advance physical time. A sequence of attempts, rather than just accepted endpoints, is the natural word space for a controller-preserving quotient.

Outer acceptance is the conjunction of `report.accepted`, `error <= 1.0`, and finiteness of every new state component. The source also has representability and endpoint/output clipping conditions: minimum-step logic, `t+h==t`, `OutputCollector::limit_step`, `adaptive_end_step`, maximum attempts and retryable versus terminal failure. A theorem involving only the scalar embedded threshold proves preservation of that threshold, not the whole driver branch.

`crates/rodas5p-integrators/src/g4_s5b0_inner_tolerance.rs`, blob `297905e37d425a26d40a479cfeae6514df717a92`, explicitly labels

\[
\tau_{\rm limit}={0.1\over\|b\|_1}\min(1,\mathrm{err})^{6/5}
\]

as a per-stage residual heuristic. The useful extension is to supply separate main, embedded and dense-output contamination bounds using D8's triangular stage transfer, and then transport those bounds over an admitted attempt word. The source does not itself identify the heuristic with a global output error bound.

### 2.2 Actual mass-form stages and signs

`crates/rodas5p-integrators/src/sequential.rs`, blob `1e5e94d7b02e6846bc425036981cb2169a7c0efb`, uses K-stage coordinates:

\[
D=M-h\gamma L,\qquad Y_i=y+\sum_{j<i}\alpha_{ij}k_j,
\]
\[
Dk_i=h f(t+c_i h,Y_i)+hL\sum_{j<i}\Gamma_{ij}k_j+h^2g_i f_t(t,y).
\]

`btilde` is already the difference/error row; dense rows in these coordinates carry no further factor of `h`. The supplied frozen operator is not automatically the exact Jacobian of the physical field.

For `r_i=rhs_i(khat_<i)-D khat_i` and `d_i=k_i-khat_i`, D8's exact identity is

\[
Dd_i=r_i+\sum_{j<i}h(\alpha_{ij}\mathcal J_i+\Gamma_{ij}L)d_j.
\]

Use this residual sign consistently when interfacing any new residual provider. Endpoint, embedded error, and a dense-output value are distinct linear reads of the stage vector.

### 2.3 Frozen metrics and actual acceptance scales

`crates/rodas5p-core/src/norms.rs`, blob `1e8b3c844d7ccbc7bbde221fa7379ee1d79a4aa5`, defines

\[
s_i=\mathrm{atol}_i+\mathrm{rtol}\max(|y_{0,i}|,|y_{1,i}|),\qquad
\|e\|_{s,\mathrm{RMS}}=\left({1\over n}\sum_i(e_i/s_i)^2\right)^{1/2}.
\]

The strict iteration `wrms` requires positive scales. The endpoint `step_error_wrms` permits zero scales, interpreting exactly zero error as zero and every nonzero/NaN error as infinite. Any positive-definite metric argument must either assume a positive scale lower bound or split zero-scale coordinates into exact constraints. Perturbing `y1` perturbs the norm itself; bounding only the embedded vector in a single arbitrary scale does not bound the actual accept/reject quantity.

`crates/rodas5p-core/src/residual_gain.rs`, blob `437762568130f7f15b31845296e82408d7bfe076`, supplies `FrozenMetric`, `LinearTargetId`, `ResidualGainWitness`, `VerifiedCorrection`, and `GainEvidence` with separate Verified/Estimated/Unavailable outcomes. The target identity binds matrix or shifted-operator data, frozen metric, model epoch, assembly uncertainty, and structural declaration. `LinearTargetId::shifted` targets `I-hγJ`; general `M-hγL` needs its own represented target or a proved mass normalization.

The inspected small dense witness construction is limited to `n <= 8`; its availability is not a generic matrix-free resolvent theorem. A Verified correction concerns one linear system's actual RHS. It must still pass through the stage dependency graph and the selected output row.

Existing `VerifiedCorrection::transport_to` applies the diagonal scale transport factor `max_i(s_old_i/s_new_i)` to vectors and includes the reverse factor where an operator gain needs it. A new FRG connection should reuse this concrete metric transport.

### 2.4 The controller is already a data-bearing machine

`crates/rodas5p-integrators/src/adaptive.rs`, blob `f94721da75de6cf6d2bae9171cb33a9f4328077d`, stores `previous_accepted_error`, `previous_step_ratio`, `last_rejected_trial`, `last_accepted_step`, and `rejection_pending`. These enter PI, H211b and predictive controllers. Output-clipped informative steps update history differently from uninformative slivers; the latter preserve history and pending rejection while returning the requested step.

Thus a physical-state-only quotient generally fails to define the next attempt map. A sufficient full state for the relevant contract includes `(t,y,h,controller,Krylov/reuse state,output schedule cursor,model epoch,route state)` and whichever diagnostics/work counters are declared observables or affect guards. State can be reduced when a specific future-read equivalence has been proved; not every implementation byte must be retained.

`crates/vigilode-coupled/src/switching.rs`, blob `5215a4fbbb52ed88e23e0346789430ed0a0d665b`, has the protocol `prepare(h,y,epoch); skip(); attempt; observe(receipt)`. Guard data include model epoch, step ratio, reference age, state dimension and normalized displacement; routing also depends on stored protected work reference, cooldown and reentry information. The current source already swaps ownership of the exact pending/reference snapshots. That previous optimization is not a new outcome of this cycle.

Source-specific extension: define an admissible word by these actual guards, give a margin bound for each selected continuous guard, and carry discrete identity/epoch/dimension checks exactly. The finite phase graph alone has less information than the actual machine.

### 2.5 Residual-first coupled correction already preserves iterate/epoch provenance

`crates/vigilode-coupled/src/residual_first.rs`, blob `95818cdc77b9baff8f301eb7f251c1a2149c52cb`, keeps `Projection { residual, relative, affine, states }`. Saved physical stage states belong to the same iterate and epoch as the residual. A derivative is requested only after the residual fails the stop test; the full-space validation remains in the parent solver after projected convergence.

The projected residual here is `affine*z-rhs-lambda*hg*projected_remainder`, i.e. target-left minus target-right, the opposite of the D8 `rhs-D*khat` convention. A composed error formula must negate or otherwise translate it explicitly. A small projected residual alone does not enclose a full-space stage residual. It is useful for iteration decisions; a final physical error certificate needs the existing full-space validation and the appropriate lift/projection defect.

## 3. Important existing providers newly inspected in this cycle

### 3.1 Full-slab metric growth already has a source module

`crates/rodas5p-core/src/nonnormal_observers.rs`, blob `b513ef3b5bb9ce5310286379feea43af26b82fdd`, implements fixed and moving metric observers. The moving-metric expression is

\[
\mu_H(t)=\lambda_{\max}\left[{1\over2}H^{-1/2}(\dot H+J^TH+HJ)H^{-1/2}\right].
\]

It also implements metric jumps with factor

\[
\gamma_{-\to+}=\sqrt{\lambda_{\max}(H_-^{-1/2}H_+H_-^{-1/2})}.
\]

`MovingHMetricObserver`, fixed point samples and continuous-QR diagnostics are explicitly `SampledDiagnostic`. `ValidatedSlabEnclosureObserver::step_slab_2x2(dt,j_slab,h_slab,hdot_slab)` takes full continuous-slab enclosures, checks the required SPD bounds through the enclosure helpers, and computes outward growth bounds. Its status enum is `Certified`. The inspected validated interface is **2 by 2**; a theorem for arbitrary dimension needs a separate provider, even if its mathematical formula is dimension independent.

Two caller obligations remain decisive for a nonlinear global error bound: (i) `j_slab` must contain every Jacobian on the relevant state tube or all mean Jacobians between compared paths, not merely the Jacobian on sampled trajectory points; (ii) successive metric enclosures and `hdot_slab` must describe one admissible metric path, or an actual metric change must use the jump interface. The source's status label presupposes truthful input enclosures. This source read does not verify its arithmetic implementation by execution.

FRG extension: compose this existing slab-growth witness with stage residual/output witnesses, boundary connection defects and an explicit tube-containment proof. Do not present the logarithmic norm formula, its `Hdot` term, or the metric jump factor as newly introduced to VigilODE.

### 3.2 Signed adjoint errors already have a local example

`crates/rodas5p-core/src/laguerre_adjoint.rs`, blob `f534cdf1e2c7d60f0d2c59d575fa29e97d3067fa`, uses a backward polynomial recurrence to express the signed final output error as a sum of weighted local recurrence defects. Bernstein coefficients and directed interval subdivision enclose the weight polynomials on the specified spectral interval. `laguerre_adjoint_envelopes_interval` handles interval coefficient data; `EnvelopeKey` binds degree, interval coefficient identity, extent, depth, proof version and resource limits.

The file explicitly separates recurrence error from truncation, coefficient, summation and normalization errors; a total polynomial-action status remains EstimateOnly until every necessary component is verified. The useful new theoretical connection is the same exact backward defect identity across the stage/step/connection graph and final goal, with each error component injected once at its actual location. It should reuse the existing signed-cancellation idea and evidence separation.

### 3.3 Transformed coefficient error already has a typed provider

`crates/rodas5p-core/src/transform_bound.rs`, blob `351f60bb58a99f9ddaa52d024c7a7281505febf6`, bounds perturbations in stored phi-combination weights by `sum_k C_k ||delta_k||`. Verified operator classes are nilpotent (declared finite polynomial behavior checked from the pattern) and dissipative (signed symmetric-part bound). Other classes return `Unbounded`. `ExpBound` keeps a mantissa and integer exponent so a mathematically positive tiny bound is not silently discarded by underflow.

This is a precise existing route for injecting representation/rounding defects into an output error contract; it is not a generic nonlinear coordinate-covariance theorem.

## 4. Algebraic/localization interface and the concrete distinction to preserve

`crates/rodas5p-integrators/src/polynomial_resolvent.rs`, blob `b711a7f0a74c406e01b45930877dc9e98e3db52a`, defines `DeclaredPolynomialResolvent` from a declared full-space polynomial relation `q(B)`, bounds on `||q(B)||_inf` and `||B||_inf`, and a strict normalized `q(1)` margin. Its identity is

\[
(I-B)p(B)=I-q(B)/q(1),\qquad \eta=\|q(B)\|/|q(1)|<1.
\]

Then `||p(B)||/(1-eta)` is a conditional inverse bound. `apply_checked` evaluates the original-space residual before committing an output. The floating bound arithmetic is explicitly conditional, not an outward total certificate. The structural exchange provider binds a live scaled provider to the witness. Exact refinement has `r_next=q(B)r/q(1)`.

This directly supports a localization interpretation: denominator invertibility is an analytic and algebraic domain condition. A quotient or symbolic relation should not remove its explicit margin or replace full-space relation validity by a few vector probes. The correct new claim would relate a declared observation algebra/relation and allowed rational step maps on a specified localization; it does not turn arbitrary adaptive solver branches into polynomial endomorphisms.

`crates/rodas5p-core/src/invariant_module.rs`, blob `a6ee97ce01b5ceac06d8dc79c3b9be5fadafd589`, uses an admitted chart `x=V(I-alpha H)^{-1}Wb`, encloses `WV-I` and `BV-VH`, tracks amplification, and verifies the original-space residual under its dissipativity assumptions. Jordan multiplicities are retained. The image-invariance relation `BV=VH` is not a global quotient relation `WB=HW`. For the candidate residual one must retain `(I-VW)b`; a right-hand side outside the chart is not handled by image invariance alone. A nonlinear observation-algebra quotient and a trial-space chart are different objects with different proof obligations.

## 5. Project handoff priorities justified by these sources

| Priority | Existing consumer/provider | New mathematical connection needed | Implementation acceptance obligation later |
|---|---|---|---|
| 1 | sequential adaptive inner forcing + residual gain | stage- and output-specific defect transfer; true nonlinear bound/tube | bind target/epoch/metric; match signs; main and embedded channels; same source stages |
| 1 | endpoint norms + adaptive controller | actual-metric guard margins and complete attempt-state relation | preserve all selected branch predicates and controller history; rejected work remains charged |
| 2 | slab growth observer + dense output | whole-slab residual/tube to final goal, with jumps/connections | full tube Jacobian enclosure and metric compatibility; identify limited 2x2 provider scope |
| 2 | coupled residual-first + invariant module | projected iteration residual to full-space physical residual and selected outputs | same iterate/epoch provenance; lift/projection defect; original-space residual |
| 2 | polynomial resolvent | rational/localized observation maps with denominator margin | exact relation witness or enclosed defect, true original-space residual, separate bound status |
| 3 | Laguerre adjoint/transform bounds | signed goal-directed composition across multiple kernels | keep all local error components distinct; final total status only after every required component |

The intended handoff is a theory contract and suggested implementation location. None of these new compositions was implemented or runtime-verified here. Existing code comments and tests are source evidence, not executed validation. A successful derived theorem can be handed off with these exact interfaces without widening its assumptions to all live callbacks or all adaptive histories.

## 6. Direct links for parent citations

- [Sequential adaptive driver](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-integrators/src/integrate.rs)
- [K-stage implementation](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-integrators/src/sequential.rs)
- [Adaptive controller](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-integrators/src/adaptive.rs)
- [Endpoint/iteration norm distinction](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-core/src/norms.rs)
- [Residual gain witness](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-core/src/residual_gain.rs)
- [Guarded switch state](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/vigilode-coupled/src/switching.rs)
- [Residual-first coupled correction](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/vigilode-coupled/src/residual_first.rs)
- [Full-slab and sampled growth observers](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-core/src/nonnormal_observers.rs)
- [Signed Laguerre adjoint bound](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-core/src/laguerre_adjoint.rs)
- [Transformed coefficient bound](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-core/src/transform_bound.rs)
- [Polynomial resolvent](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-integrators/src/polynomial_resolvent.rs)
- [Invariant module](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/crates/rodas5p-core/src/invariant_module.rs)
- [Existing dynamics and symbolic execution theory](https://github.com/cosmosapjw-quantum/vigilode/blob/933922495045796c99c530b0f1f1efd8fec83ed0/research/dynamics_symbolic_validation_20261028/theory/DYNAMICS.md)

## 7. Executed source validation

The source-manifest creation command exited 0. It confirmed all 11 reused SHA-256 values and all four newly fetched Git blob identities. The file-transfer layer appended one newline where necessary; a newline was removed only when that exact removal yielded the returned Git blob hash. This is a transport representation correction, not a source code edit. The manifest records provenance separately from mathematics. No new theorem or numerical result is inferred from these checks.
