## VigilODE v0.3.0-exp.1: structured semidiscrete integration preview

An experimental, explicitly opt-in release. This version does not replace [v0.2.0-scoped-rc2](https://github.com/cosmosapjw-quantum/vigilode/releases/tag/v0.2.0-scoped-rc2) and is not a stable or generally qualified production solver. Default routing is unchanged.

### Scope and changes
- Sparse direct endpoint integration for tested identity-mass semidiscrete 2D sphere problems with a correct declared structural sparsity pattern and exact deterministic linear JVP.
- Declared Cartesian periodic and spherical sparsity-pattern APIs, and opt-in separable right preconditioning on the tested sphere route.
- Corrected allocation and derivative-contract documentation; API migration notes for the breaking changes since 0.2.0.
- Six-colour assembly, adapters and FRG/affine/low-depth implementations remain experimental research assets. No automatic promotion.

### Validation
The exact offline source/vendor package was built twice with identical archive bytes. In a fresh extracted package with Rust 1.94.1, Linux x86-64, and the actual release profile, 31 selected test binaries passed (209 tests, 0 failed, 0 ignored), as did two quickstarts. The four registered large-sphere accuracy regressions passed using the external audit's archived CVODE/Radau references. Those reference differences are empirical, not rigorous global error bounds. No new release-profile speed benchmark was run.

The independent audit reports 6.9–13.2x CPU-time ratios in favour of sparse direct versus the supported RC2 declared-pattern banded route for four matched-error rows of one 2D sphere model on one host, in the measurement profile. These are scoped audit observations, not a general speed guarantee. The original N06 unmatched classification and original Jacobian-free G0 remain unchanged. Sparse direct assembles a Jacobian.

### Important limitations
The full-domain sparsity pattern and supplied JVP must be correct. Compressed probes can silently alias undeclared couplings or accept incorrect derivatives. A successful solve does not certify those inputs; independent derivative validation is required. Numeric sparse LU can allocate after warmup. No allocation-free or real-time guarantee. No general continuum convergence, 3D speedup, Jacobian-free G0, or external solver superiority claim. The full workspace, every feature/platform combination, and the entire RC2 performance support envelope have not been requalified.

### Offline installation and integrity
Download the attached offline archive rather than GitHub's automatically generated source-code archives. Verify its checksum with the attached SHA256SUMS file:

```sh
sha256sum -c SHA256SUMS
tar -xzf vigilode-0.3.0-exp.1-preview-offline.tar.gz
cd vigilode-0.3.0-exp.1-preview
python3 verify_candidate.py . --expected-manifest-sha256 7affd0eebb2ef8ed9e9f71ed9a97863fffb7add0a3f373a7d758c850bf3f51da
cd source
bash tools/cargo-offline.sh --vendor-dir ../vendor build --frozen --release -p vigilode --example r2_preview_quickstart
```

Rust 1.94.1 is required locally; the toolchain itself is not bundled. Read USER_CONTRACT.md, RELEASE_NOTES.md and REPRODUCE.md in the extracted envelope before use. The immutable archive retains its prepublication candidate status; this GitHub release records the subsequent owner-approved publication.

- Source commit: [63012de3](https://github.com/cosmosapjw-quantum/vigilode/commit/63012de3c23fa190d3e5c3c4b1797bac2c614ee0)
- Archive SHA-256: `c58d82feac1370545491e64759c0e6600a98ec5e53c7f57a104ab3501afe2e3d`
- Manifest SHA-256: `7affd0eebb2ef8ed9e9f71ed9a97863fffb7add0a3f373a7d758c850bf3f51da`
- [User contract](https://github.com/cosmosapjw-quantum/vigilode/blob/63012de3c23fa190d3e5c3c4b1797bac2c614ee0/docs/preview/USER_CONTRACT.md)
- [Independent audit](https://github.com/cosmosapjw-quantum/vigilode/blob/3f274dca11fa2766595ce6e15fe2fd120d7c7fc1/research/external_audit/r2-midterm-20261201/AUDIT_REPORT.md)
- [Release-profile validation record](https://github.com/cosmosapjw-quantum/vigilode/blob/b71c06aa7663a6302dbfc5ee4c911b25333263fb/research/vigilode_r2/R2-N07/PACKAGE_EXECUTION_SUMMARY.json)
