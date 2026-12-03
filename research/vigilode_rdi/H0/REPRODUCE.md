# H0 reproduction
Source base 5841f4ad208c7a8ab9eba067b65a1e969b60f56b; H0 adds only
rdi_h0_pilot to existing example, no solver source change. Use isolated target:
    export CARGO_TARGET_DIR=/home/cosmosapjw/.cargo-targets/vigilode-rdi-h0-20261203
    VENDOR=/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor
    bash tools/cargo-offline.sh --vendor-dir "$VENDOR" build --frozen --profile measurement -j4 -p vigilode --example imex_frg_unified_suite
    taskset -c 0 env RAYON_NUM_THREADS=1 OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 "$CARGO_TARGET_DIR/measurement/examples/imex_frg_unified_suite" --suite rdi_h0_pilot --out /tmp/rdi-h0-reproduction.json
Do not overwrite archived raw evidence. In separate checkout replace only its
reproduction PILOT_RAW.json; run analyze.py with SciPy 1.17.0/NumPy 2.4.2 and
one BLAS thread. Compare states and error, not timing byte identity.
    PYTHONDONTWRITEBYTECODE=1 python3 research/vigilode_rdi/H0/test_h0.py -v
    python3 tools/vigilode_rdi.py validate --check-sources
