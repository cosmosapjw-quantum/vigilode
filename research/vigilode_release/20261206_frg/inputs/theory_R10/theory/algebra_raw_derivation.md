# Algebraic numerical descent and consumer-complete stage quotients

## Work packet and evidence state

Owner: `/root/vigilode_algebra_route`. Selected work: PhysMath 1.3.0 R4–R5, with finite exact arithmetic checks supporting the construction. Base source identity supplied by the coordinator: HEAD `472004029d72fbf2b9d6fd2f0ff73c1b5ec2ea7a`. The protected checkout was initially inspected at `/home/cosmosapjw/worktrees/vigilode-full-release-gate-20261205` and was subsequently relocated, at the same HEAD, to `/home/cosmosapjw/vigilode` according to the coordinator's closeout message. This work edits no production source. Readable current-source snapshots are under `../inventory/snapshots/`. Independent R6 review is owned by the coordinator and has not been performed by the constructor.

The mathematical objective is an explicit bridge from future-observable closure to numerical computation under the original same-error/full-cost G0. Three different constructive objects are retained: an exact state quotient, an exact quotient of the stage program's linear interfaces, and a transported residual quotient. They have different hypotheses and computational consequences.

| Result | Evidence state | Meaning |
|---|---|---|
| Affine-related RK maps commute, including embedded/dense linear readouts | Established in affine-equivariance literature; direct stage proof below | Exact-arithmetic numerical-map statement |
| Affine-related raw-U Rosenbrock maps commute under shifted-operator intertwining and solvability | Derived below | Includes approximate-J/W methods only with their extra operator condition |
| Nonlinear continuous descent does not imply the same RK method descends | Derived counterexample | Local counterexample to that implication |
| Order-p one-step commutator is O(h^(p+1)) under explicit regularity/local-error assumptions | Derived below | Constants are not asserted to be stiff-uniform |
| Consumer-complete stage-prefix encoding and online update | Derived below | Constructive sufficient realization, minimal among encodings preserving specified primitive linear interfaces |
| Exact residual-to-consumer annihilator and nonlinear remainder | Derived below | Linear/fixed-secant exact; frozen tangent first order |
| Current RODAS5P readout/prefix ranks and sparse-support identification bounds | Finite exact-arithmetic verified, `algebra_exact_run/evidence.json` | Rounded current coefficient table only; residual-transfer code additionally fixes f=-y,h=1/10 |
| Same-error wall-time or JVP savings for current VigilODE | Unresolved, not executed | Requires a later finite implementation/ablation; no production modification here |

No claim of literature novelty is assigned. Ordinary observability, affine equivariance, internal-stability analysis and low-storage implementations are relevant established antecedents. The application-specific output is the precise primitive-interface set, the replay-aware compression distinction, and the equations tying quotient defects to the inspected raw-U program.

## 1. Definitions and conventions

Let V=R^n and Z=R^m. All arithmetic in the theorems is exact. A fixed nonautonomous IVP is x'=f(t,x), with local uniqueness on the domain used. A time-independent affine observation is

    q(x) = Π x + a,                 Π: V -> Z.

A reduced field g is related to f when

    Π f(t,x) = g(t,q(x)).                                      (1.1)

This is an equality on a declared stage/trajectory domain, not a probe-based inference. Π need not be invertible. Surjectivity onto the declared reduced domain is convenient; otherwise restrict g to the image and an appropriate neighborhood containing all reduced stages. If f and g are differentiable, (1.1) implies

    Π D_x f(t,x) = D_z g(t,q(x)) Π,
    Π ∂_t f(t,x) = ∂_t g(t,q(x)).                              (1.2)

The second identity assumes time-independent q. State increments U have state units; ordinary RK derivatives K have state/time units. h and s=hγ have time units, γ and tableau entries are dimensionless, J has inverse-time units, and I−sJ is dimensionless. A nonlinear q can have different units, e.g. q(x)=x²; its first and second derivatives carry the corresponding conversion units.

The ordinary RK K in Section 2 is a derivative. The native C2 canonical K stages inspected later are **state increments** because their RHS is h f; their notation must not be silently substituted into Section 2's formulas. Raw U and native canonical K are two state-increment representations whose actual coefficient maps must be retained.

The observation equivalence is x~x' iff q(x)=q(x'). For an exact numerical map Ψ, descent means there is a reduced map Ψbar satisfying q Ψ=Ψbar q. It is an additional claim that Ψbar equals application of the **same named numerical method** to g. Distinguish both from functional equivariance for the graph augmentation (x,q(x)).

