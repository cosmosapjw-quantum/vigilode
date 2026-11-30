# R6 bounded independent proof review

## Normalized claim and primary verdict

**Primary verdict: correct only after a stated restriction.** The stage norm bounds in the raw packet require a forward-step hypothesis `h >= 0` (the intended nontrivial integration case is `h > 0`), or replacement of the prefactor `h` by `abs(h)` in (S5), (A2)'s bound, and (A6). This is a real missing hypothesis in the audited revision: negative `h` makes a claimed nonnegative remainder upper bound negative. The exact signed identities remain valid for either sign of `h`.

Under that restriction and the displayed regularity, enclosure, domain, and invertibility assumptions, the specified load-bearing implications are mathematically supported. I found no further material error in the stage induction, stage/global/continuous adjoint signs, stage-to-global composition, localization argument, all-shift closure, or computed-vector mass-pencil identities. This verdict is about the conditional mathematical statements. It does not assert that a current VigilODE callback provides the required tubes, derivative bounds, inverse gains, event neighborhoods, or branch margins.

The parent acknowledged the restriction during this pass and plans to state `h > 0` in the integrated handoff. That planned correction is not retroactively present in the raw hashes below. I did not edit any proof, run a second review pass, or examine the integrated handoff.

## 1. Actual scope and identity

This was one isolated, fresh-context, stage-R6 proof review within the single authorized VigilODE-only theory cycle. The supplied raw packet was read from definitions, without accepting its scientific status labels or fixture results as proof. The selected implications were rederived algebraically. No numerical experiment, production implementation, source audit, or recursive delegation was performed.

| Audited artifact | SHA-256 | Scope of inspection |
|---|---|---|
| `work/review_packet.md` | `03ac2d9a93e407a34baf02a8c4a85c1b811374b2c72c8e28494c3f7db0c7dbe4` | All three concatenated mathematical sections; primary review snapshot |
| `work/global_defects.md` | `21742a71fe58ede6c27ef51e49c7b602b8e59b2b07f61310f3ce452d41fdf15f` | Mathematical section as supplied in the packet; original header/contract also inspected |
| `work/connections_and_reconstruction.md` | `6b8e73dea885fe160941df55347db1be4831bebefebc1e96b24bed09600c8f2e` | Mathematical section supplied in the packet |
| `work/algebra_connection.md` | `1d0fe5d5cf8f517a1189332b8bc19f7d9cd3c6427ffc140232a8bc3c654367e3` | Final constructor revision also read directly, including finite transition alphabet and common output-space typing |

The raw packet and final algebra note are distinct inputs. The final algebra note explicitly adds a finite transition alphabet and types both physical readouts into the same output space `O`. Neither change invalidates the packet's proof. The ideal-stabilization argument itself does not require a finite alphabet; finiteness makes the observations through a given finite depth a finite list. The common output-space typing removes an otherwise implicit condition in the readout subtraction.

The inherited D8/D10 theorems, current VigilODE repository mapping, test programs, run manifests, claimed assertion counts, and novelty comparisons were not re-audited. References to them below are either contextual dependencies or explicitly excluded leaves.

## 2. Claim cards and dependency graph

