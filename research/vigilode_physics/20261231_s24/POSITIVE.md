# Nonnegative density evolution on the native radius-one grid

## Contract

The Rust module `positive.rs` supports constant scalar diffusion on a periodic
square or cube and on the VigilODE latitude–longitude sphere. Its input is
**cell density**. Cell populations require conversion by the native cell
volumes before and after evolution. Length and time units must match
diffusivity. The spherical radius is explicit. Constructors require a finite
positive diffusion rate and at least four cells on each axis. Cartesian
lengths and counts are equal across axes. The sphere has twice as many
longitude cells as colatitude rings.

Example inside the Rust consumer:

```rust
let heat = positive::ReversibleHeat::sphere(16, 1.0, 0.5)?;
let mut u = vec![0.0; 16 * 32];
u[0] = 1.0;
let result = heat.advance(&u, 0.01, 1e-13)?;
let mass = heat.mass(&result.field)?;
```

The branch applies to a linear autonomous closed generator. The constructor
selects the native radius-one operator. Generic input operators, signed modes,
Dirichlet outflow, variable rates, nonlinear reactions and advection are
outside this interface. In particular, a signed radius-two second-neighbour
coefficient survives any finite positive uniformization rate. This method
does not turn the FV4 operator into a positive one.

## Derivation and error budget

Write the native operator as
\( (Lu)_i=\sum_{j\ne i} r_{ij}(u_j-u_i) \).
Native face conductances imply \(w_i r_{ij}=w_j r_{ji}\) for positive cell
weights \(w_i\). Consequently \(L1=0\), \(w^T L=0\), and the operator is
dissipative in the weighted inner product. With
\(\gamma=2\max_i\sum_{j\ne i}r_{ij}\), form
\(P_{ij}=r_{ij}/\gamma\) off diagonal and
\(P_{ii}=1-\sum_{j\ne i}P_{ij}\). The self-loop is at least one half in
exact arithmetic. The factor two is a rounding and laziness margin. It is
not a fitted physical coefficient. Each application uses sums of nonnegative
products, avoiding the subtractive update \(u+Lu/\gamma\).

For a time interval \(t\), split into \(m=\lceil\gamma t/16\rceil\)
pieces, with the zero-time map handled separately. The internal mean cap
16 keeps the Poisson seed well within normal binary64 range. For each piece,

\[
 e^{tL/m}=\sum_{k=0}^{\infty}p_kP^k,\qquad
 p_0=e^{-\mu},\quad p_{k+1}=p_k\mu/(k+1),\quad\mu=\gamma t/m.
\]

Retain terms through degree \(K\), then divide retained weights by their sum.
This operation normalizes the polynomial coefficients, leaving the input
and output fields unclipped. Since \(P\) contracts both the maximum norm and
\(\|x\|_{1,w}=\sum_i w_i|x_i|\), the difference between the normalized
partial sum and one exact step has induced norm at most twice the omitted
probability. Once \(\rho=\mu/(K+2)<1\), the omitted probability is bounded
by \(p_{K+1}/(1-\rho)\) via successive ratios. The telescoping error bound
over all pieces in either norm is therefore

\[
 \|u_{\rm out}-e^{tL}u_0\|\le
 2m\,p_{K+1}(1-\rho)^{-1}\|u_0\|.
\]

The stopping criterion uses the relative factor on the right. The reported
`truncation` evaluates this **real-arithmetic series bound** in binary64.
It has no directed rounding and provides no enclosure of arithmetic error.
The native spatial error remains distinct. In exact arithmetic, every
partial normalized map preserves nonnegativity, constants and weighted mass.
The floating implementation checks finite inputs and outputs. Subnormal
densities may underflow to zero. Relative mass drift is monitored separately
on the test suite and should be checked by the consumer on new cases.

## From the native kernel to a sparse transition

A greedy distance-two graph coloring makes the vertices in every closed
radius-one neighbourhood distinct in color. The image of a color indicator
under the native operator gives one exact matrix entry per row with that
color present, up to arithmetic roundoff. This requires at most 37 operator
calls for maximum degree six, plus a separate deterministic action probe.
No dense Jacobian or finite differencing is used. We check positive cell
weights, off-diagonal sign, all reciprocal edges, row sums, detailed balance
and the probe residual. The geometry and stencil follow from the native
constructors. A single action probe would be insufficient evidence for an
arbitrary untrusted generator.

For \(N\) cells and \(E\) directed nonzeros, storage is \(O(N+E)\),
and stepping costs \(O(mK(N+E))\). Near a pole, longitude diffusion scales
as the fourth power of angular resolution. The global uniformization rate
inherits that cost. This is a deliberately bounded short-time route for
sharp states. Grid size, number of pieces, polynomial degree and cell update
budgets are checked before iteration. The method refuses workloads beyond
262144 cells, 65536 pieces, degree 255 or 500 million cell updates.
Roundoff, truncation and mesh error should be assessed independently.

## Evidence contract

The CSV uses geometry codes 1, 2 and 3 for the sphere, 2D box and 3D box.
All three resolutions 8, 16 and 32 include an impulse with
\(T=0.01h^2/D\), matching S23. The sphere uses cell \(n^2\) in
longitude-fast storage. Boxes use cell zero. These nine runs also write
`positive_G_N.bin` in little-endian f64 density order. Three additional
polar runs start at cell zero. Nine smooth tests use
\(u_0=1+\psi/2\) at \(T=0.01\), with
\(\psi=\sin\theta\cos\phi\) or \(\prod_a\cos x_a\), and diffusivities
\(1/2\) or \(1/d\). The reported smooth norm measures the full evolution
error relative to the initial perturbation RMS. A blank field means no
continuous smooth reference is defined for the impulse.

The native transition test can be checked independently with the
semidiscrete Fourier/ring exponential. Agreement with that reference
establishes correctness for the selected lower-order operator. It gives
no evidence that the original fourth-order spatial accuracy was retained.