An error estimator, a dense polynomial, a solver stopping rule and a reporting counter are separate consumers. A counter measuring work need not be numerically equal between candidate and baseline: it is part of the cost objective. A counter or norm that changes control flow must be included when claiming identical adaptive/control traces. Equal physical error under G0 can allow different meshes and work counts, so trace equality is a useful stronger route, not the definition of G0.

## 2. Exact affine quotient of an RK step

Consider identical s-stage RK tableaus (A,b,c) on f and g:

    Y_i = x + h Σ_j a_ij K_j,       K_i = f(t+c_i h,Y_i),
    Z_i = q(x) + h Σ_j a_ij L_j,    L_i = g(t+c_i h,Z_i).

For explicit RK, suppose the required stages are in the relation domain. Inductively, if L_j=ΠK_j for j<i, then

    Z_i = Πx+a+hΣ_j a_ij ΠK_j = q(Y_i),
    L_i = g(t+c_i h,q(Y_i)) = Πf(t+c_i h,Y_i) = ΠK_i.

The induction starts with Y_1=x, Z_1=q(x). Therefore

    q(x+hΣ_i b_i K_i) = q(x)+hΣ_i b_i L_i.                    (2.1)

For implicit RK, projection of every full stage solution is a reduced stage solution. Equality with the chosen reduced numerical map follows if the reduced stage system has a unique solution in the specified domain, or if branch selection is explicitly compatible. Full-stage uniqueness is not needed merely to prove that its projection solves the reduced equations.

An embedded row bhat gives exactly

    e = hΣ_i (b_i−bhat_i)K_i,       ebar = Πe.                 (2.2)

For a continuous extension

    p_h(θ)=x+hΣ_i β_i(θ)K_i,

the same calculation gives q(p_h(θ))=pbar_h(θ) for every θ for which the extension is defined. This is an identity of the **represented polynomial/function**. It does not by itself give an enclosure of the exact ODE solution. Additional endpoint derivative stages also commute when they are actual f evaluations at already-related states.

No linearity of f is assumed: only the observed component must close as in (1.1). For example f(x,z)=(x²,(1+x)z), q(x,z)=x gives g(x)=x², while the hidden component is nonlinear and is driven by x.

### Adaptive corollary

Suppose, in addition, every decision-affecting consumer factors through the preserved data, initial controller history agrees, and the same deterministic controller and branch rules are used. This includes error normalization, interior error tests, event/readout predicates, source/method selection and any work-limit predicate. Then induction over attempted steps gives the same accepted/rejected choices, h sequence and preserved outputs. A full-state WRMS norm generally does not factor through a proper component projection. The corollary therefore cannot be applied merely because (2.2) holds for Πe.

## 3. Raw-U Rosenbrock descent and a defect identity

Use the inspected source's stage convention, with s=hγ and frozen W=I−sJ0:

    W U_i = s f(t+c_i h, x+Σ_{j<i} a_ij U_j)
            + γΣ_{j<i} C_ij U_j + h s γ_i f_t0.              (3.1)

Let Wbar=I−sJbar0, with both W and Wbar invertible. Require

    ΠJ0 = Jbar0Π,      Πf_t0 = g_t0,                          (3.2)

as well as (1.1). The exact-J choice J0=Df(t,x), Jbar0=Dg(t,qx) gives the first condition by (1.2). A lagged/approximate Jacobian must satisfy (3.2) separately. Then

    ΠW = WbarΠ,        ΠW^−1 = Wbar^−1Π.                    (3.3)

Applying Π to (3.1), and using the same induction as for RK, proves Ubar_i=ΠU_i. Thus y_new=x+Σb_iU_i, embedded difference Σd_iU_i, and any dense coefficient ΣH_riU_i commute with q/Π as appropriate. The usual affine shift a occurs on states only, not on increments.

The explicit-time derivative term is necessary in this argument: preserving only f and J while changing f_t does not preserve a nonautonomous Rosenbrock step.

### Approximate intertwining

For a declared operator defect

    E = ΠJ0−Jbar0Π,

the exact rectangular resolvent identity is

    ΠW^−1−Wbar^−1Π = s Wbar^−1 E W^−1.                    (3.4)

Proof: ΠW−WbarΠ=−sE. Multiply by Wbar^−1 on the left and W^−1 on the right, then rearrange. Hence

    ||ΠW^−1−Wbar^−1Π|| <= |s| ||Wbar^−1|| ||E|| ||W^−1||.  (3.5)

