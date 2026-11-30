# V03-N01 R3–R7: actual K/U representation bridge

Base: `6e4d94d1d5d004fb4707bcf715997e7305cf3a3b`. Source snapshots: `SOURCE_SNAPSHOT.json` and `SOURCE_CLOSURE.json`. This is a constructor's derivation, not the independent C9 review. No solver source was modified and no Rust test was executed by this child.

## 1. Scope and evidence status

The question is equality of physical stage evaluation points, main/embedded/dense readouts and target equation residuals under a fixed attempt. It is not equality of callback traces, work counts, adaptive histories or floating-point bits across two drivers.

Assume fixed finite `h>0`, same `t,y`, fixed mass matrix M over the attempt, same frozen linear operator L, same RHS f and partial time derivative f_t at the base point, same tableau and valid callback domain. No assumption L=f_y is needed for the coordinate algebra; when each actual driver obtains L from its own callback invocation, equality of those invocations is an additional input condition. Invertibility of the stage pencil D=M−hγL is needed to equate uniquely solved stages. The coordinate identity itself requires γ≠0 and triangular C. Singular M is admissible for the algebra when D is invertible; this does not establish a DAE flow/error theorem.

**derived:** identities below in exact arithmetic. **source-inspected:** actual Rust stage assembly and coefficient/readout definitions at the bound commit. **finite fixtures specified:** eight bounded fixture families in the accompanying JSON. This child does not claim their parent-owned Rust execution. Existing fixture evidence is reusable only within its original source/claim scope.

Skill context used: PhysMath Research Loop 1.3.0 selected R3 definitions, R4 construction, R5 readout transformation, R6 counterexamples, R7 target defects; actual N01 contract and COMMON_CONTRACTS; `n01_work/POLICY_INTEGRATION.md`; `n01_work/MATHBOX_COMPUTATION_AUDIT.md`. These require typed identity, one bounded objective, exact-versus-floating distinction and no stronger claim from finite checks. No recursive delegation was used.

## 2. Definitions recovered from actual coefficients

Let A,C be the strict lower triangular raw-stage matrices and γ the common nonzero diagonal parameter. Define

\[
B=\gamma^{-1}I-C,\qquad \Gamma=B^{-1},\qquad
\alpha=A\Gamma,\quad d=\Gamma\mathbf1.
\]

For stage-major arrays with s stages and n state components,

\[
\boxed{U=(\Gamma\otimes I_n)K,\qquad K=(B\otimes I_n)U.}
\]

Both K_i and U_i have state units. Neither conversion contains h. The symbol U in this section denotes raw stages; the equation-space map in FRG V5 is written \(\mathcal U\) below to avoid a type collision.

`coefficients.rs:193–201` constructs precisely B, Γ, α, b=Γᵀ b_code, btilde=Γ's last row, d=Γ1, and dense_d=HΓ. The coefficient snapshot is bound to SHA-256 `211255f6125b648c6955833c3da537d9c031ec78168b2918563c29fa88c8bce6`. The loader parses supplied literals as f64 and computes an inverse and products; the distinction from exact algebra is discussed in §7.

## 3. K stage to raw-U stage: derivation with a mass matrix

The sequential kernel assembles

\[
D K_i=h f(t+c_i h,y+\sum_{j<i}\alpha_{ij}K_j)
 +hL\sum_{j<i}\Gamma_{ij}K_j+h^2d_i f_t,
\qquad D=M-h\gamma L.
\tag{K}
\]

This is directly visible in `sequential.rs:455–485`; `build_step_context:234–242` binds f0,f_t,L and D. Add the diagonal γLK_i term to the RHS and stack all stages:

\[
(I_s\otimes M-h\Gamma\otimes L)K=hF(K)+h^2d\otimes f_t.
\]

Substitute K=(B⊗I)U. Because stage-space matrices commute with physical-space operators as tensor factors,

\[
(B\otimes M-hI_s\otimes L)U=hF(BU)+h^2d\otimes f_t.
\]

The stage point agrees because αK=AΓK=AU. Divide by h and isolate the diagonal of B:

\[
\boxed{G U_i=f(t+c_i h,y+\sum_{j<i}A_{ij}U_j)
  +\frac{M}{h}\sum_{j<i}C_{ij}U_j+h d_i f_t,\quad
G=\frac{M}{h\gamma}-L.}
\tag{U-G}
\]

Multiplying by hγ gives an alternative normalization:

