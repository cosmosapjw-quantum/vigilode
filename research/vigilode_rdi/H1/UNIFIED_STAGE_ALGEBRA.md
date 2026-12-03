# H1. Partitioned stage algebra for the three native controls

## R1–R3. Authority, domain and literature

VIGILODE-RDI-v1.0, coordinator e47d0b838ee455cb46db0e66f38486d0f426a38e, consumes H0 evidence 86616230b109e830034618e60ef30c572815451e. H0 locked the 34 native calibration calls, 0/6 strict pairs and 4/6 joint ceilings. Its actual 11-time reference vectors for IMEX-5/6 have empirical reference disagreements 2.535964566228801e-12 / 1.8562833322855963e-14. These fix the performance-claim boundary and motivate separating endpoint, embedded and dense. The asset map locates the native DOPRI, raw RODAS and IMEX seams and the directed interval algebra. H1 tests a one-step map on a small, exactly specified IVP. H0 trajectories remain the evidence for their own IVPs.

Let y'=Σ_q f_q(t,y), y(t_n)=y_n, on a regular finite-dimensional identity-mass IVP. Assume stages exist, their shifted operators are nonsingular, and required derivatives exist and are explicitly supplied. No boundary data enter a single ODE step. In a state component's units [K]=[y], [f]=[y]/[t], [W]=1/[t] in homogeneous coordinates; the corresponding Jacobian blocks carry the coordinate conversion factors. RK paths require RHS; a declared linear partition supplies application and shifted solve; ROS uses a current Jacobian or its action; W uses a specified approximation. Changing the supplied operator changes the numerical method.

Literature and code authority (accessed 2026-12-03):
- Sandu, Günther & Roberts, *Linearly implicit GARK schemes*, Defs. 2.1–2.2 and Eqs. 27–28 (published notation), https://doi.org/10.1016/j.apnum.2020.11.014 and https://arxiv.org/abs/2008.01612 . Defines colored evaluation and linear correction blocks and clock splitting.
- Sandu & Günther, *A generalized-structure approach to additive Runge–Kutta methods*, https://doi.org/10.1137/130943224 . General cross-partition RK blocks.
- Kennedy & Carpenter, *Additive Runge–Kutta schemes for convection–diffusion–reaction equations*, NASA report, Appendix C, https://ntrs.nasa.gov/api/citations/20010075154/downloads/20010075154.pdf . The ERK/ESDIRK pair supplies the shared-state construction. For this reproduction the repository specifies the actual rational and bit-pattern coefficients, including its dense extension.
- Dormand & Prince, *A family of embedded Runge–Kutta formulae*, https://doi.org/10.1016/0771-050X(80)90013-3 . The local DOPRI5 A/B/B_emb/C and quartic dense extension fix the control.
- Steinebach, *Construction of Rosenbrock–Wanner method Rodas5P*, Eqs. 1.2–1.3, https://doi.org/10.1007/s10543-023-00967-x . Local RODAS5P snapshot 211255f6125b648c6955833c3da537d9c031ec78168b2918563c29fa88c8bce6 is the numerical authority. Exact algebraic identities below apply to the chosen coefficients; stored binary64 evaluations incur rounding.

## R4–R5. Construct the three stage operations

In the GARK-ROS increment basis a causal node evaluates
```
X_i^q = y_n + Σ_{r,j} α_ij^{qr} K_j^r
K_i^q = h f_q(t_i^q,X_i^q) + h W_q Σ_{r,j} Γ_ij^{qr} K_j^r .
```
The nonlinear argument uses available predecessors. Collecting the diagonal self-edge gives (I−hΓ_ii^{qq}W_q)K_i^q = h f_q + hW_q Σ'Γ K. Coupled current-stage edges require a block solve or a valid within-stage ordering. They cannot be processed as lagged edges. The final state adds Σ_q(b^q)ᵀK^q. Full Jacobians per partition give ROS; replacing them by W gives the ROW stage form. Retention of order for arbitrary W requires its own order conditions. A shared-stage additive RK instead permits diagonal dependence inside its RHS argument. Keeping explicit, Rosenbrock solve and additive stage solve as distinct graph operations captures this distinction.

**DOPRI5.** One color with f=F+G, α=A_DP and Γ=0 gives K_i=h f(t+c_i h,y+Σ_{j<i}a_ij K_j). The native derivative buffers k_i require exactly one multiplication by h. Seven total nodes include the endpoint evaluation needed for the embedded defect/FSAL; the high formula uses b=A_row7. For identical evaluation points the two-color expansion with A^{qE}=A^{qI}=A_DP and the same weights factors by addition. Conversely W=0 in an arbitrary ROS tableau yields the explicit scheme with its own α,b. It selects DOPRI only with the actual DOPRI tuple.

