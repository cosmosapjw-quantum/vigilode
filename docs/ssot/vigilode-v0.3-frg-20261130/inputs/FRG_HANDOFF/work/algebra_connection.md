# Rational observation closure and typed mass-pencil connections for VigilODE

2026-11-30 Asia/Seoul. Constructor: `/root/vigilode_algebra_connection`. Selected work: R4/R5 and bounded R7 examples within the parent’s single VigilODE-only R1–R10 cycle.

## 0. Result and scope

Three constructions extend the previous nodes in a calculable direction: (A) D10-F1 survives rational localization when the transition pullbacks are endomorphisms of a common localized ring; (B) one finite row module controls all admissible scalar shifts of a fixed finite family of linear operators; (C) a mass-form connection must distinguish the state map from the equation-space map, producing an exact residual-compatible pencil identity. Full-state guarded factorization is reused from D8, with its exact algebraic interface specified here. These are direct derivations using standard Noetherian and Cayley–Hamilton ingredients; no priority or general impossibility claim is made.

The protected conventions are D8 K-stage coordinates, `D=M-h gamma L`, target residual `r=rhs-D khat`, and a frozen operator/metric identity for each attempt. Physical dimensions are preserved: `h` has time dimension, `gamma` is dimensionless, `L` maps state to equation-space per unit time, and `M` maps state to equation-space. Formal `epsilon` below is dimensionless and is separate from roundoff or runtime tolerance.

### Inputs and identity

| Input | SHA-256 | Reused content |
|---|---|---|
| D10_FINAL_CLOSEOUT.md | `27d0041af0413ffc0bc819bf8f2be4c9f75f4774948c9f45625e97cfdeb4937d` | F1 relation stabilization; F2 finite module/algebra distinction; F3 precision defects; F4/F5 separating examples |
| FRG_DAD_D8_vigilode_structural_analysis_20261130.md | `c7fa7827d8b2e3c89562cec6ec02dbbc161d28852314f3f1194320e097d68515` | §§2–3 mass-form stage ports; §8 resolvent identity; §9 complete guarded state and WRMS |
| FRG_DAD_D10_integrated_formulation_20261130.md | `a5147fc7108b54140fabef61d8d0a3cc8d0e9f1187422395acbdc5610fc3653a` | T1 context semantics; T2 finite-free DVR observation closure |

`skill_context_used`: actually read PhysMath Research Loop 1.3.0 `SKILL.md`, `references/THEORY_LOOP.md`, `references/POLICY_INTEGRATION.md` under `/home/agent/.codex/plugins/cache/created-by-me-remote/physmath-research-loop/1.3.0/skills/physmath-research-loop/`, plus the parent’s `WORK_SCOPE.md`. No recursive delegation, repository mutation, solver run, or floating-point experiment.

## A. Rational localization preserves finite relation depth

Let R be a commutative Noetherian ring, A0=R[x1,...,xd], and let Sigma be a multiplicative subset not containing zero. Set

\[
 A=\Sigma^{-1}A_0.
\]

Sigma may be infinite. Fix a finite alphabet of declared transitions and assume each pullback is an R-algebra endomorphism alpha_a:A->A. This is an actual hypothesis: all denominators introduced by pullback must be units in A. For a finite list of initial observables f1,...,fp in A, define

\[
 B_H=R[\alpha_w(f_j): |w|\le H,\ 1\le j\le p],\qquad
 I_H=(b\otimes1-1\otimes b:b\in B_H)\subset S=A\otimes_R A.
\]

**Proposition A1.** There is a finite H such that I_H=I_{H+1}=I_infinity. Equality of the observables through that H determines equality of every longer observable on every commutative test algebra where the declared denominator units are respected. This does not assert that B_H=B_infinity.

**Proof.** The tensor algebra S is a localization of R[x1,...,xd,u1,...,ud], inverting the copies of Sigma in both factors. Polynomial extension and arbitrary localization preserve the Noetherian property [S1]. Thus the ascending chain I_H stabilizes. If I_H=I_{H+1}, then alpha_a tensor alpha_a sends every generator delta(b) into I_{H+1}=I_H, hence preserves I_H. Induction gives delta(alpha_w b) in I_H for all w, proving stabilization of the complete equality relation. For two A-points in a commutative R-algebra T, their tensor product map S->T kills I_H exactly when all H-observations agree; it then kills every subsequent difference. The proof is the localized form of D10-F1. ∎

