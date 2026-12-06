#!/usr/bin/env python3
"""Generate engineering/CLIPPY_REPAIR_SUMMARY.json from git diff and verified Clippy logs."""
from __future__ import annotations

import json
import pathlib
import re
import subprocess

WT = pathlib.Path("/home/cosmosapjw/worktrees/vigilode-release-blockers-20261206")
INVENTORY = WT / "research/vigilode_release/20261206_frg/engineering/CLIPPY_ALL_TARGET_INVENTORY.json"
OUT_DIR = WT / "research/vigilode_release/20261206_blockers/engineering"
OUT_JSON = OUT_DIR / "CLIPPY_REPAIR_SUMMARY.json"


def git_out(*args: str) -> str:
    return subprocess.check_output(["git", "-C", str(WT), *args], text=True)


def main() -> None:
    inv = json.loads(INVENTORY.read_text())
    baseline_commit = "341a1239222d17721e319c39c9abda23196a4f6d"
    diff_files = [
        line.strip()
        for line in git_out("diff", "--name-only", baseline_commit, "--", "crates/").splitlines()
        if line.strip()
    ]
    untracked_crates = [
        line.strip()
        for line in git_out(
            "ls-files", "--others", "--exclude-standard", "--", "crates/"
        ).splitlines()
        if line.strip()
    ]

    added_allow_lines: list[dict[str, object]] = []
    added_expect_lines: list[dict[str, object]] = []
    bench_touched: list[str] = []

    for rel in diff_files:
        if rel.startswith("crates/vigilode-bench/"):
            bench_touched.append(rel)
        patch = git_out("diff", "-U0", baseline_commit, "--", rel)
        for line in patch.splitlines():
            if line.startswith("+") and not line.startswith("+++"):
                content = line[1:]
                if re.search(r"#!?\[allow\(", content):
                    added_allow_lines.append({"file": rel, "line": content.strip()})
                if re.search(r"#!?\[expect\(", content):
                    added_expect_lines.append({"file": rel, "line": content.strip()})

    # Check peers.rs decimal literal identity against baseline commit (including trailing-dot like `10.`)
    peers_rel = "crates/vigilode/examples/imex_adversarial_bench/peers.rs"
    old_peers = git_out("show", f"{baseline_commit}:{peers_rel}")
    new_peers = (WT / peers_rel).read_text()
    float_re = re.compile(r"\b\d+\.(?!\.)(?:\d+(?:[eE][+-]?\d+)?)?")
    old_floats = float_re.findall(old_peers)
    new_floats = float_re.findall(new_peers)

    receipt_fmt_verified = json.loads(
        (OUT_DIR / "logs/ALL_TARGETS_CLIPPY_FMT_VERIFIED.receipt.json").read_text()
    )
    receipt_peers_test = json.loads(
        (OUT_DIR / "logs/TEST_IMEX_PEERS.receipt.json").read_text()
    )
    receipt_dense_test = json.loads(
        (OUT_DIR / "logs/TEST_DENSE_CACHE_AND_PROBE_PARITY.receipt.json").read_text()
    )

    summary = {
        "schema": "vigilode.clippy-repair-summary.v1",
        "unit": "VIGILODE-REL-BLOCKERS-20261206",
        "baseline_commit": baseline_commit,
        "baseline_inventory_summary": {
            "unique_file_line_lint_diagnostics": inv.get("unique_file_line_lint_diagnostics", 323),
            "printed_diagnostics": inv.get("printed_diagnostics", 389),
            "files_with_diagnostics": len(
                inv.get(
                    "file_unique_file_line_lint",
                    inv.get("file_occurrences", {}),
                )
            ),
        },
        "authoritative_gate_command": [
            "cargo",
            "clippy",
            "-p",
            "vigilode",
            "-p",
            "rodas5p-core",
            "--all-targets",
            "--locked",
            "--no-deps",
            "--",
            "-D",
            "warnings",
        ],
        "authoritative_gate_exit_code": receipt_fmt_verified["exit_code"],
        "authoritative_gate_timed_out": receipt_fmt_verified["timed_out"],
        "authoritative_gate_wall_seconds": receipt_fmt_verified["wall_seconds"],
        "all_targets_clippy_status": "PASS"
        if receipt_fmt_verified["exit_code"] == 0 and not receipt_fmt_verified["timed_out"]
        else "FAIL",
        "crate_files_modified": sorted(diff_files),
        "crate_files_modified_count": len(diff_files),
        "crate_files_added": sorted(untracked_crates),
        "vigilode_bench_touched": bench_touched,
        "vigilode_bench_byte_identical": len(bench_touched) == 0,
        "added_allow_attributes": added_allow_lines,
        "added_allow_count": len(added_allow_lines),
        "added_expect_attributes_count": len(added_expect_lines),
        "peers_rs_float_literals_old_count": len(old_floats),
        "peers_rs_float_literals_new_count": len(new_floats),
        "peers_rs_float_literals_token_identical": old_floats == new_floats,
        "imex_adversarial_peer_contracts_exit_code": receipt_peers_test["exit_code"],
        "dense_cache_and_phase_probe_parity_exit_code": receipt_dense_test["exit_code"],
    }
    OUT_JSON.write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps(
        {
            "all_targets_clippy_status": summary["all_targets_clippy_status"],
            "crate_files_modified_count": summary["crate_files_modified_count"],
            "vigilode_bench_byte_identical": summary["vigilode_bench_byte_identical"],
            "added_allow_count": summary["added_allow_count"],
            "peers_rs_float_literals_token_identical": summary["peers_rs_float_literals_token_identical"],
        },
        indent=2,
    ))


if __name__ == "__main__":
    main()
