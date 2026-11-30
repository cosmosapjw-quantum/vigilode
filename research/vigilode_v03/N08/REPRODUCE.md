# Reproduction
Use the published final commit; preserve original logs.
- python3 research/vigilode_v03/N08/exact_goal.py /tmp/vigilode-n08-exact.json
- python3 research/vigilode_v03/N08/run_goal.py reproduce_new
- python3 research/vigilode_v03/N08/check_runtime.py research/vigilode_v03/N08/reproduce_new/frg_discrete_goal.stdout /tmp/vigilode-n08-runtime.json
Runner uses preserved offline vendor and external Cargo target as recorded in attempt02/EXECUTION.json. Equivalent cargo test --locked -p rodas5p-integrators --profile measurement --test frg_discrete_goal --test frg_stage_enclosure --test frg_stage_dual -- --test-threads=1 --nocapture. Structural validation: python3 tools/validate_vigilode_v03_plan.py.
The authoritative final actual runtime record is attempt02, independently checked by RUNTIME_ORACLE_RUN.json. First failing attempt retained; no source math changes after initial Rust execution, only test predicate. Incremental backup needs N07 final base.
