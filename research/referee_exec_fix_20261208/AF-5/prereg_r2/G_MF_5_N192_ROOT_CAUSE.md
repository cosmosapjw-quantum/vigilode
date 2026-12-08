# Attempt 2 `G-MF-5` Failure Root Cause (`CM4R2c_rd_dirichlet_alg_n192`, `1` req / `40` B)

## 1. Honest Attempt 2 Verdict (`VERDICT_R2.json`)

- **Frozen Commit**: `4b71c660157a1e0bbcded20d17370e0a0ec3cf6e` (`confirmatory/` absent at freeze, solver `crates/` byte-identical during execution).
- **Overall Verdict**: `FAIL` (`10/11` items `PASS`, sole failure `G-MF-5` at `n = 192`).
  - `G-MF-1` PASS (`48/48` cells, `0` mismatches)
  - `G-MF-2` PASS (`max_err_ratio = 1.0926 <= 1.25`)
  - `G-MF-3` PASS (`max_attempts_ratio = 1.0 <= 1.20`)
  - `G-MF-4` PASS (`max fast_work_ir / seq_work_ir = 1.0 <= 1.05`, median `0.9973`; diagnostic wall speedup `3.40x` median, `2.90x` 95% LCL, `5.17x` on `n <= 64`, `3.23x` on `n > 64`, `load_1m = 4.97`)
  - `G-MF-5` **FAIL**: `0` reqs / `0` B on `CM1R2(5)`, `CM2R2(30)`, `CM3R2(30)`, `CM4R2a(48)`, `CM5R2(79, dense consistent mass)`, `CM4R2b(96)`, `CM6R2(2)`; **`1` request / `40` bytes** on `CM4R2c(192)` (`accepted_steps = 12`, `steady_intervals = 9`).
  - `G-MF-6` PASS (`9/9`), `G-MF-7` PASS (`3/3`), `G-MF-8` PASS (`6/6`), `G-MF-9` PASS (`8/8` for both mutations), `G-MF-10` PASS (`5/5` script hashes), `REF-DISPUTE` PASS (`max_dispute = 9.118e-13 <= 1e-11`).
- **Holdout Status**: All 48 + 6 cells of `CM1R2..CM6R2` (`CM6R2I`) are now **SPENT** alongside `RL-N18` `CM1..CM6`.

## 2. Exact Line-Level Root Cause

1. **Main `vigilode` workspace (`Cargo.lock:317-335`)** builds `faer 0.24.4` **without** `rayon` or `spindle`, so `faer::get_global_parallelism()` is always `Par::Seq` (`0` requests / `0` bytes for every order `n`, verified in `mass_dense_alloc_contracts.rs` at `n = 65, 128, 256`).
2. **`benchmarks/adversarial_r2/rust_runner` (`Cargo.toml:74`, `Cargo.lock:330-353`)** links `diffsol = { version = "=0.16.1", features = ["faer"] }` for other benchmark binaries. Cargo feature unification activates `faer/rayon` and `spindle-0.2.6` across every binary in `vigilode-adv-r2-runner`, including `rl_n11_mass_gate` (even though `rl_n11_mass_gate.rs` never uses `diffsol`).
3. Following `CODING_AGENT_PROMPT.txt` line 130 (*"same faer algorithm, parallelism setting and parameters `LuFactorization::new` uses today"*), `FaerInPlaceLu::new` (`crates/rodas5p-integrators/src/stage_clients/mass_dense.rs:382`) stores `faer::get_global_parallelism()`. Under `faer/rayon` and `RAYON_NUM_THREADS=1`, that returns `Par::Rayon(1)` instead of `Par::Seq`.
4. In `faer-0.24.4/src/linalg/lu/partial_pivoting/factor.rs:144,218`, panel swap parallelism triggers iff `m * (ncols - n) > 128 * 128 = 16,384` (with `block_size = 64`):
   - `n = 79`: `79 * 15 = 1,185 <= 16,384` → `Par::Seq` → `0` reqs / `0` B.
   - `n = 96`: `96 * 32 = 3,072 <= 16,384` → `Par::Seq` → `0` reqs / `0` B.
   - `n = 128`: `128 * 64 = 8,192 <= 16,384` → `Par::Seq` → `0` reqs / `0` B.
   - `n = 192`: `192 * 128 = 24,576 > 16,384` (triggers for `n >= 165`) → `Par::Rayon(1)` → `spindle::with_lock(1, ...)` (`spindle-0.2.6/src/lib.rs:205-229`) heap-allocates `Worker::new(1)` + `children: Box<[AtomicArc]>` = **`1` request / `40` bytes** per factorization.

## 3. Owner Decision Needed (`OQ-7`)

Per `CODING_AGENT_PROMPT.txt` lines 130, 140 (*"stop and report the measured trade-off; do not choose"*), 160, and 165 (*"The same failure twice: stop retrying"*), solver code was left untouched and no Attempt 3 corpus was generated:

- **(a) Recommended — `Par::Seq` in `FaerInPlaceLu`** (matching `DenseLuReuseStageClient` in `dense_lu_reuse.rs:255,306,337` and `SparseLuStageClient` in `sparse_direct.rs:157,264,300`): guarantees `0` reqs / `0` B at all orders even under downstream `faer/rayon` feature unification and stays bit-identical to `LuFactorization::new` in the `vigilode` workspace and under 1-thread execution; differs from `LuFactorization::new` only if a downstream crate enables `faer/rayon` AND runs multi-threaded global `faer` (`Par::Rayon(k >= 2)`).
- **(b) Normalize `Par::Rayon(1)` → `Par::Seq`**: preserves `Par::Rayon(k >= 2)` while achieving `0/0` under `RAYON_NUM_THREADS=1`.
- **(c) Isolate gate runner crate from `diffsol`**: leaves `mass_dense.rs` untouched and tests under `vigilode`'s own `Cargo.lock` (`faer/rayon` off); downstream apps that link `faer/rayon` would still allocate `40` B per `n >= 165` factorization.
- Plus explicit approval if an Attempt 3 confirmatory gate on a fresh disjoint corpus is requested after applying the chosen option.
