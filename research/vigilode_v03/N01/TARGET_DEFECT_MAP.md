# V03-N01 — target-used residual and representation defect map

Base source commit: `6e4d94d1d5d004fb4707bcf715997e7305cf3a3b`. This document supplies the existing `minimal_integration_scope` and `representation_bridge` ports to V03-N02. It is a derived/source-bound contract. Its finite exact and native evidence are identified below; it does not introduce a production FRG residual adapter.

## 1. Fixed-attempt definitions

Take finite representable \(h>0\), fixed base \((t,y)\), tableau \((\alpha,\Gamma,c,\gamma,d)\), candidate stages \(\widehat K_i\), and stage points

\[
\widehat Y_i=y+\sum_{j<i}\alpha_{ij}\widehat K_j,
\qquad t_i=t+c_i h,\qquad d=\Gamma\mathbf1.
\]

For a declared mass/linear/RHS model \((M,L,f,f_t)\), define

\[
D=M-h\gamma L,
\qquad
r_i^K=h f(t_i,\widehat Y_i)
+hL\sum_{j<i}\Gamma_{ij}\widehat K_j
+h^2d_i f_t-D\widehat K_i.
\tag{1}
\]

The sign is RHS−LHS. The raw quantity in (1), a residual norm, a residual enclosure, a forward-error bound and a model discrepancy are different objects. An attempt record must identify which one is supplied.

If state units are X and equation units E, \([M]=E/X\), \([L]=E/(\mathrm{time}\,X)\), \([f]=E/\mathrm{time}\), \([f_t]=E/\mathrm{time}^2\), and \([r_i^K]=E\). State and equation reference scales are separate. No implicit identification of their norms is allowed for a general mass matrix.

## 2. Target-minus-used decomposition

Keep the candidate points, times, h and tableau fixed. Define

\[
\delta f_i=f_{\rm target}(t_i,\widehat Y_i)
-f_{\rm used}(t_i,\widehat Y_i),\quad
\delta f_t=f_{t,\rm target}-f_{t,\rm used},
\]
\[
\delta M=M_{\rm target}-M_{\rm used},\qquad
\delta L=L_{\rm target}-L_{\rm used}.
\]

Subtract (1) for the two models and use
\(D_{\rm target}-D_{\rm used}=\delta M-h\gamma\delta L\). This gives

\[
\boxed{
r_i^{K,\rm target}=r_i^{K,\rm used}
+h\delta f_i-\delta M\widehat K_i
+h\delta L\sum_{j\le i}\Gamma_{ij}\widehat K_j
+h^2d_i\delta f_t.
}
\tag{2}
\]

The diagonal \(j=i\) term in the \(\delta L\) sum comes from the changed left-hand operator. Removing it loses \(h\gamma\delta L\widehat K_i\). Every term in (2) has units E. Although one changed physical parameter can affect both f and L, the RHS-model term and the frozen-operator term occupy different positions in the actual stage equation; both must be included once.

| Logical defect port | Value | Required binding |
|---|---|---|
| `rhs_model_defect` | \(h\delta f_i\) | Same candidate point, time and callback/model identity |
| `mass_defect` | \(-\delta M\widehat K_i\) | State/equation spaces and represented mass target |
| `linear_operator_defect` | \(h\delta L\sum_{j\le i}\Gamma_{ij}\widehat K_j\) | Same candidate array, full diagonal-inclusive row and operator epoch |
| `partial_time_defect` | \(h^2d_i\delta f_t\) | Same base point and authorized partial-time derivative convention |

These names describe the proposed N02 bookkeeping. They are not claims that corresponding runtime APIs already exist. Each term needs one owner identified by run/attempt/stage/target; a residual that was already evaluated against the target must not receive the same target-used correction again.

**Evidence:** `EXACT_BRIDGE_RESULTS.json`, family BR07, contains the identity at stages 0–2 and twelve negative checks that omit each of the four nonzero terms separately. All fifteen registered BR07 assertions passed in the supplied exact run. The test assembles target and used residuals independently in `exact_bridge_checks.py`. This supports the listed rational cases; the general identity follows from the subtraction above.

## 3. Coordinate and normalization ports

Let \(B=\gamma^{-1}I-C\), \(\Gamma=B^{-1}\), and \(U_{\rm stage}=\Gamma K\). For consistent exact coefficients and the same candidate array,

\[
r^K=h r^{U,G}=\gamma^{-1}r^{U,D},\qquad
G=M/(h\gamma)-L,\quad D=M-h\gamma L.
\tag{3}
\]

The current dense/banded/client raw-U kernel uses G with M=I; the matrix-free raw-U kernel uses D with M=I. Consequently, a residual from one route cannot be attached to the other route's gain witness merely because both routes store raw stages named U. Their equation normalization, units and linear tolerance mapping differ. BR04 checks (3), wrong scaling and wrong sign for three perturbed stage candidates.

The current `residual_first.rs` projected root residual uses LHS−RHS. Its transport must bind the exact projected target, continuation value, lift/projection, metric and normalization before applying a negation and any scaling. BR06 shows why projection alone is insufficient: for \(W=\operatorname{diag}(2,3)\), \(Q=e_1\), \(b=(2,3)^T\), \(x=Qz\), the projected LHS−RHS is \(\pi=2z-2\), while the physical residual is \((2-2z,3)^T\). At z=1, projected residual vanishes but the off-image component is 3.

