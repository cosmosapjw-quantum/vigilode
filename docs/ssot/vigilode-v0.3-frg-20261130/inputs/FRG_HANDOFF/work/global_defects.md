# VigilODE: stage residuals to a nonlinear trajectory goal

**Research status.** The propositions below are directly derived finite-dimensional statements. The D8 exact block identity is reused; the new constructive steps are a noncircular stage enclosure, an explicitly computable stage adjoint with both nonlinear and adjoint-solve remainders, and composition with a nonlinear finite-trace goal identity. A 22-assertion exact rational fixture verifies the stated finite examples. This does not report a production implementation or a measured solver performance improvement.

**Skill context used.** `physmath-research-loop` 1.3.0, actual local `SKILL.md`, `references/THEORY_LOOP.md`, `references/POLICY_INTEGRATION.md`; parent scope `vigilode_frg_theory_20261130/WORK_SCOPE.md`; delegated stages R4/R5/R7. Also read `mathbox:computation-audit` 4.0.0, `references/runner.md`, `references/checklist.md`. No recursive delegation or review. Author write scope is this file and the `global_defects_*` files below.

**Reused inputs.** `FRG_DAD_D8_vigilode_structural_analysis_20261130.md`, §§2–4,8–10; `FRG_DAD_D10_integrated_formulation_20261130.md`, §7 (T4). Current code mapping is supplied separately by the source agent. In particular, existing `MovingHMetricObserver`, `ValidatedSlabEnclosureObserver` and `laguerre_adjoint.rs` are candidate providers of metric, full-slab and backward propagation evidence. The contribution here is their mathematically specified composition with stage injections and final outputs, not the introduction of an otherwise absent lognorm or adjoint formula.

## 1. Fixed-attempt contract

Fix one forward attempted step's `t,y,h,M,L` and coefficient arrays, with **`h>0`**. This sign restriction is used in the norm bounds below; backward stepping requires replacing the relevant scalar factors by `|h|`. Let

\[
 D=M-h\gamma L,\qquad Y_i=y+\sum_{j<i}\alpha_{ij}k_j,
\]
\[
 Dk_i=h f(t+c_i h,Y_i)+hL\sum_{j<i}\Gamma_{ij}k_j+h^2g_i f_{t,0},
 \qquad \Gamma_{ii}=\gamma.
\tag{S1}
\]

Assume `D` is invertible and that each evaluated `f` is defined. The stage argument is explicit in earlier stages. In the actual K convention the `k_i` already have state units. Let `khat` be any computed stage vector and use the fixed sign

\[
 r_i=\operatorname{rhs}_i(\widehat k_{<i})-D\widehat k_i,
 \qquad d_i=k_i-\widehat k_i.
\tag{S2}
\]

Every residual is relative to the **declared target operator and target RHS**, or is enclosed by a valid bound for those quantities. The scalar residual norm of a Krylov callback for a different operator is insufficient until its operator discrepancy has been transported into this target equation.

An output row `C=(C_1,...,C_s)` defines `z=sum_i C_i k_i`. It may be the main row `b`, the already differenced embedded row `btilde`, or a row of the actual dense extension. Endpoint arithmetic and changes of output coefficients have their own direct output defect. No additional factor of `h` multiplies a K-stage output.

One common state norm `||.||_X` and equation-space norm `||.||_R` are used within this subsection; different stage norms require explicit transport constants. In physical units, `r_i` has units `[M][y]`, `d_i` has `[y]`, and `D^{-1}` maps equation units to state units. The derivative `f_y` and `L` have units `[M]/time`. Any numerical norm comparisons require stated coordinate scales.

## 2. Proposition S: noncircular nonlinear stage tubes

Suppose a verified bound

\[
 \|D^{-1}v\|_X\le\kappa\|v\|_R,
 \qquad \|r_i\|_R\le\eta_i
\tag{S3}
\]

is available. The following forward construction does not assume the unknown exact stages lie in an independently guessed joint ball.

Having constructed `a_j` for `j<i`, set

\[
 \widehat Y_i=y+\sum_{j<i}\alpha_{ij}\widehat k_j,
 \quad R_i=\sum_{j<i}|\alpha_{ij}|a_j,
 \quad Q_i=\{z:\|z-\widehat Y_i\|_X\le R_i\}.
\tag{S4}
\]