**RODAS5P.** Let A_U,C_U be the raw strictly lower matrices, γ=0.21193756319429014, S=I/γ−C_U, Γ=S⁻¹. Use stage vectors U=ΓK. Dividing the native equation
```
(I−hγW)U_i = hγ f(t_i,y_n+Σ A_U,ij U_j) + γΣ C_U,ij U_j + h²γ g_i f_t
```
by γ and moving C_U U left gives SU = h f + h W U + h²g f_t (the action is rowwise). Hence α=A_UΓ, g=Γ1, bᵀ=b_codeᵀΓ. With nonzero γ, S is invertible by triangularity. The high-minus-low defect is the last raw stage, thus δbᵀ=e_8ᵀΓ and b_low=b−δb. Dense rows become HΓ. The ROS projection uses one color f=F+G and the full Jacobian at the step origin, independent of the decomposition. At finite precision use strictly causal parts plus the published diagonal in the native target. The existing raw_stage_allowance evaluates directed bounds on all five conversion defects.

**ARK43.** For each of six shared stages put P_i=y+Σ_{j<i}(A^E_ij K_j^E+A^I_ij K_j^I), K_i^E=hF(t_i,Y_i), K_i^I=hG(t_i,Y_i), and Y_i=P_i+a_ii^I K_i^I. The generic GARK blocks are A^{qE}=A^E, A^{qI}=A^I for either q. For G_i(Y)=L_iY+r_i and known r_i, (I−ha_ii^I L_i)Y_i=P_i+ha_ii^I r_i. Native ARK43 here uses fixed homogeneous L, stage 1 explicit, a_ii^I=1/4 for the remaining five, optional ROS defect sweep disabled. In its U=Y_i−y, R=P_i−y+hγLy convention the shifted equation is (I−hγL)U=R. Recover h L Y_i=h L y+(U−R)/γ. For residual ρ=R−(I−hγL)U the recovered increment differs from h L Y_i by −ρ/γ. The implementation stores E as a derivative and I as an increment. Output each h E + I once. Using W=J_G in another method does not supply these stage arguments or coefficients.

With G=0 one recovers this six-stage explicit ARK companion; with F=0 its ESDIRK companion. With both zero all methods preserve y. For noncommuting linear partitions preserve multiplication order: the all-stage ARK system is [I−h(A^E⊗F + A^I⊗G)]Y=1⊗y. For a scalar the stability function is 1+(z_E b_Eᵀ+z_I b_Iᵀ)(I−z_E A^E−z_I A^I)⁻¹1. ROS for scalar f=λy and frozen W=μ gives 1+z bᵀ(I−zα−hμΓ)⁻¹1. This identifies the linear exact-J limit with β=α+Γ on this test; nonlinear stages generally differ.

## R6–R7. Clock, residual, discriminating checks

Time augmentation uses t'=Σ_r τ_r with Στ_r=1. Then K_t^r=hτ_r and each time argument is t_n+hΣ_r(α^{qr}1)_i τ_r; the augmented Jacobian's time column gives h²Σ_r(Γ^{qr}1)_i τ_r ∂_t f_q. Equal row sums over source colors make these independent of the clock split. RODAS supplies c and Γ1; ARK evaluates both partitions at its declared c. The exact printed Kennedy–Carpenter rational rows approximate shared abscissae; test with an explicit tolerance. A W approximation for the time column must also be specified. H1 native admission is autonomous only. Singular shifted stages and nonidentity mass/DAEs are outside its domain.

For raw and increment residuals both taken RHS minus LHS, r_U=γ r_K in exact coordinates. Absolute budgets map by |γ|; a relative RHS budget must use the actual RHS in its own coordinates. As h→0 the stage increments vanish for bounded fields and finite resolvents. A nonlinear scalar counterexample distinguishes the two implicit operations: y'=y², y_n=1, h=0.1. Backward Euler gives (1−√0.6)/0.2≈1.127016653792583, and the frozen derivative J=2 yields 1+h/(1−2h)=1.125.

Independent exact arithmetic before native implementation: H0 F=[[-2,1],[0,-3]], G=[[0,-1],[2,0]], v=(1,2), [F,G]v=(0,−6). At h=1/10, independent partitioned rational row solves vs the monolithic 12-dimensional ARK system agree in all 12 entries, Y₂=(725/801,1438/801). High=(0.8187271440805874,1.637468351369224); low=(0.8187249666841676,1.6374619321442787). Across its six printed rows max explicit vs implicit rational row-sum difference 2.482e-26. A separate two-stage γ=1/4, C21=−2/3, A21=5/2 probe gives Γ1=(1/4,5/24) and zero exact SU−K defect even with a nonzero time derivative. The native comparison uses preselected h=1/8.

## R8–R10. Typed map and downstream contract

The research evaluator takes an autonomous regular IVP, a method tag, h and y_n, and emits stage increments in state units, separate high/low/defect results and a continuous extension. DOPRI uses its quartic Shampine weights; ARK uses θd1+θ²d2+θ³d3 against (K^E+K^I). For RODAS, with D=HΓ applied to K, the extension is (1−θ)y+θ[y_high+(1−θ)(D0+θ(D1+θ D2))]. All agree with y at θ=0 and the represented endpoint to coefficient/roundoff precision at θ=1. Unsupported operations are rejected. C1–C10 will test one evaluator, direct native control calls and an independent block oracle, using H0's noncommuting witness and zero partitions. Graph depth and shifted solve count have distinct meanings. For T1, P1 and K1 the reusable contract is this algebra plus LIMIT_MAP.json, with exact coefficient authority and tested scope. Original G0 and new-tableau order/economy remain outside H1.
