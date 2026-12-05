# Polynomial reconstruction, positive-system barriers and source-bound consumers

Date: 2026-12-06 Asia/Seoul. Evidence state before R6: **derived**, with a separate finite computation contract. This note is a constructive extension of inspected VigilODE code, not a claim that continuous residual bounds or Bernstein enclosures are new. The current code already contains scalar affine Bernstein certificates, scalar/two-dimensional exact polynomial residuals, and a sealed continuous-model provider. The extension constructed here is a dimension-independent polynomial certificate with componentwise positive-system comparison, actual degree-five C2 reconstruction, and explicit composition/consumer contracts.

## 1. Objects, units and model identity

Fix a regular identity-mass ODE

\[
 y'(t)=f(t,y(t)),\qquad y(t_0)=y_*,\qquad t=t_0+h\theta,\quad h>0,\quad 0\leq\theta\leq1.
\]

The field is continuous in time and continuously differentiable in state on an open neighborhood of a compact rectangular set \([t_0,t_0+h]\times K\). A polynomial model has coefficients in \(\mathbb Q\), including exactly interpreted binary64 constants. A rational reconstruction \(p\in\mathbb Q[\theta]^d\) represents the accepted numerical path. It is an algebraic function, distinguished from a floating-point evaluator of that function. Time and state identities include the vector-field definition, parameters, component ordering, initial data, units and represented step endpoints. An unbound provider for a different ODE is not a certificate for this one.

The signed continuous residual is

\[
 D(\theta)=h^{-1}p'(\theta)-f(t_0+h\theta,p(\theta)). \tag{1}
\]

Here prime on \(p\) means differentiation with respect to dimensionless \(\theta\). \(D_i\) has state-component/time units. Every comparison entry \(M_{ij}\) has state-i/(time times state-j) units. The radius \(\rho_i\), the state error and \(p_i\) have the same units. A change of physical units acts by the corresponding positive diagonal scaling on the comparison system.

No local truncation estimate, stage residual, Krylov residual or floating-point state-formation error is added again to (1): their effects on the represented path are already present in its coefficients. Additional uncertainty in initial data, model coefficients or the evaluation of \(p\) requires its own explicitly nonoverlapping enclosure. A DAE with a singular mass matrix is outside this theorem.

## 2. Exact coefficient reconstruction and Bernstein restriction

Let \(q(\theta)=\sum_{j=0}^n c_j\theta^j\). Its degree-n Bernstein coefficients on \([0,1]\) are

\[
 b_k=\sum_{j=0}^k\frac{\binom{k}{j}}{\binom{n}{j}}c_j,
 \qquad q(\theta)=\sum_{k=0}^n b_k\binom nk\theta^k(1-\theta)^{n-k}. \tag{2}
\]

**Proof.** The identity
\(\theta^j=\sum_{k=j}^n\binom{k}{j}\binom{n}{j}^{-1}B_{k,n}(\theta)\)
follows by factoring \(\theta^j\) and applying the binomial theorem to the remaining degree \(n-j\). Interchanging the finite sums gives (2). Since the Bernstein basis is nonnegative and sums to one, \(\min b_k\leq q\leq\max b_k\). This is a sufficient positivity test; a negative coefficient does not prove that the polynomial is negative.

On a rational cell \([a,b]\subseteq[0,1]\), substitute \(\theta=a+(b-a)u\). Every coefficient of the restricted polynomial is rational. De Casteljau subdivision expresses its Bernstein coefficients as convex combinations of parent coefficients. Thus subdivision never enlarges the inherited coefficient hull; it can sharpen it. For fixed degree and a sequence of cell widths tending to zero, the hull oscillation tends uniformly to zero. One direct proof expands at the cell's left endpoint: every nonconstant power coefficient contains a positive power of the width, while polynomial derivatives are uniformly bounded on the compact interval. The conversion (2) is a finite linear map independent of the cell location.

Residual formation commutes with physical restriction:

\[
 \frac{1}{h(b-a)}\frac{d}{du}p(a+(b-a)u)
 -f(t_0+ha+h(b-a)u,p(a+(b-a)u))=D(a+(b-a)u). \tag{3}
\]