Require `f(t+c_i h,.)` to be `C^1` on this convex set. Obtain bounds

\[
 \beta_{ij}\ge
 \sup_{z\in Q_i}\|h(\alpha_{ij}f_y(t+c_i h,z)+\Gamma_{ij}L)\|_{X\to R}.
\]

For example, if `L_i>=sup_Qi ||f_y||` and `L_*>=||L||`, then

\[
 \beta_{ij}=h(|\alpha_{ij}|L_i+|\Gamma_{ij}|L_*)
\tag{S5}
\]

is sufficient. A directly enclosed block may retain useful cancellation that this triangle bound loses. Define

\[
 a_i=\kappa\left(\eta_i+\sum_{j<i}\beta_{ij}a_j\right).
\tag{S6}
\]

Then every stage is uniquely defined and

\[
 \|k_i-\widehat k_i\|_X\le a_i.
\tag{S7}
\]

**Proof.** At the first stage `Y_1=Yhat_1=y`; hence `d_1=D^{-1}r_1`. Assume the conclusion for every earlier stage. Equation (S4) then encloses the exact `Y_i`, and convexity encloses its full segment to `Yhat_i`. Subtracting the stage equations and integrating the derivative along this segment gives

\[
 Dd_i=r_i+\sum_{j<i}h(\alpha_{ij}\mathcal J_i+\Gamma_{ij}L)d_j,
 \qquad \mathcal J_i=\int_0^1 f_y(\widehat Y_i+\theta(Y_i-\widehat Y_i))\,d\theta.
\]

Apply (S3) and the block bounds to obtain (S6). The only linear solve is through invertible `D`, so existence and uniqueness follow sequentially. Each derivative enclosure uses only radii from earlier stages. There is no circular dependency on `a_i`, and no contraction condition is needed for this explicit triangular stage structure. ∎

**Output bounds.** For a scalar output weight row,

\[
 \|\Delta y_{\rm main}\|_X\le\sum_i|b_i|a_i,
 \qquad
 \|\Delta e_{\rm emb}\|_X\le\sum_i|\widetilde b_i|a_i.
\tag{S8}
\]

The same construction supplies a dense-output bound at a declared parameter, or an interval bound over the parameter if the row coefficients are enclosed uniformly. The embedded difference in (S8) is the perturbation of the **specified embedded estimator**. It is not by definition the local truncation error of the main method.

A fixed error-weighted norm can make (S8) useful for acceptance; a state-dependent WRMS scale additionally needs the metric-variation bounds in D8 §9. A derivative enclosure over only the computed stage point is not a valid input to (S5) unless the relevant derivative is constant.

## 3. Proposition A: a computable stage adjoint with two explicit remainders

Assume `f(t_i,.)` is `C^2` on each `Q_i`. Let `H_i` bound its bilinear second derivative from `X×X` to `R`. Define

\[
 \widehat J_i=f_y(t_i,\widehat Y_i),
 \quad \widehat{\mathcal B}_{ii}=D,
 \quad \widehat{\mathcal B}_{ij}=-h(\alpha_{ij}\widehat J_i+\Gamma_{ij}L)\quad(j<i),
\tag{A1}
\]

with zeros above the diagonal. This block matrix is invertible by triangularity. Let

\[
 v_i=\sum_{j<i}\alpha_{ij}d_j,
 \quad
 \nu_i=h\{f(t_i,\widehat Y_i+v_i)-f(t_i,\widehat Y_i)-\widehat J_i v_i\}.
\]

The exact finite equation and its enclosure are

\[
 \boxed{\widehat{\mathcal B}d=r+\nu},
 \qquad
 \boxed{\|\nu_i\|_R\le\zeta_i:=\tfrac h2 H_i R_i^2.}
\tag{A2}
\]

Let `ell` be any covector on the chosen output, and let `psi` be **any computed stage covector**, not necessarily an exact solution. Define its dual residual

\[
 s=C^*\ell-\widehat{\mathcal B}^{*}\psi.
\tag{A3}
\]

Then

\[
 \boxed{\ell^* C d=\psi^*r+\psi^*\nu+s^*d},
\tag{A4}
\]

and therefore

\[
 \boxed{
 |\ell^*Cd-\psi^*r|
 \le\sum_i\bigl(\|\psi_i\|_{R^*}\zeta_i+\|s_i\|_{X^*}a_i\bigr).
 }
\tag{A5}
\]