No commutativity or stiffness-based cancellation is used. This is distinct from the historical C2 split-resolvent claim corrected in the supplied erratum.

### Stagewise quotient mismatch in computational form

Let Utilde_i be the full computed stages and Ubar_i reduced computed stages. Define signed residual contributions by

    W Utilde_i = RHS_f(Utilde_<i) + r_i,
    Wbar Ubar_i = RHS_g(Ubar_<i) + rbar_i.

Thus the conventional true residual RHS−WUtilde is −r_i. Using norms hides this sign; the signed identities do not. Set

    δ_i = ΠUtilde_i−Ubar_i,
    d_i = Πf(t_i,Ytilde_i)−g(t_i,q(Ytilde_i)),
    d_t = Πf_t0−g_t0,
    Δr_i = Πr_i−rbar_i.

If q of the initial states agrees, direct subtraction gives

    Wbar δ_i = s [g(t_i,q(Ytilde_i))−g(t_i,Zbar_i)]
               + γΣ_{j<i}C_ijδ_j
               + s d_i + h s γ_i d_t + Δr_i + s E Utilde_i. (3.6)

The sign of the E term is positive since WbarΠ=ΠW+sE. If g is L_i-Lipschitz on the line segments involved and κbar bounds ||Wbar^−1||, define dnorm_i=||δ_i||. Then

    dnorm_i <= κbar [Σ_{j<i}(|s|L_i|a_ij|+|γC_ij|)dnorm_j
                    + |s| ||d_i|| + |hsγ_i| ||d_t||
                    + ||Δr_i|| + |s| ||EUtilde_i||].         (3.7)

This finite lower-triangular recurrence separates source closure error, derivative compatibility error, solve error and shifted-operator error. Exactly zero terms recover the descent theorem. It is a direct sufficient bound; it is not a uniform stiff-order theorem and does not supply missing source-owned defect bounds.

## 4. Nonlinear descent: counterexample, commutator and a positive correction

For a smooth nonlinear q, continuous projectability means

    Dq(x)f(t,x)=g(t,q(x)).                                    (4.1)

With uniqueness, exact flows satisfy q φ_f^h=φ_g^h q. The same RK map need not commute.

Take x'=λx, q(x)=x², u'=2λu, x0=1. Forward Euler gives

    q(Ψ_f^h(x))−Ψ_g^h(q(x)) = λ²h²x².                      (4.2)

At λ=1, h=1/2, the values are 9/4 and 2, with difference 1/4. The map is a genuine many-to-one observation on R, and the same example also works as a coordinate change on x>0. Equation (4.1) holds exactly. The failed implication is specifically “continuous projectability implies the same Euler method commutes”.

More generally Euler's defect is exactly

    q(x+hf)−q(x)−hDq(x)f
      = h² ∫_0^1(1−τ) D²q(x+τhf)[f,f] dτ.                 (4.3)

Thus ||D²q||<=M on this segment implies a defect bound h²M||f||²/2. Curvature of the observation is the explicit mechanism.

### Corrected order statement

Assume both one-step methods have local order p on a common compact domain:

    ||Ψ_f^h(x)−φ_f^h(x)|| <= C_f |h|^(p+1),
    ||Ψ_g^h(qx)−φ_g^h(qx)|| <= C_g |h|^(p+1),

and q is L_q-Lipschitz between the full exact/numerical outputs. Exact flow descent and the triangle inequality give

    ||qΨ_f^h(x)−Ψ_g^h(qx)||
      <= (L_q C_f+C_g)|h|^(p+1).                           (4.4)

If signed local-error expansions exist, with Ψ−φ=h^(p+1)E+O(h^(p+2)), then

    qΨ_f^h−Ψ_g^h q
      = h^(p+1)[Dq(x)E_f(x)−E_g(qx)] + O(h^(p+2)).         (4.5)

These constants can depend on stiffness, derivatives and the observation geometry. For matched fixed steps and a reduced step Lipschitz factor at most 1+Lh with L>=0, the mismatch over a fixed interval T is at most K T exp(LT) h^p, K=L_qC_f+C_g. The compared trajectories and local estimates must remain in the common declared domain. The same telescoping proof gives K T exp(LT) h_max^p for matched variable steps. If a signed growth coefficient is used, replace the exponential by exp(max(L,0)T). Adaptive methods choosing different meshes need a different comparison.

