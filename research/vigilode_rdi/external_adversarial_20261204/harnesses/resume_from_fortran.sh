#!/usr/bin/env bash
set -euo pipefail
HERE="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# All three historical entrypoint names now require an explicit bounded selection
# and a fresh output directory. No old worktree, /tmp binary, append, or resume.
exec python3 -B "$HERE/run_selected_campaign.py" "$@"
