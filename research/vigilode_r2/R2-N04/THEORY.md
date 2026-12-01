# Restricted six-sweep common-shift affine scalar obstruction

## Scope and prior evidence
Actual base 1988a03d987b6aa0d873ea80979d166b8466c4be. The D6 and D6LL ideal tables are six fixed preconditioned Picard sweeps of three-node Gauss collocation, widths (1,3,3,3,3,3), 16 solves. Scope: smooth autonomous identity-mass ODE, exact arithmetic and solves, bounded T frozen per step for classical W order. For stiff stability analyze scalar y'=lambda y, z=h lambda, T=theta J. The historical UC-W1 stale factor driver uses effective T=(h_p/h) T_stored when the stored factor is scaled by h/h_p. With T_stored=J constant, theta=4/5 is within the driver's allowed |h-h_p|/(h+h_p)<=1/2 (actual 1/9). Thus this specific scalar condition is physically relevant to the existing route. No assumption that all approximate Jacobians are proportional or that scalar stability guarantees nonnormal/nonlinear stability.

Prior VR3C depth5 fixed gamma limitation, VR3D D6/D6LL exact-J table and negative runtime, VR3E anchored residual violation, UC-W1 K1/K2 and UC-W2 emulation failures remain historical. We do not reopen unchanged routes. The mutation is positive common gamma g plus compensating final-sweep main beta and embedded kappa; stage count/graph unchanged. The choice to require stability at theta=4/5 is a necessary mechanism-specific screen, not a new universal G0 condition.

## Derivation
Let Q,w be the three-node Gauss collocation integration matrix and quadrature. K^0=0 and K^(l+1)=(I-hgT)^-1[h F(y+Q K^l)-hgT K^l]. The fixed point K*=h F(y+Q K*) has O(h) magnitude, and for bounded T the Lipschitz constant of the iteration is O(h), so K^l-K*=O(h^(l+1)). Six sweeps with any finite beta in main w^T K6+beta w^T(K6-K5) preserve local order >=6 (classical global5); embedded adds eta w^T(K5-K4)+kappa w^T(K6-K5), eta=1/2, and is order4. This is not uniform stiff convergence. Exact W-tree checks include 58 main and 21 embedded identities for each constructed table; embedded grade5 is nonzero.

For the scalar equation and a=theta*g, divide increments by y (or solve on y=1). K^(l+1)=z/(1-az) 1+ z/(1-az)(Q-a I)K^l. Let
m_k(a)=w^T(Q-aI)^k 1=sum_(j=0)^k C(k,j)(-a)^(k-j)/(j+1)!,
p_k(a)=sum_(j=0)^k C(6,j)(-a)^j/(k-j)!.
The moment formula follows from exact Gauss moments w^T Q^j 1=1/(j+1)! for j=0..5, checked against exact source. The main stability function is
R_theta(z)=[sum_(k=0)^6 p_k(a) z^k+beta m5(a) z^6]/(1-az)^6.
This follows from the finite geometric sweep sum and Gauss moments, not extrapolation from a numerical grid. For exact-J L condition the z^6 numerator must vanish, so beta=-p6(g)/m5(g). If m5(g)=0, exact gcd(p6,m5)=1 excludes a solution. Embedded L at theta=1 gives kappa=eta*g*m4(g)/m5(g); its numerator adds eta*m4(a)z^5(1-az)+kappa*m5(a)z^6. Embedded correction cannot fix a main instability.

At theta=1, main R=P5(z)/(1-gz)^6, P5=sum_(k=0)^5 p_k(g)z^k. The imaginary-axis defect
Delta_g(x)=(1+g^2 x^2)^6-P5(ix)P5(-ix)
has coefficients x^0,x^2,x^4 zero and x^6 coefficient -2p6(g). Scalar A-stability requires Delta_g(x)>=0 for all real x, hence p6(g)<=0. At theta=4/5 the negative-real stiff limit is N(g)/D(g), with
N=p6(4g/5)m5(g)-p6(g)m5(4g/5),
D=(4g/5)^6 m5(g).
For g>0 and m5(g)!=0, |N/D|<=1 iff (N-D)(N+D)<=0.

## Restricted obstruction: exact sign certificate
p6=(720g^6-4320g^5+5400g^4-2400g^3+450g^2-36g+1)/720.
m5=-(720g^5-1800g^4+1200g^3-300g^2+30g-1)/720.
The six p6 roots are simple and positive, each in one of (62,63),(101,102),(173,174),(334,335),(841,842),(4487,4488) divided by 1000. Degree six, positive at zero and leading coefficient positive; p6<=0 lies in alternating intervals [r1,r2],[r3,r4],[r5,r6]. All such g are in (0,67/200] or [21/25,9/2].

Low interval: define L=(N-D)/g and U=(N+D)/g. Each is a polynomial of degree ten. Independent rational Sturm chains count zero roots on [0,67/200]; L(1/3)=182123/59049000000>0, U(1/3)=5813/10935000000>0. Hence for g>0 in low interval (N-D)(N+D)=g^2 LU>0, so |R_4/5(-infinity)|>1.

High interval: define H_u(g)=g^10 Delta_g(u/g), a polynomial (degree ten; apparent negative powers cancel). H_(1/2) has zero roots on [21/25,1] and H_(1/2)(1)=-222821/14745600<0. H_1 has zero roots on [1,9/2] and H_1(1)=-8353/7200<0. Thus throughout high interval some imaginary-axis point has Delta<0, violating exact-J A-stability. All boundaries included by strict signs and the gcd argument.

Therefore no positive g and finite beta in this fixed six-sweep, last-two-sweep main family simultaneously achieve exact-J scalar A/L stability and |R_4/5(-infinity)|<=1. This is a derived, scoped exact obstruction, not a general low-depth no-go admission or a claim of literature novelty. It does not exclude different sweep operators, non-common shifts, different main row families, tightened refresh policy, or an exact-J-only route. Scalar counterexample alone suffices to reject this particular robustness objective; no new native or fixed-h run required by node stop rule. It does not prove performance impossibility for all routes.

## Conditional depth/economy
Actual raw A/C dependency graph has depths [1,2,2,2,3,3,3,4,4,4,5,5,5,6,6,6]. 16 solves, ideal solve-span6 with three workers versus RODAS5P 8 sequential solves. With equal per-stage cost, no setup or scheduling overhead, and equal work of other operations ignored, stage-only ideal speedup 8/(6r) for accepted-step ratio r; 1.15 requires r<=80/69 (~1.1594). This is a conditional model, not a universal wall-time bound. Observed UC-W1 r>1.66 both 2D cases (interpolated comparison) already exceeded it; stale-factor savings are real but actual wall failed. Prior exact-J VR3D D6/D6LL also failed; no distinct surviving mutation from this family to spend native budget on.

## Evidence boundaries
Independent Fraction/Sturm computation in sturm_exact.py, exact Q(sqrt15) and represented raw dyadic reconstruction in construct_tables.py, direct original scalar recurrence at z=-1,-100,+1/8 and theta=.8,1,1.2. Independent Wolfram exact polynomial root counts/signs agree. Eight full tables (seven mutations and D6LL control), all reject before native. No new temporal order ladder, T1/T3 timing, same-error training or complete allocation claims. Existing negative runtime retained unchanged. No native subagent available, serial calculation and independent arithmetic cross-check.
