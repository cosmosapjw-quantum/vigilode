# N12 static spatial error separation

All quantities refer to the original cell-centre samples, boundary conditions and norm unless expressly labelled diagnostic. No temporal solver is called. Historical failure ledger is immutable.

## C1: static inverse error, not time-stepping

Let P_h be cell-centre evaluation, A_h=I-L_h, f_h=P_h(u-Lu), tau_h=L_h P_h u-P_h Lu, and r=f_h-A_h x_cg. For the exact discrete solution x_*,
A_h(x_*-P_h u)=tau_h, and x_*-x_cg=A_h^-1 r.
The signs follow from f_h-A_h P_h u=tau_h. With nonnegative diffusivities, each off-diagonal of A_h is nonpositive and each diagonal minus the sum of absolute off-diagonals is at least 1 (Dirichlet faces increase this margin). At a component of largest absolute error, ||A_h e||_inf >= ||e||_inf, hence ||A_h^-1||_inf<=1 in exact real arithmetic. The computed relative CG residual times ||f||_2/||P_h u||_inf is a diagnostic inverse-error scale, not a rigorous outward bound on floating evaluation. Independent separable spectral solve controls both the iteration and discrete reference.

In a single axis with rate D/h², cell-centred samples have eigenvalues -4D/h² sin²(pi k/N) for periodic Fourier modes, -4D/h² sin²(pi k/(2N)) for Neumann DCT-II modes k=0,...,N-1, and -4D/h² sin²(pi(k+1)/(2N)) for Dirichlet DST-II modes. The ghost conventions are respectively wrap, even, odd. Tensor products diagonalize the Kronecker sum; I-L_h has eigenvalues 1-sum(lambda_a)>=1. Divide the transformed source by this eigenvalue, then inverse-transform. No iterative error or time discretization. Float64 and 64-bit-mantissa longdouble references compared; not an exact floating roundoff proof.

Interior central stencil: L_h u-Lu=sum_a D_a(h_a²/12) partial_a^4 u+O(h_a^4) on smooth fields. For periodic Fourier mode k, exact symbol -4D sin²(kh/2)/h²=-Dk²+D k^4 h²/12+O(h^4). Smooth manufactured exp(sin) products contain many harmonics and the solution norm samples move with refinement. The two failing coarse spatial inverse rows are reproduced by the independent spectral solution; no evidence for CG as their cause. Dirichlet ghost odd extension need not be smooth when u'' at the boundary is nonzero: do not equate local boundary consistency order with global elliptic solution error. No general boundary-order proof claimed.

## C2: sampled maximum vs fixed-band supremum

For h=pi/N_t=2pi/N_phi, s=sin(h/2), C=D/R², zonal ring stencil at centre t is
L_h f=C[sin(t-h/2)(f(t-h)-f(t))+sin(t+h/2)(f(t+h)-f(t))]/[2h s sin(t)].
Pole face contributions vanish. For separated azimuth cos(m phi), add C[2 cos(mh)-2]f(t)/(2h s sin²(t)).
For x=cos(t) the two exact zonal identities are
L_h x=-2C (sin h/h)x,
L_h P2(x)=-3C (sin h/h)[(1+2 cos h)x²-(1+cos h)/2].
Wolfram independently simplified both identities to zero difference, and obtained residual expansions divided by C: for Y10 (h²/3-h⁴/60)x; for Y20 h²(-5+18x²)/4 + h⁴(17-66x²)/80 + O(h^6). Both are second order on a fixed nonpolar band; for Y20 residual is affine in x², so the exact fixed-band supremum occurs at x²=0 or 3/4. For Y10 use |x|=sqrt(3)/2. Normalize by |lambda| times continuum global maximum 1. This is a different diagnostic norm, not a replacement for the original sampled norm.
Original E_N is sample max over centres pi/6<=t<=5pi/6 divided by |lambda| times sampled global max. E_N=F_N E_fixed,N; exact identity p_sample=p_fixed+log2(F_N/F_2N). The first included ring moves from t/pi=7/32 (N=16) to 11/64 (N=32), then 23/128 and 43/256. The moving discrete max and sampled denominator fully explain the low observed Y10/Y20 orders relative to the fixed-band residual. Y11 pole-ring first order is reproduced; weighted L2 and band are not interchangeable. No polar accuracy extension.

## C7: reaction cancellation and sampled normalization

For f_h(y)=D L_h y+R(y), f(y)=D Ly+R(y) at identical sampled state, f_h-f=D(L_h-L)y in exact arithmetic. Here L denotes unit Laplacian and D the species coefficient; sine-Gordon first component v has zero spatial defect. Allen-Cahn's affine offset is annihilated by the periodic Laplacian. Pointwise reaction cancels; it contributes to the denominator ||f||_inf, not the truncation numerator.
For g=e^{sin(kx+phase)}, g''''/g=k^4[cos^4 z-6 sin z cos² z+3 sin² z-4 cos² z+sin z]. The leading central-difference term is h² g''''/12, but coarse kh=2pi/N and higher harmonics/products need not be asymptotic. N(h)=||D(L_h-L)y||_inf, B(h)=||f(y)||_inf sampled; E=N/B, hence p_E=p_N-p_B. Diagnostic fixed denominator uses finest ORIGINAL level's B. No change to original normalization or fixture. Longdouble independent grid and Float64 comparison; near exact reaction cancellation observed. Low 3D GrayScott order remains in numerator; sampled denominator partly masks the coarse spatial error rather than causing it. Max locations and higher terms may both matter; no unique h^4 coefficient fitted or universal asymptotic theorem claimed.

## Error ownership and decisions

For PDE trajectories only, Q_cont-Q_computed=(Q_cont-Q_semidiscrete_exact)+(Q_semidiscrete_exact-Q_computed). The latter may include temporal, algebraic, and arithmetic errors, with separate reference/observable evaluation errors. These original static tests contain no temporal contribution. Historical thresholds and failure rows retained; no surgical correction of correct discretization just to pass a finite coarse ladder. No new production continuum capability. Previously scoped semi-discrete endpoint evidence is retained, not broadened.