Finite relation depth, finite generation of the observation algebra, finite-dimensional linear realization, preservation of guards, and norm conditioning are different conclusions. A1 supplies the first. D10-F4 already separates it from algebra generation even without denominators. A finite ideal generating set can also contain coefficients involving many denominator factors; A1 is an existence statement, not an efficient termination bound or a finite description of all enabled domains.

### A.1 What the denominator obligation means

For a finite declared trace, multiply its finitely many pulled-back denominators and work on the corresponding principal domain. For an unbounded context language, either exhibit a common invariant domain/ring or retain partial transitions with explicit enabledness. Do not pass from separate finite domains to one global admissible carrier without that construction.

The explicit rational map

\[
 F(x)=\frac{x}{1-x},\qquad F^n(x)=\frac{x}{1-nx}
\]

isolates this distinction. In characteristic zero,

\[
 A=k\bigl[x,(1-nx)^{-1}:n\ge1\bigr]
\]

admits the pullback F*:A->A, because

\[
 F^*((1-nx)^{-1})=\frac{1-x}{1-(n+1)x}.
\]

A is Noetherian. It is not a finite type k-algebra: any finite set of its rational generators uses finitely many irreducible denominator factors, and the algebra they generate cannot invert a new linear factor 1-nx. In the real carrier, the forward-denominator domain excludes all 1/n. These excluded points accumulate at 0, although every individual F^n is regular near 0. Hence there is no single open interval around 0 on which all these rational iterates are regular. Current observation x already has relation depth zero. This example separates finite relation depth and Noetherianity from uniform analytic domain. It is a rational-map example; no identification with a specific VigilODE runtime method or a physical continuation through ODE blow-up is used.

A denominator predicate `d != 0` alone also supplies no norm margin. With

\[
 B_K=\begin{pmatrix}-1&K\\0&-1\end{pmatrix},\qquad z=1,
\]

\[
 \det(I-B_K)=4,\qquad
 (I-B_K)^{-1}=\begin{pmatrix}1/2&K/4\\0&1/2\end{pmatrix}.
\]

The inverse infinity norm is 1/2+|K|/4. A uniform determinant value is compatible with arbitrarily large nonnormal inverse gain as K varies. A valid stage error bound therefore retains the operator/norm witness from D8, rather than only algebraic invertibility.

### A.2 Guards live in the declared observation contract

For a real state, the map q(x)=x^2 has a trivial finite relation horizon under identity dynamics. The guard x>0 is not constant on its fibers: x=1 and x=-1 agree in q and choose different branches. Guard preservation follows if the guard’s actual decision quantity factors through q, or if its truth value is explicitly retained with a compatible transition. It does not follow from equality of an unrelated finite generating set.

Rational quantities, absolute values, WRMS square roots, clipping, and sign branches can be represented piecewise, but their common ordered-domain assumptions must be stated. A Zariski equality ideal by itself does not encode the ordered branch policy.

## B. One finite observable closure for a continuum of shifts

### B.1 Explicit rational reduction from an annihilating polynomial

Let V=R^d, let B be an R-linear endomorphism, and let

\[
 m_B(\lambda)=\lambda^m+a_1\lambda^{m-1}+\cdots+a_m,
 \qquad m_B(B)=0.
\]

Cayley–Hamilton supplies such a monic polynomial; a verified lower-degree annihilator can be used instead [S2]. Write a0=1 and define

\[
 d_B(z)=\sum_{j=0}^{m}a_jz^j,
\qquad
 P_B(z)=\sum_{r=0}^{m-1}z^r\sum_{j=0}^{r}a_jB^{r-j}.
\]

Direct cancellation, with the final coefficient equal to minus the annihilating polynomial, gives

\[
 (I-zB)P_B(z)=P_B(z)(I-zB)=d_B(z)I. \tag{B1}
\]

Thus whenever d_B(z) is a unit,

\[
 (I-zB)^{-1}=d_B(z)^{-1}P_B(z). \tag{B2}
\]

The parameter z is central. For an invertible mass matrix, B=M^{-1}L and z=h gamma; (M-zL)^{-1}=(I-zB)^{-1}M^{-1}. Each term z^r B^r is dimensionless, and the coefficient a_j carries the appropriate inverse-time power when B does.

**Proposition B1 (all-shift row closure).** Fix finitely many B_a in End_R(V), initial rows C, and the row module

