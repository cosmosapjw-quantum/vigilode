# W6 R4 Proposal Equations & Composed Kernels

- **W6-C1 (`#03` + `CC-02`)**: Checked-periodic 1D/2D/3D Fourier resolvent composed with step-local causal affine chart (`2 apply_l/step`).
- **W6-C2 (`#02` + `#12` + structured shift tier)**: 2-sweep `omega=1` RODAS5P residual lift composed with lazy `W_0`-double-resolvent quintic dense lift (and optional Fourier `#03` / tridiagonal band `#11` shift backend).
- **W6-C3 (`#12` + `GC-06`)**: Strict JVP-only (`jacobian_builds == 0`) 8x8 discrete-stage adjoint tolerance budget + causal multi-stage `B_dual` fallback composed with `W`-filtered midpoint control and lazy quintic dense lift + outward `B_{lift,krylov}`.