\[
\boxed{D U_i=h\gamma f_i+\gamma M\sum_{j<i}C_{ij}U_j
 +h^2\gamma d_i f_t.}
\tag{U-D}
\]

The M multiplying C-coupling is essential for nonidentity mass. No commutativity of M and L is used.

Actual coverage:

- Dense/banded/client raw-U kernel `rodas5p_fast.rs:1141–1145,1415–1462` uses (U-G) with **M=I**.
- Matrix-free raw-U kernel `rodas5p_matrix_free_fast.rs:3038–3045,3117–3152` uses (U-D) with **M=I** and a counted JVP shifted operator. It maps the absolute linear tolerance using `raw_absolute_residual_budget`, not an arbitrary unchanged tolerance.
- General mass support is supplied by the sequential K route according to facade routing (`lib.rs:51–58,74–82`). The generalized U equations above are a derived test oracle, not a claim that the current raw-U driver accepts general M.

## 4. Main, embedded, dense and time-derivative readouts

Let b_U=b_code and e_s the row selecting the last raw stage. Then

\[
y_+=y+b_U^TU=y+b_K^TK,\quad b_K=\Gamma^Tb_U,
\]
\[
e_{\rm emb}=U_s=e_s^TU=e_s^T\Gamma K=\widetilde b_K^TK.
\]

`btilde` is the **difference row**; it is not an embedded solution weight that must be subtracted from b again. `sequential.rs:837–842` applies b and btilde directly; `rodas5p_fast.rs:1456–1473` assembles the raw main output and selects the final U stage for error. No additional h belongs in either output.

Write H_r for the three raw dense rows and D_r=H_rΓ. Then q_r=H_rU=D_rK. Both current implementations evaluate

\[
Y(\theta)=(1-\theta)y+\theta\{y_++(1-\theta)
 [q_0+\theta(q_1+\theta q_2)]\},\quad 0\le\theta\le1.
\tag{dense}
\]

Equivalently the full stage readout is

\[
C_U(\theta)=\theta b_U^T+\theta(1-\theta)
(H_0+\theta H_1+\theta^2H_2),\quad C_K(\theta)=C_U(\theta)\Gamma.
\]

Source: `rodas5p_fast_dense.rs:350–383` and `dense_output_v2.rs:1110–1189`. The displayed polynomial is generically quartic in θ; the old source comment calling it “third-degree” does not change the actual expression.

For physical-time differentiation let Δ be the actual represented interval t_new−t_old and θ=(t−t_old)/Δ. With q=q0+θq1+θ²q2,

\[
\frac{dY}{dt}=\frac{y_+-y+(1-2\theta)q+
\theta(1-\theta)(q_1+2\theta q_2)}{\Delta}.
\]

The derivative has one inverse time factor; the state readout has none. In exact real arithmetic Δ=h. For floating endpoints the verified segment code deliberately encloses the actual endpoint difference (`dense_output_v2.rs:870–929`); it must not silently substitute an unrelated stored step length.

For the nonautonomous contribution, K uses h²d_i f_t, (U-G) uses h d_i f_t and (U-D) uses h²γd_i f_t. This is the same transformation, not a changed derivative convention. Autonomous-zero and user-supplied derivative permission remain the native driver's responsibility.

## 5. Residual signs and normalization

At one consistent candidate Khat and Uhat=ΓKhat, evaluate each RHS using its own preceding candidate stages. Define all following physical equation residuals as RHS−LHS:

\[
r_i^K=R_i^K(Khat_{<i})-D Khat_i,
\quad r_i^{U,G}=R_i^{U,G}(Uhat_{<i})-G Uhat_i,
\]
\[
r_i^{U,D}=R_i^{U,D}(Uhat_{<i})-D Uhat_i.
\]

Substitution into the stacked identities gives

\[
\boxed{r^K=h r^{U,G}=r^{U,D}/\gamma.}
\tag{residual bridge}
\]

These are distinct residual port types even though the raw stage vectors U are the same. Copying a numerical residual scalar between the dense raw-G and matrix-free raw-D route without recording normalization is invalid. The identity requires the same candidate stage array and target; separately obtained inexact stages need an additional coordinate/solve discrepancy.

With [y]=X, [M]=E/X, [f]=E/time and [L]=E/(time·X), K,U have X, rK and rU,D have E, whereas rU,G has E/time. Thus the factors in the boxed identity pass the dimensional check. Equation-space norms and state-space norms remain separately typed.