| Claim | Quantified objects and conclusion | Load-bearing assumptions | Verdict for the mathematical implication |
|---|---|---|---|
| Stage S | Finite triangular K-stages with `D k_i = rhs_i(k_<i)`; computed stages and true residuals produce recursively valid radii `a_i` | Fixed target data; invertible `D`; actual inverse-norm witness; regularity and block derivative bounds on each forward-built `Q_i`; nonnegative bound data | Passed for the stated block bounds; the explicit bound formula (S5) needs `h >= 0` or `abs(h)` |
| Stage A | Arbitrary computed stage covector `psi` gives an exact signed output identity plus nonlinear and dual-residual bounds | Stage tubes; `C^2` target field; valid Hessian/Jacobian-defect bounds; dual spaces and residual signs as defined | Exact identity passed; norm bounds require the same `h` restriction |
| Global G and bridge | A finite chosen map sequence, arbitrary dual covectors, and a terminal goal give (G4); local defects decompose into flow-minus-method and implementation terms | Convex comparison segments; `C^2` maps and goal; independently valid state tubes; fixed schedule or complete guarded algorithmic-state contract | Passed as a conditional theorem |
| Continuous reconstruction | `r = f(t,U)-U'`, reconstruction jumps, and any continuous piecewise `C^1` dual give (C6) and (C7) | Defined exact solution on the comparison interval; tube regularity; valid residual/quadrature and Hessian enclosures; consistent one-sided jump convention | Passed as a conditional theorem |
| Moving metric and first exit | A tube-wide logarithmic norm inequality bounds the error in `H(t)`; strict self-consistent majorant validates the tube | Positive definite piecewise `C^1` metric; comparison integrability; all-time tube-wide bounds; correct boundary map and candidate-domain containment | Passed with the majorant construction described below |
| Localized relation closure | For `A = Sigma^-1 R[x]`, equality of observations through some finite depth implies equality of every longer observation | Commutative Noetherian `R`; actual transition endomorphisms of one common localization; commutative `R`-test algebra with denominators respected | Passed |
| All-shift row closure | A finite `B`-word row module stabilizes and is invariant under every declared admissible resolvent and its words | Finite free state module; commutative Noetherian coefficient ring; central shifts; relevant annihilator denominators are units; scalar extension in the declared coefficient domain | Passed |
| Field quotient and converse | The unobservable quotient intertwines all admissible resolvents; selected resolvents recover the same invariant kernel | Finite-dimensional field setting; at least one nonzero admissible shift for each mode; unrestricted selected-resolvent word language for the converse | Passed |
| Typed mass pencil | Exact inverse, computed-vector, and physical-readout defect identities | Separately typed state/equation maps; target/source pencil inverses where invoked; identical sign convention; common output space | Passed |
| Coordinate/event connections | Nonlinear semantic flow descent does not remove numerical connection defects; event derivative is the stated saltation matrix | Uniqueness and chart-domain validity; required smoothness; physical event isolation/transversality; explicit distinction from sampled algorithmic guards | Passed for the displayed identities; quantitative event remainders still need their stated bounds instantiated |

The dependency graph is finite:

1. Fixed stage equations + invertible diagonal `D` -> exact stages by forward recursion.
2. Earlier stage radii + target derivative bounds -> next stage radius -> stage Taylor enclosure.
3. Stage Taylor equation + arbitrary dual residual -> signed local goal formula.
4. Chosen map trajectory + global tube/derivative bounds -> error recurrence -> telescoping global goal formula.
5. One local-defect partition + local signed formula -> stage-to-global composition, with each defect counted once.
6. Alternatively, reconstruction residual + jumps + continuous dual + tube -> one complete continuous goal budget.
7. Polynomial Noetherianity + localization -> Noetherian tensor ring -> ideal stabilization -> invariant equality relation.
8. Finite-module Noetherianity + annihilator identity -> all-shift row invariance -> field quotient; adaptive shift factorization is an additional assumption.
9. Typed pencil definitions + inverse multiplication -> mass connection; residual definitions -> computed-vector and readout versions.

The external theorem leaves needed for (7) and the annihilator existence in (8) were checked directly. The analytic witnesses in (2), (4), and (6) are hypotheses, not proved runtime inputs. The old D10 Tor/Smith comparison is outside this bounded review.

## 3. Decisive derivations and obligation matrix

### 3.1 Noncircular stage enclosure

At stage one, `Y_1 = Yhat_1`, so `d_1 = D^-1 r_1`. Suppose `||d_j|| <= a_j` for every earlier stage. Then

`||Y_i-Yhat_i|| <= sum_(j<i) |alpha_ij| a_j = R_i`.

Thus the entire segment from the computed to the exact stage argument lies in the convex `Q_i`. The mean derivative gives

`D d_i = r_i + sum_(j<i) h (alpha_ij Jbar_i + Gamma_ij L) d_j`.

Each mean block is the integral of the pointwise block whose norm is bounded by `beta_ij`; hence its norm is also at most `beta_ij`. Applying the inverse witness yields (S6). The construction does not use `a_i` to justify `Q_i`; it only uses already established earlier radii. The next exact stage is then a single well-defined solve. No contraction or coupled fixed-point argument is being silently invoked.

This implication is **passed**. Failure to obtain a valid derivative bound on a particular `Q_i` would block that instance of the certificate, not invalidate the induction. Smoothness on a closed ball is read in the standard sense of a smooth extension to a neighborhood, or equivalent segment-wise differentiability sufficient for the displayed integral formula.

### 3.2 Stage, global, and continuous signs

For the stage dual, `s = C* ell - Bhat* psi` and `Bhat d = r+nu` imply

