#!/usr/bin/env python3
"""Verify the 2026-12-21 local-execution audit unit from its committed data only.

Recomputes the report's tables from data/, checks the referenced commits exist in the
repository, and checks the failing committed test and the refusal-kind evidence. Read-only.
Exit 0 on PASS, 1 on any FAIL.
"""
import collections
import csv
import json
import pathlib
import re
import subprocess
import sys

U = pathlib.Path(__file__).resolve().parent
D = U / "data"
checks = []


def check(name, cond, detail=""):
    checks.append((name, bool(cond), detail))


def load(p):
    return [json.loads(l) for l in open(p) if l.strip().startswith("{")]


def git(*a):
    return subprocess.run(["git", "-C", str(U), *a], capture_output=True, text=True)


# 1. Referenced commits exist.
for c in ["af020d3e", "e818ff23", "f12b5338", "da25e5cd", "bcc65791", "eeef8f42",
          "7f5ba964", "f8653d52", "b18c53d2", "3e490754"]:
    check(f"commit {c} exists", git("cat-file", "-e", c + "^{commit}").returncode == 0)
check("audit base is 7f5ba964",
      git("merge-base", "--is-ancestor", "7f5ba964", "HEAD").returncode == 0)

# 2. The failing committed test exists in the base tree, unchanged since 12-07.
t = git("show", "7f5ba964:crates/rodas5p-integrators/tests/mass_fast_client_contracts.rs").stdout
check("test nonsingular_diagonal_mass_matches_the_equivalent_ode present",
      "fn nonsingular_diagonal_mass_matches_the_equivalent_ode" in t)
log = git("log", "--format=%h", "af020d3e..7f5ba964", "--",
          "crates/rodas5p-integrators/tests/mass_fast_client_contracts.rs").stdout.split()
check("test file unchanged after af020d3e", log == [], str(log))

# 3. Bisect logs: pass at f12b5338/da25e5cd, fail from bcc65791, same endpoints.
expect = {"f12b5338": True, "da25e5cd": True, "bcc65791": False, "eeef8f42": False, "7f5ba964": False}
ends = set()
for rev, ok in expect.items():
    s = (D / "logs" / f"bisect_mass_fast_client_contracts_{rev}.log").read_text()
    passed = "test result: ok. 6 passed" in s
    check(f"bisect {rev} {'pass' if ok else 'fail'}", passed == ok)
    m = re.search(r"mass-form endpoint (\S+) against (\S+)", s)
    if m:
        ends.add(m.groups())
check("failing revisions share one endpoint pair", len(ends) == 1, str(ends))
a, b = map(float, next(iter(ends)))
check("relative difference > 1e-9", abs(a - b) / abs(b) > 1e-9, f"{abs(a - b) / abs(b):.3e}")

# 4. Survey table.
want = {"f12b5338": (246, 0, 0, 0, 99786), "da25e5cd": (230, 13, 8, 3, 985579),
        "bcc65791": (165, 66, 46, 32, 6664136), "7f5ba964": (165, 66, 46, 32, 6664136)}
surveys = {}
for rev, w in want.items():
    S = load(D / "survey" / f"{rev}.survey.jsonl")
    surveys[rev] = {(r["case"], r["mass"], r["rtol"]): r for r in S}
    ratio = [r["attempts"] / max(1, r["plain_attempts"]) for r in S]
    got = (sum(x <= 1.05 for x in ratio), sum(x > 1.5 for x in ratio), sum(x > 10 for x in ratio),
           sum(not r["ok"] for r in S), sum(r["attempts"] for r in S))
    check(f"survey {rev} cells=246", len(S) == 246)
    check(f"survey {rev} table row", got == w, str(got))
check("plain attempts identical across revisions",
      all(surveys[r][k]["plain_attempts"] == surveys["f12b5338"][k]["plain_attempts"]
          for r in want for k in surveys["f12b5338"]))
