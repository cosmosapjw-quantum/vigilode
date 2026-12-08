# `AF-1` Facade Callback Contract Scan

Scanned crates:
- `benchmarks/adversarial_r2/rust_runner`
- `benchmarks/referee_20261207/runner`

Contract (`crates/vigilode/src/fd.rs:100-135`, `crates/vigilode/src/error.rs:5-30`, unchanged): returning `Ok(())` with any non-finite component is treated by the facade as a terminal `NonFiniteCallback` violation; retryable non-finite trial states must return `Err(CallbackError::Recoverable(...))`.

| `file:line` | Function / Closure | Checks finiteness? | Can produce non-finite? | Committed record has failure signature? |
|---|---|---|---|---|
| `benchmarks/adversarial_r2/rust_runner/src/bin/rl_n16_stage_eval.rs:235-236` | `to_facade_mf` (RHS + JVP) | No | Yes (`cusp1d`) | **Yes (`RL-N16` `RL_N2_REG` `cusp1d`) — fixed in `rl_n16_stage_eval_r2.rs`** |
| `benchmarks/adversarial_r2/rust_runner/src/bin/rl_n16_stage_eval.rs:243-256` | `to_facade_dense_twin` (RHS + dense Jac) | No | Yes | No (fixed in `rl_n16_stage_eval_r2.rs` per `AF-1`) |
| `benchmarks/adversarial_r2/rust_runner/src/builders.rs:29-36,55-69,81-96,107-125,134-149` | `build_vigilode_{dense,fd,banded,sparse,jvp}` | No | Yes (nonlinear models) | No |
| `benchmarks/adversarial_r2/rust_runner/src/lib.rs:529-538` | unit test linear oscillator | No | No | No |
| `benchmarks/adversarial_r2/rust_runner/src/bin/rl_n3_eval.rs:123-168` | `verify_orders` (PR + 2D stiff) | No | Yes | No |
| `benchmarks/adversarial_r2/rust_runner/src/bin/rl_n6_eval.rs:14-44` | `e4_problem`, `e5_problem` | No | No | No |
| `benchmarks/adversarial_r2/rust_runner/src/bin/rl_n7_eval.rs:74-78` | harmonic order-8 check | No | No | No |
| `benchmarks/adversarial_r2/rust_runner/src/bin/rl_n11_mass_gate.rs:177-179,286-289,386-389,507-510,589-592,776-785,898,916,964-985,1047-1060` | `CM1-CM6`, Robertson, Brusselator, refusal parity | No | Yes (nonlinear cases) | No |
| `benchmarks/referee_20261207/runner/src/bin/cusp1d_audit.rs:78-87` | `cusp1d_400` audit probe | RHS conditional (`recoverable` arg); JVP No | Yes | Intentional reproducer |
| `benchmarks/referee_20261207/runner/src/bin/vr1b_lineage_probe.rs:178-200` | `matrix_free_problem`, `dense_twin_problem` | No | Yes | No |
| `benchmarks/referee_20261207/runner/src/main.rs:70-163` | `base`, `problem_{dense,jvp,sparse,c12_hoisted}` | No | Yes (nonlinear cases) | No |

**Conclusion**: Consistent with audit check `AC-12`, only `RL-N16`'s `RL_N2_REG` `cusp1d(400)` record carries the facade `NonFiniteCallback` failure signature. No other committed binary needs rerunning.