`ell* C d = psi* Bhat d + s* d = psi* r + psi* nu + s* d`.

Both remainder signs in (A4) are positive with the defined residual. With the target-minus-used convention, direct RHS subtraction also reproduces (A7), including the diagonal contribution `h gamma deltaL khat_i` and the mass term `-deltaM khat_i`.

For the global dual,

`lambda_(n+1)* e_(n+1) - lambda_n* e_n`
`= lambda_(n+1)*(d_n+R_n) + (B_n*lambda_(n+1)-lambda_n)*e_n`.

Summing and using `c = lambda_N + s_N` gives (G4), including the positive `s_n*e_n` and `s_N*e_N` terms. No commutation of step matrices or equality of intermediate state dimensions is required.

The bridge uses `d_n = tau_n + eta_n` and `eta_n = C_m d_stage + delta_out`. Substituting the stage formula into the global one reproduces (B3). The global nonlinear remainder describes propagation from `Y_n` to `u_n`; the stage nonlinear remainder describes the exact-versus-computed stage solve at the same local starting state. They are different terms and are not duplicated by the composition.

For the continuous dual, `s = -psi' - J^T psi` yields

`d/dt (psi^T e) = psi^T r + psi^T nu - s^T e`.

Continuity of `psi` and the reconstruction jump `e^+ = e^- + j` add `psi(t_j)^T j`. The terminal defect `ell-psi(T)` then gives precisely (C6), including its negative integral of `s^T e`. The apparent sign difference from the discrete/stage formulas is explained by their different explicitly defined dual residuals; it is not an inconsistency.

These identities and their dual-norm inequalities are **passed**, with the stage `h` restriction below. The combined stage/global bound does not prove a trajectory is in its assumed tube; that input remains separately certified as stated.

### 3.3 Moving metric and first exit

For `e' = A e + r`, differentiation gives

`(1/2) d/dt (e^T H e) = (1/2)e^T(Hdot+A^T H+HA)e + e^T H r`.

The stated matrix inequality and Cauchy-Schwarz imply the upper Dini derivative bound, including at `e=0`. The boundary estimate follows directly from `e^+ = P e^- + j` in the two declared metric norms. Omitting `Hdot` or the cross-metric operator norm of `P` would invalidate this inference; neither is omitted in the packet.

For the first-exit step, comparison is applied only up to a hypothetical first exit, where the tube-wide hypotheses are still valid. A strictly smaller computed majorant at that boundary contradicts exit. This requires the scalar comparison bound throughout each continuous slab and at each declared jump, as the packet already says; endpoint samples do not suffice.

**Representation clarification, not a new gate:** in (C9), construct the certified majorant by setting it equal to the displayed right-hand side, or to a rigorously rounded upper enclosure of that quantity. Arbitrary numbers satisfying only an inequality of the form `a_next <= RHS` are not automatically upper bounds for the true error. The surrounding prose supplies the intended comparison interpretation, but assignment notation would make its computational contract unambiguous.

### 3.4 Localization and resolvent closure

The tensor ring is

`A tensor_R A = T^-1 R[x_1,...,x_d,u_1,...,u_d]`,

where `T` is generated by the two copies of `Sigma`. It is Noetherian even if `Sigma` is infinite. If `I_H = I_(H+1)`, then every `alpha_a tensor alpha_a` sends each generator `delta(b)` into `I_H`, and hence sends the whole ideal into itself. Induction preserves the ideal under all future words. A pair of `R`-algebra maps to a commutative test algebra induces the tensor-product evaluation, so annihilation of `I_H` forces every longer observable difference to vanish. No finite-type conclusion about the observation algebra has been inserted.

For the annihilator construction, write `q_r = sum_(j=0)^r a_j B^(r-j)`. For `1 <= r < m`,

`q_r - B q_(r-1) = a_r I`.

The last coefficient is `-B q_(m-1) = a_m I` by the annihilator equation. These coefficient equalities prove both sides of `(I-zB)P_B(z) = d_B(z)I`; centrality of coefficients is essential. Unit denominators then make the inverse a polynomial in `B` over the extended ring. A stabilized row module is invariant under each `B_a`, hence under these polynomials, their finite products, and their linear combinations.

