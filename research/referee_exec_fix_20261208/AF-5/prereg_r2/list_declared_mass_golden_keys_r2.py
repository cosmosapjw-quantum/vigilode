#!/usr/bin/env python3
"""Deterministically list the G-MF-6 declared mass set from default_path golden files (Attempt 2).

Produces every golden key whose problem carries a mass matrix and is solved today
(outcome == "solution", entry_point == "Rodas5p::solve"). Read-only on golden files.
"""
from __future__ import annotations

import json
import sys
from pathlib import Path


def collect_declared_mass_keys(golden_dir: Path) -> list[dict[str, str]]:
    out: list[dict[str, str]] = []
    for path in sorted(golden_dir.glob("*.json")):
        if path.name == "decision_grid.json":
            continue
        doc = json.loads(path.read_text())
        for key, entry in sorted(doc.get("cases", {}).items()):
            if not isinstance(entry, dict):
                continue
            if entry.get("outcome") != "solution":
                continue
            if entry.get("entry_point") != "Rodas5p::solve":
                continue
            key_lower = key.lower()
            if "mass" in key_lower or "dae" in key_lower:
                out.append(
                    {
                        "file": path.name,
                        "key": key,
                        "route": entry.get("capabilities", {}).get("route", ""),
                        "dense_output": str(
                            entry.get("record", {})
                            .get("stats", {})
                            .get("options", {})
                            .get("dense_output", False)
                        ).lower(),
                        "interior_error": entry.get("record", {})
                        .get("stats", {})
                        .get("options", {})
                        .get("interior_error", ""),
                    }
                )
    return out


def main() -> int:
    root = Path(__file__).resolve().parents[4]
    golden_dir = root / "crates/vigilode/tests/golden/default_path"
    keys = collect_declared_mass_keys(golden_dir)
    print(json.dumps({"count": len(keys), "declared_mass_set": keys}, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