Dense extensions satisfy the analogous uniform-in-θ estimate if both local dense-error bounds are uniform in θ. The polynomial degree alone does not supply those bounds.

### Positive nonlinear construction: a corrected quotient step

For implicit midpoint on x'=x, write Y=x+(h/2)Y and x_+=x+hY. Set u=x² and Z=Y². Squaring x=(1−h/2)Y yields

    Z = u + h Z − (h²/4)Z,
    u_+ = u + 2hZ.                                         (4.6)

This reduced rule is exactly the descended midpoint map, while it is not ordinary implicit midpoint on u'=2u. At h=1/2,u=1 it gives Z=16/9 and u_+=25/9; ordinary reduced midpoint gives 3. Formula (4.6) is a special case of quadratic projectability with an additional F''(f,f) correction. It shows a constructive route after the simple commuting-square claim fails. It does not meet current fifth-order G0 by itself.

## 5. Completed-stage readouts and future propagation are different quotients

Let U=(U_0,...,U_{s−1}) be a completed stage record. A specified family of linear readouts has form O=C U (constant/base terms cancel between compared records). For polynomial dense output, equality for every θ is equivalent to equality of each coefficient in a linearly independent scalar basis. Stack these coefficient rows, endpoint, and embedded rows in C.

Then the exact static equivalence is

    U~U' iff C(U−U')=0.                                    (5.1)

This statement is just linear algebra; it is useful as a **completed record** storage/evaluation quotient. It does not say that a perturbation introduced during stage i remains in this kernel after future stages are recomputed.

For example the three scalar stage readouts endpoint U0, embedded U1 and dense θU0+θ(1−θ)U2 distinguish δU=(0,0,1): endpoint and embedded changes vanish while the dense change at θ=1/2 is 1/4. This is an interface example, not a claimed RODAS tableau.

### Exact residual transport for an affine stage program

Let each W_i be invertible and consider the acyclic stage equations

    W_i U_i = b_i + Σ_{j<i} B_ij U_j + r_i.

Set R_i=W_i^−1, K_ij=R_iB_ij, D=diag(R_i). The block matrix K is strictly lower triangular, hence K^s=0 and

    δU = (I−K)^−1 D δr = (I+K+...+K^(s−1))Dδr.            (5.2)

For readout O=Σ_i C_iU_i, compute the backward block rows

    Λ_j = C_j + Σ_{i>j}Λ_iK_ij,
    S_j = Λ_jR_j.                                          (5.3)

Substitution, or multiplication of (5.2), proves exactly

    δO = Σ_j S_j δr_j.                                    (5.4)

For several consumers stack their Λ and S maps. The maximal residual perturbation space invisible to this declared fixed linear stage program is ker[S_0 ... S_(s−1)]. A perturbation only at stage j is invisible precisely when it belongs to ker S_j. These two kernels differ: coordinated cancellations between residuals are not independently disposable residual directions.

For scalar/covector outputs one may compute (5.3) by transpose actions/solves. Such actions have a cost and require access; they are not implicitly free. A kernel characterization alone does not provide a cheaper algorithm for finding or enforcing its elements.

### Future-stage nonlinear feed-through

For raw-U stages (3.1) compare two fixed-map trajectories with the same x,h,W,f_t0. If f is C¹ on the line segment between each pair of stage states, define the actual secant Jacobian

    Jsec_i = ∫_0^1 Df(t_i,Y_i+τδY_i)dτ.

Then the exact finite perturbation satisfies (5.2)–(5.4) with

    B_ij = s a_ij Jsec_i + γC_ij I.                         (5.5)

The transfer operator now depends on the compared trajectories/residuals. It is an exact conditional formula, not a fixed universal nonlinear quotient known before solving.

If J_i=Df(t_i,Y_i) is frozen at an unperturbed stage, let Λ_i and S_i use this tangent linearization. Let Δr_i=r_i^perturbed−r_i^base be the difference of the signed residual contributions; the baseline need not be an exact solve. If ||D²f(t_i,·)||<=H_i along the segment, Taylor's theorem gives

    δO = Σ_i S_i Δr_i + sΣ_i S_i η_i,
    ||η_i|| <= (H_i/2)||δY_i||²,
    ||δY_i|| <= Σ_{j<i}|a_ij| ||δU_j||.

Consequently

    ||δO−Σ_iS_i Δr_i||
      <= (|s|/2)Σ_i ||S_i||H_i(Σ_{j<i}|a_ij| ||δU_j||)².  (5.6)