\[
 \mathcal O_H=\sum_{|w|\le H}\operatorname{row}_R(CB_w)\subset V^*.
\]

For Noetherian R, some finite H stabilizes this module. Its scalar extension to any ring where the required d_{B_a}(z) are units is invariant under every resolvent (I-zB_a)^{-1}, every finite product of those resolvents, and every linear combination of such products. Hence a single verified closure handles arbitrary externally supplied admissible shifts without sampling h or treating each value as a new transition generator.

**Proof.** V* is Noetherian, so the increasing modules stabilize; one-step equality implies invariance under each B_a. Formula B2 is a polynomial in B_a with central coefficients in the localized coefficient ring. Therefore it preserves the extended row module. Products and linear combinations preserve it as well. ∎

When R is a field and C has rank r>0, H<=d-r: each pre-stabilization step strictly raises dimension, and dimension is at most d. This dimension bound is a field statement. Over k[[epsilon]], torsion can delay module stabilization after fraction-field rank has stopped, exactly as in D10-F2/T2; a field rank test is insufficient.

### B.2 Exact quotient and a converse over a field

Let k be a field. Put Z=intersection_w ker(CB_w), and let Q:V->V/Z be the quotient. There are induced operators bar B_a and an output bar C with

\[
 QB_a=\bar B_aQ,\qquad C=\bar C Q.
\]

If I-zB_a is invertible, its restriction to invariant Z and its induced quotient map are invertible by finite-dimensional block triangularity. Therefore

\[
 Q(I-zB_a)^{-1}=(I-z\bar B_a)^{-1}Q. \tag{B3}
\]

This preserves every declared linear output after any externally selected mode/shift word. For each a, suppose at least one nonzero admissible z_a is included and arbitrary words in these selected resolvents are allowed. Then the largest invariant subspace inside ker C is the same for the B_a family and for those resolvents. Indeed, invariance under B_a gives resolvent invariance by B2; conversely a finite-dimensional Z invariant under the invertible resolvent T_a has T_a Z=Z, hence T_a^{-1}Z=Z and B_a=(I-T_a^{-1})/z_a preserves Z. This equality concerns the stated unrestricted word language. A constrained controller language can have a larger unobservable subspace and needs its own reachable-context analysis.

**Constructive example.** On k^3, take

\[
 B_1=\begin{pmatrix}-1&1&0\\0&-2&0\\0&0&-3\end{pmatrix},\quad
 B_2=\begin{pmatrix}-1&0&0\\1&-1&0\\0&0&-4\end{pmatrix},\quad C=(1,0,0).
\]

The matrices do not commute. C and CB1 span the first two coordinate rows, which are invariant under both. Q(x1,x2,x3)=(x1,x2), with the upper-left 2-by-2 blocks as bar B_a, therefore preserves every output C after every product of admissible shifted resolvents. The third coordinate is removed once for the entire h-family. This is a precise linear candidate, not a claim that the current nonlinear solver has this particular quotient.

If there are inputs or stage residual ports G_j, the reduced model must also specify bar G_j=QG_j; a transformation of the port coordinates has to be included explicitly. Nominal state observability does not authorize merging independently injected residual ports, as D8 §4 already demonstrates. Main, embedded, dense-output, and guard decision quantities belong in the declared output list when they are to be preserved.

### B.3 When adaptive h can be included

If z=z(x) depends on state, B1 does not make x->(I-z(x)B)^{-1}x a linear transition. A positive sufficient condition still exists: if z=bar z composed with Q and B descends as above, then B3 at the shared z gives the exact nonlinear factorization

\[
 Q(I-z(x)B)^{-1}x=(I-\bar z(Qx)\bar B)^{-1}Qx.
\]

The same applies to a mode chosen from quantities that factor through Q. If the step size depends on discarded controller history, no such inference is available. For y'=-y with the rational step y+=y/(1+h), two full states with y=1 and h=1 or h=2 have the same physical projection and outputs 1/2 or 1/3 at the next accepted attempt. Even retaining current h may be insufficient: a PI update includes previous accepted error. Equal current y,h,error with distinct previous errors can generate different next h. Frozen Jacobian/cache state can likewise affect the next computed map, and a rejected attempt may update those variables while leaving physical time unchanged.

Use the full-state contract of D8 §9: on all reachable states xi, outputs, enabledness, deterministic priority/tie policy, and transitions must factor through q. A transition includes accept/reject, cache restore/update, controller memory and mode change. Induction then preserves the declared trace and outputs. Store only variables that actually affect future declared outputs/costs/guards; “full state” is a dependency requirement, not a demand to retain unrelated data.

