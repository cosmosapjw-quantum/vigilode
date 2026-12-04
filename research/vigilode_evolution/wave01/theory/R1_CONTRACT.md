# Wave01 R1: Research Contract, Domain, Units & Comparison Protocol

- **Base Commit**: `7086b2021b6092ddb77f646b797c701154ba5f00` (`lineage_anchor`: `a890b8c9f7f68765897f9856f6bcdceb74cb943e`)
- **Grammars**: `TRI_GARK5` (4 proposals), `RESIDUAL_LIFT` (4 proposals), `KRYLOV_TRANSPORT` (4 proposals) — **12 total proposals** (+5 already-discarded inactive aliases).
- **Hard Caps**: `<= 3` native implementations, wave wall `<= 7200 s`, per-native `120 s / 8 GiB / 10000 attempts`, build jobs total `<= 4`, `numerical_threads = 1`, unchanged failure retry `<= 1`.
- **Units & H1 Conventions**: `[K_i] = [U_i] = [Y]`, `[f] = [Y]/[T]`, `[L] = [J] = 1/[T]`, `[sigma] = [h gamma] = [T]`, `[h^2 gamma_i f_t] = [Y]`, `[R_i(K)] = [Y]`. Raw-`U` ↔ `K` mapping `U = S K` keeps exact vs rounded `f64` discrepancy enclosed via `raw_stage_allowance`.
- **Original G0 Unchanged**: `order >= 4.8`, same-error speedup `>= 1.15` vs protected sequential matrix-free RODAS5P, accepted ratio `<= 1.2`, critical depth `<= 8`, fallback `<= 0.1`, explicit Jacobian `= 0`, Newton `= 0`. Narrower improvements may be adopted under explicit scoped contracts; production defaults remain `owner_decision`.
