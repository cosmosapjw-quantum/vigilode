# Typed certificate composition, tropical cost, and information loss

Date: 2026-12-06 Asia/Seoul. This is a paper-level construction for the current numerical application. It does not extend the previously checked Agda modules automatically. Latest base FRG source is the verified stage44 family, with the later integrated classification and structured-identity report superseding the old weighted-witness note's intermediate H04 PARTIAL status.

## 1. What is transferred from the current FRG results

The source FRG programme distinguishes full marked witnesses from their even/endpoint/length/linear observations. Different reducts preserve different information; extra marks may be indispensable. Its positive length reconstruction requires strict arrow-level data and specific generators, and its nonnegative-cost classification retains a zero-cost subgroupoid rather than declaring every zero-cost identification reversible.

The numerical analogue is precise but narrower. A completed-stage linear observation C U identifies exactly ker C, while future stage calls, replay and controller predicates may require a larger family. A continuous polynomial certificate retains model, time, state ordering, initial radius and exact coefficient identities; forgetting these can make an apparently valid bound inapplicable. We transfer the requirement to specify observations and coherent transport. We do not identify numerical truncation error with a homotopy path, claim univalence of approximate states, or apply the FRG free-groupoid reconstruction theorem to arbitrary numerical programs with extra relations.

## 2. Dependent certificate interface

For fixed exact model m and interval I, define a mathematical dependent record

\[
 \operatorname{Cert}(m,I,p,r_{\rm in},r_{\rm out};\mathcal A)
\]

with fields: coefficient representation p, arithmetic interpretation A, a domain K, comparison matrix M, polynomial radius rho, proofs of the hypotheses of continuous-certificate Theorem 1, incoming bound rho(0)>=r_in, and endpoint bound r_out>=rho(1). Its enclosure promise is uniform over every initial state in the box p(0)+[-r_in,r_in]; the proof of Theorem 1 applies to each such initial state. A also records the native packet/source binding and any separately certified evaluation error. The record is inhabited only when these obligations have been proved. A hash helps bind bytes but is not itself a mathematical proof of semantic identity.

**Composition.** Two certificates for adjacent intervals and the same model compose when their seam satisfies

\[
 r^{\rm in}_2\geq r^{\rm out}_1+|p_1(1)-p_2(0)|.
\]

The output is a certificate for the piecewise path. Composition is associative as a trajectory-enclosure statement because each seam inequality is fixed independently of parenthesization. Syntactic nested record types may need explicit reassociation; we do not assert definitional equality in an unimplemented type theory. Identity certificates are zero-duration seam identities, kept as a separate constructor; the h>0 polynomial theorem is never divided by zero.

**Weakening.** Increasing an allowed incoming uncertainty requires rechecking a certificate's initial inequality; it is not freely allowed. Decreasing the promised input bound or increasing the output bound preserves a proved record. Likewise enlarging a radius without checking its differential inequality need not give a new polynomial-barrier certificate, although enlarging an already-proved final enclosure is logically valid.

**Representation transport.** If an invertible coefficient transform T satisfies the verified functional identity eval_new(Tc)=eval_old(c), then p is unchanged and an exact real-arithmetic certificate transports to the new representation. A one-way enclosure p in interval-box is a refinement assertion, not an equivalence. Native floating-point evaluation uses a further error term because equivalent polynomial expressions can round differently.

## 3. Quantitative approximate transport

Let an approximate implementation map F approximate a reference map F0 with \(\|F(x)-F_0(x)\|\leq\epsilon_F\) on D. Suppose a later reference G0 is L_G-Lipschitz on the relevant outputs and \(\|G(z)-G_0(z)\|\leq\epsilon_G\). Then

\[
 \|G(F(x))-G_0(F_0(x))\|\leq\epsilon_G+L_G\epsilon_F. \tag{1}
\]

This follows by inserting G0(F(x)) and using the triangle inequality. If F0 also has Lipschitz constant L_F, a bound pair (L,epsilon) composes as

\[
 (L_G,\epsilon_G)\circ(L_F,\epsilon_F)
 =(L_GL_F,\epsilon_G+L_G\epsilon_F). \tag{2}
\]

Associativity follows by expanding either parenthesization to
\(\epsilon_H+L_H\epsilon_G+L_HL_G\epsilon_F\). The identity pair is (1,0). This is an algebra of error budgets for composable maps, conditional on domains; it supplies a constructive quantitative interface. The same algebra appears in classical perturbation/control analysis. A fixed tolerance relation is generally not transitive: 0 and epsilon, and epsilon and 2epsilon, are each epsilon-close, while the endpoints are not. Consequently it cannot be declared an identity type.

For componentwise nonnegative transfer matrices replace L by A and use
\((A_2,b_2)\circ(A_1,b_1)=(A_2A_1,b_2+A_2b_1)\). This composes comparison enclosures and stage sensitivity budgets without losing directional structure. Matrix multiplication here is ordinary positive linear algebra; it is not max-plus multiplication.

## 4. Radius-indexed min-plus optimization

Fix a **finite catalogue** of already valid local certificates. A state consists of a time-cell boundary, a declared state/model identity, and an incoming-radius bin. An edge e is usable only when its certificate's incoming tolerance dominates the state's radius (including the seam jump), and its output radius fits the destination bin. Edges carry an additive nonnegative cost w(e), measured by the selected cost model. The graph is acyclic in increasing time.