A tangent-annihilating perturbation therefore leaves, in general, a quadratic readout change. Equation (5.6) gives a concrete correction rather than promoting tangent cancellation to exact nonlinear invisibility.

Take explicit midpoint on y'=y², y=1, h=1/2:

    K0=1,
    K1=(1+(h/2)K0)²,
    y_+=1+hK1.

Perturb K0 by ε=1/4 before recomputing K1. The endpoint row has zero direct coefficient on K0, yet the final endpoint changes by 41/512. If an additive residual r1=−hY1 ε=−5/32 is also inserted at the second derivative stage, the tangent endpoint response cancels but the exact endpoint change is h³ε²/4=1/512. Endpoint, embedded and dense consumers must each be tested with their own rows.

## 6. Exact online compression of stage interfaces

This is the principal constructive program-level result. It gives an executable representation, not only an output-equivalence definition.

Fix an acyclic stage program whose nonlinear calls see affine combinations of prior stages. At a cut k, the completed prefix is U_<k=(U0,...,U_(k−1)). Let F_k be the finite family of coefficient rows of **all primitive linear values that the allowed future execution may request from this prefix**. These include:

* state combinations before every future nonlinear RHS call;
* Rosenbrock C-row couplings before every future solve;
* final, embedded and polynomial dense readout rows;
* any prefix-dependent decision input;
* combinations used by allowed replay/fallback branches.

Already-computed scalar/Boolean summaries, controller history and source/operator identity are auxiliary state and are kept separately. If a future norm/finite-value decision has not yet been evaluated, its full linear vector argument belongs to F_k. The rank result below concerns the displayed stage-vector interfaces, not an assertion that every piece of algorithmic state is a linear function of U.

Take a matrix M_k whose rows form a basis of span F_k, and store

    Z_k=(M_k⊗I_n)U_<k.                                     (6.1)

Every row v∈F_k has v=α_v M_k, so the corresponding primitive value is α_vZ_k. Therefore all subsequent nonlinear calls, solve right-hand sides and named readouts can be reconstructed exactly from Z_k plus new stages. No linearity, approximation or derivative bound on f is needed: the inputs to f are equal.

For a forward acyclic execution with no newly introduced consumer, the restriction to the first k entries of each row needed at cut k+1 lies in span F_k. Hence there are T_k and a column v_k with

    M_(k+1)[:,0:k] = T_k M_k,
    Z_(k+1)=(T_k⊗I_n)Z_k+(v_k⊗I_n)U_k.                    (6.2)

This proves an online realization. The rows determine what must be retained; (6.2) determines how to update it.

Among linear encodings that preserve every specified primitive interface for arbitrary prefix values, rank M_k is minimal. Indeed, if an encoding N_k admits a factorization of all these rows, then ker N_k is contained in ker M_k, so rank N_k>=rank M_k. The qualifier matters: preserving only final outputs after algebraic cancellation, or restricting to a particular reachable stage manifold, can admit smaller encodings.

The theorem is a source-consumer form of finite-dimensional sufficient representation and low-storage stage algebra. Its application is not inferred from continuous observability alone. Replay closure can change rank, and transformations can change floating-point rounding/internal stability. The exact-arithmetic result must be followed by same-error/full-cost validation if implemented.

### A stable basis bound, independent of RREF conditioning

Choose M_k=Q_k with orthonormal rows. Then ||Q_k U||_F<=||U||_F. A primitive row v in its row space has the exact reconstruction α_v=vQ_k^T and ||α_v||_2=||v||_2. Thus the representation introduces no extra Euclidean condition factor beyond the norm of the original requested row.

For successive cuts let T_k=Q_(k+1)[:,0:k]Q_k^T and v_k=Q_(k+1)[:,k]. Row-space nesting gives

    T_k T_k^T+v_k v_k^T=I,
    ||[T_k v_k]||_2=1                                     (6.7)

whenever the new quotient is nonzero. The combined update in (6.2) is therefore a contraction of the concatenated old encoding and new stage in Euclidean norm. In particular ||T_k||_2<=1. This is an exact representation bound; it avoids the potentially severe coordinate conditioning of a rational RREF basis.

For floating-point coefficients Qhat,That,vhat, retain their representation residuals explicitly: E_v=v−αhat_v Qhat and E_k=Qhat_(k+1)[:,0:k]−That_kQhat_k. A reconstructed primitive has error bounded by

    ||αhat_v Zhat−vU|| <= ||αhat_v|| ||Zhat−Qhat U|| + ||E_v|| ||U||

