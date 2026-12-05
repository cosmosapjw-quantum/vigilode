# Bounded exact computation command

Run from the project root. The three declared input files match the execution_artifacts list exactly. The experiment output directory must be fresh.

```sh
python /home/agent/.codex/plugins/cache/openai-curated-remote/mathbox/4.0.0/skills/computation-audit/scripts/run_experiment.py --root . --contract theory/continuous_check_contract.json --input theory/continuous_exact_checks.py --input fixtures/c2_dense_export/native_export.json --input fixtures/c2_dense_export/EXACT_RECONSTRUCTION.json --output theory/continuous_exact_run --result theory/continuous_exact_run/evidence.json --timeout 60 --max-output-bytes 1048576 --max-memory-bytes 1073741824 --max-cpu-seconds 30 --max-cores 1 --max-threads 1 -- python theory/continuous_exact_checks.py --output theory/continuous_exact_run/evidence.json
python /home/agent/.codex/plugins/cache/openai-curated-remote/mathbox/4.0.0/skills/computation-audit/scripts/validate_manifest.py theory/continuous_exact_run/manifest.json --root .
```

The script can also be rerun directly with a different output path, preserving the original evidence. Mathbox is a provenance helper; its zero exit is not a proof of the universal theorem. Native source execution occurred separately and is recorded under fixtures/c2_dense_export/.
