#!/usr/bin/env bash
set -euo pipefail
export PYTHONDONTWRITEBYTECODE=1
exec python3 /home/cosmosapjw/worktrees/vigilode-rdi-local-bench-20261203/research/vigilode_rdi/Z1/prepare_local_bench.py \
  --repo /home/cosmosapjw/worktrees/vigilode-rdi-20261203 \
  --source-commit 71f474088370cec3e75c4262ae48e2b3e6dab5c8 \
  --worktree /home/cosmosapjw/worktrees/vigilode-rdi-local-bench-20261203 \
  --branch research/vigilode-rdi-local-bench-20261203 \
  --cpu 0 --launch