Over a field, the quotient result uses the invariant kernel and finite-dimensional block triangularity. For the converse, a subspace invariant under an invertible resolvent `T` satisfies `TZ = Z` by finite dimension, and therefore is invariant under `T^-1` and `B=(I-T^-1)/z`. The nonzero-shift and unrestricted-word assumptions are essential and are present.

These implications are **passed**. The inverse-norm and guard counterexamples correctly separate algebraic closure from analytic conditioning and branch preservation. The same proof does not certify a state-dependent step size unless that step size and its controller dependencies factor through the quotient, as the text explicitly requires.

The formal-precision section is safe as a claim about the chosen `B`-word module and unit-denominator operators over `k[[epsilon]]`. It must not be read as proving minimality or identical torsion data for an arbitrary restricted language of shifted resolvents. Its field converse is not a converse over the DVR when the chosen nonzero shift is a nonunit. The report already limits the converse to a field; this is a scope note rather than a discovered contradiction.

### 3.5 Typed mass-pencil identities

Use the note's equation-space map `R:E->Ebar` and state map `P:V->Vbar`. Every term of `E_D = R D - Dbar P` has type `V->Ebar`. Multiplication gives

`Dbar (P D^-1 - Dbar^-1 R) D = Dbar P - R D = -E_D`,

which proves (C1) with its negative sign. For computed vectors,

`Dbar(P uhat - ubarhat)`
`= -E_D uhat + R(b-rho) - (bbar-rhobar)`.

This proves (C2) with `-R rho + rhobar`. All bracketed terms live in `Ebar`; applying `Dbar^-1` gives the target state difference. Inserting and subtracting `Cbar P uhat` proves the physical-readout identity once both outputs live in the same declared space.

These identities are **passed**. They do not require `M` itself to be invertible and do not provide a singular-mass DAE flow theorem. The special case `M=Mbar=I`, `R=P` gives `E_D=-zE_L`, hence the expected positive `z` factor in the identity-mass resolvent connection. A script using `Dbar P-RD` instead is using `-E_D`; its formula must change signs accordingly. I did not inspect the parent's script and make no execution claim about it.

### 3.6 Coordinate and event implications

The flow-descending identity follows by differentiating `q(y(t))` and applying uniqueness of the target ODE. Inserting the exact flows into the numerical connection defect gives the two local-error terms with the factor `L_q`. Differentiating `g composed with q = Dq f` yields both the similarity term and `D^2q[f,Dq^-1(.)]`; the nonlinear-coordinate Hessian is necessary. The displayed scalar defects reproduce algebraically. Their use as continuing numerical maps still requires the relevant iterates to stay in their declared coordinate domains.

At a physical event, `delta_tau = -g_x delta_x_minus / d`. Propagate to the perturbed event, apply the time-dependent reset, and transport back to the nominal time to obtain

`delta_x_plus = R_x delta_x_minus + (R_x f_minus + R_t - f_plus) delta_tau`.

Substitution gives the stated saltation matrix and the dual jump `psi_minus = Xi^T psi_plus`. The derivative formula is **passed**. A finite error certificate additionally needs the stated transversal neighborhood, event isolation, and an actual bound for the quadratic remainder. A sampled controller threshold does not satisfy this event model merely because it switches a branch. The packet correctly preserves that distinction and does not claim an implemented event path.

## 4. Material finding and smallest repair

**Finding H1 — missing forward-step sign hypothesis.** Affected expressions: (S5), (A2)'s bound, and (A6) in `global_defects.md` and the corresponding packet section. Current-task relevance: fix before presenting these particular bounds as valid for arbitrary real `h`. The stage/global signed identities themselves are unaffected.

A smallest explicit counterexample to the (A2) norm inequality is a scalar two-stage fixture with

`h=-1, M=D=1, L=0, y=0, f(y)=y^2, alpha_21=1, khat_1=1, khat_2=0`,

and all irrelevant off-diagonal Gamma terms zero. The exact stages are both zero. Thus `d_1=-1`, `r_1=-1`, `a_1=1`, `Yhat_2=1`, `R_2=1`, `v_2=-1`, and the second-derivative bound is `H_2=2`. Valid stage block bounds can be chosen independently of the defective example formula (S5). The exact second-stage remainder is

`nu_2 = -[f(0)-f(1)-f'(1)(-1)] = -1`.

Therefore `||nu_2||=1`, while the printed upper bound is `zeta_2=(h/2)H_2 R_2^2=-1`. All relevant regularity and invertibility assumptions hold. This is an algebraic counterexample, not a numerical experiment.

