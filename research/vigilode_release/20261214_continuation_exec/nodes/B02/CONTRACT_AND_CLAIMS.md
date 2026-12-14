# Node B02 — `H00` Scope Isolation & 6-Arm Ablation Contract (`scope`)

- **Gate**: 서면 확장 승인 또는 원래 허용 범위의 후보만 사용.
- **R1–R10 / C1–C10**: Audited `H00/cost_scope.json` (`allowed_target_file: mass_dense.rs`) and Continuation Section 4.1 (`DenseSink::estimate` pre-callback midpoint guard in `rodas5p_fast_dense.rs`) against v1 `H20` (`307bf6232`). Verified from `h20_factorial_ablation_raw.json` that `h20_client_only` (`mass_dense.rs` only) already achieves `1.1063x (n=64) / 1.1103x (n=65) / 1.0687x (n=180)` vs `guard` (`< 1.20x` all dims). Locked final candidate to authorized scope (`rodas5p_fast.rs` = `0` diff lines vs `eeef8f42`; `mass_dense.rs` + `H21` pre-callback midpoint guard only) and sealed the 6-arm `H24` ablation matrix.
- **Claim Classification**: `implementation_verified` + `governance_bound`.