**Proof.** Taylor's integral remainder gives (A2). From (A3), `C*ell=Bhat*psi+s`. Pair this with `d` and substitute (A2), obtaining (A4). Dual norm inequalities, (S7) and the Taylor remainder bound give (A5). ∎

This removes the practical ambiguity in treating the unknown mean Jacobian in D8 as if it were the frozen operator. The computed Jacobian at each stage gives the central signed estimate, the previously constructed tube bounds the nonlinear remainder, and the dual residual certifies an inexact adjoint solve. If `f` is affine, `nu=0`. If the dual equation is solved exactly, `s=0`. Both vanish in the affine exact-adjoint case, giving an exact signed residual-to-goal identity.

If a callback supplies an approximation `Japp_i` with

\[
 \|f_y(t_i,\widehat Y_i)-J^{\rm app}_i\|_{X\to R}\le\epsilon_{J,i},
\]

replace the Taylor bound by

\[
 \zeta_i=h\left(\epsilon_{J,i}R_i+\tfrac12H_iR_i^2\right)
\tag{A6}
\]

and form `Bhat` with `Japp_i`. This is a first-order Jacobian defect plus a second-order nonlinear remainder; a frozen `L` need not coincide with the true derivative.

When residuals are known as a joint enclosure rather than exact vectors, the central term `psi*r` is evaluated on that enclosure. A box gives a safe sum of absolute contributions; preserving shared parameterization can be sharper. Replacing a shared error with independent random errors would change the model.

### Target-operator residual conversion

Let `M,L,f,f_t` be the target quantities, and put hats on the quantities actually used. With `delta=target-used`, fixed coefficients and identical computed stage arguments,

\[
 r_i^{\rm target}=r_i^{\rm used}
 +h\,\delta f_i
 +h^2g_i\,\delta f_{t,0}
 +h\sum_{j\le i}\Gamma_{ij}\delta L\,\widehat k_j
 -\delta M\,\widehat k_i.
\tag{A7}
\]

The diagonal term arises from `D=M-h gamma L`; omitting it changes the target linear operator. These terms may be combined once into `r_target`, or retained as separately labeled injection ports inside the same formula. They must not also be added as a second copy of the same model error in the global budget.

## 4. Proposition G: nonlinear finite-trace goal identity

Choose one fixed finite sequence of maps

\[
 F_n:X_n\to X_{n+1},\quad 0\le n<N.
\]

They may represent exact ODE flow on the observed time grid, a declared exact-arithmetic numerical method on that grid, or full continuous pieces of an adaptive algorithm state. This choice is part of the contract. Let

\[
 u_{n+1}=F_n(u_n),\quad e_n=u_n-Y_n,
 \quad d_n=F_n(Y_n)-Y_{n+1}.
\tag{G1}
\]

Assume a known tube `||e_n||_n<=E_n`, convex domains containing the segments from `Y_n` to `u_n`, `F_n` of class `C^2` there, and a bound `L_n` on `D^2F_n` in the selected norms. Let `B_n=DF_n(Y_n)`, or any approximate derivative with a stated bound

\[
 \|DF_n(Y_n)-B_n\|_{n\to n+1}\le\epsilon_n.
\]

Then

\[
 e_{n+1}=B_ne_n+d_n+R_n,
 \quad
 \|R_n\|_{n+1}\le\rho_n:=\epsilon_n E_n+\tfrac12 L_nE_n^2.
\tag{G2}
\]

For a `C^2` terminal goal `J:X_N->R`, put `c=DJ(Y_N)` and bound its second derivative by `L_J`. Choose arbitrary covectors `lambda_n`, with dual residuals

\[
 s_n=B_n^*\lambda_{n+1}-\lambda_n,\qquad s_N=c-\lambda_N.
\tag{G3}
\]

These signs are local to (G3); the stage residual (A3) has its own explicitly defined sign. Let `Delta J=J(u_N)-J(Y_N)`. Then

\[
\begin{aligned}
 \Delta J={}&\lambda_0^*e_0+\sum_{n=0}^{N-1}\lambda_{n+1}^*d_n\\
 &+\sum_{n=0}^{N-1}\{\lambda_{n+1}^*R_n+s_n^*e_n\}
 +s_N^*e_N+R_J,
\end{aligned}
\tag{G4}
\]

where `|R_J|<=L_J E_N^2/2`. Consequently,

