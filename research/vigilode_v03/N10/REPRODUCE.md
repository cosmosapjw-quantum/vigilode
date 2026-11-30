# Reproduce N10
Use the final published commit. Preserve recorded outputs.
- python3 research/vigilode_v03/N10/adapter_exact.py /tmp/vigilode-n10-exact.json
- python3 research/vigilode_v03/N10/run_adapters_final.py reproduce_new
- python3 research/vigilode_v03/N10/check_runtime.py research/vigilode_v03/N10/reproduce_new/frg_adapter_examples.stdout /tmp/vigilode-n10-runtime.json
Offline vendor and external Cargo target are recorded in final01/EXECUTION.json. The original focused red/green command is in red01/EXECUTION.json and green01/EXECUTION.json; the scaffold and initial test/source snapshots are stored as .rs.txt, not executable production modules. Reconstruct red/green only in a separate isolated worktree if needed. Structural validation: python3 tools/validate_vigilode_v03_plan.py. Incremental backup requires N09 final base.
