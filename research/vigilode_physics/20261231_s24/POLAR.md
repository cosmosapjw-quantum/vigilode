# Smooth signed angular heat flow

## Scope and interface

This opt-in branch solves the scalar homogeneous isotropic heat equation on a sphere of radius R for fields declared band limited through degree L. Define the dimensionless interval τ = D Δt/R² ≥ 0, where D has dimensions of length²/time. For a unit-direction sphere and an angular diffusion rate in inverse time, use τ = DΩ Δt. A coefficient of degree ℓ evolves by exp[−τℓ(ℓ+1)] independently of m. The constant coefficient is unchanged. The method applies no polar finite differences.

Use PolarGrid::new(n_mu, n_phi, L) with even n_phi for the S23 midpoint path. Use midpoint_mu() and nodes().1 for the latitude cosines and longitudes, in north-to-south ring order with longitude varying fastest. Call analyze_midpoints on the entire sampled field once. Alternatively analyze accepts samples at the Gaussian nodes from nodes(), including odd longitude counts. PolarSpectrum::synthesize(mu, phi, tau) returns values at the Cartesian product of any supplied cosines of colatitude in [−1,1] and longitudes in [−2π,2π], including both poles. A single point uses two one-element slices. The transform receives no specific harmonic indices. The mean() method returns the initial Gaussian-quadrature spherical average.

## S23 midpoint input

Let N = n_mu, M = n_phi and θᵢ = (i + 1/2)π/N. The azimuthal half turn changes the sign of odd m while preserving even m, so form the half-sum and half-difference of each sample and its longitude partner j + M/2. For integer m, the associated Legendre function is sin(θ)^m times a polynomial of degree ℓ−m in cos θ. Consequently the even part consists only of cos(kθ), 0 ≤ k ≤ L, and the odd part only of sin(kθ), 1 ≤ k ≤ L. The input need not distinguish different ℓ or m.

DCT-II and DST-II orthogonality on the latitude midpoint grid give coefficients by summing against each basis function with weight 2/N, except for the cosine constant whose weight is 1/N. Since L < N, the sine Nyquist term is absent. Evaluate these two interpolants at the internal Gaussian colatitudes, adding or subtracting to recover each longitude of the pair. The input samples are those of the original equiangular grid. This adapter uses O(N M L) operations and O(N M + N L) scratch, independent of the subsequent harmonic transform. The parity decomposition and interpolation are exact in real arithmetic under the declared band limit.

## Discrete identity

For normalized measure dΩ/(4π), use

  B_{ℓm}(x) = √[(2ℓ+1)(ℓ−m)!/(ℓ+m)!] P_ℓ^m(x),

where the associated Legendre polynomial includes the Condon–Shortley phase. Multiply by 1 for m=0 or by √2 cos(mφ) and √2 sin(mφ) for m>0. polar.rs computes these latitude factors by normalized recurrence and uses a real discrete Fourier sum. Requiring n_phi ≥ 2L+1 eliminates every nonzero product frequency through 2L on the uniform longitude grid. After that sum only equal m survive. The product of two latitude functions of the same order m is a polynomial of degree at most 2L. Gaussian quadrature with n_mu ≥ L+1 integrates this product exactly in real arithmetic. The discrete Gram matrix is therefore the identity under the specified weights. The eigenvalue rule follows from the spherical Laplacian, with normalization and quadrature conventions as in [DLMF §14.30](https://dlmf.nist.gov/14.30) and [DLMF §3.5(v)](https://dlmf.nist.gov/3.5#v).

The two separable passes take O(n_mu n_phi L + n_mu L²) operations on comparable input and output grids. Cached longitude factors and streamed latitude tables take O(n_phi L + L²) extra storage, excluding fields. L≤128, n_mu≤512 and n_phi≤2048 are input resource guards. Numerical testing here centers on L=26.

## Interpretation of the run

The CSV contains eight individual real cosine modes and one mixture with constant, cosine and sine terms. The manufactured reference evaluates ordinary unnormalized associated Legendre functions by a separate recurrence and applies the exact scalar decay per component. For single modes τ=0.4/[ℓ(ℓ+1)]. For the mixture τ=0.4/702. Both the initial and evolved fields use the original S23 32×64 equiangular point centers. Gaussian nodes are only used internally. One separate coefficient-level test compares the midpoint and Gaussian input paths at L=26 on 27×54 grids with mixed azimuthal parity including m=25. relative_rms divides the error norm by the initial field norm at those output centers using S23 area weights. max_abs is the largest output discrepancy. mean_drift compares harmonic constants recovered from the midpoint input and output through the internal Gaussian rule. source_residual is the maximum absolute τ=0 reconstruction error on the input grid.

The adapter assumes point samples. Accurate recovery from finite-volume cell averages remains a separate obligation. Conservation applies to the Gaussian spherical average. Summing output samples with the old equiangular weights can shift that average. An unobserved high mode can alias or vanish entirely at these nodes. Negative controls use cos(5θ) on five latitude midpoints and P₅ on five Gaussian roots. In both cases a false L=4 declaration is undetectable from those samples alone. A small reconstruction residual gives no proof of band limitation.

This is a signed-field propagator. Finite spectral projection of general data does not preserve pointwise positivity. Do not apply it to sharp nonnegative impulses, spin-weighted fields, variable diffusivity or anisotropic source terms without a separate derivation.
