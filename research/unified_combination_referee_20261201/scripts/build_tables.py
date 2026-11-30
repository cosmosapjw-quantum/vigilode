#!/usr/bin/env python3
"""Machine-readable tables of the run that are derived from other files.

  LINEAGE.json                  pull requests and branches of the repository (inputs: the GitHub REST
                                listing of pull requests and `git ls-remote`, both taken on 2026-12-01)
  NEGATIVE_INDEX.json           every ledger row whose verdict is not PASS (input: research/LEDGER.jsonl)
  results/MODULE_INVENTORY.json the module inventory of `module_inventory.py` without consumer lists

Usage: build_tables.py <repo root> <pulls.json> <ls-remote.txt> <full inventory.json>
"""
import collections
import json
import re
import sys

HERE = __file__.rsplit("/", 2)[0]


def lineage(pulls_path, refs_path):
    pulls = json.load(open(pulls_path))
    heads = [line.split("\t")[1].strip()[len("refs/heads/"):] for line in open(refs_path)
             if "\trefs/heads/" in line]
    tags = [line.split("\t")[1].strip()[len("refs/tags/"):] for line in open(refs_path)
            if "\trefs/tags/" in line and not line.strip().endswith("^{}")]
    month = lambda name: (re.findall(r"(2026\d{2})\d{2}", name) or ["undated"])[0]
    return {
        "schema": "vigilode.uc20261201.lineage.v1",
        "taken": "2026-12-01",
        "sources": ["GET /repos/cosmosapjw-quantum/vigilode/pulls?state=all", "git ls-remote origin"],
        "pull_requests": {
            "count": len(pulls),
            "by_state": dict(collections.Counter(p["state"] for p in pulls)),
            "by_month_created": dict(sorted(collections.Counter(p["created"][:7] for p in pulls).items())),
            "by_head_family": dict(collections.Counter(p["head"].split("/")[0] for p in pulls).most_common()),
            "by_base": dict(collections.Counter(p["base"] for p in pulls).most_common(12)),
            "items": [{"number": p["n"], "title": p["title"], "state": p["state"], "base": p["base"],
                       "head": p["head"], "created": p["created"]} for p in pulls],
        },
        "branches": {
            "count": len(heads),
            "by_family": dict(collections.Counter(h.split("/")[0] for h in heads).most_common()),
            "by_month_in_name": dict(sorted(collections.Counter(month(h) for h in heads).items())),
            "names": sorted(heads),
        },
        "tags": sorted(tags),
        "head_chain": [
            {"ref": "main", "commit": "8d0c791", "note": "merge of pull request 19 (2026-08)"},
            {"ref": "v0.2.0-scoped-rc2", "commit": "efcad405", "note": "scoped release candidate, preserved"},
            {"ref": "research/v0.3-frg-plan-20261130", "commit": "f16a45f7",
             "note": "latest code: RETRO/WARP, M0, M1, M2, VR0-VR6, v0.3 FRG N01-N14 in one linear history"},
            {"ref": "research/unified-combination-referee-20261201", "commit": "this run",
             "note": "branched from f16a45f7"},
        ],
    }


def negatives(repo):
    rows = [json.loads(line) for line in open(f"{repo}/research/LEDGER.jsonl") if line.strip()]
    keep = [r for r in rows if r.get("verdict") != "PASS"]
    return {
        "schema": "vigilode.uc20261201.negative-index.v1",
        "source": "research/LEDGER.jsonl (read only; the ledger is not changed by this run)",
        "rows_total": len(rows),
        "by_verdict": dict(collections.Counter(r.get("verdict") for r in rows)),
        "non_pass": [{"id": r["id"], "date": r.get("date"), "verdict": r.get("verdict"),
                      "profile": r.get("profile"), "claim": (r.get("claim") or "")[:400]} for r in keep],
    }


def inventory(full_path):
    full = json.load(open(full_path))
    slim = [{"path": m["path"], "crate": m["crate"], "lines": m["lines"], "reach": m["reach"],
             "exercise": m["exercise"], "feature_gate": m["feature_gate"], "threads": m["threads"],
             "consumers": m["consumers"], "public_items": m["public_item_count"],
             "ledger": [f"{x['id']}:{x['verdict']}" for x in m["ledger"]]} for m in full["modules"]]
    return {"schema": "vigilode.uc20261201.module-inventory.v2-slim", "method": full["method"],
            "threads": full["threads"], "summary": full["summary"], "modules": slim}


if __name__ == "__main__":
    repo, pulls, refs, full = sys.argv[1:5]
    for name, table in [("LINEAGE.json", lineage(pulls, refs)),
                        ("NEGATIVE_INDEX.json", negatives(repo)),
                        ("results/MODULE_INVENTORY.json", inventory(full))]:
        with open(f"{HERE}/{name}", "w") as fh:
            json.dump(table, fh, indent=1)
        print(name, "written")
