# Coordinate, reconstruction and event connections for VigilODE

Scope: parent construction, R4–R7 of one VigilODE-only theory cycle, 2026-11-30. Symbols are target-minus-computed unless specified. These are direct derivations with literature attribution for the classical mechanisms. All ordinary ODE statements assume finite-dimensional real spaces, local existence/uniqueness and the stated tube regularity. A singular mass matrix needs a separate DAE consistency/index analysis; stage-pencil identities alone do not supply it.

## C1. Nonlinear observation closure and discretization are separate arrows

Let q:U→V be C1 and let f,g satisfy Dq(y)f(y)=g(q(y)), with the compared exact solutions staying in U,V. Uniqueness gives q φ_h^f=φ_h^g q. For numerical maps Ψ_h and Ψbar_h define the connection defect

χ_h(y)=q(Ψ_h(y))−Ψbar_h(q(y)).

If ||Ψ_h(y)−φ_h^f(y)||≤τ_f and ||Ψbar_h(q(y))−φ_h^g(q(y))||≤τ_g, and q has Lipschitz constant L_q on the connecting segment, then

||χ_h(y)||≤L_q τ_f+τ_g.                                         (C1)

Proof: insert q(φ_h^f(y))=φ_h^g(q(y)), then use the triangle inequality. If both local bounds are uniform O(h^(p+1)), so is χ; the constants must be uniform over any stiffness family under consideration. q need not be invertible. This theorem turns a nonlinear semantic quotient into a controlled method-comparison port.

Concrete polynomial example: y'=λy, q(y)=y², z'=2λz. The observation algebra k[y²] is invariant under the Lie derivation λy∂_y. Exact dynamics descends. Rosenbrock–Euler with the exact frozen Jacobian is backward Euler on these linear equations, and, writing a=hλ,

χ_h(y)=y²[(1−a)^(-2)−(1−2a)^(-1)]
      =−y² a²/[(1−a)²(1−2a)].                                 (C2)

For y=1, a=−1 this is −1/12. Thus finite observable algebra closure can be valid while same-tableau stepping has a nonzero O(h²) connection defect. An embedded error, residual or guard that depends on this observable must consume that defect. Exact affine stage transport is a separate positive case. McLachlan–Modin–Munthe-Kaas–Verdier, arXiv:1409.1019v2, Theorem2.4 treats affine equivariance of sequences of formal integrator maps; it does not establish arbitrary nonlinear coordinate covariance or adaptive-controller covariance.

For a C2 diffeomorphism q, the transformed vector field g(q(y))=Dq(y)f(y) has Jacobian

Dg(q(y))=Dq(y)Df(y)Dq(y)^(-1)
          +D²q(y)[f(y),Dq(y)^(-1)(·)].                         (C3)

This follows by differentiating g∘q=Dq f in a tangent direction. The Hessian term is required unless it vanishes. For q(y)=y² on y>0 and f=1, g(z)=2√z, Dg=1/y. Rosenbrock–Euler gives

q(y+h)−[y²+2hy/(1−h/y)] = −h²(y+h)/(y−h),                    (C4)

valid for y>0 and h≠y. At y=1,h=1/4 the defect is −5/48. A mere similarity transform of the source Jacobian 0 misses this term.

A dimensional reading uses x=y/Y*, z=(y/Y*)² and τ=t/t*; the displayed examples are dimensionless. In physical coordinates Dq has output/input units, χ has target-state units and hλ is dimensionless.

## C2. A dense reconstruction gives a complete residual budget

Let the reference ODE be y'=f(t,y), t∈[0,T]. Let U be a piecewise C1 reconstruction of the computed solution, with finitely many known jump times, and e=y−U. Assume f is C2 on a closed tube containing every segment [U(t),y(t)]. Define

r(t)=f(t,U(t))−U'(t), J(t)=D_y f(t,U(t)),
ν(t)=f(t,U+e)−f(t,U)−J(t)e.

Then e'=Je+r+ν and ||ν||≤(1/2)K_2(t)||e||², where K_2 bounds the Hessian as a bilinear map in the declared norms. At a reconstruction jump, j=U(t−)−U(t+), e(t+)=e(t−)+j. The physical reference y is continuous here.

For an approximate model f_used, the total residual decomposes exactly as

