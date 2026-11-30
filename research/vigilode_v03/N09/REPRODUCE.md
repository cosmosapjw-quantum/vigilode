# Reproduce N09
Use final published commit; preserve original logs.
- python3 research/vigilode_v03/N09/exact_reconstruction.py /tmp/vigilode-n09-exact.json
- python3 research/vigilode_v03/N09/run_reconstruction.py reproduce_new
- python3 research/vigilode_v03/N09/exact_reconstruction.py research/vigilode_v03/N09/reproduce_new/frg_reconstruction_goal.stdout /tmp/vigilode-n09-runtime.json
- python3 research/vigilode_v03/N09/run_observer_regression.py reproduce_observer_new
The runners use preserved offline vendor and external Cargo target recorded in attempt02/EXECUTION.json and observer_regression/EXECUTION.json. Core and integrator tests are separate packages. Authoritative runtime attempt02, failed compilation attempt01 preserved. Structural validation: python3 tools/validate_vigilode_v03_plan.py. Incremental backup requires N08 final base.