`residual_first.rs:67–78` computes its projected root residual as **LHS−RHS**, and `correct:200–203` solves against its negative. The physical residual sign is therefore opposite when the same target is projected. Projection adds a separate issue: zero projected residual does not imply zero full-space residual. The full reconstruction is conditional on the exact lift/projector and target normalization; no equality is inferred merely from the name `projected_relative_residual`.

Minimal counterexample: W=diag(2,3), Q=(1,0)ᵀ, b=(2,3)ᵀ and candidate x=Qz. Projected LHS−RHS is π=2z−2; physical r=b−Wx=(2−2z,3)ᵀ. At z=0, Qᵀr=2=−π. At z=1, π=0 while r=(0,3)ᵀ. An off-image residual port is necessary.

## 6. Target-used defects and typed mass connection

Hold h, tableau, base state, stage candidates and stage times fixed. Let δM=M_target−M_used, δL=L_target−L_used, δf_i=f_target(t_i,Yhat_i)−f_used(t_i,Yhat_i), δf_t=f_t,target−f_t,used. Then

\[
\boxed{r_i^{K,target}=r_i^{K,used}+h\delta f_i
 -\delta M Khat_i+h\delta L\sum_{j\le i}\Gamma_{ij}Khat_j
 +h^2d_i\delta f_t.}
\tag{target defect}
\]

All terms have equation units E. A stale state, changed h/tableau, different stage evaluation point, or changed time abscissa requires an additional discrepancy and is not hidden in this fixed-candidate formula. If the model changes from f to M⁻¹f, transport the residual and metric as well; do not merely replace the matrix label.

For FRG V5, keep P:state→state and \(\mathcal U\):equation→equation separate:

\[
E_D=\mathcal U D-\bar D P,
\quad\rho=b-D\widehat x,\quad\bar\rho=\bar b-\bar D\widehat{\bar x},
\]
\[
P\widehat x-\widehat{\bar x}
=\bar D^{-1}[\mathcal U b-\bar b-E_D\widehat x
-\mathcal U\rho+\bar\rho].
\]

Physical readout additionally includes `(C_read−Cbar_read P)xhat`. Invertible Dbar is required. Setting \(\mathcal U=P\) can define a *different valid identity if all defects and RHS ports are recomputed consistently*; it does not preserve the original declared connection or witness. The negative fixture must target an inconsistent replacement, not falsely claim the algebra forbids choosing equal maps.

Hand-checkable rational fixture: M=diag(2,3), L=[[-1,1],[0,-2]], z=hγ=1/4, P=[1,1], \(\mathcal U\)=[2,1], Mbar=5, Lbar=−3. Then D=[[9/4,−1/4],[0,7/2]], Dbar=23/4, ED=[−5/4,−11/4]. For b=(1,2), xhat=(1/3,−1/5), bbar=7/6, xbarhat=2/7, rho=(1/5,27/10), rhobar=−10/21. Both sides equal −16/105. With C_read=[2,−1], Cbar_read=3 the physical readout difference is 1/105. Replacing only the transported residual \(\mathcal U\rho\) by Pρ creates an error 4/115. This finite arithmetic is directly derived here; parent can execute it exactly.

## 7. Floating arithmetic and effective coefficient defects

Do not claim the exact algebra is bitwise identical in the actual kernels. `coefficients.rs` parses f64, numerically inverts B and multiplies matrices. `rodas5p_fast_dense.rs:1328–1395` already documents tiny above-diagonal entries in computed Γ and checks U=ΓK against the sum of absolute terms with a 1e−12 criterion on its Robertson fixture. That existing criterion is evidence for that finite source-bound test, not a uniform forward-error proof.

For a precise future target record, distinguish the computed full Γtilde from the effective stage matrix

\[
\Gamma_s=\gamma I+\operatorname{strictLower}(\widetilde\Gamma),
\]

because the K kernel uses fixed γ on its pencil and only strict-lower Γ entries in coupling. Let A_K be the effective strict-lower stored alpha and A_U the effective raw A. Track

\[
\Delta_B=B\Gamma_s-I,\quad\Delta_A=A_K-A_U\Gamma_s,
\]
\[
\Delta_b=b_K-\Gamma_s^Tb_U,\quad
\Delta_e=\widetilde b_K-\Gamma_s^Te_s,\quad
\Delta_H=D_{dense}-H\Gamma_s.
\]

Both actual paths read the same stored gamma_rows, so their f_t row agrees as an input; comparison to an exact ideal tableau may additionally need Δd=d_stored−Γ_s1. With U=Γ_sK, ignoring only evaluation-rounding for the displayed identity,

