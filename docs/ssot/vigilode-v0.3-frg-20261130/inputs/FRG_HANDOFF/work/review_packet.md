# Raw mathematical section from global_defects.md

## 1. Fixed-attempt contract

Fix one attempted step's `t,y,h,M,L` and coefficient arrays. Let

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


# Raw mathematical section from connections_and_reconstruction.md

## C1. Nonlinear observation closure and discretization are separate arrows

Let q:U→V be C1 and let f,g satisfy Dq(y)f(y)=g(q(y)), with the compared exact solutions staying in U,V. Uniqueness gives q φ_h^f=φ_h^g q. For numerical maps Ψ_h and Ψbar_h define the connection defect

χ_h(y)=q(Ψ_h(y))−Ψbar_h(q(y)).

If ||Ψ_h(y)−φ_h^f(y)||≤τ_f and ||Ψbar_h(q(y))−φ_h^g(q(y))||≤τ_g, and q has Lipschitz constant L_q on the connecting segment, then

||χ_h(y)||≤L_q τ_f+τ_g.                                         (C1)

Proof: insert q(φ_h^f(y))=φ_h^g(q(y)), then use the triangle inequality. If both local bounds are uniform O(h^(p+1)), so is χ; the constants must be uniform over any stiffness family under consideration. q need not be invertible. This theorem turns a nonlinear semantic quotient into a controlled method-comparison port.

Concrete polynomial example: y'=λy, q(y)=y², z'=2λz. The observation algebra k[y²] is invariant under the Lie derivation λy∂_y. Exact dynamics descends. Rosenbrock–Euler with the exact frozen Jacobian is backward Euler on these linear equations, and, writing a=hλ,

χ_h(y)=y²[(1−a)^(-2)−(1−2a)^(-1)]
      =−y² a²/[(1−a)²(1−2a)].                                 (C2)

For y=1, a=−1 this is −1/12. Thus finite observable algebra closure can be valid while same-tableau stepping has a nonzero O(h²) connection defect. An embedded error, residual or guard that depends on this observable must consume that defect. Exact affine stage transport is a separate positive case. McLachlan–Modin–Munthe-Kaas–Verdier, arXiv:1409.1019v2, Theorem2.4 treats affine equivariance of sequences of formal integrator maps; it does not establish arbitrary nonlinear coordinate covariance or adaptive-controller covariance.

For a C2 diffeomorphism q, the transformed vector field g(q(y))=Dq(y)f(y) has Jacobian

Dg(q(y))=Dq(y)Df(y)Dq(y)^(-1)
          +D²q(y)[f(y),Dq(y)^(-1)(·)].                         (C3)

This follows by differentiating g∘q=Dq f in a tangent direction. The Hessian term is required unless it vanishes. For q(y)=y² on y>0 and f=1, g(z)=2√z, Dg=1/y. Rosenbrock–Euler gives

q(y+h)−[y²+2hy/(1−h/y)] = −h²(y+h)/(y−h),                    (C4)

valid for y>0 and h≠y. At y=1,h=1/4 the defect is −5/48. A mere similarity transform of the source Jacobian 0 misses this term.

A dimensional reading uses x=y/Y*, z=(y/Y*)² and τ=t/t*; the displayed examples are dimensionless. In physical coordinates Dq has output/input units, χ has target-state units and hλ is dimensionless.

## C2. A dense reconstruction gives a complete residual budget

Let the reference ODE be y'=f(t,y), t∈[0,T]. Let U be a piecewise C1 reconstruction of the computed solution, with finitely many known jump times, and e=y−U. Assume f is C2 on a closed tube containing every segment [U(t),y(t)]. Define

r(t)=f(t,U(t))−U'(t), J(t)=D_y f(t,U(t)),
ν(t)=f(t,U+e)−f(t,U)−J(t)e.

Then e'=Je+r+ν and ||ν||≤(1/2)K_2(t)||e||², where K_2 bounds the Hessian as a bilinear map in the declared norms. At a reconstruction jump, j=U(t−)−U(t+), e(t+)=e(t−)+j. The physical reference y is continuous here.

For an approximate model f_used, the total residual decomposes exactly as