fin = [r["err"] for r in surveys["7f5ba964"].values() if r["ok"]]
plain = [r["plain_err"] for r in surveys["7f5ba964"].values()]
check("finished mass-form runs not less accurate than plain (max scaled error)",
      max(fin) <= 1.001 * max(plain), f"{max(fin):.4g} vs {max(plain):.4g}")
with open(D / "mass_form_survey_four_revisions.csv") as f:
    rows = list(csv.DictReader(f))
check("csv rows=246 and matches survey", len(rows) == 246 and all(
    int(r["attempts_7f5ba964"]) == surveys["7f5ba964"][(r["case"], r["mass"], float(r["rtol"]))]["attempts"]
    for r in rows))


# 5. Defaults probe.
def defaults(rev):
    out = {}
    for l in open(D / "logs" / f"{rev}.defaults.log"):
        m = re.search(r"AUDITD (\S+) (\S+) success=(\w+) acc=\d+ rej=\d+ attempts=(\d+)", l)
        if m:
            out[(m.group(1), m.group(2))] = (m.group(3) == "true", int(m.group(4)))
    return out


d0, d1 = defaults("f12b5338"), defaults("7f5ba964")
check("defaults f12b5338: every mass form equals plain attempts",
      all(v[0] and v[1] == d0[(k[0], "plain-ode")][1] for k, v in d0.items()))
check("defaults 7f5ba964: Van der Pol fails for M=I",
      d1[("vanderpol_eps1e-6_t2", "mass=identity")] == (False, 100000))
check("defaults 7f5ba964: Robertson diag(3,0.7,5) 17994 attempts",
      d1[("robertson_t40", "mass=diag(3,0.7,5,...)")] == (True, 17994))

# 6. Refusal kinds.
kinds = collections.Counter()
for l in open(D / "logs" / "7f5ba964.kinds2.log"):
    m = re.search(r"AUDITK\s+(\S+:\w+) count=(\d+)", l)
    if m:
        kinds[m.group(1)] += int(m.group(2))
check("all refusals are ComponentwiseResidualExceeded",
      set(kinds) == {"solve:ComponentwiseResidualExceeded"}, str(dict(kinds)))
check("refusal total 218214", sum(kinds.values()) == 218214, str(sum(kinds.values())))

# 7. Scaling probe: no false success.
P = load(D / "probe" / "scaling_probe_7f5ba964.jsonl")
cls = collections.Counter(r["class"] for r in P)
check("scaling probe 1314 runs", len(P) == 1314)
check("scaling probe zero false success", cls.get("FALSE_SUCCESS", 0) == 0, str(dict(cls)))
check("published counterexamples all stopped",
      all(r["class"] == "stopped" for r in P if r["family"] == "AB"))

# 8. Host benchmark rows (owner's committed raw runs).
adv = json.load(open(D / "advbench_mass_arm_1206_vs_1215.json"))
e3 = [x for x in adv if x["case"] == "E3" and x["rtol"] == 1e-10][0]
check("advbench E3 1e-10 rejections 221 -> 8462", (e3["rej06"], e3["rej15"]) == (221, 8462))

# 9. f8653d52 targeted reruns.
s = (D / "logs" / "f8653d52_integrators_subset_release.log").read_text()
tot = [sum(int(x) for x in re.findall(rf"(\d+) {k}", s)) for k in ("passed", "failed", "ignored")]
check("f8653d52 integrators subset 142/7/5", tot == [142, 7, 5], str(tot))
s = (D / "logs" / "f8653d52_vigilode_subset_measurement.log").read_text()
check("f8653d52 vigilode subset no failures", not re.search(r"[1-9]\d* failed", s))

ok = all(c[1] for c in checks)
for name, passed, detail in checks:
    print(("PASS " if passed else "FAIL ") + name + (f"  [{detail}]" if detail and not passed else ""))
print(f"{'PASS' if ok else 'FAIL'} {sum(c[1] for c in checks)}/{len(checks)}")
sys.exit(0 if ok else 1)
