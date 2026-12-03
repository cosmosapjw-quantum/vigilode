# T2 | Stiff order, balance and stability

Authority: T1 science 46bc0a79124d2f74de37118da254cb48cf047823. Training only.
R1/R2: PR (Prothero & Robinson, Math Comp 28 (1974) 145–162,
https://doi.org/10.1090/S0025-5718-1974-0331793-2) studies y'=g'+lambda(y-g),
stiff order distinct from formal order. Kennedy & Carpenter, NASA/TM-2001-211038
https://ntrs.nasa.gov/citations/20010075154 (2001), reports stage/order reduction
for additive ERK/ESDIRK. Biswas, Ketcheson, Seibold & Shirokoff,
https://doi.org/10.1137/22M1483943 (2024), establishes algebraic WSO conditions
for linear time-independent operators; see also https://doi.org/10.2140/camcos.2023.18.1.
Primary abstract/PR text checked, not a new literature novelty claim.
Use the exact T1 tableau and already-screened alternate-evaluation recipe.
H0 original IMEX-6 is a stiff noncommuting diffusion/reaction training case with
a nonzero initial deviation; exact g is NOT its IVP solution. H0 independent
Radau/BDF reference is reused, not substituted by g.

R3–R5. For one branch m, substep d=h/m, current state v,
E=d F(t,v), I=(I-d L)^(-1)d L(v+a E), v+=E+I (W=L, G=Lv).
Time in F is t+j*d. For scalar F=fv, G=lambda v, x=hf, z=h lambda,
r_m(x,z)=[1+x/m+(a-1)x*z/m^2]/[1-z/m].
R(x,z)=sum w_m r_m^m, high w=(-1/6,4,-27/2,32/3),
low w=(1/2,-4,9/2,0). For x=0 both a choices have the same
pure implicit negative-real-axis limit zero and poles at m=1,2,3,4.
Exact imaginary-axis witness from T1 disproves A-stability, and the
strict left-half-plane rational witness below independently checks it.
No L-stability assertion follows merely from decay.

For a constant matrix L and linear F=Bv, preserve operator order:
M_m=I+dB+d(I-dL)^(-1)L(I+a dB). High amplification is sum w_m M_m^m.
For a Jordan block Z=z I+N, N^2=0, pure implicit R(Z)=R(z)I+R'(z)N.
Eigenvalue-wise amplification does not bound matrix norm.

For the split PR y'=g'+(L+B)(y-g),
F=g'-Lg+B(y-g), G=Ly, B,L constant, with e=y-g.
Set P=(I-dL)^(-1), s=dL. Since v+=P[v+(I+(a-1)s)E],
e_next=P[(I+d(I+(a-1)s)B)e
 + g+(I+(a-1)s)d(g'-Lg)] - g(t+d).
For g(t)=g0 constant, B=0, e_next=P e + (1-a)P s^2 g0.
From e=0, branch defect is (1-a)s(P^m-I)g0.
Weights satisfy sum w/m=0, so the macro defect is
D_a(z)=(1-a) z sum_m (w_m/m)(1-z/m)^(-m) times g0.
Thus a=1/2 exhibits an exact nonzero defect even for constant
equilibrium in the h->0, z fixed negative family. Its high defect as
z->-infty is -(1-a)w_1*g0=g0/12. Constant equilibrium preservation is
restored by a=1 with no extra solves, but for linear g(t)=g0+t,
a=1 yields D_linear=h sum_m w_m/m (1-z/m)^(-m) (g'=1).
Hence generic fixed-z local and repeated stable-step error remains O(h),
not O(h^4). These are split-specific PR defects, not impossibility results
for arbitrary mixed tableaux. Classical order at fixed bounded L follows
from the existing T1 exact conditions; a=1 is its alternate evaluation.

For shared additive RK, g_i=g(t+c_i h), G_i=Lg_i,
F_i=g'_i-Lg_i+B E_i, E_i=Y_i-g_i:
[I-h(A_E tensor B + A_I tensor L)] E =
1 tensor e_n + h A_E g' - (g_stage-1 tensor g_n)
+ h((A_I-A_E) tensor L) g_stage.
With equal high weights for both partitions, e_{n+1} =
e_n+h b^T g'-(g_{n+1}-g_n) + h(b^T tensor (B+L))E.
The term A_I-A_E matters even if both abscissae agree.
The unsplit WSO condition b^T A^j tau_k=0,
tau_k=A c^(k-1)-c^k/k, cannot simply be imposed on A_I alone to
certify split PR order: cross-block coupling remains. Correction sweeps
would add charged shifted solves and require their own tested benefit.
No such correction is presumed necessary or admitted in this node.

R6/R7: exact witnesses and independent scalar/matrix recurrence checks in
theory.py; numerical fixed lambda and fixed z ladders are distinct.
Boundary PDE training: u=e^t p(x), p=1+x+x^2 on [0,1],
u_t=u_xx+e^t(p-2), Dirichlet e^t,3e^t. Centered difference
is exact on quadratic p with exact boundary injection. On n interior
points L=dx^-2 tridiagonal(1,-2,1); F=g'-Lg from the volume forcing
and boundary injection. This is an exact semidiscrete reference, not a
spatial convergence claim. Use same split for all split arms. For the
noncommuting PR case L=[[-100,350],[0,-100]], B=[[0,2],[-1,0]],
g=(1+sin t, 2+cos t), exact initial g(0).
Fixed-z PR changes lambda with h, so cannot compare its per-N costs as
same-IVP work precision. No dense output inferred for either T1 recipe.

R8/R9/R10: the two existing graph recipes are finite candidates, not
new general stability-qualified methods. Preserve high/low weights and
no dense extension. Final selection depends on actual diagnostic outcomes
and the exact counterexample, not on scalar samples as stability proof.

R2 source clarification: Biswas et al., arXiv:2204.03603, PDF p. 2,
Eq. (3), Eq. (4), Definition 1.1, directly checked:
tau^(k)=A c^(k-1)-c^k/k; WSO S(q) requires b^T A^j tau^(k)=0
for 0<=j<=s-1, 1<=k<=q. This is a linear-problem condition, not
an automatic uniform-order theorem for our split noncommuting system.
Kennedy-Carpenter NASA primary abstract checked; the full NASA PDF
could not be retrieved. ARK implementation details below come from
the pinned native coefficients and source, not an uninspected paper.
