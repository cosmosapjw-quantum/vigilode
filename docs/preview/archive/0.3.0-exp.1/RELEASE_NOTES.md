# VigilODE 0.3.0-exp.1 (unpublished experimental preview candidate)

This is a separate experimental source candidate, not a replacement for RC2 and
not an approved release or general G0 qualification. Original RC2 remains
available unchanged. All changes in this candidate relative to R2 N06 are
versioning, documentation, test/consumer examples and packaged reference data,
not new solver algorithms or default-route changes.

## Scope
- Opt-in sparse direct for identity-mass semidiscrete 2D sphere endpoint problems
  with a declared correct structural pattern and exact deterministic linear JVP.
- Cartesian periodic and sphere sparsity-pattern construction, within tested
  geometries. Pattern construction is not a universal solver qualification.
- Opt-in separable right-preconditioned matrix-free sphere endpoint path,
  with its true residual check, not a guarantee of speed or global error.
- Six-colour assembly, registry adapters and FRG/low-depth/affine assets remain
  experimental/research-only; no automatic activation. No continuum spatial
  convergence, general 3D speed, opaque-JVP or external-solver superiority claim.

The independent audit at 3f274dca11fa2766595ce6e15fe2fd120d7c7fc1 reports four
matched rows on one 2D sphere model against RC2's supported declared-pattern
banded path, CPU ratios 6.9–13.2 and instruction ratios 7.7–14.0 in the measurement
profile on one host. That is separate audit evidence, not N06 qualification or
a performance promise for this release-profile package. N06 remains 0/4 matched,
0/70 qualified; original C1/C2/C7 spatial failures and original G0 remain.
Sparse direct assembles a Jacobian; it is outside the original Jacobian-free G0.

## Migration from RC2
The pre-1.0 minor version increases from 0.2.0 to 0.3.0-exp.1 because source
compatibility was broken in UC-C4/UC-P3. Workspace crates inheriting the version
and their lock entries change together. No registry publication. In particular:
- MethodParams has added fields. Prefer MethodParams::default() and set named
  fields or use struct update syntax. Old two-field literals no longer compile.
- MethodOutputGrid includes AcceptedStepsWithoutInitial and CommittedWindows;
  an old exhaustive match must account for actual variants (or a wildcard).
- Public enums/output structs are not uniformly non-exhaustive; inspect actual
  declarations. This preview does not promise complete API source compatibility.
- SparseJvp and solve_sparse document the caller's full-domain sparsity and
  derivative correctness obligations. Numeric LU can allocate after warmup.
- Default banded/matrix-free selection is unchanged; request sparse explicitly.
- A poor preconditioner can cause rejected attempts or failure. Check status.
See USER_CONTRACT.md for a runnable example and scope/rollback.
