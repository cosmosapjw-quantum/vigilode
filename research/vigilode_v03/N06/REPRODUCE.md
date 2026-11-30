# Reproduce
Use the final published commit. Do not overwrite prior evidence.
python3 research/vigilode_v03/N06/exact_connection.py /tmp/vigilode-n06-exact.json
python3 research/vigilode_v03/N06/run_connection.py reproduce_new
The runner uses the preserved offline vendor and external Cargo target recorded in attempt02/EXECUTION.json; equivalent: cargo test --locked -p rodas5p-core --profile measurement --test frg_connection --test invariant_module_contracts -- --test-threads=1 --nocapture.
python3 tools/validate_vigilode_v03_plan.py (structural only).
Original rational and represented binary64 candidates kept separate. Independent Wolfram calculation stored. Incremental bundle requires N05 final base.