## 4. Coefficient, evaluation-point and roundoff defects

The supplied coefficient JSON contains decimal strings. Exact checks interpret those strings as exact decimal rationals. The Rust loader parses f64, inverts B numerically and multiplies matrices; the finite native test uses a declared scale-aware \(10^{-12}\) comparison. Neither evidence class is a rigorous enclosure of arbitrary Rust computations or a proof that the literal coefficients are the original method's exact algebraic values.

For a future precise effective-coefficient record, set

\[
\Gamma_s=\gamma I+\operatorname{strictLower}(\widetilde\Gamma),
\quad \Delta_B=B\Gamma_s-I,
\quad \Delta_A=A_K-A_U\Gamma_s.
\]

Here \(\widetilde\Gamma\) is the stored computed matrix, \(A_K\) the effective strict-lower stored alpha, and \(A_U\) the raw A. For \(\widehat U=\Gamma_s\widehat K\),

\[
r^K-h r^{U,G}
=h(F_K-F_U)+(\Delta_B\otimes M)\widehat K
+h^2(d_K-d_U)\otimes f_t,
\tag{4}
\]

before adding actual floating evaluation and assembly rounding. The two actual routes share stored `gamma_rows`, so their f_t-row input agrees; a comparison to an ideal tableau can still require \(d_{\rm stored}-\Gamma_s\mathbf1\). The stage-point difference is \(\Delta_A\widehat K\), and bounding its RHS effect requires an appropriate derivative-domain bound or a directly valid enclosure.

The corresponding main, embedded and dense readout defects are

\[
\Delta_b=b_K-\Gamma_s^Tb_U,\quad
\Delta_e=\widetilde b_K-\Gamma_s^Te_s,\quad
\Delta_H=D_{\rm dense}-H\Gamma_s.
\]

Their output contributions are the actual row defects applied to \(\widehat K\). A f64 point discrepancy may be recorded as observed or estimated; it cannot be relabelled a certified upper bound. The source itself documents small above-diagonal inverse roundoff in the existing native stage comparison. The parent-owned new characterization confirms its declared finite values and work semantics without claiming bit identity.

Changing base state, stage times, h, tableau, partial-time convention, callback epoch or mass normalization changes the hypotheses of (2)–(4). Such a change requires an explicit additional discrepancy/transport or a new bound context. It must not be hidden under a reused identity hash.

## 5. General mass, state/equation connection and witnesses

Use P for the state map and \(\mathcal U\) for the equation map, separate from raw-stage \(U_{\rm stage}\):

\[
E_D=\mathcal U D-\bar D P,
\quad\rho=b-D\widehat x,
\quad\bar\rho=\bar b-\bar D\widehat{\bar x}.
\]

For invertible \(\bar D\),

\[
P\widehat x-\widehat{\bar x}
=\bar D^{-1}[\mathcal U b-\bar b-E_D\widehat x
-\mathcal U\rho+\bar\rho].
\tag{5}
\]

Physical readout C adds \((C-\bar C P)\widehat x\). BR05 checks the nonidentity-mass instance with state difference \(-16/105\), readout difference \(1/105\), and an inconsistent equation-map substitution error \(4/115\). Choosing \(\mathcal U=P\) consistently defines another possible connection; the error is mixing that substitution with defects from a different declared map.

These are algebraic and exact-fixture results. The current raw-U driver rejects general mass; the native BR03 test explicitly confirms rejection for its nonidentity mass fixture. The sequential K route retains its existing mass support. No new mass or DAE capability is introduced.

`LinearTargetId::shifted` is bound to \(I-h\gamma J\). A general mass pencil needs `LinearTargetId::represented` with its own declared assembly uncertainty, or a justified mass normalization which transports equation residual and metric as well. Normalizing a noninvertible M is not admitted by the mere regularity of D. N02 must preserve the existing `GainEvidence::{Verified,Estimated,Unavailable}` objects and conditions; source identity and enum labels alone do not supply their inequalities.

## 6. Native evidence and handoff boundary

`evidence/attempt02_api_repair/RUNTIME_VALIDATION.json` records five completed commands, seven passed tests, zero failed tests and unchanged bound test inputs. Three tests belong to the new characterization file; four are selected existing callback tests. The native BR03 output reports, at both h values, `K_rhs=8`, `U_rhs=8`, `K_Jmv=15`, `U_Jmv=0`. It also asserts the differing setup callback order. This is positive evidence for preserving route-native observed work, and a counterexample to complete trace equality.

N02's first consumer remains the additive opt-in K-stage attempt/witness seam described in `SEMANTIC_SCOPE.json`. Required residual/gain leaves that are not supplied must remain explicitly unavailable or estimated. The node's semantic output does not authorize derivative calls, enable hidden dense matrices on a strict matrix-free route, run another DAG node, or expand RC2 support. All detailed formulas, normalization types and readout identities are indexed in `READOUT_MAP.json`; negative claims and actual result references are indexed in `BRIDGE_COUNTEREXAMPLES.json`.
