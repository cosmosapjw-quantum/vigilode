# H2 reproduction
Exact measured source b3522ac3fc9e72c213e883e52099519c9e662078; test source e506c9f135ea55e9366c81523ed6124ff717d626; executable SHA256
cb9b41e3786de2b57cee73e597e057ab270b84e9130ba244d63768c4b486818e. Use isolated checkout, existing vendor and Cargo.lock.
export CARGO_TARGET_DIR=/home/cosmosapjw/.cargo-targets/vigilode-rdi-h2-20261203
vendor=/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor
bash tools/cargo-offline.sh --vendor-dir "$vendor" build --frozen --profile measurement -j4 -p vigilode --example rdi_h2
bash tools/cargo-offline.sh --vendor-dir "$vendor" test --frozen --profile measurement -j4 -p vigilode --example rdi_h2 -- --test-threads=1
PYTHONPATH=tools/mathharness_vigilode python3 -m unittest discover -s tools/mathharness_vigilode/tests -v
Python exact.py, references.py, run.py, analyze.py, timing.py and oracle.py
in research/vigilode_rdi/H2; for oracle run executable diagnostic NC2,
NL2, PR2 saving DIAG_CASE.json. Use exact measured source for native
run; corrected oracle and test-only additions in terminal evidence.
run.py logs commands and pre/post hash; CPU0 single thread 8GiB/120s
each, campaign 360s. Compare numeric/work/status fields not timing/RSS.
FROZEN_CANDIDATE.json selects only existing K1 path for independent
V1/V2 evaluation, not the mixed Rich/Fine implementation.