plus its dot-product rounding. An update adds E_k U_<k, coefficient-rounding error and multiply/add rounding to the propagated old encoding error. Under the standard floating-point model without under/overflow, a length-r dot product satisfies |fl(α·z)−α·z|<=γ_r |α|·|z|, γ_r=ru/(1−ru). This local bound, together with (5.2) or (5.6), identifies the error quantities to test. A numerical SVD diagnostic is useful but not a proof that rounded Q spans the exact rational row space. Keeping the exact rank and recording residual norms avoids silently deleting a nearly dependent direction.

These bounds establish a stable **available basis**, not a cost win: applying an orthogonal compression can require more matrix-vector work than the original structured primitive rows. The source's A/C/H rows provide an alternative basis with simpler reuse; its singular values and condition number are diagnostics for choosing between representations.

### The current RODAS5P completed record

The inspected source computes

    y_new = y_old + b U,
    e_emb = U7,
    D_r = H_r U,  r=0,1,2,
    p4(θ)=y_old+ℓ(θ)U,
    ℓ(θ)=θb+θ(1−θ)(H0+θH1+θ²H2).                          (6.3)

Thus the completed polynomial/embedded record uses C=[b;e7;H0;H1;H2]. For this table it has five rows and eight columns; the finite exact rank check determines whether all five are independent. An arbitrary static kernel perturbation preserves the entire quartic and its derivative, not merely a finite sample set.

At cut k=7, b[0:7]=A7[0:7], exactly in the supplied rounded table. For a forward-only program, before stage 7 one may preserve the five primitive vectors

    A7 U_<7,  C7 U_<7,  H0 U_<7,  H1 U_<7,  H2 U_<7.       (6.4)

The future stage state and RHS use the first two; the endpoint uses A7 U_<7+U7; the three dense rows update with H_r7 U7; embedded output is U7. This is a concrete 7-to-5 prefix encoding when the five rows are independent.

The live C3 program has an additional consumer. After all eight solves it may choose `worst_stage` from residual contributions and recompute that stage through stage 7. Supporting every such suffix replay with preserved prefix data requires earlier A/C rows as well. All seven subdiagonal A_(i,i−1), i=1,...,7, are nonzero in the table, so the replay set includes a triangular family spanning all seven old stages. The forward-only 7-to-5 encoding therefore cannot silently replace C3's storage while preserving its current replay policy. It can be applied after replay has finished, or combined with an explicit reconstruction/recompute policy whose cost is counted. This is a local source-specific constraint, not a theorem against other compression strategies.

### Dense lift closure

