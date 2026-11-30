# V03-N03 — sequential stage enclosure and distinct output contamination

## 1. Scope, identities and conventions

Base commit: 231bfbb9d2c2ad00dc3ea7d53c30b568db4aab81.
The node contract is the unchanged V03-N03 planning view. N01 supplies the actual
K-coordinate mapping; N02 supplies immutable attempt binding and original
current-input GainEvidence. Their historical evidence is reused without relabeling.

The question is local to one fixed attempted step: how does the true residual of
each computed stage bound the difference from the exact-arithmetic stages of the
same declared numerical method? The starting state, time, positive step h, frozen
target, coefficient arrays and output rows agree. The reference is these exact
numerical stages, not exact ODE flow. Stage contamination, main local truncation
error, trajectory accumulation and adaptive decision stability are different
objects.

Let X and E be finite-dimensional state and equation spaces. M maps X to E,
L and f_y map X to E/time, f has E/time units, f_t has E/time^2 units, and K-stage
increments have X units. Gamma and alpha are dimensionless. Set

\[
 D=M-h\gamma L,\quad t_i=t+c_i h,\quad
 Y_i=y_0+\sum_{j<i}\alpha_{ij}k_j,
\]
\[
 Dk_i=h f(t_i,Y_i)+h\sum_{j<i}\Gamma_{ij}Lk_j+h^2g_i f_{t,0}.
 \tag{1}
\]

D must be nonsingular at the actual shift. The selected represented-matrix
fixture declares D and L, with M:=D+h gamma L; it does not silently claim that a
rounded assembly of a different supplied M is exact. An existing shifted target
retains its I-h gamma J definition. Inverse-gain uncertainty, if admitted, must
cover the whole declared target enclosure.

The effective sequential coefficients are the stored strictly lower alpha and
Gamma entries, scalar gamma on the stage diagonal, and zero above. The native
raw transformed arrays have small rounding leakage; exact triangularity of the
raw storage is not assumed. Separate gamma_rows is used for the time derivative.
All selected analytic model fixtures are autonomous, so f_t=0; the theorem itself
retains nonautonomous t_i explicitly.

The implemented norm target is frozen weighted infinity norm. In general,

\[
 \|x\|_X=\|S_X^{-1}x\|_\infty,\quad
 \|v\|_E=\|S_E^{-1}v\|_\infty,\quad
 \kappa\ge\|S_X^{-1}D^{-1}S_E\|_\infty .
 \tag{2}
\]

Both scale matrices have positive diagonal entries. The available N02 inverse
gain uses matched state/equation metrics. Other metric transport requires
its own proof and is explicitly unavailable in this implementation. The theorem
does not identify infinity gain with WRMS gain.

## 2. Definition of the residual and exact error equation

For supplied computed stages khat, define the exact represented stage argument

\[
 \widehat Y_i=y_0+\sum_{j<i}\alpha_{ij}\widehat k_j,\qquad
 r_i=h f(t_i,\widehat Y_i)+h\sum_{j<i}\Gamma_{ij}L\widehat k_j
       +h^2g_i f_{t,0}-D\widehat k_i,\qquad d_i=k_i-\widehat k_i.
 \tag{3}
\]

Thus r is RHS minus LHS. Metadata agreement alone does not establish that a
generic callback evaluates this RHS. N03 initially uses sealed analytic affine
and scalar quadratic model definitions, permitting actual interval reevaluation.

Suppose prior stage bounds \|d_j\|_X<=a_j have been established. Then

\[
 R_i=\sum_{j<i}|\alpha_{ij}|a_j,\quad
 Q_i=\{z:\|z-\widehat Y_i\|_X\le R_i\}
 \tag{4}
\]

contains Y_i and the segment from Yhat_i to Y_i. Assume f(t_i,.) is C^1 on this
convex set. Exact subtraction of (1) and (3), followed by the integral mean value
formula, gives

\[
 Dd_i=r_i+\sum_{j<i}H_{ij}d_j,\qquad
 H_{ij}=h(\alpha_{ij}\overline J_i+\Gamma_{ij}L),
\]
\[
 \overline J_i=\int_0^1 f_y(t_i,\widehat Y_i+
        \theta(Y_i-\widehat Y_i))\,d\theta .
 \tag{5}
\]

The constant f_t term cancels because the two reference equations share it.
The derivative is evaluated at stage time; L remains the selected frozen start
operator and need not equal that derivative. Matrix order is retained. No
commutation of D^{-1}, J, L or distinct coupling blocks is used.

## 3. Proposition: noncircular forward enclosure

Suppose (2) holds, eta_i bounds the true residual in E norm, and

\[
 \beta_{ij}\ge
 \sup_{z\in Q_i}\|h(\alpha_{ij}f_y(t_i,z)+\Gamma_{ij}L)\|_{X\to E}.
 \tag{6}
\]

Construct Q_i from prior a_j only, obtain its derivative bound, and set

\[
 \boxed{a_i=\kappa\left(\eta_i+\sum_{j<i}\beta_{ij}a_j\right).}
 \tag{7}
\]

Then every stage is uniquely defined and \|k_i-khat_i\|_X<=a_i.

