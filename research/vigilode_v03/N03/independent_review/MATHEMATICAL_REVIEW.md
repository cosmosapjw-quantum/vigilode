# V03-N03 independent mathematical review

Primary mathematical verdict: **proved as written**, for the conditional finite-dimensional V1/Proposition S statement read in the immutable handoff. This does not assign a blanket runtime Verified status. Implementation and authoritative runtime evidence are reviewed separately in ../REVIEW.md.

## Claim card and audited identity

Audited source: docs/ssot/vigilode-v0.3-frg-20261130/inputs/FRG_HANDOFF/work/global_defects.md, sections 1–2 (S1–S8), plus the actual source equations in the nonlinear fixture global_defects_exact.py. Repository base: 231bfbb9d2c2ad00dc3ea7d53c30b568db4aab81. The actual input byte hashes are in RUN.json; hashes identify the inputs and are not a proof.

Let s be finite, X and E finite-dimensional normed spaces with fixed coordinate scales, and h>0. Fix the same starting state y, time, M, L, tableau, and constant time-derivative contribution for exact and computed stages. Let D=M−hγL:X→E be invertible at this actual shift. Put
Y_i=y+Σ_(j<i) α_ij k_j,
Yhat_i=y+Σ_(j<i) α_ij khat_j,
r_i=rhs_i(khat_<i)−D khat_i,
d_i=k_i−khat_i.

Assume ||D^{-1}||_(E→X)≤κ and ||r_i||_E≤η_i. After the earlier radii a_j have been established, set
R_i=Σ_(j<i)|α_ij|a_j,
Q_i={z:||z−Yhat_i||_X≤R_i}.
For each stage require f(t_i,·) to be continuously differentiable on a neighborhood of this convex set and β_ij≥sup_(z∈Q_i)||h(α_ij f_y(t_i,z)+Γ_ij L)||_(X→E).

The conclusion is ||d_i||_X≤a_i, where a_i=κ(η_i+Σ_(j<i)β_ij a_j). For scalar readout row C, ||Σ_i C_i d_i||_X≤Σ_i|C_i|a_i.

## Dependency graph and direct reconstruction

Fixed-attempt equations and the residual definition imply, without replacing L by f_y,
D d_i = r_i + h[f(t_i,Y_i)−f(t_i,Yhat_i)] + h L Σ_(j<i)Γ_ij d_j.

At the first stage the two arguments are the same y, so d_1=D^{-1}r_1. Inductively, the earlier stage bounds imply ||Y_i−Yhat_i||_X≤R_i. Convexity puts the whole segment in Q_i. The fundamental theorem of calculus gives
Jbar_i=∫_0^1 f_y(t_i,Yhat_i+θ(Y_i−Yhat_i))dθ
and
D d_i=r_i+Σ_(j<i) h(α_ij Jbar_i+Γ_ij L)d_j.
The integral of each coupling block is bounded by its Q_i-wide β_ij. Applying the inverse-gain and triangle inequalities yields the recurrence. Every Q_i depends only on earlier radii, so neither a contraction assumption nor a condition involving the unknown a_i is needed. Sequentially defined explicit arguments and invertible D give existence and uniqueness. No matrices are commuted.

Leaves: fixed equations and norm definitions are internal conventions; the segment mean-value identity and norm inequalities are direct mathematical arguments; κ, η, and β are named input assumptions; the separate exact script provides finite discriminating examples. There is no external unverified theorem leaf and no circular dependency.

## Units and norm transport

K-stage increments have state units; a_i follows the chosen state-norm units and is dimensionless when the norm divides by physical reference scales. The residual vector r has equation units [M][y]. D maps state to equation units; h f_y and hL have the same state-to-equation units as M. Thus κη and κβa have the same norm units as a_i. Scalar main, already-differenced embedded, and dense coefficient rows carry no additional h.