## C. A typed mass-pencil connection with residuals

The mass-form extension needs two maps. Let V and E be source state and equation spaces; let bar V and bar E be the target spaces. Let

\[
 M,L:V\longrightarrow E,\quad
 \bar M,\bar L:\bar V\longrightarrow\bar E,\quad
 P:V\longrightarrow\bar V,\quad R:E\longrightarrow\bar E.
\]

Here R denotes the equation-space map, not the coefficient ring of earlier sections. To avoid this collision in a merged report, rename it T or U. Set z=h gamma,

\[
 D=M-zL,\quad\bar D=\bar M-z\bar L,
\]

and assume D and bar D are invertible between their respective spaces. M itself may be singular. Define

\[
 E_M=RM-\bar MP,\quad E_L=RL-\bar LP,\quad
 E_D=RD-\bar DP=E_M-zE_L.
\]

**Proposition C1.** The exact connection defect is

\[
 \boxed{PD^{-1}-\bar D^{-1}R=-\bar D^{-1}E_DD^{-1}.} \tag{C1}
\]

**Proof.** Multiply the claimed difference on the left by bar D and on the right by D. The result is bar D P-RD=-E_D. Since both pencils are invertible, multiplication back gives C1. No commutation between M,L,P,R is used. ∎

In the special case M=bar M=I and R=P, E_D=-zE_L and C1 becomes the D8 identity with its positive z sign. C1 adds the separate equation map and mass defect required by genuine mass-form representations. A common special case is a change of state coordinates P and independent equation preconditioning R, with bar M=RMP^{-1}, bar L=RLP^{-1}. Then both defects vanish. This construction preserves the equation represented by the pencil and exposes exactly what fails for an approximate transform.

For chosen state/equation norms,

\[
 \|PD^{-1}-\bar D^{-1}R\|
 \le \|\bar D^{-1}\|\bigl(\|E_M\|+|z|\|E_L\|\bigr)\|D^{-1}\|.
\]

A direct applied-forcing bound using E_D D^{-1}b is often sharper than this product of worst-case norms.

### C.1 An identity available from computed vectors

Let computed stage vectors uhat and bar uhat have true residuals

\[
 \rho=b-D\widehat u,\qquad
 \bar\rho=\bar b-\bar D\widehat{\bar u}.
\]

Then

\[
 \boxed{P\widehat u-\widehat{\bar u}
 =\bar D^{-1}\bigl[
 Rb-\bar b-E_D\widehat u-R\rho+\bar\rho
 \bigr].} \tag{C2}
\]

**Proof.** Multiplication by bar D gives
bar D P uhat-bar D bar uhat = -E_D uhat+R(b-rho)-(bar b-bar rho).
This is the bracket in C2. ∎

C2 does not need the unavailable exact source stage. Its five named terms separate RHS transformation, mass/operator connection, source solve residual, target solve residual, and target inverse gain. In sequential Rosenbrock stages, b also depends on earlier computed stages; its difference is the upstream coupling term derived in D8 rather than an independent free estimate.

For physical readouts C:V->O and bar C:bar V->O into the same declared output space O,

\[
 C\widehat u-\bar C\widehat{\bar u}
 =(C-\bar CP)\widehat u
 +\bar C\bar D^{-1}
 [Rb-\bar b-E_D\widehat u-R\rho+\bar\rho]. \tag{C3}
\]

Signed terms should be kept together before taking a norm when shared errors can cancel. A norm bound on the transformed internal state alone is not yet the error of the original physical readout. This is the local pencil version of D10-T4’s readout contract.

### C.2 Source-to-theory use

The current source mapper must bind the following correspondences to the inspected ref; no new function is asserted to exist by this construction.

| Mathematical object | VigilODE handoff use |
|---|---|
| D=M-h gamma L | Frozen K-stage linear system; preserve actual operator/shift/model/metric identity |
| P and R | State projection/coordinate map and equation preconditioning map, separately typed |
| E_M, E_L | Direct defect actions on a vector, or certified operator-norm bounds |
| rho=b-D uhat | True residual in equation units; callback/operator approximation must be charged to the same target equation |
| bar D inverse witness | Current target shifted solve gain, transported into declared state norm |
| C, bar C | Main, embedded, dense or physical goal readout, with readout defect retained |
| B-word row closure | Finite linear semantic reduction covering the declared frozen family and all admissible shifts |
| denominator and guard domain | Explicit enabledness/pole domain; separate real norm margin |