\[
\boxed{
 \left|\Delta J-\lambda_0^*e_0-\sum_n\lambda_{n+1}^*d_n\right|
 \le\sum_n\bigl(\|\lambda_{n+1}\|_{n+1,*}\rho_n+\|s_n\|_{n,*}E_n\bigr)
 +\|s_N\|_{N,*}E_N+\tfrac12 L_JE_N^2.
}
\tag{G5}
\]

**Proof.** Taylor expansion with an integral remainder gives (G2). Subtract `lambda_n*e_n` from `lambda_{n+1}*e_{n+1}` and use (G3). Sum all steps; the left side telescopes to `lambda_N*e_N-lambda_0*e_0`. Expand the terminal goal about `Y_N`, and add the terminal dual residual. This gives (G4); dual inequalities give (G5). No matrices are commuted and the spaces may have different dimensions. ∎

The exact averaged-Jacobian version is recovered by taking `B_n=integral_0^1 DF_n(Y_n+theta e_n)dtheta`, `c=integral_0^1 DJ(Y_N+theta e_N)dtheta`, and exact dual solves; all Taylor and dual remainders then vanish. This is an identity but generally not a directly computable certificate, since the exact solution appears in those averages. Formula (G5) is the finite computable alternative once the enclosing tubes and derivative bounds have independent evidence.

### Noncircular global tubes

If a valid `Gamma_n` bounds `||DF_n||` on a known forward tube and `||d_n||<=D_n`, the simple propagation

\[
 E_{n+1}=\Gamma_nE_n+D_n
\tag{G6}
\]

is sufficient by the segment mean-value bound. As in any validated propagation, the domain on which `Gamma_n` is certified must contain the propagated states; either build it forward or validate a self-consistent enclosure. A point sample of a derivative does not establish this domain condition.

Existing VigilODE full-slab and moving-metric observers provide a route to smaller physical-time propagation bounds than a product of unsigned matrix norms. Their `Hdot` and metric transition factors are part of the witness. Changing the scale between time nodes without including that transition changes `Gamma_n`. For a general singular mass matrix, a stage inverse does not supply the missing constrained-flow/DAE hypotheses; use an index/constraint-specific propagation theorem.

## 5. The exact bridge from stage ports to the final goal

For a fixed accepted step, write `Psi_n` for the target exact-stage numerical map and `Y_{n+1}` for the computed endpoint. If `F_n` is the exact ODE flow on the same interval, decompose the **single** local defect as

\[
 d_n=\underbrace{F_n(Y_n)-\Psi_n(Y_n)}_{\tau_n\text{, flow-minus-method defect}}
 +\underbrace{\Psi_n(Y_n)-Y_{n+1}}_{\eta_n\text{, implementation/model/solve defect}}.
\tag{B1}
\]

For a reference exact numerical-method trajectory choose `F_n=Psi_n`; then `tau_n=0`. The latter result certifies agreement with that method, not agreement with the differential equation.

For the main endpoint map and fixed starting state, `eta_n=C_m d_stage` plus explicit output arithmetic or readout defects. Apply (A4) to `ell=lambda_{n+1}` and `C=C_m`; this gives

\[
 \lambda_{n+1}^*\eta_n
 =\sum_i\psi_{n,i}^*r_{n,i}
 +\sum_i\psi_{n,i}^*\nu_{n,i}
 +\sum_i s_{n,i}^{\rm st,*}d_{n,i}^{\rm st}
 +\lambda_{n+1}^*\delta_{n}^{\rm out}.
\tag{B2}
\]

Substitute (B1) and (B2) into (G4). The leading signed contribution to the final goal is

\[
 \boxed{\lambda_0^*e_0+\sum_n\lambda_{n+1}^*\tau_n
       +\sum_{n,i}\psi_{n,i}^*r_{n,i}
       +\sum_n\lambda_{n+1}^*\delta_n^{\rm out}.}
\tag{B3}
\]

The bounded remainder consists of exactly the local nonlinear-stage, local dual-solve, global nonlinear/derivative, global dual-solve and terminal-goal terms displayed above. Thus the relevant goal weight for a residual port is the **composed stage adjoint** `psi_{n,i}`, not just `|b_i|`, and not just the diagonal inverse gain of its stage.

