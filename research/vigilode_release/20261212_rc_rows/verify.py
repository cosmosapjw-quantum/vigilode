"""Verify a development snapshot. Mismatches are findings, never silently relabeled."""
import csv
import gzip
import hashlib
import io
import json
import math
import sys
from collections import Counter
from pathlib import Path

root = Path(__file__).resolve().parent
sys.path.insert(0, str(root.parent / "20261212_rc_repair"))
from verify_evidence import load, require
if not __debug__:
    sys.exit("verification requires assertions")


def paired(name, ext):
    a, b = (gzip.decompress((root / "raw" / f"{name}-{p}.{ext}.gz").read_bytes())
            for p in ("debug", "measurement"))
    require(a == b, f"{name} replay profile mismatch")
    hashes[name] = hashlib.sha256(a).hexdigest()
    if ext == "csv":
        return list(csv.DictReader(io.StringIO(a.decode())))
    return [load(x) for x in a.splitlines()]


def keys():
    n3 = [64, 65, 180]
    for n in [1] + n3:
        for k in [1, 2, 3, 4, 8, 16, 32, 256, 4096]:
            yield f"Tiny({k})", n
    for n in [2] + n3:
        for p in [-100, -174, -175, -200]:
            yield f"Split({p})", n
    for n in n3:
        for case in ("Block", "Diag", "Hetero", "Time(true)", "Time(false)", "Alg"):
            yield case, n
        for p in [0, 1003, 1004, 1008, 1023]:
            yield f"Dae({p})", n


def arms(c):
    yield from ("guard", "unit", "rows")
    if c.startswith("Split"):
        yield "common"
    if c == "Dae(1023)":
        yield from ("shift19", "shift20")


def finite(x):
    return type(x) in (int, float) and math.isfinite(x)


hashes = {}
rows = paired("rows", "jsonl")
expected = {(c, n, m, a) for c, n in keys() for m in ("end", "off", "wf") for a in arms(c)}
assert len(expected) == len(rows) == 831
index = {}
counts = {a: Counter() for a in ("unit", "rows", "guard", "shift19", "shift20", "common")}
for r in rows:
    k = c, n, m, a = tuple(r[x] for x in ("case", "n", "mode", "arm"))
    assert type(n) is int and k in expected and k not in index
    index[k] = r
    if a == "common" and c in ("Split(-175)", "Split(-200)"):
        state = "refused_at_setup"
        assert len(r) == 5
    else:
        assert r["api_equal"] is True and r["driver"] == {
            "end": "rodas5p-fast-client-v1", "off": "rodas5p-fast-client-dense-v1",
            "wf": "rodas5p-fast-client-dense-wfiltered-v1"}[m]
        assert type(r["success"]) is type(r["unit_equal"]) is bool
        assert type(r["attempts"]) is int and 1 <= r["attempts"] <= 8
        h = 2.0**(-16 if c.startswith(("Tiny", "Split", "Diag", "Block")) else -18)
        assert r["target"] == h and finite(r["actual_t"]) and finite(r["v0"])
        assert (r["v1"] is None if n == 1 else finite(r["v1"]))
        cnt = r["counters"]
        assert all(type(v) is int and v >= 0 for v in cnt.values())
        assert cnt["accepted_steps"] + cnt["rejected_steps"] == r["attempts"]
        e, p, w = (r[name] for name in ("end", "peak", "constraint"))
        if r["success"]:
            assert r["actual_t"] == h and r["stop"] == "None"
            assert r["grid"] == (1 if m == "end" else 129)
            assert all(map(finite, (e, p, w))) and 0 <= e <= p and w >= 0
            state = ("wrong_endpoint" if e > 1e-12 else
                     "wrong_dense" if max(p, w) > 1e-12 else "accurate")
        else:
            assert 0 <= r["actual_t"] < h and r["grid"] == 0 and (
                "AttemptBudget" in r["stop"] or (a == "common" and c == "Split(-174)"
                                                and "FatalCallback" in r["stop"]))
            assert e is p is w is None
            state = "stopped"
        if a in ("unit", "rows", "shift20"):
            assert state == "accurate"
            assert r["unit_equal"] == (a != "rows" or c != "Tiny(3)")
        if a == "shift19":
            assert state == "stopped"
        if a == "guard":
            tiny = c in ("Tiny(2)", "Tiny(4)", "Tiny(4096)") and n <= 64
            split = c in ("Split(-175)", "Split(-200)") and m != "wf"
            assert (state == "wrong_endpoint") == (tiny or split)
    assert r["state"] == state
    counts[a][state] += 1