## D. Formal precision after rational extension

For R=k[[epsilon]], assume B_a and C have R entries and every used denominator d_{B_a}(z) is a unit of R (nonzero reduction modulo epsilon). Formula B2 stays in End_R(V), so its reduction commutes with every R_n=R/(epsilon^n). The finite B-word row closure and D10-T2’s Tor/Smith comparison remain available, with the same observation map K and its actual torsion data. No new unbounded list of h-samples is needed to define the structural closure.

If d(z) has positive epsilon valuation, its inverse is not an R-endomorphism. It may live only over k((epsilon)) and lower valuation. This changes the precision contract and cannot be treated as a unit localization preserving the original R_n states. For the scalar D=epsilon, an exact solve u=b/epsilon loses one epsilon-adic order; the formal algebra must record that loss explicitly. A floating resolvent norm and the formal valuation are separate estimates; neither is inferred from the other.

The rational-localization theorem A1 may still hold in a larger ring, but this does not preserve the old reduction tower automatically. Likewise finite generation of an observation algebra does not imply bounded precision overhead: D10-F5’s R[epsilon x] inside R[x] already has unbounded torsion exponents among its powers. In VigilODE, the useful finite precision route is the declared finite module of linear quantities plus verified operator/shift hypotheses, not an unrestricted polynomial algebra promise.

## E. Scientific disposition and evidence

Adopt A1 as a relation-level extension with a common pullback domain. Adopt B1–B3 for fixed finite operator families, central admissible shifts, and matching output/residual/guard contracts. Adopt C1–C3 as exact mass-pencil identities with separately typed state and equation maps, valid even for singular M when D is invertible. Reuse D8’s full-state factor theorem and stage dependency propagation. The scalar domain, guard and inverse-gain examples identify missing hypotheses in concrete candidate reductions; they are not new strong no-go results.

New beyond D8: localization-level relation closure, all-shift finite closure with explicit polynomial formula and its adaptive qualification, and the mass/equation-space connection decomposition. Reused from D8/D10: abstract guarded factorization, identity-mass resolvent commutator, residual triangular propagation, readout correction, finite-free precision comparison.

Remaining project obligations are specific: identify an actual frozen operator family with useful proper row closure; give current denominator/inverse-gain witnesses; state all retained outputs/guards/ports; instantiate P,R and their defects; evaluate whether bound construction costs less than the work it saves. The last item is not measured in this theory cycle.

### Primary source checks

[S1] The Stacks Project, Lemma 10.31.1 (tag 00FN), polynomial finite type extensions and arbitrary localization preserve Noetherianity. Opened full HTML 2026-11-30: https://stacks.math.columbia.edu/tag/00FN . Used only for the two ambient rings in A1; finite observation-algebra generation is not inferred.

[S2] The Stacks Project, Section 10.16, Lemma 10.16.1 (tag 05G6), Cayley–Hamilton over commutative rings. Opened full HTML 2026-11-30: https://stacks.math.columbia.edu/tag/05G6 . Formula B1 and the quotient/connection deductions above are derived explicitly from an annihilator, rather than attributed verbatim to that source.

General finite-dimensional observability and behavioral quotients are already cited in D8/D10; this note makes no fresh novelty comparison beyond the two exact algebraic ingredients. Exact example output is in `algebra_connection_checks.json`, generated by the accompanying script; finite checks supplement the displayed general proofs.

### Actual exact-check execution

Command: `python3 vigilode_frg_theory_20261130/work/algebra_connection_checks.py`. Exit code 0. Python 3.12.14, SymPy 1.14.0. All 114 exact assertions passed. They include 46 matrix-entry checks of the annihilator polynomial/inverse formulas, 30 quotient/word matrix-entry checks, 9 typed-pencil/computed-vector/readout entries, 16 rational-iterate/pullback cases (n=1,...,8), and remaining structural and counterexample checks. The singular-mass example has det M=0 but det D=z(5 z^2+12 z+6), so the symbolic identities are interpreted where that polynomial and the target determinant are nonzero. Checks use rational symbolic algebra; no floating calculation. Proof status of A1/B1/C1/C2 rests on the displayed derivations, independently of the finite example checks. Parent/fresh review is not claimed to have occurred in this constructor artifact.
