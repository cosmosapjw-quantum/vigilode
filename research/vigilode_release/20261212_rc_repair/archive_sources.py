#!/usr/bin/env python3
"""Export the published development consumer and its source, excluding gated corpora."""
from pathlib import Path
import subprocess
import sys


def archive(root, commit, destination):
    files = subprocess.check_output(["git", "ls-tree", "-rz", "--name-only", commit]).decode().split("\x00")
    packages = {"rodas5p-core", "rodas5p-krylov", "rodas5p-integrators", "rodas5p-fair-ab",
                "rodas5p-cli", "vigilode", "vigilode-coupled"}
    root_files = {"Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "README.md", "LICENSE",
                  "AGENTS.md", "RELEASE_SSOT.json", "RELEASE_SSOT.md",
                  "fixtures/rodas5p_coefficients_snapshot.json"}
    paths = []
    for name in files:
        p = Path(name)
        if name in root_files or name.startswith((".cargo/", root + "/")):
            paths.append(name)
        elif len(p.parts) >= 3 and p.parts[0] == "crates" and p.parts[1] in packages:
            if (p.parts[2] in ("Cargo.toml", "build.rs", "src", "data")
                or name == "crates/vigilode/tests/mass_range_regression.rs"
                or name.startswith("crates/vigilode/examples/rc_repair_")):
                paths.append(name)
    with Path(destination).open("xb") as target:
        subprocess.run(["git", "archive", "--format=tar", commit, "--", *paths], stdout=target, check=True)


if __name__ == "__main__":
    archive(*sys.argv[1:])
