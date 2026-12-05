# R9 handoff: exact numerical interfaces

This file specifies concrete implementation contracts; it does not claim the proposed cache, stage quotient or general certifier is deployed. Current code snapshots and proof/result paths are in the source bundle.

## 1. Immutable dense record

Bind a record to source/method/solver identity, model parameters, component order/units, physical t0,h, native y0/y1 bits, the three dense rows, midpoint correction vectors and every represented basis constant. In C2 preserve the actual captured s4_half denominator; recomputing it as an exact rational evaluation of separately rounded d_inf coefficients is a different representation. Coefficients must be exported from the native accepted seam, not fitted from samples.

Computational form: reconstruct p4 in ascending powers as [y0,y1-y0+d0,d1-d0,d2-d1,-d2], then apply the exact source-specific quintic correction with captured constants. Test exact endpoints and compare source-grouped evaluation at declared samples. A continuous proof is about this represented p; native evaluation needs its own rounding enclosure.

## 2. Polynomial model certificate

Input: a named exact polynomial f, identity mass, compact box K, h>0, p coefficients, incoming componentwise radius, and a model-specific signed-diagonal/absolute-off-diagonal Jacobian bound M. Output: either a certificate with rho, all Bernstein inequality/domain witnesses and exact endpoint bounds, or a classified failure (domain not covered, lower bound not proved, arithmetic/resource failure). A failed coefficient positivity test is UNDECIDED, not a counterexample to nonnegativity.

The existing Python checker implements the predeclared scalar/upper-triangular3D cases and reusable polynomial operations. It is not a generalized Rust provider. A production provider must preserve the same ODE/model authority and attempted-work counters. Existing sealed VerifiedModelProvider architecture and source-bound constructors should be reused.

## 3. Adaptive decision transport

Input: approximate endpoint/error vectors, their componentwise enclosures, a_i>0 and r_i>=0, matching component/time/model identities. Compute squared bounds L2,U2 directly. Return ACCEPT_CERTIFIED if U2<=1; REJECT_CERTIFIED if L2>1; otherwise UNDECIDED. To certify a native branch, add outward bounds for its actual floating-point arithmetic. Controller history, clipping, method selection and next-h magnitudes remain separate indexed inputs.

No contract infers true ODE error from the embedded vector, or infers a complete adaptive trace from a single Boolean match.

## 4. Dense-row cache candidate

State: (stage_generation, exact coefficient/method identity, three row vectors). Validity: the generation equals that of every consumed stage, and all final mutations/replay are complete. Build once using the original summation order. Invalidate on every stage correction, replay or coefficient change. Reuse in quartic value, physical derivative, midpoint and outward evaluation only where they consume the same rows. Keep E1/E2 lazy-solve policy and transactional output checks unchanged unless separately analyzed.

Required evidence for a later implementation: source diff, readout equality/rounding bound, edge cases m=0/1 and multiple interior queries, cache invalidation through fallback, complete setup/memory/work accounting, and the protected same-error qualification comparison. The theory already establishes why inserting prefix compression before replay is not justified by the completed readout rank alone.

## 5. Certificate path and type indices

Index every local certificate by model, interval, represented center/path, arithmetic convention and admissible incoming radius. Edge composition checks outgoing radius plus represented jump against the next incoming allowance. A finite min-plus catalogue can choose the least declared additive work only after these edges are valid. A positive-matrix error budget uses ordinary matrix products; a critical path uses max-plus. Do not interchange them.

For a proof assistant, first mechanize polynomial/linear equalities and interval inequalities over a concrete rational representation, then the comparison theorem and composition. Previous FRG HIT/SIP checks do not automatically verify this new numerical interface. No univalence/extraction or hardware-correctness claim is attached to the present paper-level record.