The main and embedded rows remain distinct. A stage solve budget can impose both a final-goal restriction from (B3) and an acceptance-robustness restriction from (S8) and D8's moving-WRMS bound. Dense/event rows are included only when those outputs are actually needed. There is no mathematical requirement to solve a separate global adjoint when a conservative forward norm bound already answers the chosen goal.

**Alternative continuous route.** A continuous reconstruction `U(t)` can instead be compared with the exact ODE using `r(t)=F(t,U)-Udot` plus reconstruction jumps and a continuous adjoint. That route already includes the error represented in the reconstruction's residual; it is an alternative to (B1), or a partition of the defect if the partition is proved. Adding its complete bound to separately counted copies of all stage and truncation defects would double count. The root report supplies this route and its primary-source grounding.

## 6. What differentiating a step actually requires

A finite-trace adjoint of `Psi_n` must differentiate the map it claims to represent. For fixed `t,h,M,L` and coefficients, a tangent variation `v` of starting state satisfies

\[
 D\,\delta k_i
 =hJ_i\left(v+\sum_{j<i}\alpha_{ij}\delta k_j\right)
  +hL\sum_{j<i}\Gamma_{ij}\delta k_j+h^2g_i\,D_yf_{t,0}v,
\tag{B4}
\]

and `D_yPsi_n v=v+sum_i b_i delta k_i`. If `M` or `L` depends on the varied input, the additional terms are

\[
 -\delta M\,k_i+h\sum_{j\le i}\Gamma_{ij}\delta L\,k_j.
\tag{B5}
\]

Variations of time, step size, coefficient mode or controller memory require their corresponding terms. A frozen-operator tangent is valid for the map with that operator frozen. It is not automatically the derivative of an adaptive map that reconstructs that operator from input state or cache history.

An adaptive trace therefore requires one of two precise scopes:

1. The physical time grid, method choices and operator-context inputs are fixed external data; the theorem compares trajectories on that declared schedule.
2. The maps act on the full state including `t`, `h`, controller history and semantically active cache/reject data. Every relevant guard is shown to remain on the same branch inside the compared tube, and all state variations enter the derivative or its defect bound.

Equality of accept/reject labels alone does not make two step-size sequences equal. If a guard's uncertainty interval meets its threshold, the fixed-branch derivative argument stops there; split the reachable alternatives or use a set-valued enclosure. This identifies the precise remaining comparison problem rather than converting an unresolved trace into an unconditional global claim.

## 7. Exact discriminating examples and results

### 7.1 Nonlinear stage fixture

Use `h=1/2`, `M=1`, `L=-2`, `gamma=1`, hence `D=2`; `f(y)=y^2`, starting `y=1/3`, and

\[
 \alpha=\begin{pmatrix}0&0&0\\1/2&0&0\\-1/3&2/3&0\end{pmatrix},
 \quad
 \Gamma=\begin{pmatrix}1&0&0\\1/3&1&0\\-1/4&1/5&1\end{pmatrix}.
\]

Take `khat=(1/40,1/35,1/50)`, `b=(1/6,2/3,1/6)`, and `btilde=(1/4,-1/2,1/4)`. This is an algebraic stage fixture, not a claim that this tableau has a particular integration order. All exact stages are obtained sequentially over the rationals. For the first stage `|d_1|=a_1=1/360`. The next two stage errors satisfy their forward-built bounds. Since `f''=2`, the exact nonlinear remainder is `nu_i=h v_i^2`, and the computed enclosures are `h R_i^2`.

For the main row, the exact output difference is

\[
 \Delta y_m=\frac{367103311}{4063327027200},
 \quad
 \psi^*r=\frac{6558947}{73156608000},
 \quad
 \psi^*\nu=\frac{98022917}{142216445952000}.
\]

The displayed difference equals the sum exactly. Its remainder is bounded by

\[
 \frac{8793951289}{11377315676160000}.
\]

The embedded row has its own different signed output and bounds; both are recorded in the JSON. Perturbing the exact adjoint by `(1/100,-1/70,1/80)` gives a nonzero dual residual; (A4) still holds exactly and (A5) remains valid. This distinguishes a meaningful dual certificate from an assumption that the backward solve is exact.

### 7.2 Nonlinear global fixture