Proof. At stage zero, Y_0=Yhat_0=y_0 and d_0=D^{-1}r_0. Assume the result for
j<i. The triangle inequality gives (4), which contains the exact Y_i and its
segment from Yhat_i. Integrating the bound in (6) bounds the operator H_ij in
(5). Applying D^{-1}, (2) and the norm triangle inequality gives (7).
The stage RHS depends only on earlier stages and D is invertible, giving
existence and uniqueness sequentially. Q_i does not depend on the unknown a_i,
so this construction needs no contraction hypothesis involving a_i. This is a
conditional finite-dimensional theorem, not a novel strong no-go claim. End proof.

A point derivative is enough when the derivative is constant, as in an affine
model. For a nonlinear model, point sampling without a tube-wide bound is not a
premise of the proposition. The first missing tube or inverse-gain leaf must retain
its stage index and reason.

## 4. Two constructive derivative bounds

### Affine class

For f(y)=Jy+c with fixed represented coefficients, f_y=J everywhere. Direct block
evaluation gives

\[
 \beta^{\rm direct}_{ij}
 =\|S_E^{-1}h(\alpha_{ij}J+\Gamma_{ij}L)S_X\|_\infty .
 \tag{8}
\]

An alternative is the triangle bound

\[
 \beta^{\rm triangle}_{ij}
 =h\left(|\alpha_{ij}|\|S_E^{-1}JS_X\|_\infty+
         |\Gamma_{ij}|\|S_E^{-1}LS_X\|_\infty\right).
 \tag{9}
\]

Both are valid; (8) retains cancellation. This comparison is a concrete use of
the theory within the existing node, not an additional search graph.

### Scalar quadratic class

For f(y)=a y^2+b y+c, f_y=2ay+b. On a scalar interval Q=[u,v], its derivative
image is enclosed by interval evaluation of 2a Q+b. For the direct coupling
bound, evaluate the entire affine function

\[
 h\{\alpha_{ij}(2az+b)+\Gamma_{ij}L\},\quad z\in Q .
 \tag{10}
\]

Its absolute maximum occurs at an endpoint, which gives an exact rational
reference for the selected fixture. The triangle alternative uses
sup_Q |2az+b| and |L| separately. The selected handoff fixture has a=1,b=c=0.
This supplies a constructive tube lemma, rather than assuming a generic
derivative certificate exists.

For a scalar operator interval D=[d_-,d_+] excluding zero, a matched-metric
inverse gain is

\[
 \sup_{d\in D}|d^{-1}|=1/\operatorname{mig}(D),\qquad
 \operatorname{mig}(D)=\min(|d_-|,|d_+|)>0.
 \tag{11}
\]

Choose kappa at least this value; an outward upper division provides a valid upper bound. This elementary scalar
leaf is distinguished from the existing core witness gain; it does not modify
the original GainEvidence or expose an arbitrary user-asserted Verified bound.

## 5. Arithmetic and current-input contract

The original rational fixture and the represented binary64 counterpart are
different mathematical inputs. An actual loaded f64 coefficient is treated as
its exact represented real value; outward arithmetic encloses operations on
those values. Missing higher-precision intended coefficients are not recovered
by a hash or an interval flag.

In particular, Yhat in (3) is an exact real sum, not necessarily a stored
rounded point. Recompute an interval Ybold containing that sum. For weighted
infinity norm, a derivative box

\[
 \mathbf Q_i=\mathbf Y_i+
       \prod_\ell[-S_{X,\ell}R_i,S_{X,\ell}R_i]
 \tag{12}
\]

contains Q_i. Using a rounded center without its assembly uncertainty could
invalidate a small nonlinear tube.

Similarly, a point RHS passed to the existing N02 witness certifies only that
point input equation. If btilde_rhs is this point and bbold encloses the analytic
true RHS, a safe residual construction is

\[
 \mathbf r_i=\mathbf r^{N02}_i+
              (\mathbf b_i-\widetilde b_{{\rm rhs},i}).
 \tag{13}
\]

The original target/current candidate/context binding and GainEvidence are
retained. The residual norm eta is obtained from residual intervals; an existing
forward correction bound is not substituted for eta and multiplied by kappa
again. There is one owner for each arithmetic discrepancy. Equivalent direct
interval evaluation of the full true residual is also valid when all target
semantics are preserved.

Every bound sum/product uses nonnegative outward arithmetic, and every interval
operation must reject nonfinite endpoints, overflow or a singular denominator.
The range of (11) is not recovered by clamping infinity to a finite number.
The certified scalar or affine model is the actual declared analytic formula,
not a claim that an unrelated native callback equals it.

## 6. Main, embedded and dense readouts

For any actual scalar coefficient row C, the exact same-row stage contamination is

\[
 \Delta z_C=\sum_i C_i d_i,\qquad
 \|\Delta z_C\|_X\le B_C:=\sum_i |C_i|a_i.
 \tag{14}
\]

K carries state units, so no further h appears. Main C=b and embedded C=btilde
are distinct. The current btilde array is already the difference row. Its
contamination is not the main method's local truncation error.

