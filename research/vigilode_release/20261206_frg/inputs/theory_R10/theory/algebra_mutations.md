# Bounded algebraic, control, coding and tropical mutations

This is the R4–R5 addendum requested by the coordinator after the user's scope expanded. It retains VigilODE's same-error/full-cost G0, performs no production edits and claims no field-wide novelty. The exact proofs and current-source consumer map are in `algebra_raw_derivation.md`. This addendum supplies different actual constructions rather than new names for a single missing lemma.

## 1. Coefficient-variety mutation with an exact nonlinear discriminator

Consider an explicit three-stage RK family. Use stage indices 1,2,3 and set

    A = [[0,0,0], [1/2,0,0], [1−t,t,0]],
    b = [w,1−2w,w],
    c = A 1 = [0,1/2,1],
    3tw=1.                                                   (M1)

The equation 3tw−1=0 defines an affine algebraic curve in (t,w); it excludes t=0 without hiding a division. All coefficients are dimensionless. It is a family of actual numerical stage equations, with the same initial state, h and vector field in each comparison.

The linear-test stability polynomial for an explicit RK method is

    R(z)=1+z b^T1+z²b^TA1+z³b^TA²1.

For (M1),

    b^T1=1,
    b^Tc=(1−2w)/2+w=1/2,
    b^TAc=wt/2=1/6.

Hence every point on the curve has

    R(z)=1+z+z²/2+z³/6.                                     (M2)

The independent third-order branched-tree condition is

    b^T(c∘c)=1/3.

On the curve its left-hand side is (1−2w)/4+w=1/4+w/2. Therefore full order three requires w=1/6 and t=2. The coefficient curve preserving R intersects this nonlinear-order variety at this single point. At t=1,w=1/3 all weights are nonnegative and the same scalar R is preserved, but the third-order nonlinear condition fails.

This is visible without a tree-library dependency. For y'=y², y0=1, the exact local solution is 1/(1−h), for |h|<1. Direct expansion of the three stages gives

    y_RK(h)=1+h+h²+(2/3+b^Tc²)h³+O(h⁴)
           =1+h+h²+(11/12+w/2)h³+O(h⁴).

At t=1 this coefficient is 13/12, so the local error starts with h³/12. At t=2 the coefficient is one. The direct exact-rational polynomial calculation checks both cases. This is a discriminator between preserving the scalar stability polynomial and preserving nonlinear order, not a claim that the entire coefficient-variety problem is solved.

**Constructive continuation:** for a proposed mutation family, impose main, embedded, dense and colored/nonautonomous order polynomials separately, then use elimination or exact arithmetic on the resulting variety. Adding a free parameter that preserves only one readout or R(z) is an exploratory candidate, not an admitted fifth-order replacement.

## 2. Tropical support and actual critical depth

For a fixed explicit stage DAG, define a node weight τ_i as the cost/depth of the required nonlinear evaluation and subsequent serial stage work. With an edge j→i whenever the actual primitive input depends on stage j, the earliest finish times satisfy the max-plus recurrence

    d_i = τ_i + max({0} ∪ {d_j : j→i}).                     (M3)

For Rosenbrock raw-U stages, both nonzero A_ij and nonzero C_ij create dependencies; a solve belongs to the stage's node weight. Shared factorizations/Jacobians and parallel vector operations require their own graph nodes rather than being treated as free.

In (M1), a21=1/2 and a32=t are nonzero on 3tw=1. Thus the path 1→2→3 exists for the whole family. With unit RHS depth, d=(1,2,3). At t=1 the edge 1→3 disappears, but the critical depth remains three. The support change is real; it does not shorten the critical path.

A direct path-counting fact sharpens the example. For an explicit RK matrix A, A^k sums length-k directed path weights. If b^TA^(p−1)1≠0, some output-relevant path has p stages. Thus a nonzero z^p coefficient in R(z) requires at least p sequential RHS levels in this explicit fixed-stage representation. Cancellations may reduce the polynomial degree despite a long graph, but cannot create a nonzero path sum with no path. This is a local statement about this representation class; it gives no exclusion for implicit, extrapolated, parallel-in-time, exponential or source-structured methods.

An invertible linear change of stored stage coordinates leaves the abstract completed readout unchanged. It does not by itself replace f(y+ΣaK) by fewer nonlinear evaluations. The new representation must provide the actual argument of every f call, preserve the stage equations and satisfy the same order conditions. Prefix encoding in the main derivation reduces stored/evaluated linear information, while the original nonlinear stage dependencies remain.

