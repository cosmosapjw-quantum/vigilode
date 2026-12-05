# A finite algebraic search space carrying order, enclosure and cost

This final construction links the divergent routes without identifying their different semantics. It is a derived finite-representation theorem, not a completed global optimizer for current RODAS5P.

## Theorem 4: semialgebraic feasibility on a fixed support stratum

Fix the following finite data: a polynomial vector field with rational coefficients; finitely many rational initial states and time intervals; an explicit s-stage RK architecture with polynomial continuous extension of fixed degree; a desired classical order p and its finite rooted-tree polynomial conditions; a finite support pattern for all required stage and readout coefficients; a finite set of polynomial model boxes and rational subdivisions; fixed rational polynomial Metzler comparison matrices valid on those boxes; and fixed degrees for the radius polynomials. Require internal consistency c=A1. For a nonautonomous field apply the rooted-tree conditions to the autonomous time augmentation (t,y)'=(1,f(t,y)); alternatively an architecture with independent stage times must supply the complete additional nonautonomous order equations. Dense and embedded order conditions, when desired, are separate supplied constraints. Fix also polynomial equality constraints on required readouts, if any. These readout constraints must be supplied explicitly: endpoint equality at finitely many fixtures is not equality of methods on every ODE.

Let the tableau/readout coefficients, the radius coefficients and a finite number of denominator inverses be unknown real variables. Suppose all architecture expressions are rational functions in these variables and specified input data. Then the set of candidates satisfying:

1. the declared order equalities and support zero/nonzero conditions;
2. the declared readout equalities;
3. every Bernstein-coefficient inequality of the continuous polynomial certificate, including incoming radius and strict box margins;
4. nonvanishing denominators and positive step lengths;

is a semialgebraic set described by an explicitly constructible finite system of polynomial equalities and inequalities over Q.

**Proof.** For an explicit RK scheme, recursively substitute the polynomial vector field into each stage. Every stage value at the specified finite inputs is polynomial in the preceding stages and tableau variables. Thus all stage and dense coefficients are polynomial, or rational if the supplied architecture contains denominators. Polynomial composition and differentiation form the residual coefficients by finite sums/products. Each Bernstein conversion at a fixed rational subdivision is linear with rational coefficients. Fixed M times a variable radius is polynomial, and all barrier/box inequalities therefore have rational-function left-hand sides. For each distinct denominator d introduce z with dz=1. This eliminates division without multiplying an inequality by a denominator of unknown sign. A support condition a!=0 is the semialgebraic alternative a>0 or -a>0 (or equivalently a^2>0). Order/readout constraints were already polynomial or rational; the same elimination applies. The resulting finite Boolean combination defines exactly the stated feasible candidates. Strict domain margins may be an extra positive variable or a specified positive rational. No compactness, existence of a minimizer or efficient quantifier elimination is inferred.

The theorem does not prove generic numerical order from finite IVP samples: generic order is supplied by the explicit rooted-tree equalities, while the continuous certificates concern the declared finite model/initial/time instances. It does not apply an explicit-RK order ideal to a Rosenbrock/W method. A Rosenbrock extension needs its own order equations, derivative identities, invertible shifted operators and branch/solve contracts.

## Cost on the strata

There are finitely many zero/nonzero patterns for a fixed architecture. On each pattern, the declared operation graph is finite; its work is a sum and its ideal critical path is computed by max-plus. Extra algebraic identities may remove dependencies beyond the raw pattern, but they must be demonstrated by an actual alternative execution expression. After valid local certificates have been generated, a finite catalogue can be composed by the radius-indexed min-plus construction. Thus the coupled search has three mathematically distinct layers:

\[
 \text{polynomial equalities/inequalities}
 \longrightarrow\text{admissible numerical constructions}
 \longrightarrow\text{dependency and composability cost graphs}.
\]

Tropical valuations can propose asymptotic support strata, but they do not replace the original real feasibility system or the certificate checks. No universal polynomial-time optimizer follows: order ideals, real feasibility, sparsity and scheduling can all be expensive.

## Worked instance and current interpretation

The companion three-stage family gives the algebraic curve 3tw=1. Nonlinear order3 imposes w=1/6 and t=2. This exact elimination is checked both in Python and Wolfram. The nonzero entries a21=1/2 and a32=t force a causal chain of depth3 at the feasible point. The family therefore supplies an explicit negative result: moving along a fiber of the linear stability polynomial does not provide a valid lower-depth third-order method. It is a useful eliminated mutation, not a failed software run.

For current VigilODE, the directly executable candidate is smaller: cache the unchanged final dense coefficient rows after the last sweep/replay mutation. Its algebraic readout equality is immediate if the same operation grouping is used; its declared row-dot-product count improves. Future-consumer compression and alternative methods require more intrusive representations and finite-precision transport. The newly constructed continuous certificate supplies a way to assess the actual represented output of any such candidate without treating the embedded norm as a true-error oracle. Actual G0 success still requires the protected same-external-error, complete-work comparison and release gates.

## Significance and unproved scope

The useful contribution is a checkable **joint contract**: algebraic order/readout constraints, source-aware consumer preservation, continuous physical-error enclosure and an honest cost graph. Each ingredient has substantial established prior art. This report's source-specific assembly, counterexamples and exact native C2 instantiations are reproducible research results. Worldwide novelty, generic applicability to arbitrary implicit/DAE/infinite-dimensional systems, automated HoTT extraction and current-source speedup are unresolved.