Let V(v) be minimal total cost from the source to state v. In topological order,

\[
 V(v)=\min_{e:u\to v}(V(u)+w(e)),\qquad V(s)=0. \tag{3}
\]

**Theorem 3 (finite-catalogue optimum).** Formula (3) gives the least declared additive cost among all composable certificate paths in this graph. Every finite-cost path certifies the composed trajectory enclosure.

**Proof.** The enclosure statement follows by repeated certificate composition. Any path to v ends with one incoming edge. By induction, replacing its prefix by the least-cost prefix to the same state cannot change that edge's admissibility, because the state retains all declared compatibility data. Minimizing over incoming edges proves the claim. Failure to include a relevant hidden state breaks this last premise.

This is min-plus linear algebra: with infinity as unreachable, addition=min and multiplication=ordinary addition, the Bellman recurrence is a semiring matrix operation. It is classical shortest-path dynamic programming. It is not, by itself, tropicalization of an algebraic variety or a linearization of nonlinear ODE dynamics. If candidate certificates must be searched or checked online, rejected attempts, construction, communication and verification work must be charged in w or in additional graph state. Precomputed edge costs alone cannot establish wall-time economy.

### Decisive two-cell control

At the first cell let candidate A cost 1 and output radius 2, and candidate B cost 3 and output radius 1/2. The second cell has a cost-1 certificate requiring incoming radius <=1, and a cost-100 alternative accepting radius <=2. All endpoint jumps are zero. Selecting the cheapest first-cell certificate and then the cheapest second-cell certificate produces the incompatible cost-2 pair. The legitimate optimum is B followed by the cost-1 certificate, total cost 4; A's compatible path costs 101. Radius-indexed states prevent the incorrect local minimization.

### Pareto pruning

At the same time/model/path-endpoint state, label (r,c) dominates (r',c') if r<=r' componentwise and c<=c'. If all future catalogue admissibility predicates are monotone in incoming radius and future costs depend only on the retained state, the dominated label can be removed: every continuation admissible for the larger radius is admissible for the smaller one at no larger prefix cost. If endpoints or hidden controller states differ, no such pruning theorem is implied. This gives a concrete controlled state-space reduction, not an unqualified equivalence of histories.

## 5. Max-plus critical paths and support information

For an acyclic program with operation costs \(\tau_i\geq0\) and actual dependency edges j->i, earliest completion under unlimited resources satisfies

\[
 T_i=\tau_i+\max\bigl(\{0\}\cup\{T_j:j\to i\}\bigr). \tag{4}
\]

This is the max-plus recurrence. It describes critical-path duration/depth; ordinary sums describe total work. It is generally impossible to replace both by a single scalar additive resource. Finite processors, scheduling overhead and memory contention are further constraints.

Algebraic elimination can delete an edge only if it removes the actual dependency under the preserved consumer contract. Compressing final readout storage or changing a basis does not, by itself, delete nonlinear stage dependencies. In the companion 3-stage RK family the chain 0->1->2 remains for every admissible t!=0, even though all family members have the same linear stability polynomial. Its dependency depth is 3.

The support of a polynomial equation does not preserve cancellation of leading terms. True tropical algebraic geometry uses a valuation on a specified coefficient field and a suitable initial ideal/tropical basis. Applying min/max to arbitrary numerical coefficients without these structures cannot decide the RK order variety. The exact family calculation in algebra_mutations.md retains ordinary polynomial cancellation first. Tropical geometry is a future route for organizing valuations/support regimes of that ideal; no computed tropical basis for current RODAS5P is claimed here.

## 6. Code/observation duality and its boundary

For a fixed exact rational readout matrix C, the invisible perturbations form the linear code K=ker C; the syndrome of a perturbation is C delta. Define spark(C) as the minimum support size of a nonzero kernel vector, infinity if the kernel is zero. If spark(C)>2t, at most one t-sparse perturbation has a specified syndrome: the difference of two such perturbations would be a nonzero kernel vector supported on at most 2t coordinates. Conversely a nonzero kernel vector supported on <=2t can be split into two vectors of support <=t with equal syndromes, proving sharpness of unique identifiability.

This is exact algebra over Q or R. Numerical stability, noisy recovery, fault localization, syndrome acquisition cost and finite-field code performance are additional questions. The inspected completed-stage matrix and transported-residual matrix have different spark values; their signals and meanings cannot be exchanged. The code is a characterization of detectable perturbations, not an implemented hardware fault corrector and not a Shannon-capacity theorem.

## 7. Research decisions

Retain finite-catalogue certificate scheduling, positive-matrix budget composition, future-consumer quotients and exact sparse-syndrome controls as concrete mutation routes. Retain full model/time/normalization/replay marks. Reject the claims that a fixed approximation tolerance is equality, that a Boolean acceptance result preserves the next step, that an arbitrary scalar cost descends through all observational quotients, or that min-plus notation alone proves a tropical algebraic-geometric reduction. The remaining constructive task is to choose and implement one representation/certificate cache whose complete cost and same-error behavior can pass the unchanged G0 gates; this theory study supplies candidate contracts, not that performance result.