\[
r^K-h r^{U,G}=h(F_K-F_U)
+(\Delta_B\otimes M)K+h^2(d_K-d_U)\otimes f_t.
\]

Here FK−FU is evaluated at the two points separated by ΔA K. Real floating evaluation/assembly errors must then be enclosed or labelled estimated. The main/dense observable discrepancies have explicit coefficient-defect readouts Δb K and ΔH K. A bounded f64 comparison and an exact rational model check are complementary evidence classes; neither can be silently upgraded to a rigorous enclosure for the other.

## 8. What the bridge preserves and what remains native

The conditional exact bridge preserves stage points, physical main output, embedded difference and represented dense curve; it maps residuals with the named operator normalization. Native driver routes retain their own callback authorization, caches, rejection handling and work counters.

Actual call-order counterexample to a stronger claim: sequential setup calls f0→f_t→linearize (`sequential.rs:234–236`), while fast setup invokes Jacobian→f0→f_t (`rodas5p_fast.rs:1378–1412`). K stages also perform JVPs for LΓ-coupling which raw-U algebra removes. Thus fixed-function mathematics may agree while callback trace and cost legitimately differ. Stateful callbacks or failure-on-call-number cannot be assumed interchangeable. A contract comparing work must retain each route's actual receipt.

Minimum N02 input additions justified by this derivation: coordinate enum `{K,RawU}`; operator-normalization enum `{MMinusHGammaL,MOverHGammaMinusL}`; residual sign; stage-array/tableau identity; effective coefficient/assembly semantics; source/epoch/domain; separate state/equation metrics; optional target-used defect terms; exact readout row identity. These are semantic requirements, not an assertion that a new runtime API already exists.

## 9. Source reading and remaining obligation

Read commands: bounded `sed`, `rg`, `cat` against source snapshots and the immutable attached FRG handoff; exact file identities are in the parent snapshot manifests. No external theorem or novelty claim was introduced. The central mathematical identities were derived directly from those equations, so fresh literature search was not needed for this child.

Parent's remaining constructive obligation: implement/execute at most eight registered representation fixture families and the scoped Rust characterization target; bind actual command/exit and roundoff criteria; integrate callback receipt evidence; obtain the one separate fresh-context C9 review. Do not expand this into a solver optimization or general mass support change.

## 10. Actual child arithmetic spot check

A bounded in-memory Python/SymPy calculation was executed after this derivation, with no source/file mutation. Command: `python -` with the rational constants of the synthetic Gamma in section2 and the V5 fixture in section6; Python 3.12.14, SymPy1.14.0, exit0. The computed expressions were `(I/gamma-C).inv()`, its row sums, `D=M-z*L`, `ED=Ueq*D-Dbar*P`, and both sides of the computed connection/readout formulas. Assertions checked the explicitly printed rational values and the wrong-map difference. This was a spot check of those finite constants, not execution of the full eight families.

Decisive output:
```json
{"status":"PASS","Gamma":[["1/2","0","0"],["1/12","1/2","0"],["-11/240","1/10","1/2"]],"connection":"-16/105","readout":"1/105","inconsistent_map_error":"4/115","sympy":"1.14.0"}
```

`python -m json.tool n01_work/representation_spec.json` also exited0. The parent-owned formal run manifest and complete fixture execution remain separate.


## 11. Parent execution reconciliation — 2026-11-30

The preceding constructor record is retained with its original evidence boundaries. Parent execution has now completed the seven exact families with 70 assertions (`EXACT_BRIDGE_RESULTS.json`) and native BR03 plus callback characterizations (`RUNTIME_VALIDATION.json`: five commands, seven tests passed, zero failed, inputs unchanged). The two native affine cases observe K/Jacobian-matvec=15 and raw-U/Jacobian-matvec=0; callback setup orders differ as derived. Dense values were executed; a native derivative enclosure was not. General-mass raw-U support remains unavailable and its rejection was tested.

`READOUT_MAP.json`, `TARGET_DEFECT_MAP.md`, `BRIDGE_COUNTEREXAMPLES.json`, `CALLBACK_ACCOUNTING_RESULTS.json`, and `SEMANTIC_SCOPE.json` provide the final port views. R6 independent review is in `R6_REVIEW.md`. C9 and publication are recorded separately in `EXECUTION_RECORD.json` and `NODE_CLOSEOUT.json`; those records, not the constructor's earlier prospective statements, determine current workflow status.