Current C3 computes a W-filtered midpoint defect and then an optional second solve:

    E1 = R[(h/2)(p4'_t(1/2)−f(t+h/2,p4(1/2))) + rE1],
    E2 = R[E1+rE2],
    p5(θ)=p4(θ)+A(θ)E1−[A(θ)+B5(θ)]E2.                   (6.5)

At fixed y_old,h,W and equal solve residual contributions, equality of the complete p4 polynomial implies equal midpoint nonlinear input, derivative and E1/E2; hence the same p5. Thus C's static quotient suffices for this downstream value computation. Stage RHS norms, fallback decisions, residual certificates and work traces remain separate consumers.

For transported stage perturbations, append E1 and E2 to the acyclic graph. Set ΔrE1=rE1^perturbed−rE1^base and ΔrE2=rE2^perturbed−rE2^base. Since δp4(θ)=Σ_iℓ_i(θ)δU_i,

    δE1 = R[ΔrE1+Σ_i((1/2)ℓ_i'(1/2)I−(h/2)ℓ_i(1/2)Jsec_mid)δU_i],
    δE2 = R[ΔrE2+δE1].                                   (6.6)

The factor 1/h in the physical-time derivative cancels the h/2 prefactor. Equations (5.3)–(5.5) now apply to the enlarged graph. This includes nonlinear midpoint feed-through and both added solve residuals, while the already-supplied C3 two-solve lemma holds polynomial input fixed. Formula (6.6) is a direct missing connection, not a claim that the current source evaluates or certifies it.

### C2 canonical-K sweeps and lazy lift

The inspected C2 program uses canonical state-increment K stages and a fixed split operator W0=I−hγL. The predictor's primitive rows are alpha_i K and gamma_matrix_i K. Every configured residual sweep revisits all stages, consumes each individual K_i through the full frozen-J residual, tests the maximum residual norm against the previous sweep, solves for corrections delta K_i using (alpha+gamma_matrix) rows, and updates all K_i. Consequently a completed-record quotient cannot be inserted before these residual/sweep consumers finish.

After the last sweep, the named linear readouts are

    y_trial = y_old + b K,
    e_emb = btilde K,
    D_r = dense_d_r K.

The C2 lazy lift is invoked only after endpoint acceptance and when an interior output is requested. It computes the same quartic midpoint value/derivative from these rows, evaluates N(t_mid,p4)+L p4, then makes two W0 solves and uses the same p5 combination as (6.5). Its tolerances additionally read ||midpoint RHS|| and ||E1||, so those norms belong to the live postprocessing interface. Equality of all five completed linear readouts preserves the quartic, the midpoint nonlinear input and these solve RHS values, conditional on fixed source/operator/solver behavior. Outward polynomial-width and transactional finite-output consumers remain included. The raw-U numeric rank result below is not relabeled as a numeric rank proof for C2's transformed coefficients.

Both C2 and C3 recompute the same three dense rows in the midpoint probe and in both output phases for every interior sample. Caching these three final rows after all stage/sweep/fallback mutation has finished is a concrete evaluation-reuse candidate. For m interior samples, C3 calls this 3-row evaluation once for its mandatory probe and 2m times for validation/emission. A cache reduces 1+2m identical evaluations to one. C2 uses 1+2m when the lazy lift is active and 2m otherwise. Since each row is an 8-term dot product, the literal source loop uses 24n multiplications and 24n accumulations per evaluation; an idealized first-term-initialized dot product would use 21n additions instead. The cached values can be formed with exactly the original summation order. Memory traffic, cache invalidation, output multiplicity and full wall time must decide the actual benefit. This changes neither the number of nonlinear stages nor their dependency depth.

## 7. Current source contract and G0 relevance

The current inspected `crates/vigilode/src/evo_wave06.rs` contains these exact interfaces:

| Source section | Mathematical interface | Consequence |
|---|---|---|
| `BorrowedShiftedJvp::apply` | x−hγJ(t_n,y_n)x | W is frozen at the attempt's old state |
| `assemble_stage_rhs` | Equation (3.1) | A, C and explicit-time derivative must be preserved |
| stage solve loop | RHS norm, `tol_i`, solve residual norm and finite checks | A mere output kernel does not preserve stopping/fallback behavior |
| frozen-J diagnostic and causal fallback | weighted residual sum, worst-stage suffix replay | Replay must be added to the future-interface set |
| endpoint/WRMS loop | bU and U7; scale atol+rtol max(|y_old|,|y_new|) | Full error vector and endpoint-dependent normalization are distinct |
| midpoint probe | E1 from p4 and f(midpoint,p4) | Adds a nonlinear downstream consumer |
| acceptance | max(err_end,eta_mid)<=1 | Endpoint acceptance alone is incomplete |
| optional lift/emission | E2, p5, outward represented-polynomial widths | Lift inputs and finite-output checks must be retained |

The supplied release erratum already corrected the broad C3 certificate. This work uses its raw-U equation and respects the current comment describing B_dual as a frozen-J model diagnostic. No repetition of its scalar absolute majorant is labeled new here.

An implementation contract for this route would require: a source-owned q or interface matrix; the exact coefficient/operator epoch; a declared primitive-consumer and replay set; reconstruction maps; error-norm and output-clock identity; floating-point/internal-stability tests for changed arithmetic; and total cost including basis construction, transforms, transpose/JVP actions, residual recomputation, failed solves and replay. These are concrete data, not a permission flow.

For the original full-state G0, replacing a full physical solution by a few observables changes the target unless a certified full reconstruction is supplied. Stage-interface compression preserves the physical state target and is therefore the more immediate exact-algebra bridge. The present result identifies a completed-record reduction and a replay obstruction to a particular early reduction; it does not yet establish compute savings. A same-error candidate can alternatively use the transported-residual bounds, but their evaluation cost and validity domain must be included.

## 8. Literature correspondence and limits

McLachlan, Modin, Munthe-Kaas and Verdier, *B-series methods are exactly the affine equivariant methods*, Numer. Math. 133 (2016), 599–622, arXiv:1409.1019, is the primary affine-naturality antecedent. The direct finite-stage proof above is narrower and exposes main/embedded/dense interfaces explicitly.

McLachlan and Stern, *Functional equivariance and conservation laws in numerical integration*, arXiv:2111.10042v2, Definition 2.4 and Section 2.2, distinguish graph functional equivariance from strong equivariance for every related pair of vector fields. The present exact quotient asks for the latter commuting relation on the declared source, plus stage solvability; graph augmentation alone does not prove a closed reduced stage program.

Stern and Viviani, arXiv:2411.12634v2, investigate quadratic projectable RK methods with an additional F''(f,f) closure and altered descended stage equations. Equation (4.6) is a direct scalar instance of this positive mechanism. Its lower-order family is not claimed to replace the current fifth-order requirement.

Ketcheson, Lóczi and Parsani, *Internal Error Propagation in Explicit Runge–Kutta Methods*, SIAM J. Numer. Anal. 52(5) (2014), 2227–2249, arXiv:1309.1317, analyze implementation-dependent internal stability. This is why exact representation equivalence in (6.2) does not imply unchanged floating-point behavior.

Primary-source URLs: https://arxiv.org/abs/1409.1019 ; https://arxiv.org/abs/2111.10042 ; https://arxiv.org/abs/2411.12634 ; https://arxiv.org/abs/1309.1317 . The literature agent owns full-text source checking and novelty comparison. The constructor has not independently re-proved the cited classification theorems, and none is needed to validate the elementary direct proofs here.

## 9. Scope closeout for this work package

The R4–R5 outputs are the constructive maps/proofs (2.1)–(6.7), explicit rational discriminators and a current-source primitive-interface contract. The finite table-rank, spark, transport and example checks have completed under the frozen contract. Remaining obligations are sharply separated: independent R6 proof checking; later implementation and same-error/full-cost measurement if this route is selected. No universal impossibility claim, solver release claim, or numerical-performance claim follows from the present algebra.

## 10. Executed finite evidence

`algebra_exact_checks.py` ran through Mathbox 4.0.0's bounded runner using Python 3.12.16, standard-library Fraction and NumPy 2.3.5. The contract and command were written before execution. The observed manifest reports `completed`, exit 0, runtime 0.317995 s, unchanged input hashes and all declared outputs. The independent manifest validator returned exit 0 with `valid evidence record`. This validates provenance/execution; mathematical evidence comes from the finite assertions below and the direct proofs above.

The current coefficient fixture is parsed exactly as binary64 literals and then converted to rational numbers. All rank, kernel, spark, forward/backward identity and nonlinear example assertions use rational arithmetic after that conversion. The theorem does not require the rounded coefficients to equal unavailable higher-precision author coefficients.

| Finite object | Result |
|---|---|
| C=[b;e7;H0;H1;H2] | rank 5, nullity 3; exact nonzero pivot minor and kernel basis stored |
| Forward-only rank at cuts 0,...,8 | 0,1,2,3,4,5,6,5,5 |
| Rank with all allowed suffix-replay interfaces still live | 0,1,2,3,4,5,6,7,8 |
| spark(C) | 5; all 162 subsets of sizes 1–4 independent; columns 0–4 give an exact dependence |
| S=C(I−K)^−1D for f=-y,h=1/10 | rank 5, spark 6; all 218 subsets of sizes 1–5 independent; first six columns dependent |
| Static kernel versus injection kernel | Stored nonzero v satisfies Cv=0 but Sv≠0 |
| Per-stage scalar injection | Every individual stage has a nonzero stacked consumer response |
| Forward substitution versus backward transpose recurrence | Exactly identical consumer transfer matrix |
| Nonlinear examples | Euler defect 1/4; corrected midpoint 25/9 vs same-RK reduced midpoint 3; future feed-through 41/512; tangent-cancelled remainder 1/512 |
| RK variety t=1,2 | Both have fixed cubic R; y'=y² h³ local coefficient is 13/12 and 1 respectively |

The primitive 5-by-7 prefix basis has numerical singular values approximately (202.49070,46.30771,25.17476,1.73490,0.73508), hence κ2≈275.46734. The completed 5-by-8 C has κ2≈145.04446. These are binary64 diagnostics, not interval-certified values. The orthonormal transition construction had maximum measured row-space nesting residual 3.5264e−15. The norm bound (6.7), rather than these floating-point residuals, is the analytic statement.

Raw evidence: `algebra_exact_run/evidence.json`; manifest and raw stdout/stderr are in the same directory. The raw script, contract and command remain adjacent. No native solver, adaptive trajectory or benchmark was run.
