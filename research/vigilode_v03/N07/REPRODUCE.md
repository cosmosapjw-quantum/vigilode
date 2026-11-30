# Reproduce
Use final published commit; do not overwrite recorded evidence.
python3 research/vigilode_v03/N07/closure_exact.py /tmp/vigilode-n07-exact.json
python3 research/vigilode_v03/N07/run_observation.py reproduce_new
Runner uses preserved offline vendor and external Cargo target. Equivalent: cargo test --locked -p rodas5p-integrators --profile measurement --test frg_observation_closure --test frontier_polynomial_provider --test conditioned_polynomial_contracts -- --test-threads=1 --nocapture.
python3 tools/validate_vigilode_v03_plan.py (structure only).
Original exact input and runtime represented relation are separate checks. Incremental backup requires N06 final base.
