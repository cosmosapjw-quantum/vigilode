# H2 | Integrated adaptive additive Richardson graph

Exact three-branch join; see PLAN.json, actual T2/P2/K2 ports and H1. All
three promotion ports are unavailable; T2 A-stability/PR failure, P2
raw increment feedthrough with no tolerance economy, K2 kernel nonpromotion.
Retain original stage tolerance and declared split. No use of failed
tableau, relaxed residual, or new K2 kernel; K1 transport only independent
existing control. No production/default/release mutation.

R2/C1-C2. FrgCompositeWorkspace evaluates its two-JVP heuristic then
selects native FSAL DOPRI5 or RODAS5P Current-W v2; on repeated explicit
rejection it switches from committed prefix. Not a mixed stage map.
H1 DOPRI5 explicit, raw Rosenbrock U=Gamma K, and ARK shared stage
algebra distinct. ARK548 peer adaptive uses native Hermite output;
ARK43 cubic extension; sparse RODAS full RHS, analytic JVP and partial_t.
Controls preserve exact f and output times, different permissions
reported separately. H2 opts into fixed-L identity mass; no generic
ROS-W, nonlinear implicit part, hidden assembly or time-dependent L.
Nonautonomous F evaluated at actual substep abscissae, not frozen clock.

R3-R5: Let M_h(t,y) denote ARK43 high additive map with fixed L, smooth F.
Define C=M_h(t,y), m=M_(h/2)(t,y), S=M_(h/2)(t+h/2,m).
Common derivative pair (F(t,y), L y) evaluated once and used in both
branches, scaled separately. All other stage arguments evaluated
independently. Graph 17 distinct state nodes: initial common node,
5 coarse stages, 5 half1 stages, midpoint node, 5 half2 stages. 15 shifted
solves, critical shifted depth 10 (coarse may parallelize with half path,
actual execution serialized). Same two shifts; sparse native caches
half shift for two consecutive half substeps. Graph not a solver selector.
For exact arithmetic and base classical order4, augmented autonomous
clock and smooth local error expansion M_h = Phi_h + h^5 e(t,y)+O(h^6).
Composition S = Phi_h + h^5 e/16 + O(h^6) by smooth transport of the
first half error and second half defect. Thus
  high R = S + (S-C)/15 (order5 local O(h^6)),
  fine S (order4 local O(h^5)), d=(S-C)/15 = - h^5 e/16+O(h^6).
Both use d as WRMS local estimator, controller power 1/5, not an
estimator of the high's own sixth-order local defect. No rigorous
LTE upper bound: cancellation at stiff scale can mask error.
Variable macro h preserves local order on a regular smooth fixed IVP
with exact arithmetic, bounded ratios not required for one-step
consistency. No blanket stiff uniform-order statement.
Base coefficients exact rational fixture vs native binary64 distinction.
For each branch stage solve D U=p (D=I-h_sub gamma L), compute actual
rho=p-D U, recover implicit increment h_sub L y+(U-p)/gamma. P2 direct
feedthrough -rho/gamma (computed minus exact at fixed rhs).
If exact substep map M has derivatives and local stage solve error
eps, coarse perturbation eps_C and two fine perturbations eps_1,eps_2
give delta S = DM_half(mid) eps_1 + eps_2 + nonlinear remainder.
For exact-minus-inexact convention, delta R=(16 delta S-delta C)/15.
Norm bound needs actual branch sensitivities, derivative bounds and
remainder; no claimed global certificate. P2 negative controller not used.
Each live residual checked at original native absolute tol
clamp(.005 rtol,1e-13,1e-6) max(||p||2,atol); failed candidate rejected.

Dense: branch cubic native D_j(theta) corrected by theta*(M_j-D_j(1))
to enforce endpoint identity (coefficient/roundoff-size difference in
exact order interpretation). Piecewise fine curve Df from half1 at 2theta
or half2 at 2theta-1, midpoint is committed to half1 *within trial only*.
Rich dense (16 Df-Dc)/15, fine Df, at endpoints exact represented start/main.
Continuous in exact arithmetic; dense local O(h^4) and global >=3 under
standard smooth bounded fixed-IVP assumptions, NOT classical fifth-order
dense. Derivative discontinuity at midpoint allowed. Test nodal and
interior errors independently. At machine precision error floor persists.

R6: pure implicit rational stability R0(z) from pinned fixture:
Rrich=(16 R0(z/2)^2-R0(z))/15. Denominator poles positive real
4,8; negative imaginary-axis gap coefficient at y^6 establishes
A-stability failure even near zero; use exact strict LHP witness in
EXACT.json. Fine R0(z/2)^2 inherits base scalar A/L stability for
ideal rational coefficients (verify imaginary-axis polynomial).
Compiled dyadics not identical ideal asymptote, H1 noted tiny nonzero
main constant and dense coefficient drift. For constant PR balance
F=-L g0, G=L y and equal exact c rows, equilibrium exact in exact
arithmetic for each branch; no uniform tracking order follows.
Counterexample both C,S strongly damp stiff pure mode, d small while
relative error may be large; d not certificate.
Shared stage0 only when identical time/state/partition and model owner.
No cross-attempt FSAL; no reuse of rejected trial derivatives. Midpoint
is not an accepted macro state. Current residual and output transaction:
commit state/time/all observations only after main/error/dense checks.
Unsupported contract explicitly returns error before work; caller may
choose unchanged native control, no hidden fallback to a different f.
Fatal callback preserves committed prefix. Typed linear/nonfinite failure
retries smaller h in adaptive, fixed step stops. No true-residual
certificate of nonlinear remainder or callback purity.

R7-R10/C3-C10: frozen two readouts, shared start graph implemented in
rdi_mixed.rs, direct controls and historical K1 control; exact NC2 and
independent nonlinear nonautonomous Radau/BDF references, fixed-step
exact tracking controls, historical H0 independent trajectory. Train only,
no new heldout descriptor evaluated. Select no general stiff-rich
promotion on exact counterexample; fine only on valid measured economy
against strongest legal control. If no mixed winner, narrower kernel
or explicit null, freeze immutable source/config for V1/V2; no tuning.