Use three maps `F_0(x)=x+x^2/4`, `F_1(x)=(2x+x^2)/3`, `F_2(x)=(x+x^2)/2`. Start the reference at `u_0=1/5` and computed trajectory at `Y_0=1/4`, and impose `d=(1/100,-1/80,1/120)`. The terminal goal is `J(x)=x^2+2x`. Every recurrence, nonlinear Taylor term, exact adjoint telescope and perturbed-adjoint telescope was checked over the rationals. The full goal difference equals

\[
 -\frac{17484445815651096047609957}{309237645312000000000000000}.
\]

The first-order central term alone differs from it. This verifies in a discriminating finite example why the nonlinear remainder in (G4) is mathematically needed.

### 7.3 Embedded zero with nonzero local flow error

For `y'=t(1-t)`, `y(0)=0`, take one Heun/Euler embedded step of length `1`. Both endpoint stage samples are zero, so both method outputs and their difference are zero. The exact solution satisfies

\[
 y(1)=\int_0^1t(1-t)\,dt=1/6.
\]

Thus an embedded estimate is a separately defined output; without a suitable analytic reliability hypothesis its value cannot replace `tau_n` in (B1). This is a concrete counterexample to that substitution, not a new general impossibility theorem or a claim about VigilODE's specific RODAS5P pair.

### Run evidence

Command:

```bash
python3 /home/agent/.codex/plugins/cache/openai-curated-remote/mathbox/4.0.0/skills/computation-audit/scripts/run_experiment.py \
  --root /workspace/scratch/30a85e420d50/vigilode_frg_theory_20261130 \
  --contract /workspace/scratch/30a85e420d50/vigilode_frg_theory_20261130/work/global_defects_contract.json \
  --input work/global_defects_exact.py --output work/global_defects_run \
  --result work/global_defects_run/result.json --timeout 30 \
  --max-output-bytes 1048576 --max-memory-bytes 1073741824 \
  --max-cpu-seconds 20 --max-cores 1 --max-threads 1 \
  -- python3 work/global_defects_exact.py
```

Observed exit code `0`, runner status `completed`, result status `passed`, **22 assertions**. Python `3.12.14`, SymPy `1.14.0`, exact rational/symbolic arithmetic, no randomness. The supplied script was read against the mathematical fixture: separately constructed exact stages, computed-stage residuals and Taylor identities; separate forward and adjoint recurrences; both nonzero and zero-remainder cases. The test population is these fixtures, not an exhaustive range of solvers or tableaus. The manifest validator returned `valid evidence record (run status: completed); mathematical interpretation requires review`.

Files: `work/global_defects_exact.py`, `work/global_defects_contract.json`, `work/global_defects_run/result.json`, `work/global_defects_run/manifest.json`, and captured stdout/stderr. The general proofs are in §§2–5; the program is finite evidence supporting implementation of the displayed algebra, not a substitute for those proofs.

## 8. Project handoff consequences

The minimal candidate composition has the following explicit data flow:

| Existing / proposed interface | Mathematical obligation supplied or consumed |
|---|---|
| Current-operator residual/correction witness | `eta_i`, `kappa`, operator and metric identity; target residual (A7) |
| New stage coupling/tube composer | sequential `Q_i,R_i,a_i`, derivative/Hessian enclosures, output rows |
| Optional stage dual composer | `psi`, stage dual residual `s`, scalar goal and (A5) |
| Existing full-slab/moving-metric propagation | accepted-grid or continuous tube, physical-time amplification, metric jumps |
| Backward goal propagation | actual chosen map derivative, dual residual, endpoint covector |
| Adaptive controller interface | embedded and main error bounds, scale movement, guard margins, history inputs |
| Final observation | original units and readout, output arithmetic defect, initial-state mismatch |

The required source identity is `(operator, mass, shift, model epoch, metric, stage convention, output row, time interval)` as applicable. A witness whose identity no longer matches the current attempt must be recomputed or transported under an explicit equivalence proof. This is reuse of existing semantic fields, not a demand for an extra general policy layer.

Remaining implementation work is concrete: supply valid nonlinear derivative/Hessian bounds for a selected problem class; implement the triangular composer and exact fixture regression; decide whether a forward bound or goal dual has favorable complete cost; bind full-slab and guard witnesses to the same attempt; then evaluate at unchanged target accuracy under the project's coding/benchmark policy. That coding cycle is outside this theory-only task. No currently unresolved lemma is hidden in the statements: each theorem's claims are conditional exactly on its displayed enclosure and regularity assumptions.