r=(f−f_used)(t,U) + [f_used(t,U)−U'].                         (C5)

Model switching changes the first term; it is not automatically removed by an accurate solve of f_used. A reconstruction built from inexact stages already includes their numerical effects in U'. Consequently, a full true-residual estimate must not be supplemented by the same solve-error contribution a second time. An alternative is the fixed-grid map decomposition into exact local truncation, stage/solve error and model/connection error; choose one complete representation and document it.

## C3. Computed continuous adjoint with certified remainder

Let ℓ be a fixed terminal linear observable and let ψ be any continuous piecewise C1 dual function. It need not solve its adjoint equation exactly. Put

s=−ψ'−J^Tψ,  t_d=ℓ−ψ(T),
η=ψ(0)^Te(0)+∫_0^T ψ^T r dt+Σ_j ψ(t_j)^T j_j.

Direct differentiation of ψ^Te and integration on each smooth interval give the exact identity

ℓ^Te(T)=η+∫_0^T ψ^Tν dt−∫_0^T s^Te dt+t_d^Te(T).          (C6)

Thus, given a rigorously established error tube ||e(t)||≤a(t),

|ℓ^Te(T)−η|≤||t_d||_*a(T)
 +∫_0^T [||s||_*a+(1/2)||ψ||_*K_2 a²]dt.                  (C7)

If η is evaluated with an enclosure radius ε_η, add ε_η. Initial-value uncertainty can be bounded in its first pairing instead of treated as an exact known vector. For a nonlinear terminal goal G, set ℓ=∇G(U(T)) and add (1/2)K_G a(T)². Goals integrated in time can be encoded by an accumulator state, with the associated unit/normalization specified.

The theorem retains signed cancellation in η while bounding the linearization and adjoint errors explicitly. It is conditional on the tube and on valid residual/quadrature enclosures. It is a composed certificate, not an instruction to solve a global dual for every use case. Cao–Petzold2004 §2.1 Eqs.(4)–(7) is a classical adjoint-error antecedent; our residual sign is fixed above and the displayed identity is independently derived. Ranocha–Giesselmann arXiv:2307.12677v3 §2.1 treats continuous-reconstruction residual bounds. No probability estimate from Cao–Petzold is used here.

Exact discriminator: y'=y²,y(0)=1, U(t)=1, T=1/4, ψ=1, ℓ=1. Then e=t/(1−t), r=1,J=2,ν=e²,s=−2. The true goal error is1/3, η=1/4 and ∫(e²+2e)dt=1/12. Dropping the nonlinear/dual corrections gives the wrong exact value. Independently, y'=0,U=0 before t=1/2 and U=a afterwards gives e(T)=−a solely from the jump term; the smooth residual vanishes on both subintervals.

## C4. Moving metrics and a noncircular tube

Let H(t)>0 be piecewise C1, defining ||v||_H=(v^THv)^(1/2), and suppose

(1/2)[Hdot+A^TH+HA] ≤ μ(t)H                              (C8)

for every averaged Jacobian A between U and a state in a prescribed tube. The exact error equation e'=A e+r implies

D^+||e||_H≤μ||e||_H+||r||_H.

For a boundary connection e^+=P e^-+j define θ=||P||_{H^-→H^+} and β=||j||_{H^+}. Define the scalar majorant by the following right-hand sides (or choose certified upper enclosures of these values):

a_{n+1}^-:=exp(∫μ)a_n^+
             +∫ exp(∫_s^{t_(n+1)}μ)ρ(s)ds,
a_{n+1}^+:=θ a_{n+1}^-+β.                                  (C9)

The tensor H includes physical reference scales; if different coordinates have different units, first scale them to a stated common dimensionless norm. μ has time^(-1), ρ has norm/time and θ is dimensionless. A change in coordinates is handled by H^-→H^+, not by silently comparing matrices in unrelated norms.

To establish the tube without assuming the conclusion, preselect a candidate radius a_bar(t) inside the callback domain. Establish (C8) and the residual enclosure for all states in that tube. If (C9), started from the actual initial enclosure, stays strictly below a_bar at every potential exit boundary, the first-exit argument proves the exact error stays in the tube. Non-strict boundary versions need an invariant-set/limit argument. Finite endpoint samples alone do not supply tube-wide bounds. This is where VigilODE's existing full-slab observer can provide one constituent when its 2×2 model and enclosure hypotheses apply.

For scalar e'=−λe and H=e^(2νt), μ=ν−λ. Omitting Hdot would yield −λ and incorrectly treat the changing norm as fixed. Across H^+=4H^− with P=I, θ=2 even though the state has not jumped.

## C5. Separate two kinds of switching

### Algorithmic switching

An accept/reject, preconditioner choice or solver-method switch is a discrete map on full algorithmic state. It is governed by the finite-trace Jacobian/guard-margin theorem. Even if two attempts choose the same guard label, continuous controller values (h and history) may differ; the chosen action word alone does not identify the numerical grid. Include t,h and relevant histories in state or condition the comparison on a common grid.

### Physical event switching

If the modeled ODE itself has an event g(t,x)=0, a reset R(t,x), pre/post fields f^−,f^+, and an isolated transversal crossing, define

d=g_t+g_x f^− ≠0,
Ξ=R_x+(f^+−R_x f^−−R_t)g_x/d.                             (C10)

The event-time perturbation is δτ=−g_x δx^−/d. Propagate to the perturbed event, apply the reset and transport back to the nominal comparison time:

δx^+=R_xδx^−+(R_xf^−+R_t−f^+)δτ=Ξδx^−.

This derives the standard saltation matrix. For a quantitative first-order error contract, assume sufficient C2 regularity, event isolation and |d|≥ν_event>0 on a neighborhood, and include the quadratic remainder. The adjoint jump is ψ^−=Ξ^Tψ^+ by pairing invariance. This is a conditional event-adapter theory; no implemented VigilODE event path is asserted by source reading.

For x'=a before x=0, x'=b after, a,b>0, no reset, x0<0 and final T after the event, x(T)=b(T+x0/a). Therefore its initial derivative is b/a, agreeing with Ξ=1+(b−a)/a. The reset derivative1 alone is insufficient. With a=b the jump becomes the identity. At grazing d=0 this differentiable crossing formula is undefined; the theorem is simply outside its domain.

Primary antecedent: Kong–Payne–Zhu–Johnson, arXiv:2306.06862v1 §III-A/B, Definition2 and the event-time derivation. v1 is the exact HTML version inspected; the source metadata also records the 2024 publication. A sampled algorithmic threshold is not automatically a physical event surface, so the two contracts are kept distinct.

## FRG interpretation used by these results

A certification region is a subset of attempt/reconstruction data on which denominator bounds, a derivative tube, metric identity and guard margins are valid. Regions may overlap. A witness restricts to any smaller region without losing validity. Two coordinate descriptions are connected by an actual map P (or nonlinear q) and an explicitly transported residual/defect. Compatible local enclosures of the same physical observable may be intersected on an overlap; an empty intersection exposes inconsistent premises, evaluation or model identity. Gluing requires overlap compatibility, not only existence of local witnesses. This is an application of the original overlapping-region/connection idea, with concrete analytic witnesses; it does not introduce a new topos or require a point-free implementation.
