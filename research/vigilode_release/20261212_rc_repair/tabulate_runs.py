#!/usr/bin/env python3
"""Export the validated development CSVs with an arm and profile column."""
import csv
from pathlib import Path
import sys


def table(root, example, field, destination):
    records = []
    for arm in ("base", "guard", "scaling"):
        for profile in ("dev", "measurement"):
            path = root / "raw" / "live" / arm / f"{profile}-{example}" / "stdout"
            with path.open() as handle:
                for row in csv.DictReader(handle):
                    result = {"arm": arm, "profile": profile} | row
                    if field:
                        result["endpoint_error"] = row[field] if row["reached"] == "true" else ""
                    records.append(result)
    with (root / destination).open("w", newline="") as stream:
        writer = csv.DictWriter(stream, records[0], lineterminator="\n")
        writer.writeheader()
        writer.writerows(records)


if __name__ == "__main__":
    root = Path(sys.argv[1])
    table(root, "rc_repair_range", "max_abs_err", "RANGE_RESULTS.csv")
    table(root, "rc_repair_path", None, "DAE_RESULTS.csv")