Min-plus enters a different question: selecting an evaluation representation after assigning measured costs. If an unchanged dense row costs C_D per evaluation, storing it costs C_store and loading it costs C_load, then N repeated uses favor caching precisely when

    C_D+C_store+N C_load < N C_D.

This can be rearranged when C_D>C_load, but the constants must be measured on the admitted workload. An algebraic minimum over unmeasured cost symbols is not runtime evidence.

## 3. Linear-code syndrome and control realization mutation

For a completed scalar stage record U∈R^8, the inspected RODAS readout matrix is

    C = [b; e7; H0; H1; H2].                               (M4)

The encoded value z=CU is a real linear syndrome: two records have identical named outputs iff their difference lies in ker C. If rank C=5, three real degrees of freedom are discarded per physical component. This is an exact dimension statement over the declared coefficient field, not a Shannon bit-rate claim or a probabilistic noise guarantee.

Adding an output row intersects the old kernel with that row's kernel. Adding an allowed replay interface can likewise remove directions previously invisible to the completed readout. This gives a direct control/coding interpretation of the source's `worst_stage` branch: retaining only the final syndrome loses prefix information needed by a possible future reconstruction request.

For actual injected linear-solve residuals r, the observed syndrome is not Cr but

    δz=C(I−K)^−1Dr,

where K is the lower-triangular stage dependency operator and D contains shifted inverses. Thus the propagated checks are the rows of S=C(I−K)^−1D. Coding language distinguishes the injection space from the stage-record space; control language calls S the finite input-output transfer. Both identify the same concrete matrix, so they are two interpretations of this one result, not two independent pieces of evidence.

For a fixed nonlinear source the exact finite transfer uses actual secant Jacobians and depends on the compared trajectories. The tangent S only detects the linearized component; the explicit midpoint example in the main derivation leaves a 1/512 quadratic endpoint change despite tangent cancellation.

### Exact spark and sparse perturbation identification

Define spark(C) as the minimum number of linearly dependent columns, equivalently the smallest support of a nonzero vector in ker C. The exact rounded-table check finds spark(C)=5: all 162 subsets with sizes 1,2,3,4 are independent, while the first five columns are dependent. The isolated e7 row forces every kernel vector's last component to vanish, so this is not a generic full-spark-five-row assumption. The full rational witness is preserved in `algebra_exact_run/evidence.json`.

For any matrix S, two vectors each supported on at most t coordinates can have the same syndrome only if their difference is a kernel vector supported on at most 2t coordinates. Hence spark(S)>2t guarantees unique identification. Conversely a kernel vector with support at most 2t can be partitioned into two supports of size at most t, giving two distinct t-sparse vectors with the same syndrome. Thus the condition is exact for this sparse-corruption model.

For C this proves uniqueness for at most two corrupted scalar stage entries and failure of uniform uniqueness for three. It also detects every nonzero perturbation supported on at most four stages, provided an exact reference syndrome is known. The same statement extends to stage-vector blocks C⊗I_n: column independence makes the corresponding block map injective, and a scalar dependence tensored with one nonzero physical vector attains the bound.

For the distinct scalar residual-injection matrix S at f=-y,h=1/10, the exact finite check gives spark(S)=6: all 218 subsets of sizes at most five are independent, followed by a six-column dependence. Its two-sparse identification guarantee is the same, but its guaranteed detection support is one larger. This second spark result is tied to the declared scalar affine source; it is not a general noncommuting or nonlinear stage theorem.

A native solver does not ordinarily possess the exact undamaged output syndrome. Therefore these identification statements do not automatically recover an actual solve error or authorize suffix fallback. To make a recovery algorithm, one must provide the reference/independent syndrome, a justified stage-sparsity model, an accurate transport map and the full cost of acquiring and solving those checks. The algebra supplies a precise candidate and a discriminating support bound.

## 4. Stable basis mutations of the same quotient

Three representations can realize the same row space while making different numerical/cost tradeoffs:

| Representation | Construction | Exact benefit | Numerical/computational obligation |
|---|---|---|---|
| Rational RREF | exact elimination on the rounded-table fractions | Exact rank/kernel and symbolic certificates | Large coefficients can amplify rounding; unsuitable as an automatic runtime basis |
| Primitive A/C/H rows | store already-needed RHS/dense combinations | Reuses actual program linear evaluations | Potentially nonorthogonal/poorly conditioned; quantify row norms and reconstruction coefficients |
| Orthonormal Q | QR/SVD basis of the exact row space with rank fixed by exact arithmetic | Storage and combined update norm at most one | Basis generation, finite-precision representation residual and transform cost |

