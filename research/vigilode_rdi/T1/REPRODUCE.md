# T1 reproduction

Use the T1 branch and the H1 Git objects, including parent cd5b293330b238322ab49acca40497a537f6d3e7. The scripts were run with Python 3.12, SymPy 1.14.0 and mpmath 1.3.0. Measurement used rustc/cargo 1.94.1 on the AMD Ryzen 9 5900X under Ubuntu Linux, CPU 0. The pinned Cargo.lock is inherited from H1. The Rust executable embeds TABLEAU_CANDIDATES.json from the T1 research directory.

```bash
export PYTHONPATH="$PWD/tools/mathharness_vigilode" PYTHONDONTWRITEBYTECODE=1
python3 research/vigilode_rdi/T1/construct.py
export CARGO_TARGET_DIR=/home/cosmosapjw/.cargo-targets/vigilode-rdi-t1-20261203
vendor=/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor
bash tools/cargo-offline.sh --vendor-dir "$vendor" build --frozen --profile measurement -j4 -p vigilode --example rdi_t1
bash tools/cargo-offline.sh --vendor-dir "$vendor" test --frozen --profile measurement -j4 -p vigilode --example rdi_t1 -- --test-threads=1
bash research/vigilode_rdi/T1/replay.sh "$(mktemp -d)"
```

The constructor regenerates the two deterministic ports in place. The replay puts runtime traces, convergence checks, the timed samples, and harness regressions in the supplied directory. Per-process replay caps are 120 s and 8 GiB, with timing windows serialized. Compiler wall time and timings vary by host. The numerical document contains a batch wall time; disregard that field when comparing deterministic values.
