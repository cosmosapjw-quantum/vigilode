# Local benchmark handoff helper

`prepare_local_bench.py` is intended to be committed into Z1 alongside
`LOCAL_CODING_AGENT_PROMPT.md`. The published prompt contains the exact V2 reproduction commands and corrected
observer policy. The helper rejects unresolved command placeholders and requires
`Z1/FINAL_DECISION.json`. Binary identities are read from that final decision.

Example preparation after publication (replace the literal SHA and paths):

```bash
python3 research/vigilode_rdi/Z1/prepare_local_bench.py \
  --repo /home/cosmosapjw/worktrees/vigilode-rdi-20261203 \
  --source-commit FULL_PUBLISHED_Z1_COMMIT \
  --worktree /home/cosmosapjw/worktrees/vigilode-rdi-local-bench-YYYYMMDD \
  --branch research/vigilode-rdi-local-bench-YYYYMMDD \
  --prepare
```

The default is prepare only. It creates a new independent worktree and branch,
authenticates measured frozen sources and the published decision, records the
installed tool versions, and writes runtime-bound context and input under
`research/vigilode_rdi/local_benchmark/runtime/` inside the new worktree. It
does not query credentials or launch an agent.

Explicit `--launch` with the same arguments can resume only the matching
preparation made by this helper, with the original source, branch, prompt and
unchanged tracked files. An arbitrary existing directory, reused branch, prior
agent output or changed frozen source is refused. No file is overwritten by
preparation. The actual agent command has normal workspace-write permissions,
the user's existing model and approval defaults, and no bypass options.

Agent logs and output remain inside the worktree. Exit zero means the process
finished; it does not certify benchmark correctness. A prepared but unlaunched
receipt has `launched: false`, `pid: null`, and `exit_code: null`.

Focused local helper verification:

```bash
python3 -m unittest discover -s research/vigilode_rdi/Z1 \
  -p 'test_prepare_local_bench.py' -v
```

Tests use disposable real Git repositories and mocked version preflight. They
never launch Codex, contact an agent service, or modify the user's repository.