For the orthonormal choice the theorem gives α_v=vQ^T and ||α_v||=||v||, and successive-cut update [T v] has orthonormal rows. These are rigorous norm bounds. Numerical singular values in the finite check are diagnostics of the practical primitive basis; they do not decide the G0 comparison.

Because current C3 can replay an arbitrary stage suffix, prefix basis rank must include replay before the branch closes. A cached completed dense row is still available after replay. The cache mutation is therefore a simpler source-compatible candidate than aggressive early stage deletion. No source implementation is performed in this theory cycle.

## 5. Polynomial-coordinate-ring mutation and the finite-span distinction

For a polynomial source f and polynomial observation q, the continuous closure test is the polynomial identity Dq(x)f(x)−g(q(x))=0. A candidate reduced g can be sought using elimination in the graph ideal I_q=<z−q(x)>. This checks the actual algebraic closure map; the degree chosen for g is a search restriction and must be stated.

Numerical descent asks for a larger identity in the stage/update graph ideal. For Euler on x'=x,q=x²,u'=2u, introduce x_+,u_+ and the ideal

    I=<u−x², x_+−x−hx, u_+−u−2hu>.

Substitution reduces x_+²−u_+ modulo I to h²x², which is nonzero in Q[x,h]. Thus the continuous graph relation is invariant under the vector field but is not preserved by this discrete product update. The exact defect vanishes modulo h², corresponding to first-order agreement. The order-p commutator theorem supplies the analogous truncated-jet statement modulo h^(p+1) when the maps have the required expansions. An equality in a truncated ring must carry its truncation order; it is not exact numerical-map equality for finite h.

For the linear completed-record quotient z=CU, complete the five independent rows of C to an invertible coordinate change U↦(z,w), with w∈R³. A polynomial P(U) constant under every translation U↦U+v, v∈ker C, is a polynomial Ptilde(z,w) independent of w, hence belongs to R[z1,...,z5]. Conversely every such polynomial is constant on the fibers. This explicitly identifies the full polynomial observable algebra of the quotient.

The **linear span** of the five readouts is finite-dimensional, while the algebra they generate contains products such as z1² and is generally infinite-dimensional as a vector space. Storing the five generating values still evaluates every prescribed polynomial in them, and also any defined norm/controller function that factors through them. Therefore a finite exact representation need not be a finite-dimensional full pointwise observable algebra. Which functions are actually future consumers determines the computational contract.

## 6. A bounded type-theoretic specification

A useful exact quotient witness can be represented by the tuple

    (domain, q, g, relation Dq·f=g∘q,
     discrete comparison map, solve/branch compatibility,
     consumer factorizations, reconstruction, cost observables).

For affine q the discrete comparison is established by the stage induction. For nonlinear q the witness must carry either the corrected descended rule, or a quantified commutator bound. The Euler example prevents treating a continuous relation proof as an inhabitant of the stronger same-RK discrete-commutation obligation.

The stage-prefix witness is more concrete: it consists of Q_k,T_k,v_k and coefficients α for each primitive consumer, with identities

    v_consumer=α Q_k,
    Q_(k+1)[:,0:k]=T_kQ_k.

A checker can verify these equalities for rational coefficient representations. This is a plausible use of dependent records/proof-carrying source interfaces. It does not prove that the problem has a useful low-rank quotient, and constructing witnesses has a cost.

There is also an explicit path inside a completed-record fiber: for v∈ker C,

    U(τ)=U0+τv,   0<=τ<=1,

has constant CU(τ). This homotopy of records preserves the named readouts. To be a path of valid numerical stage solutions, it must additionally satisfy each nonlinear stage equation; generally it does not. One can define the residual r(τ)=W U_i(τ)−RHS_i(U_<i(τ)), but then admissible solve-error budgets must be checked along the path. This separates a valid mathematical homotopy from the stronger computational admissibility claim without discarding the constructive fiber geometry.

## 7. Decision after these mutations

The coefficient-variety route supplies an exact adverse discriminator and a surviving full-order point. The tropical route supplies actual critical-path information for that family. The control/coding route gives the correct residual injection map and replay-aware state representation. The basis route supplies rigorous norm control and an explicit cache candidate. The type-theoretic route specifies what a certificate must contain. These constructions all preserve the original target and expose which additional calculations would decide a real candidate.

None establishes a fifth-order current-VigilODE acceleration. The most immediate exact-algebra candidate is repeated dense-row caching after stage mutation/replay closes; the more ambitious paths need source-owned closed observations or an order-preserving modified stage method, followed by full-cost same-error measurement.
