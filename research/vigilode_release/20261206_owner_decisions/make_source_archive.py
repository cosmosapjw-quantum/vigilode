#!/usr/bin/env python3
"""Build and verify the VIGILODE-OWNER-DECISIONS-20261206 source archive, including
prior release evidence and runtime fixture `research/rnext04_laguerre_admission_20261003/cases.json`."""
from __future__ import annotations

import argparse
import importlib.util
import json
import pathlib
import subprocess


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", required=True)
    parser.add_argument("--extract")
    args = parser.parse_args()

    root = pathlib.Path(__file__).resolve().parents[3]
    spec = importlib.util.spec_from_file_location(
        "source_archive", root / "tools/vigilode_release/source_archive.py"
    )
    mod = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(mod)

    extensions = (
        "research/vigilode_release/20261205_full_gate/",
        "research/vigilode_release/20261206_frg/",
        "research/vigilode_release/20261206_blockers/",
        "research/vigilode_release/20261206_owner_decisions/",
    )
    runtime = ("research/rnext04_laguerre_admission_20261003/cases.json",)
    mod.PREFIXES = mod.PREFIXES + extensions
    mod.EXACT = mod.EXACT + runtime

    head = subprocess.check_output(["git", "-C", str(root), "rev-parse", "HEAD"], text=True).strip()
    archive = pathlib.Path(args.output)
    receipt = mod.build(root, head, archive)
    verified = mod.verify(
        archive,
        archive.with_name(archive.name + ".receipt.json"),
        pathlib.Path(args.extract) if args.extract else None,
    )
    scope = {
        "schema": "vigilode.owner-decisions-source-archive-scope.v1",
        "unit": "VIGILODE-OWNER-DECISIONS-20261206",
        "source_commit": head,
        "prefix_extensions": extensions,
        "runtime_fixture_extensions": runtime,
        "reason": (
            "Preserve full-gate, FRG, release-blockers, and owner-decisions evidence "
            "(including Dual-Epoch v2 manifests and legacy g3/h2 snapshots) plus the "
            "runtime JSON fixture required by laguerre_component_export outside static "
            "Rust include closure."
        ),
        "receipt": receipt,
        "payload_verification": verified,
        "execution_verification": (
            "Separate restored-source native execution receipt required; payload verification "
            "alone is not native compilation or execution."
        ),
    }
    archive.with_name(archive.name + ".scope.json").write_text(json.dumps(scope, indent=2) + "\n")
    print(json.dumps(scope), flush=True)


if __name__ == "__main__":
    main()
