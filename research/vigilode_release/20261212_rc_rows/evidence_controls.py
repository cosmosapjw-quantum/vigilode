"""Only synthetic fixtures. No earlier evidence bytes or holdout used."""
import sys
import math
import tempfile
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "20261212_rc_repair"))
import verify_evidence as old
from test_verify_evidence import Controls, bits


def strict(plan, root, expected):
    ok = old.require
    ok(type(plan["cells"]) is dict and expected and set(plan["cells"]) == set(expected),
       "missing independent nonempty cell set")
    for side in ("before", "after"):
        arm = plan["arms"][side]
        # Validate the original immutable inputs before interpreting any fields.
        log = old.provenance(root.resolve(), arm)
        for name in ("receipt", "build_receipt"):
            ok(type(old.load((root / arm[name]).read_bytes())["exit_code"]) is int, "exit type")
        ok(type(log["rows"]) is list, "rows")
        for row in log["rows"]:
            ok(type(row["t_bits"]) is list and type(row["y_bits"]) is list and
               all(type(s) is list for s in row["y_bits"]), "trajectory type")
            if plan["mode"] == "comparison":
                for key in ("seconds", "error"):
                    x = row[key]
                    ok(type(x) in (float, int) and math.isfinite(x), "number type")
                ok(row["seconds"] > 0 and row["error"] >= 0, "range")
    old.validate(plan, root)


def main():
    def bad_state(p, r, b, log):
        seq = log["rows"][0]["y_bits"]
        seq[1] = dict.fromkeys(seq[1])

    def negative(p, root, expected):
        old.validate(p, root)
        try:
            strict(p, root, expected)
        except ValueError:
            return
        raise AssertionError("accepted malformed evidence")

    with tempfile.TemporaryDirectory() as path:
        root = Path(path)
        fixture = Controls().fixture

        def build(mutation=None):
            return fixture(root, "comparison", mutation)

        for mode in ("comparison", "state_identity"):
            strict(fixture(root, mode), root, {"c"})
        for mutation in [lambda p, r, b, log: log["rows"][0].update(seconds=True),
                         lambda p, r, b, log: r.update(exit_code=False),
                         lambda p, r, b, log: b.update(exit_code=False), bad_state]:
            negative(build(mutation), root, {"c"})
        p = build()
        p["cells"] = {}
        for arm in p["arms"].values():
            path = root / arm["log"]
            log = old.load(path.read_bytes())
            log["rows"] = []
            import json
            path.write_bytes(json.dumps(log).encode())
            arm["log_sha256"] = old.sha(path.read_bytes())
            path = root / arm["receipt"]
            receipt = old.load(path.read_bytes())
            receipt["log_sha256"] = arm["log_sha256"]
            path.write_bytes(json.dumps(receipt).encode())
            arm["receipt_sha256"] = old.sha(path.read_bytes())
        negative(p, root, {"c"})

        def wide(p, r, b, log):
            row = log["rows"][0]
            row["y_bits"][1][0] = row["y_bits"][2][0] = bits(0.5)
            row["error"] = 0.5
        strict(build(wide), root, {"c"})
        print("2 positive controls, 5 legacy acceptances rejected. Wide band admits 2:1 by design.")


if __name__ == "__main__":
    main()