assert counts["guard"] == {"accurate": 51, "stopped": 170, "wrong_endpoint": 34}
pilot = paired("tiny", "csv")
assert len(pilot) == len({(r["n"], r["units"], r["mode"]) for r in pilot}) == 108
for r in pilot:
    t = index[f"Tiny({r['units']})", int(r["n"]), r["mode"], "guard"]
    assert r["ok"] == r["reached"] == str(t["success"]).lower()
    assert float(r["actual"]) == t["v0"] and int(r["attempts"]) == t["attempts"]
    assert (float(r["abs_error"]) if r["abs_error"] != "NA" else None) == t["end"]

derived = load((root / "DERIVATION.json").read_bytes())
assert abs(index["Tiny(2)", 1, "end", "guard"]["v0"]-derived["tiny"]["predicted_y"]) < 1e-19
stages = paired("stage", "jsonl")
assert len(stages) == 37
assert {(r["n"], r["p"], r["rows"]) for r in stages[:32]} == {
    (n, p, b) for n in (2, 64, 65, 180) for p in (-100, -174, -175, -200) for b in (True, False)}
for r in stages[:32]:
    assert 0 <= r["eta1"] < 1e-14
    if r["rows"] or r["p"] >= -174:
        assert 0 <= r["eta2"] < 1e-14 and abs(r["v"]-1) < 1e-14
    elif r["p"] == -200:
        assert abs(r["eta2"]-float(derived["split"]["eta2"])) < 1e-14
        v = index["Split(-200)", r["n"], "end", "guard"]["v1"]
        assert abs(v-float(derived["split"]["predicted_y2"])) < 1e-18
    else:
        assert r["eta2"] > 0.17
assert stages[32]["value"] == 0 and abs(stages[33]["value"]-2**-18) < 1e-18
assert {r["negative"] for r in stages[34:]} == {"inf_rhs", "inf_ft", "lost_nonzero_rhs"}
assert all("FatalCallback" in r["result"] for r in stages[34:])
old = [load(s) for s in (root / "raw/local_dae.jsonl").read_bytes().splitlines()]
assert len(old) == 9 and len({(r["exponent"],r["mode"]) for r in old}) == 9
for r in old:
    assert r["exponent"] in (0, 1008, 1023) and r["success"] is (r["exponent"] == 0)
    assert (r["actual_t"] == r["target"] and r["error"] < 1e-12) if r["success"] else r["actual_t"] == 0
cand = [r for r in rows if r["arm"] == "rows"]
wrong = [r for r in rows if r["arm"] == "guard" and r["state"] == "wrong_endpoint"]
result = dict(base="330cfca17d32457ebbe360cd00d9904e9c2ac6f7",
              crates_tree="27d5ff57f72a1338cf9c6d24a042a92ef72f7066",
              study="VIGILODE-RC-ROWS-20261212", release="HOLD", guard="BLOCKER",
              promotion=False, confirmation=False, default_change=False,
              per_profile=counts, paired_profile_uncompressed_sha256=hashes,
              api_identical=sum(r.get("api_equal", False) for r in rows),
              candidate_equal_to_unit=sum(r["unit_equal"] for r in cand),
              candidate_max={k:max(r[k] for r in cand) for k in ("end","peak","constraint")},
              guard_wrong_by_mode=Counter(r["mode"] for r in wrong),
              guard_wrong_by_family=Counter(r["case"].split("(")[0] for r in wrong),
              guard_stops_partial=sum(r["arm"]=="guard" and r["state"]=="stopped"
                                      and r["actual_t"]>0 for r in rows))
print(json.dumps(result, sort_keys=True, indent=2))