**Smallest repair:** explicitly restrict this forward integration contract to `h>=0` (or `h>0` as planned), retaining all signed equations unchanged. If backward steps belong to the contract, use `abs(h)` in all such norm/Taylor prefactors, including the approximate-Jacobian bound. No new proof route or altered residual convention is needed.

There is no second material mathematical finding in the selected obligations. The (C9) assignment clarification and restricted-language precision note above are local contract clarifications, not additional blockers or reasons to initiate another review layer.

## 5. External-source and computation checks

The exact required Noetherian and Cayley-Hamilton inputs were opened and read on 2026-11-30:

1. The Stacks Project, Lemma 10.31.1, tag `00FN`, https://stacks.math.columbia.edu/tag/00FN . Its statement and proof cover finite-type extensions of a Noetherian ring and arbitrary localization. These are exactly the two ambient-ring operations used above. Retrieval reference: `turn288580105view0`.
2. The Stacks Project, Section 10.16, Lemma 10.16.1, https://stacks.math.columbia.edu/tag/05G6 . Its statement and proof supply a monic characteristic-polynomial annihilator for a matrix over the commutative coefficient ring in this application. The resolvent coefficient formula was independently derived above rather than attributed to that source. Retrieval reference: `turn288580105view1`.

The finite-fixture programs and their reported 22/114 assertion counts were not re-executed or used as evidence for universal statements. The specified general identities were checked directly, and the sign defect was settled by the explicit exact counterexample. No optional computation was needed to resolve a remaining mathematical risk. Literature antecedents for adjoints, affine equivariance, and saltation are not load-bearing proof leaves in this review because the relevant identities were derived from the displayed definitions; their historical/novelty accuracy was outside scope.

Commands used to identify the audited revision included `sha256sum` on the four artifacts and targeted `cat`/`sed` reads. The only written artifact from this reviewer is `work/proof_review.md`.

## 6. Strongest safe statement and remaining obligations

After the explicit forward-step restriction, the handoff may present these as derived conditional theorems: a noncircular triangular stage enclosure; a computable inexact stage adjoint with nonlinear and dual remainders; a nonlinear finite-trace goal identity and exact stage-to-global decomposition; a continuous residual/dual alternative with jumps; relation stabilization under rational localization; all-admissible-shift invariance of a verified finite row closure; and separately typed mass-pencil connection identities.

Their application to a specific VigilODE problem still consumes actual inverse/derivative/Hessian and metric witnesses, a declared target residual and readout, validated tube/branch domains, and matching full-state or fixed-schedule semantics. A quantitative event adapter also consumes a bounded second-order event remainder. These are implementation/application inputs already named in the source, not newly discovered missing proof lemmas. No measured speedup, current solver certificate, DAE flow result, or full adaptive equivalence follows solely from this review.

The cheapest next action is the already identified local hypothesis correction and ordinary integration into the handoff. A new audit cycle is not warranted by the findings of this pass.

## 7. Review provenance and skill context used

Reviewer: isolated subagent `/root/vigilode_proof_review`, asked to inspect raw mathematical claims and reconstruct the critical implications independently. The constructor's evidence labels were ignored. The parent later communicated its planned hypothesis repair and the final algebra-note hash; neither communication was treated as proof. No recursive delegation and no review of this review occurred.

Actually read:

- `/home/agent/.codex/plugins/cache/created-by-me-remote/physmath-research-loop/1.3.0/skills/physmath-research-loop/SKILL.md`.
- The same package's `references/THEORY_LOOP.md`, in particular the R6 definition and completion contract.
- The same package's `references/POLICY_INTEGRATION.md`, including finite review, typed identity, and selected-stage boundaries.
- `/home/agent/.codex/plugins/cache/openai-curated-remote/mathbox/4.0.0/skills/proof-audit/SKILL.md`.
- That package's `references/obligation-checklists.md`; relevant obligations were general logic/typing, sign-sensitive arguments, duality/variance, computation dependence, and exact external-source matching. Unrelated topology/representation/spectral-sequence checklists were not applied.
- `/workspace/scratch/30a85e420d50/vigilode_frg_theory_20261130/WORK_SCOPE.md`.

`skill_context_used`: `physmath-research-loop 1.3.0 / R6`; `mathbox proof-audit 4.0.0`; bounded fresh-context mathematical review; one pass; no production implementation; no numerical experiment; no recursive audit layer.