The factor \(h(b-a)\) is essential. Treating a refined cell as if it had duration h changes the ODE residual.

If \(f\) has maximal time degree r and state degree q and p has degree m, then \(\deg D\leq\max(m-1,r+qm)\). This is a safe bound; sparsity and cancellation may lower the degree. Compute \(f(t,p)\) and the subtraction in the polynomial ring **before** enclosing their values. Enclosing \(p'/h\) and \(f(t,p)\) separately discards cancellations. For example, for \(y'=1\) and \(p(\theta)=y_0+h\theta\), the exact residual is zero on every cell. General interval subtraction would also be exact in this constant example; a sharper cancellation witness is \(y'=2t\), \(p=t^2\): on a nontrivial time interval separate ranges of \(p'_t\) and \(2t\) produce a nonzero interval, while their coefficient-level difference is identically zero.

## 3. Componentwise polynomial-barrier theorem

Let \(M(\theta)\) be a continuous Metzler matrix (all off-diagonal entries nonnegative), polynomial with rational coefficients when an algebraic certificate is wanted. For every \(x\in K\), require

\[
 \partial_i f_i(t,x)\leq M_{ii}(\theta),\qquad
 |\partial_j f_i(t,x)|\leq M_{ij}(\theta)\quad (i\ne j),
 \qquad t=t_0+h\theta. \tag{4}
\]

The diagonal bound is signed: negative diagonal entries retain dissipative information. Eigenvalues of a Jacobian alone do not establish (4).

Choose a continuously differentiable componentwise nonnegative radius \(\rho(\theta)\). Assume the entire box \(p(\theta)+[-\rho(\theta),\rho(\theta)]\) lies in the interior of K with a uniform positive margin, and that

\[
 |y_*-p(0)|\leq\rho(0),\qquad
 h^{-1}\rho'(\theta)-M(\theta)\rho(\theta)\pm D(\theta)\geq0
 \quad\text{componentwise}. \tag{5}
\]

**Theorem 1 (continuous enclosure).** Under these hypotheses the exact solution exists throughout the slab and

\[
 |y(t_0+h\theta)-p(\theta)|\leq\rho(\theta),\qquad0\leq\theta\leq1. \tag{6}
\]

**Proof.** Up to the first possible exit from K, set \(e(t)=y(t)-p((t-t_0)/h)\). Convexity of K and the fundamental theorem of calculus give

\[
 e'=A(t)e-D,\qquad
 A(t)=\int_0^1D_yf(t,p+se)\,ds.
\]

For each component, the upper right Dini derivative obeys

\[
 D^+|e_i|\leq M_{ii}|e_i|+\sum_{j\ne i}M_{ij}|e_j|+|D_i|. \tag{7}
\]

For \(e_i\ne0\), multiply its differential equation by its sign; the diagonal contribution is \(A_{ii}|e_i|\). For \(e_i=0\), the upper derivative of its absolute value is bounded by the absolute value of its right derivative, giving the same inequality. Both signs in (5) are equivalent to \(\dot\rho\geq M\rho+|D|\).

For a completely explicit comparison argument, choose a positive constant vector v with the respective state-component units and \(c>\max_{t,i}(M(t)v)_i/v_i\). Use \(\rho_\epsilon(t)=\rho(t)+\epsilon e^{c(t-t_0)}v\), with dimensionless epsilon. Its supersolution inequality is strict and the ratios defining c have inverse-time units. At a first componentwise contact of \(|e|\) with \(\rho_\epsilon\), all other component differences are nonpositive and the off-diagonal entries of M are nonnegative, so (7) contradicts the strictly positive outward gap. Choose epsilon small enough that the enlarged tube remains inside K. Let epsilon decrease to zero. The compact tube and the assumed open neighborhood prevent finite-time loss of existence on the slab by the standard continuation theorem for locally Lipschitz ODEs. This also rules out the putative first exit and proves (6). No diagonalization or normality is used.

### Finite algebraic certificate and convex search

