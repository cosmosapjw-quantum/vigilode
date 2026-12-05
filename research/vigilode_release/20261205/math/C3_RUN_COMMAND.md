# Frozen finite C3 witness command

Python was observed as 3.12.16 before contract creation. Source coefficient copy was read from the audited remote checkout and is required to match SHA-256 `211255f6125b648c6955833c3da537d9c031ec78168b2918563c29fa88c8bce6` before computation. This is an exact rational finite perturbation calculation, not a native solve. No randomness or external dependencies.

```bash
python3 /home/agent/.codex/plugins/cache/openai-curated-remote/mathbox/4.0.0/skills/computation-audit/scripts/run_experiment.py --root /workspace/scratch/bf62c9d24eb3/release_math_review --contract /workspace/scratch/bf62c9d24eb3/release_math_review/c3_stage_sensitivity_contract.json --input c3_stage_sensitivity_witness.py --input rodas5p_coefficients_snapshot.json --output computations/c3-stage-sensitivity-001 --result computations/c3-stage-sensitivity-001/evidence.json --timeout 30 --max-output-bytes 1048576 --max-memory-bytes 268435456 --max-cpu-seconds 10 --max-cores 1 --max-threads 1 -- python3 c3_stage_sensitivity_witness.py
python3 /home/agent/.codex/plugins/cache/openai-curated-remote/mathbox/4.0.0/skills/computation-audit/scripts/validate_manifest.py /workspace/scratch/bf62c9d24eb3/release_math_review/computations/c3-stage-sensitivity-001/manifest.json --root /workspace/scratch/bf62c9d24eb3/release_math_review
```

Budget: one case, eight stages, 30-second wall cap, 10-second CPU cap, 256 MiB address-space cap, one core, one conventional library thread, 1 MiB logs. A completed status alone does not prove a universal theorem; the exact checks and non-claims in the contract control interpretation. The existing resolvent witness and its raw output remain unchanged.
