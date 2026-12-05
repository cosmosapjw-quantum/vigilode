# Frozen finite-check command

Contract: `theory/algebra_check_contract.json`. New bounded run; no production source execution.

```bash
python3 /home/agent/.codex/plugins/cache/openai-curated-remote/mathbox/4.0.0/skills/computation-audit/scripts/run_experiment.py --root /workspace/scratch/fb9305e3ec88/frg_vigilode_focus_20261206 --contract /workspace/scratch/fb9305e3ec88/frg_vigilode_focus_20261206/theory/algebra_check_contract.json --input theory/algebra_exact_checks.py --input inventory/snapshots/fixtures/rodas5p_coefficients_snapshot.json --input inventory/snapshots/crates/vigilode/src/evo_wave06.rs --output theory/algebra_exact_run --result theory/algebra_exact_run/evidence.json --timeout 45 --max-output-bytes 1048576 --max-memory-bytes 1073741824 --max-cpu-seconds 30 --max-cores 1 --max-threads 1 -- python3 theory/algebra_exact_checks.py
```

Validation command, after completion:

```bash
python3 /home/agent/.codex/plugins/cache/openai-curated-remote/mathbox/4.0.0/skills/computation-audit/scripts/validate_manifest.py /workspace/scratch/fb9305e3ec88/frg_vigilode_focus_20261206/theory/algebra_exact_run/manifest.json --root /workspace/scratch/fb9305e3ec88/frg_vigilode_focus_20261206
```