For polynomial p,f,M,rho, all expressions in (5) are polynomial. Nonnegative Bernstein coefficients on a declared finite rational subdivision certify (5) exactly. The tube/domain inequalities and \(\rho\geq0\) are also polynomial inequalities. The Jacobian bounds (4) may be supplied by a model-specific exact proof or by multivariate box Bernstein coefficients; either way they remain explicit proof obligations.

If K, M, the degree of rho and the subdivision are fixed, Bernstein coefficients of rho and of \(h^{-1}\rho'-M\rho\pm D\) are affine functions of rho's unknown coefficients. Initial-radius, positivity and box constraints are also linear. Minimizing a weighted sum of endpoint radii is therefore a finite linear program. This is a sound **sufficient** certificate search, not a claim that coefficient positivity is necessary or that simultaneous optimization of K and M is convex. A floating-point LP solution must be rationalized and rechecked exactly; an optimizer status alone is not a certificate.

### Constructive positive-system radius for the predeclared 3D field

The native fixture uses

\[
 f(y)=(-2y_0+\tfrac12y_0^2+12y_1,\ -3y_1+2y_2,\ -5y_2).
\]

On \(K=[-1,1]^3\), a valid constant comparison matrix is

\[
 M=\begin{pmatrix}-1&12&0\\0&-3&2\\0&0&-5\end{pmatrix},\qquad
 B=\begin{pmatrix}0&12&0\\0&0&2\\0&0&0\end{pmatrix}\geq M.
\]

Let \(\delta_i\) be an exact Bernstein upper bound on \(|D_i|\). Since \(B^3=0\), the polynomial

\[
 \rho(\theta)=h\theta\delta+\frac{(h\theta)^2}{2}B\delta
              +\frac{(h\theta)^3}{6}B^2\delta \tag{8}
\]

satisfies \(\rho(0)=0\) and \(\dot\rho=\delta+B\rho\geq|D|+M\rho\). All its coefficients are nonnegative. Tube inclusion is checked separately against the actual p. This gives a finite rational certificate for the exact ODE trajectory from the native represented initial state. It is not a fitted trajectory and does not use an external high-accuracy numerical reference.

For a nonzero initial radius r, add the finite polynomial \((I+h\theta B+(h\theta)^2 B^2/2)r\). A constant-radius alternative exists whenever M is Hurwitz Metzler and \(-M^{-1}\delta\geq r\): use that vector. Its dissipative benefit and the zero-start radius (8) can be compared as independent certificate candidates.

The scalar fixture \(f(y)=-2y+y^2/2\) on \([-1,1]\) has M=-1 and B=0. Thus rho=h theta delta suffices. It ignores useful contraction but is exact, simple and source-independent.

### Nonnormality discriminator

For \(M=\left(\begin{smallmatrix}-1&K\\0&-1\end{smallmatrix}\right)\), forcing \(\delta=(0,1)\) and zero initial error, the comparison solution is
\((K[1-(1+t)e^{-t}],1-e^{-t})\). Both eigenvalues are -1 for every K, yet the first component grows initially as \(Kt^2/2\). Dropping the off-diagonal coupling falsely certifies zero first-component error. Formula (8) with the two-dimensional nilpotent B gives the valid polynomial bound \((Kt^2/2,t)\). This distinguishes componentwise control from a stiffness/eigenvalue slogan.

## 4. Piecewise composition and represented endpoint jumps

Suppose slab j ends at time \(t_j\), with p_j(1) and radius r_j, while the next represented path begins at p_(j+1)(0). A sufficient incoming radius is

\[
 r_{j+1}^{\rm in}\geq r_j+|p_j(1)-p_{j+1}(0)|. \tag{9}
\]

The triangle inequality proves the initial condition for the next application of Theorem 1. Induction supplies a global piecewise enclosure. Equality of native endpoint variables does not automatically prove equality of two differently formed rational polynomials; (9) makes that representational seam explicit. For a polynomial whose exact endpoints are copied native y0/y1, the jump vanishes when successive packets copy the same bits.

If a floating-point sample \(\widehat p(\theta)\) has certified evaluation error \(\epsilon_{\rm eval}(\theta)\), then
\(|y-\widehat p|\leq\rho+\epsilon_{\rm eval}\). The fixture's exact differences at 17 selected points certify evaluation at those points only. An all-time floating-point evaluation claim requires an all-time outward evaluator; the existing source has such interval-evaluation machinery, but it is not silently substituted for this experiment's finite comparison.

## 5. Adaptive normalization is an independent consumer

The inspected C2 code computes

\[
 E^2=\frac1d\sum_i\left(\frac{e_i}{s_i}\right)^2,
 \qquad s_i=a_i+r_i\max(|y_{0i}|,|y_{1i}|). \tag{10}
\]

For the scalar-tolerance source r_i=rtol and a_i=atol. This e is the source's accumulated embedded-error vector, not the continuous residual D and not a proven exact IVP error. Throughout this theorem require a_i>0, r_i>=0 and componentwise nonnegative enclosure radii. These conditions make every lower scale s_i^- below strictly positive, not merely the actual s_i. The proof also applies under the more general explicit conditions r_i>=0 and s_i^->0 with nonnegative a_i. Source cases with a zero lower scale, overflow or nonfinite values need their explicit native policies and are outside this finite-bound lemma.

Let approximate values carry componentwise enclosures
\(|y_k-\widehat y_k|\leq d_k\), \(|e-\widehat e|\leq d_e\). Define

\[
 s_i^- = a_i+r_i\max((|\widehat y_{0i}|-d_{0i})_+,(|\widehat y_{1i}|-d_{1i})_+),
\quad
 s_i^+ = a_i+r_i\max(|\widehat y_{0i}|+d_{0i},|\widehat y_{1i}|+d_{1i}),
\]
\[
 L^2=\frac1d\sum_i\frac{(|\widehat e_i|-d_{ei})_+^2}{(s_i^+)^2},\qquad
 U^2=\frac1d\sum_i\frac{(|\widehat e_i|+d_{ei})^2}{(s_i^-)^2}. \tag{11}
\]

**Theorem 2 (normalized decision enclosure).** \(L^2\leq E^2\leq U^2\). Thus \(U^2\leq1\) certifies ideal-arithmetic acceptance and \(L^2>1\) certifies rejection under the E<=1 rule. Otherwise this certificate is undecided.

**Proof.** Absolute value is 1-Lipschitz and max is monotone in each argument. This gives the scale and numerator intervals. Division by a positive denominator and squaring a nonnegative quantity are monotone in the required directions. Sum componentwise bounds and divide by d. Correlations have been discarded, which may widen the result but cannot invalidate it. The square-root evaluation is unnecessary for the exact threshold comparison.

This lemma does not prove that two accepted implementations have the same next h. The current controller reads error magnitudes, previous accepted/rejected states, method order, clipping and controller kind. Matching only the Boolean E<=1 leaves these inputs different. Exact trace equivalence requires every such input to agree (as in the affine consumer theorem); interval trace reasoning must propagate controller history and h intervals separately. We deliberately make no universal monotonic-controller assertion across all current controller variants.

Moreover (11) is a real-arithmetic statement about represented inputs. A native binary64 branch certificate must also enclose its actual reduction, division and square-root rounding, or be computed by a bound outward implementation. The native fixture directly records its actual accepted branch; it does not turn this proposed interface into deployed solver code.

## 6. Evidence and reuse boundary

Current source: HEAD472004029d72fbf2b9d6fd2f0ff73c1b5ec2ea7a. Native instrumentation is an isolated diagnostic accessor at the actual C2 accepted-commit seam; it preserves a distinct source identity and exports private dense coefficients and correction vectors rather than fitting them from output samples.

Existing `frg_reconstruction_goal.rs` already forms exact polynomial defects for scalar/2x2 examples and tracks metric/jump effects. Existing `affine_event_certificate.rs` already uses Bernstein enclosures and continuous tubes. The present contribution candidate is the combined arbitrary-dimension polynomial/Metzler certificate, actual C2 quintic instantiation, primitive-consumer normalization contract and typed/costed composition developed in the companion note. Theorems 1–2 are built from classical comparison, polynomial enclosure and interval monotonicity mechanisms; publication priority for the combined construction is unresolved.