For diagonal scales S_X and S_E in weighted infinity norms,
κ=||S_X^{-1}D^{-1}S_E||_∞,
β_ij=||S_E^{-1}h(α_ij J+Γ_ij L)S_X||_∞
in the affine case. A same-metric infinity gain cannot be relabelled as a different-metric or arbitrary WRMS gain. N02's StageWitness::inverse_gain_inf preserves this distinction by rejecting distinct state/equation metrics.

## Output and arithmetic semantics

The bound controls exact real assembly using the declared represented coefficient row and the same starting state. Rounded endpoint accumulation, dense coefficient accumulation/evaluation, or a changed target row has a separate direct output defect. The theorem does not absorb that defect automatically.

Actual source mapping read: sequential.rs::finish_step uses b for the main increment and btilde directly for the embedded difference; it adds no h. dense_output_v2.rs's scalar quartic and evaluated polynomial imply
C_i(θ)=θ b_i+θ(1−θ)[dense_d(0,i)+θ dense_d(1,i)+θ² dense_d(2,i)].
A uniform dense bound requires coefficient enclosures for the declared θ-domain. Point sampling does not establish that uniform claim.

Yhat in the theorem is the exact real represented sum y+Σα khat. A stored rounded center needs its assembly error included in the tube/residual. Interval assembly of this sum is a valid constructive treatment.

## Obligation matrix

| Obligation | Disposition | Evidence |
|---|---|---|
| Residual sign and same starting state | passed | Direct subtraction; d_1=D^{-1}r_1 |
| Noncircular tube and existence | passed | Earlier-stage induction above |
| L distinct from true derivative | passed | L retained in every block; affine exact example |
| Noncommuting block order | passed | Exact 6×6 solve and order-mutant discrimination |
| State/equation norm distinction | passed mathematically | Explicit scaled operator formula and unequal-scale example |
| Main/embedded/dense distinction | passed at source/formula level | Actual finish_step and dense polynomial inspected |
| Arbitrary runtime leaf validity | conditional | Must be supplied by the admitted implementation/provider |
| Native runtime correctness | not addressed by this exact script | Separate C9 source/log review |
| General DAE flow, LTE, adaptive acceptance, speedup | out of scope | Not implied by a local same-start stage enclosure |

## Independent finite computation

One run only: python3 research/vigilode_v03/N03/independent_review/run_bounded.py, cwd repository. Actual exit 0; 27 exact assertions; 0.3819082250120118 seconds; Python 3.12.3 and SymPy 1.14.0; 30-second/512-MiB/one-thread ceiling; no randomness.

The independently chosen affine case has two state variables, three stages, noncommuting J and L and coupling blocks, and an independent full 6×6 block solve. It uses unequal frozen scales and obtains κ=2056/1193. The ordered-operator mutant is not equal to the correct result.

The reconstructed scalar nonlinear handoff produces triangle radii
(1/360, 51413/14515200, 10554700407289/948109639680000)
and sharper direct-block radii
(1/360, 44441/14515200, 9573389313841/948109639680000).
The exact main contamination is 367103311/4063327027200 and the embedded difference contamination is 12801860431/2708884684800. All are enclosed. Extra h and re-differencing btilde produce discriminating mutants.

The affine computation's readout rows are explicitly synthetic and are not claimed to be the actual native coefficient arrays. Native-row coverage belongs to the implementation evidence. These finite examples support algebra/implementation correspondence, not a proof by sampling.

## Review provenance and scope

Independent delegated reconstruction from raw equations and raw handoff inputs; the production composer was not imported or executed. No recursive reviewer, no source edits, no suite reruns, no N04 work. The parent owns final scientific admission/publication.

skill_context_used:
- physmath-research-loop 1.3.0: SKILL.md; references/POLICY_INTEGRATION.md; THEORY_LOOP.md R6; CODING_LOOP.md C9; SUBAGENT_MODE.md.
- mathbox:proof-audit 4.0.0: SKILL.md; obligation-checklists.md general logic and computation-dependent claims.

No material defect was found in the stated V1 theorem. The single C9 implementation review is complete in ../REVIEW.md: one arithmetic finding was reproduced and closed, final N03 tests passed 14/14, and relevant unchanged N02 tests passed 14/14. No further review or execution is requested.