The actual dense_output_v2 source uses

\[
 C_i(\theta)=\theta b_i+\theta(1-\theta)
 [d_{0i}+\theta(d_{1i}+\theta d_{2i})],\quad 0\le\theta\le1,
 \tag{15}
\]

where d0,d1,d2 are actual dense_d rows. C(0)=0 and C(1)=b. For a declared interval
Theta contained in [0,1], enclose every C_i(Theta) by outward interval polynomial
evaluation and use

\[
 \sup_{\theta\in\Theta}\|\Delta z_C(\theta)\|_X
 \le\sum_i \sup_{\theta\in\Theta}|C_i(\theta)|a_i .
 \tag{16}
\]

Domain-wide validity follows from interval enclosure and (14), not from point
samples. Different source papers place an extra theta factor in their definition
of the dense coefficient; the native expression (15) fixes this repository's
meaning. Do not import an external sign/factor convention without its coefficient
mapping.

Equations (14)–(16) compare exact same-row assembly of exact versus computed
stages. Stored rounded y_new or dense polynomial evaluations may contain a
separate direct output arithmetic defect. That defect, coefficient replacement,
initial-state discrepancy, truncation and global accumulation are outside this
stage-contamination quantity. The API and closeout must preserve this distinction.

## 7. Actual finite computations

ACTUAL_TABLEAU.json was exported by a standalone Rust 1.94.1 program using the
unchanged core library from the prior authoritative build. TABLEAU_EXPORT_RUN.json
binds exporter, library, source snapshot, argv and actual output. The coefficient
snapshot file hash is 211255f6125b648c6955833c3da537d9c031ec78168b2918563c29fa88c8bce6.
The exported actual tableau hash is
5471cbe41ed681b79cb254e7a6480dc580878348d0425ba40c8c8b5deff36a7c.

The parent exact program solves a full 16-by-16 block system with Fraction Gaussian
elimination for the actual eight-stage/two-state affine example. It separately
reassembles each residual from (3), then compares stage and all actual readout
errors with exact direct/triangle radii. The two state matrices J,L do not commute,
and distinct coupling blocks do not commute. This direct block solve is independent
of the Rust forward radius composer.

Six affine discriminator cases vary h in {1/2,1/4,1/8}, represented D conditioning,
and candidate perturbation. The h-axis holds represented D and frozen L fixed, so the implied M=D+h gamma L varies with h; this is an algebraic sensitivity experiment, not refinement of one fixed physical IVP. The original rational nonlinear example and its
represented binary64 counterpart give eight finite cases total. EXACT_RESULTS.json
records 190 passing assertions. Parent exact run: Python 3.12.3, exit 0, about
0.135 seconds, one thread, 512 MiB, CPU/wall timeout 30 seconds, unchanged inputs.

The original rational quadratic fixture has

\[
 a^{triangle}=
 \left(\frac1{360},\frac{51413}{14515200},
 \frac{10554700407289}{948109639680000}\right),
\]
\[
 a^{direct}=
 \left(\frac1{360},\frac{44441}{14515200},
 \frac{9573389313841}{948109639680000}\right).
 \tag{17}
\]

The exact main and embedded contamination magnitudes are respectively

\[
 \frac{367103311}{4063327027200},\qquad
 \frac{12801860431}{2708884684800}.
 \tag{18}
\]

A separate reviewer computation uses an independently selected 2-state/3-stage
affine problem with unequal norms, a full 6-by-6 solve, and the original nonlinear
fixture. Its 27 assertions also discriminate an incorrectly commuted operator
order. Wolfram exactly confirms (17)–(18) and the extra-h embedded failure.
These computations are complementary finite evidence; the induction proof gives
the general conditional result.

At h=1/4 in the actual eight-stage affine fixture, main contamination is about
0.07924998, while direct and triangle upper bounds are respectively 3.67877830 and
10.79854396. At kappa=16 in the conditioning case, they are about 4.99534421,
456521.78316 and 20734221.73615. Cancellation-aware blocks tighten the bound, but
the ill-conditioned scalar-norm propagation can remain far too wide for useful
acceptance. Valid-but-wide is a distinct outcome from an invalid enclosure.
These are finite contamination/conditioning experiments, not time-order,
trajectory accuracy or speedup benchmarks.

## 8. Literature correspondence and continuation

Steinebach (2023), Eqs. (1.2)–(1.3), supplies the K-stage/readout convention;
Eqs. (3.4)–(3.6) distinguishes the dense extension and its parameter domain.
Savcenco (2007), §5.1, Eqs. (5.3)–(5.9), exhibits internal-residual propagation
for a linear nonautonomous test equation. Its defect normalization differs
from (3). Neither source is claimed to supply this exact nonlinear tube theorem.
The conditional theorem above is a direct derivation and reuses the preserved
handoff Proposition S. LITERATURE_CHECK.json records exact source locations.

The selected implementation must provide stage_radii, output_contamination and
work_receipt with their actual status. Current native generic callback equivalence,
global error and performance economics remain separate downstream questions.
N04 consumes the completed stage bounds under its own contract; N03 does not
execute N04 or append a new node.
