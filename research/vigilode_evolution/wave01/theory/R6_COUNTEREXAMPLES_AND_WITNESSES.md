# Wave01 R6: Independent Counterexamples & Witnesses

- **W-R6-01 (`TRI_GARK5` / `equation`)**: Literal wave01 TRI_GARK5 cross-blocks theta_qr P^{qr} with 5 zero off-diagonal blocks violate GARK order-2 coupling (b^q)^T c^{q,r}=1/2 and cap pure-I order at 4 (ARK43).
  - Observed: Exact max order-2 coupling defect = 1/2; all 4 proposals (#01,#04,#07,#10) show empirical 2x2 noncommuting/nonautonomous slope 1.010-1.011; pure-I ARK43 order-5 defect = 27463/3000000
  - Implication: Refute all 4 wave01 TRI_GARK5 recipes before coding; require order-5 implicit base and full bidirectional coupled GARK-ROS equations in future waves.
- **W-R6-02 (`RESIDUAL_LIFT` / `equation`)**: Under-relaxed finite sweeps (omega in {3/4, 1/2}) preserve (1-omega)^m = 1/4 of the W=L predictor defect and fail to lift classical or stiff PR2 order.
  - Observed: #08 (m=1, omega=3/4): bivariate order 2, NL2=1.990, PR2=1.101; #11 (m=2, omega=1/2): bivariate order 2, NL2=1.991, PR2=1.103 vs #02 (m=2, omega=1): bivariate order 3, NL2=3.030, PR2=4.423.
  - Implication: Refute #08 and #11 at R8; admit only omega=1 sweeps (#02) with explicit scoped order-3/stiff-PR contract.
- **W-R6-03 (`KRYLOV_TRANSPORT` / `implementation`)**: GcrodrConfig.recycle_dim=0 is illegal and mutated L without invalidation produces nonzero residual defect in W_sigma U = U - sigma L U.
  - Observed: 4-site periodic exact rational check: unchanged L defect = [0,0,0,0]; mutated L' defect = ['1', '-1', '1', '-1']
  - Implication: Mandate explicit solve_gmres bypass for recycle_dimension=0 (seed, #06) and epoch/live-residual invalidation for positive recycle_dimension (#03).
- **W-R6-04 (`KRYLOV_TRANSPORT` / `numerical`)**: Iteration/matvec reduction alone does not guarantee net flop reduction under every-shift QR refresh.
  - Observed: On nonnormal32+diffusion64 20-shift sequence, #09 (k=8) reduces matvecs (1902 vs 2197 seed) yet increases net vector-op cost (79170n vs 72325n seed); #03 (k=2) minimizes net cost among positive-k (73121n).
  - Implication: Select #03 (k=2) over #12 (k=4) and #09 (k=8) as the single positive-recycle-dimension native candidate under implementation budget=3.