r=(f−f_used)(t,U) + [f_used(t,U)−U'].                         (C5)

Model switching changes the first term; it is not automatically removed by an accurate solve of f_used. A reconstruction built from inexact stages already includes their numerical effects in U'. Consequently, a full true-residual estimate must not be supplemented by the same solve-error contribution a second time. An alternative is the fixed-grid map decomposition into exact local truncation, stage/solve error and model/connection error; choose one complete representation and document it.

## C3. Computed continuous adjoint with certified remainder

Let ℓ be a fixed terminal linear observable and let ψ be any continuous piecewise C1 dual function. It need not solve its adjoint equation exactly. Put

s=−ψ'−J^Tψ,  t_d=ℓ−ψ(T),
η=ψ(0)^Te(0)+∫_0^T ψ^T r dt+Σ_j ψ(t_j)^T j_j.

Direct differentiation of ψ^Te and integration on each smooth interval give the exact identity

ℓ^Te(T)=η+∫_0^T ψ^Tν dt−∫_0^T s^Te dt+t_d^Te(T).          (C6)

Thus, given a rigorously established error tube ||e(t)||≤a(t),

|ℓ^Te(T)−η|≤||t_d||_*a(T)
 +∫_0^T [||s||_*a+(1/2)||ψ||_*K_2 a²]dt.                  (C7)

If η is evaluated with an enclosure radius ε_η, add ε_η. Initial-value uncertainty can be bounded in its first pairing instead of treated as an exact known vector. For a nonlinear terminal goal G, set ℓ=∇G(U(T)) and add (1/2)K_G a(T)². Goals integrated in time can be encoded by an accumulator state, with the associated unit/normalization specified.

The theorem retains signed cancellation in η while bounding the linearization and adjoint errors explicitly. It is conditional on the tube and on valid residual/quadrature enclosures. It is a composed certificate, not an instruction to solve a global dual for every use case. Cao–Petzold2004 §2.1 Eqs.(4)–(7) is a classical adjoint-error antecedent; our residual sign is fixed above and the displayed identity is independently derived. Ranocha–Giesselmann arXiv:2307.12677v3 §2.1 treats continuous-reconstruction residual bounds. No probability estimate from Cao–Petzold is used here.

Exact discriminator: y'=y²,y(0)=1, U(t)=1, T=1/4, ψ=1, ℓ=1. Then e=t/(1−t), r=1,J=2,ν=e²,s=−2. The true goal error is1/3, η=1/4 and ∫(e²+2e)dt=1/12. Dropping the nonlinear/dual corrections gives the wrong exact value. Independently, y'=0,U=0 before t=1/2 and U=a afterwards gives e(T)=−a solely from the jump term; the smooth residual vanishes on both subintervals.

## C4. Moving metrics and a noncircular tube

Let H(t)>0 be piecewise C1, defining ||v||_H=(v^THv)^(1/2), and suppose

(1/2)[Hdot+A^TH+HA] ≤ μ(t)H                              (C8)

for every averaged Jacobian A between U and a state in a prescribed tube. The exact error equation e'=A e+r implies

D^+||e||_H≤μ||e||_H+||r||_H.

For a boundary connection e^+=P e^-+j define θ=||P||_{H^-→H^+} and β=||j||_{H^+}. Then a scalar bound propagates by

a_{n+1}^-≤exp(∫μ)a_n^+
             +∫ exp(∫_s^{t_(n+1)}μ)ρ(s)ds,
a_{n+1}^+≤θ a_{n+1}^-+β.                                  (C9)

The tensor H includes physical reference scales; if different coordinates have different units, first scale them to a stated common dimensionless norm. μ has time^(-1), ρ has norm/time and θ is dimensionless. A change in coordinates is handled by H^-→H^+, not by silently comparing matrices in unrelated norms.

To establish the tube without assuming the conclusion, preselect a candidate radius a_bar(t) inside the callback domain. Establish (C8) and the residual enclosure for all states in that tube. If (C9), started from the actual initial enclosure, stays strictly below a_bar at every potential exit boundary, the first-exit argument proves the exact error stays in the tube. Non-strict boundary versions need an invariant-set/limit argument. Finite endpoint samples alone do not supply tube-wide bounds. This is where VigilODE's existing full-slab observer can provide one constituent when its 2×2 model and enclosure hypotheses apply.

For scalar e'=−λe and H=e^(2νt), μ=ν−λ. Omitting Hdot would yield −λ and incorrectly treat the changing norm as fixed. Across H^+=4H^− with P=I, θ=2 even though the state has not jumped.

## C5. Separate two kinds of switching

### Algorithmic switching

An accept/reject, preconditioner choice or solver-method switch is a discrete map on full algorithmic state. It is governed by the finite-trace Jacobian/guard-margin theorem. Even if two attempts choose the same guard label, continuous controller values (h and history) may differ; the chosen action word alone does not identify the numerical grid. Include t,h and relevant histories in state or condition the comparison on a common grid.

### Physical event switching

If the modeled ODE itself has an event g(t,x)=0, a reset R(t,x), pre/post fields f^−,f^+, and an isolated transversal crossing, define

d=g_t+g_x f^− ≠0,
Ξ=R_x+(f^+−R_x f^−−R_t)g_x/d.                             (C10)

The event-time perturbation is δτ=−g_x δx^−/d. Propagate to the perturbed event, apply the reset and transport back to the nominal comparison time:

δx^+=R_xδx^−+(R_xf^−+R_t−f^+)δτ=Ξδx^−.

This derives the standard saltation matrix. For a quantitative first-order error contract, assume sufficient C2 regularity, event isolation and |d|≥ν_event>0 on a neighborhood, and include the quadratic remainder. The adjoint jump is ψ^−=Ξ^Tψ^+ by pairing invariance. This is a conditional event-adapter theory; no implemented VigilODE event path is asserted by source reading.

For x'=a before x=0, x'=b after, a,b>0, no reset, x0<0 and final T after the event, x(T)=b(T+x0/a). Therefore its initial derivative is b/a, agreeing with Ξ=1+(b−a)/a. The reset derivative1 alone is insufficient. With a=b the jump becomes the identity. At grazing d=0 this differentiable crossing formula is undefined; the theorem is simply outside its domain.

Primary antecedent: Kong–Payne–Zhu–Johnson, arXiv:2306.06862v1 §III-A/B, Definition2 and the event-time derivation. v1 is the exact HTML version inspected; the source metadata also records the 2024 publication. A sampled algorithmic threshold is not automatically a physical event surface, so the two contracts are kept distinct.

## FRG interpretation used by these results

A certification region is a subset of attempt/reconstruction data on which denominator bounds, a derivative tube, metric identity and guard margins are valid. Regions may overlap. A witness restricts to any smaller region without losing validity. Two coordinate descriptions are connected by an actual map P (or nonlinear q) and an explicitly transported residual/defect. Compatible local enclosures of the same physical observable may be intersected on an overlap; an empty intersection exposes inconsistent premises, evaluation or model identity. Gluing requires overlap compatibility, not only existence of local witnesses. This is an application of the original overlapping-region/connection idea, with concrete analytic witnesses; it does not introduce a new topos or require a point-free implementation.


# Raw mathematical section from algebra_connection.md

## A. Rational localization preserves finite relation depth

Let R be a commutative Noetherian ring, A0=R[x1,...,xd], and let Sigma be a multiplicative subset not containing zero. Set

\[
 A=\Sigma^{-1}A_0.
\]

Sigma may be infinite. Assume each declared transition pullback is an R-algebra endomorphism alpha_a:A->A. This is an actual hypothesis: all denominators introduced by pullback must be units in A. For a finite list of initial observables f1,...,fp in A, define

\[
 B_H=R[\alpha_w(f_j): |w|\le H,\ 1\le j\le p],\qquad
 I_H=(b\otimes1-1\otimes b:b\in B_H)\subset S=A\otimes_R A.
\]

**Proposition A1.** There is a finite H such that I_H=I_{H+1}=I_infinity. Equality of the observables through that H determines equality of every longer observable on every commutative test algebra where the declared denominator units are respected. This does not assert that B_H=B_infinity.

**Proof.** The tensor algebra S is a localization of R[x1,...,xd,u1,...,ud], inverting the copies of Sigma in both factors. Polynomial extension and arbitrary localization preserve the Noetherian property [S1]. Thus the ascending chain I_H stabilizes. If I_H=I_{H+1}, then alpha_a tensor alpha_a sends every generator delta(b) into I_{H+1}=I_H, hence preserves I_H. Induction gives delta(alpha_w b) in I_H for all w, proving stabilization of the complete equality relation. For two A-points in a commutative R-algebra T, their tensor product map S->T kills I_H exactly when all H-observations agree; it then kills every subsequent difference. The proof is the localized form of D10-F1. ∎

Finite relation depth, finite generation of the observation algebra, finite-dimensional linear realization, preservation of guards, and norm conditioning are different conclusions. A1 supplies the first. D10-F4 already separates it from algebra generation even without denominators. A finite ideal generating set can also contain coefficients involving many denominator factors; A1 is an existence statement, not an efficient termination bound or a finite description of all enabled domains.

### A.1 What the denominator obligation means

For a finite declared trace, multiply its finitely many pulled-back denominators and work on the corresponding principal domain. For an unbounded context language, either exhibit a common invariant domain/ring or retain partial transitions with explicit enabledness. Do not pass from separate finite domains to one global admissible carrier without that construction.

The explicit rational map

\[
 F(x)=\frac{x}{1-x},\qquad F^n(x)=\frac{x}{1-nx}
\]

isolates this distinction. In characteristic zero,

\[
 A=k\bigl[x,(1-nx)^{-1}:n\ge1\bigr]
\]

admits the pullback F*:A->A, because

\[
 F^*((1-nx)^{-1})=\frac{1-x}{1-(n+1)x}.
\]

A is Noetherian. It is not a finite type k-algebra: any finite set of its rational generators uses finitely many irreducible denominator factors, and the algebra they generate cannot invert a new linear factor 1-nx. In the real carrier, the forward-denominator domain excludes all 1/n. These excluded points accumulate at 0, although every individual F^n is regular near 0. Hence there is no single open interval around 0 on which all these rational iterates are regular. Current observation x already has relation depth zero. This example separates finite relation depth and Noetherianity from uniform analytic domain. It is a rational-map example; no identification with a specific VigilODE runtime method or a physical continuation through ODE blow-up is used.

A denominator predicate `d != 0` alone also supplies no norm margin. With

\[
 B_K=\begin{pmatrix}-1&K\\0&-1\end{pmatrix},\qquad z=1,
\]

\[
 \det(I-B_K)=4,\qquad
 (I-B_K)^{-1}=\begin{pmatrix}1/2&K/4\\0&1/2\end{pmatrix}.
\]

The inverse infinity norm is 1/2+|K|/4. A uniform determinant value is compatible with arbitrarily large nonnormal inverse gain as K varies. A valid stage error bound therefore retains the operator/norm witness from D8, rather than only algebraic invertibility.

### A.2 Guards live in the declared observation contract

For a real state, the map q(x)=x^2 has a trivial finite relation horizon under identity dynamics. The guard x>0 is not constant on its fibers: x=1 and x=-1 agree in q and choose different branches. Guard preservation follows if the guard’s actual decision quantity factors through q, or if its truth value is explicitly retained with a compatible transition. It does not follow from equality of an unrelated finite generating set.

Rational quantities, absolute values, WRMS square roots, clipping, and sign branches can be represented piecewise, but their common ordered-domain assumptions must be stated. A Zariski equality ideal by itself does not encode the ordered branch policy.

## B. One finite observable closure for a continuum of shifts

### B.1 Explicit rational reduction from an annihilating polynomial

Let V=R^d, let B be an R-linear endomorphism, and let

\[
 m_B(\lambda)=\lambda^m+a_1\lambda^{m-1}+\cdots+a_m,
 \qquad m_B(B)=0.
\]

Cayley–Hamilton supplies such a monic polynomial; a verified lower-degree annihilator can be used instead [S2]. Write a0=1 and define

\[
 d_B(z)=\sum_{j=0}^{m}a_jz^j,
\qquad
 P_B(z)=\sum_{r=0}^{m-1}z^r\sum_{j=0}^{r}a_jB^{r-j}.
\]

Direct cancellation, with the final coefficient equal to minus the annihilating polynomial, gives

\[
 (I-zB)P_B(z)=P_B(z)(I-zB)=d_B(z)I. \tag{B1}
\]

Thus whenever d_B(z) is a unit,

\[
 (I-zB)^{-1}=d_B(z)^{-1}P_B(z). \tag{B2}
\]

The parameter z is central. For an invertible mass matrix, B=M^{-1}L and z=h gamma; (M-zL)^{-1}=(I-zB)^{-1}M^{-1}. Each term z^r B^r is dimensionless, and the coefficient a_j carries the appropriate inverse-time power when B does.

**Proposition B1 (all-shift row closure).** Fix finitely many B_a in End_R(V), initial rows C, and the row module

\[
 \mathcal O_H=\sum_{|w|\le H}\operatorname{row}_R(CB_w)\subset V^*.
\]

For Noetherian R, some finite H stabilizes this module. Its scalar extension to any ring where the required d_{B_a}(z) are units is invariant under every resolvent (I-zB_a)^{-1}, every finite product of those resolvents, and every linear combination of such products. Hence a single verified closure handles arbitrary externally supplied admissible shifts without sampling h or treating each value as a new transition generator.

**Proof.** V* is Noetherian, so the increasing modules stabilize; one-step equality implies invariance under each B_a. Formula B2 is a polynomial in B_a with central coefficients in the localized coefficient ring. Therefore it preserves the extended row module. Products and linear combinations preserve it as well. ∎

When R is a field and C has rank r>0, H<=d-r: each pre-stabilization step strictly raises dimension, and dimension is at most d. This dimension bound is a field statement. Over k[[epsilon]], torsion can delay module stabilization after fraction-field rank has stopped, exactly as in D10-F2/T2; a field rank test is insufficient.

### B.2 Exact quotient and a converse over a field

Let k be a field. Put Z=intersection_w ker(CB_w), and let Q:V->V/Z be the quotient. There are induced operators bar B_a and an output bar C with

\[
 QB_a=\bar B_aQ,\qquad C=\bar C Q.
\]

If I-zB_a is invertible, its restriction to invariant Z and its induced quotient map are invertible by finite-dimensional block triangularity. Therefore

\[
 Q(I-zB_a)^{-1}=(I-z\bar B_a)^{-1}Q. \tag{B3}
\]

This preserves every declared linear output after any externally selected mode/shift word. For each a, suppose at least one nonzero admissible z_a is included and arbitrary words in these selected resolvents are allowed. Then the largest invariant subspace inside ker C is the same for the B_a family and for those resolvents. Indeed, invariance under B_a gives resolvent invariance by B2; conversely a finite-dimensional Z invariant under the invertible resolvent T_a has T_a Z=Z, hence T_a^{-1}Z=Z and B_a=(I-T_a^{-1})/z_a preserves Z. This equality concerns the stated unrestricted word language. A constrained controller language can have a larger unobservable subspace and needs its own reachable-context analysis.

**Constructive example.** On k^3, take

\[
 B_1=\begin{pmatrix}-1&1&0\\0&-2&0\\0&0&-3\end{pmatrix},\quad
 B_2=\begin{pmatrix}-1&0&0\\1&-1&0\\0&0&-4\end{pmatrix},\quad C=(1,0,0).
\]

The matrices do not commute. C and CB1 span the first two coordinate rows, which are invariant under both. Q(x1,x2,x3)=(x1,x2), with the upper-left 2-by-2 blocks as bar B_a, therefore preserves every output C after every product of admissible shifted resolvents. The third coordinate is removed once for the entire h-family. This is a precise linear candidate, not a claim that the current nonlinear solver has this particular quotient.

If there are inputs or stage residual ports G_j, the reduced model must also specify bar G_j=QG_j; a transformation of the port coordinates has to be included explicitly. Nominal state observability does not authorize merging independently injected residual ports, as D8 §4 already demonstrates. Main, embedded, dense-output, and guard decision quantities belong in the declared output list when they are to be preserved.

### B.3 When adaptive h can be included

If z=z(x) depends on state, B1 does not make x->(I-z(x)B)^{-1}x a linear transition. A positive sufficient condition still exists: if z=bar z composed with Q and B descends as above, then B3 at the shared z gives the exact nonlinear factorization

\[
 Q(I-z(x)B)^{-1}x=(I-\bar z(Qx)\bar B)^{-1}Qx.
\]

The same applies to a mode chosen from quantities that factor through Q. If the step size depends on discarded controller history, no such inference is available. For y'=-y with the rational step y+=y/(1+h), two full states with y=1 and h=1 or h=2 have the same physical projection and outputs 1/2 or 1/3 at the next accepted attempt. Even retaining current h may be insufficient: a PI update includes previous accepted error. Equal current y,h,error with distinct previous errors can generate different next h. Frozen Jacobian/cache state can likewise affect the next computed map, and a rejected attempt may update those variables while leaving physical time unchanged.

Use the full-state contract of D8 §9: on all reachable states xi, outputs, enabledness, deterministic priority/tie policy, and transitions must factor through q. A transition includes accept/reject, cache restore/update, controller memory and mode change. Induction then preserves the declared trace and outputs. Store only variables that actually affect future declared outputs/costs/guards; “full state” is a dependency requirement, not a demand to retain unrelated data.

## C. A typed mass-pencil connection with residuals

The mass-form extension needs two maps. Let V and E be source state and equation spaces; let bar V and bar E be the target spaces. Let

\[
 M,L:V\longrightarrow E,\quad
 \bar M,\bar L:\bar V\longrightarrow\bar E,\quad
 P:V\longrightarrow\bar V,\quad R:E\longrightarrow\bar E.
\]

Here R denotes the equation-space map, not the coefficient ring of earlier sections. To avoid this collision in a merged report, rename it T or U. Set z=h gamma,

\[
 D=M-zL,\quad\bar D=\bar M-z\bar L,
\]

and assume D and bar D are invertible between their respective spaces. M itself may be singular. Define

\[
 E_M=RM-\bar MP,\quad E_L=RL-\bar LP,\quad
 E_D=RD-\bar DP=E_M-zE_L.
\]

**Proposition C1.** The exact connection defect is

\[
 \boxed{PD^{-1}-\bar D^{-1}R=-\bar D^{-1}E_DD^{-1}.} \tag{C1}
\]

**Proof.** Multiply the claimed difference on the left by bar D and on the right by D. The result is bar D P-RD=-E_D. Since both pencils are invertible, multiplication back gives C1. No commutation between M,L,P,R is used. ∎

In the special case M=bar M=I and R=P, E_D=-zE_L and C1 becomes the D8 identity with its positive z sign. C1 adds the separate equation map and mass defect required by genuine mass-form representations. A common special case is a change of state coordinates P and independent equation preconditioning R, with bar M=RMP^{-1}, bar L=RLP^{-1}. Then both defects vanish. This construction preserves the equation represented by the pencil and exposes exactly what fails for an approximate transform.

For chosen state/equation norms,

\[
 \|PD^{-1}-\bar D^{-1}R\|
 \le \|\bar D^{-1}\|\bigl(\|E_M\|+|z|\|E_L\|\bigr)\|D^{-1}\|.
\]

A direct applied-forcing bound using E_D D^{-1}b is often sharper than this product of worst-case norms.

### C.1 An identity available from computed vectors

Let computed stage vectors uhat and bar uhat have true residuals

\[
 \rho=b-D\widehat u,\qquad
 \bar\rho=\bar b-\bar D\widehat{\bar u}.
\]

Then

\[
 \boxed{P\widehat u-\widehat{\bar u}
 =\bar D^{-1}\bigl[
 Rb-\bar b-E_D\widehat u-R\rho+\bar\rho
 \bigr].} \tag{C2}
\]

**Proof.** Multiplication by bar D gives
bar D P uhat-bar D bar uhat = -E_D uhat+R(b-rho)-(bar b-bar rho).
This is the bracket in C2. ∎

C2 does not need the unavailable exact source stage. Its five named terms separate RHS transformation, mass/operator connection, source solve residual, target solve residual, and target inverse gain. In sequential Rosenbrock stages, b also depends on earlier computed stages; its difference is the upstream coupling term derived in D8 rather than an independent free estimate.

For physical readouts C and bar C,

\[
 C\widehat u-\bar C\widehat{\bar u}
 =(C-\bar CP)\widehat u
 +\bar C\bar D^{-1}
 [Rb-\bar b-E_D\widehat u-R\rho+\bar\rho]. \tag{C3}
\]

Signed terms should be kept together before taking a norm when shared errors can cancel. A norm bound on the transformed internal state alone is not yet the error of the original physical readout. This is the local pencil version of D10-T4’s readout contract.

### C.2 Source-to-theory use

The current source mapper must bind the following correspondences to the inspected ref; no new function is asserted to exist by this construction.

| Mathematical object | VigilODE handoff use |
|---|---|
| D=M-h gamma L | Frozen K-stage linear system; preserve actual operator/shift/model/metric identity |
| P and R | State projection/coordinate map and equation preconditioning map, separately typed |
| E_M, E_L | Direct defect actions on a vector, or certified operator-norm bounds |
| rho=b-D uhat | True residual in equation units; callback/operator approximation must be charged to the same target equation |
| bar D inverse witness | Current target shifted solve gain, transported into declared state norm |
| C, bar C | Main, embedded, dense or physical goal readout, with readout defect retained |
| B-word row closure | Finite linear semantic reduction covering the declared frozen family and all admissible shifts |
| denominator and guard domain | Explicit enabledness/pole domain; separate real norm margin |

## D. Formal precision after rational extension

For R=k[[epsilon]], assume B_a and C have R entries and every used denominator d_{B_a}(z) is a unit of R (nonzero reduction modulo epsilon). Formula B2 stays in End_R(V), so its reduction commutes with every R_n=R/(epsilon^n). The finite B-word row closure and D10-T2’s Tor/Smith comparison remain available, with the same observation map K and its actual torsion data. No new unbounded list of h-samples is needed to define the structural closure.

If d(z) has positive epsilon valuation, its inverse is not an R-endomorphism. It may live only over k((epsilon)) and lower valuation. This changes the precision contract and cannot be treated as a unit localization preserving the original R_n states. For the scalar D=epsilon, an exact solve u=b/epsilon loses one epsilon-adic order; the formal algebra must record that loss explicitly. A floating resolvent norm and the formal valuation are separate estimates; neither is inferred from the other.

The rational-localization theorem A1 may still hold in a larger ring, but this does not preserve the old reduction tower automatically. Likewise finite generation of an observation algebra does not imply bounded precision overhead: D10-F5’s R[epsilon x] inside R[x] already has unbounded torsion exponents among its powers. In VigilODE, the useful finite precision route is the declared finite module of linear quantities plus verified operator/shift hypotheses, not an unrestricted polynomial algebra promise.

## E. Scientific disposition and evidence

Adopt A1 as a relation-level extension with a common pullback domain. Adopt B1–B3 for fixed finite operator families, central admissible shifts, and matching output/residual/guard contracts. Adopt C1–C3 as exact mass-pencil identities with separately typed state and equation maps, valid even for singular M when D is invertible. Reuse D8’s full-state factor theorem and stage dependency propagation. The scalar domain, guard and inverse-gain examples identify missing hypotheses in concrete candidate reductions; they are not new strong no-go results.

New beyond D8: localization-level relation closure, all-shift finite closure with explicit polynomial formula and its adaptive qualification, and the mass/equation-space connection decomposition. Reused from D8/D10: abstract guarded factorization, identity-mass resolvent commutator, residual triangular propagation, readout correction, finite-free precision comparison.

Remaining project obligations are specific: identify an actual frozen operator family with useful proper row closure; give current denominator/inverse-gain witnesses; state all retained outputs/guards/ports; instantiate P,R and their defects; evaluate whether bound construction costs less than the work it saves. The last item is not measured in this theory cycle.

### Primary source checks

[S1] The Stacks Project, Lemma 10.31.1 (tag 00FN), polynomial finite type extensions and arbitrary localization preserve Noetherianity. Opened full HTML 2026-11-30: https://stacks.math.columbia.edu/tag/00FN . Used only for the two ambient rings in A1; finite observation-algebra generation is not inferred.

[S2] The Stacks Project, Section 10.16, Lemma 10.16.1 (tag 05G6), Cayley–Hamilton over commutative rings. Opened full HTML 2026-11-30: https://stacks.math.columbia.edu/tag/05G6 . Formula B1 and the quotient/connection deductions above are derived explicitly from an annihilator, rather than attributed verbatim to that source.

General finite-dimensional observability and behavioral quotients are already cited in D8/D10; this note makes no fresh novelty comparison beyond the two exact algebraic ingredients. Exact example output is in `algebra_connection_checks.json`, generated by the accompanying script; finite checks supplement the displayed general proofs.
