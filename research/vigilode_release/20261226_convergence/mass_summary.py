"""Development mass audit. Compare keyed cells, never timings across toolchains."""
from collections import Counter
from pathlib import Path
import gzip
import hashlib
import json
import math
import re
import sys

D = Path(__file__).resolve().parent
A = D.parents[1] / "local_exec_audit_20261221" / "data"
FILES = {
    "7f5ba964": A / "survey/7f5ba964.survey.jsonl",
    "f12b5338": A / "survey/f12b5338.survey.jsonl",
    "trial3": D / "mass_after.jsonl",
    "defaults": D / "mass_defaults.txt",
    "probe": D / "mass_probe.txt.gz",
    "old_probe": A / "probe/scaling_probe_7f5ba964.jsonl",
}


def need(ok, message):
    if not ok:
        raise ValueError(message)


def unique(records, key, size):
    out = {}
    for x in records:
        ix = key(x)
        need(ix not in out, "duplicate row")
        out[ix] = x
    need(len(out) == size, "incomplete sample")
    return out


def survey(rows):
    results = unique(rows, lambda x: (x["case"], x["mass"], x["rtol"]), 246)
    for x in results.values():
        need(x["ref_ok"] is True and x["plain_ok"] is True, "reference failure")
        need(isinstance(x["ok"], bool) and x["ok"] == (x["stop"] == "None"), "status")
        need(0 < x["attempts"] == x["acc"] + x["rej"] <= x["cap"], "counter mismatch")
        need(x["cap"] == max(20000, x["plain_attempts"] * 200), "cap mismatch")
        for y in (x["err"], x["plain_err"]):
            need(math.isfinite(y) and y >= 0, "invalid error")
    return results


def compare(new, old):
    need(new.keys() == old.keys(), "unpaired keys")
    for key, x in new.items():
        need(all(old[key][k] == x[k] for k in
                 ("n", "cap", "plain_attempts", "plain_err", "plain_rej")), "plain drift")
    pair = [i for i in sorted(new) if new[i]["ok"] and old[i]["ok"]]
    out = dict(both_finished=len(pair),
               newly_finished=sum(x["ok"] and not old[k]["ok"] for k, x in new.items()),
               newly_failed=sum(not x["ok"] and old[k]["ok"] for k, x in new.items()))
    for metric in ("attempts", "err"):
        values = [(new[k][metric]/old[k][metric], k) for k in pair if old[k][metric]]
        bad = [(v, k, new[k][metric], old[k][metric]) for v, k in values if v > 1.5]
        out[metric] = {
            "ratios_gt": {str(m): sum(v > m for v, k in values)
                          for m in (1.001, 1.05, 1.5, 2, 10)},
            "zero_denominator": [k for k in pair if not old[k][metric]],
            "max_ratio_and_key": max(values, default=None),
            "tail_ratio_key_after_before": sorted(bad, reverse=True),
        }
    return out


def probe(rows):
    index = unique(rows, lambda x: tuple(x[k] for k in
                   ("family", "id", "n", "mode", "R", "C", "seed")) + (x.get("span"),), 1314)
    for x in index.values():
        t = {None: 2**-16, "one": .0625, "many": .5, "t1": 1.}[x.get("span")]
        bound = 1e4 if x["family"] == "D" else 100
        need(type(x["success"]) is bool, "success flag")
        if x["success"]:
            need(x["t"] == t and 0 <= x["max_scaled_err"] <= bound, "false success")
            need(x["family"] != "AB", "known adverse case unexpectedly accepted")
        need(x["class"] == ("accurate" if x["success"] else "stopped"), "probe label")
    return index


def defaults(text):
    rows = {}
    names = ("robertson_t40", "vanderpol_eps1e-6_t2", "oregonator_t360", "diffusion_n32_k1e4_t1")
    for name in names:
        need(f"AUDITD {name} reference_ok=true" in text, "invalid reference")
        matches = re.findall(r"^AUDITD " + name + r" (\S+) success=true acc=(\d+) rej=(\d+) "
                             r"attempts=(\d+) \S+ true_err_scaled=(\S+)", text, re.M)
        need(len(matches) == 5 and len(set(m[0] for m in matches)) == 5, "defaults incomplete")
        rows[name] = {}
        for arm, acc, rej, attempts, err in matches:
            need(int(acc) + int(rej) == int(attempts), "default counter")
            rows[name][arm] = dict(attempts=int(attempts), scaled_error=float(err))
    return rows


def report():
    raw = {k: p.read_bytes() for k, p in FILES.items()}
    runs = {k: survey(map(json.loads, raw[k].splitlines())) for k in
            ("f12b5338", "7f5ba964", "trial3")}
    new = runs["trial3"]
    runs["plain"] = {k: dict(x, ok=True, err=x["plain_err"], attempts=x["plain_attempts"],
                             rej=x["plain_rej"]) for k, x in new.items()}
    stats = {}
    for label, data in runs.items():
        ok = [x["err"] for x in data.values() if x["ok"]]
        stats[label] = dict(finished=len(ok), attempts=sum(x["attempts"] for x in data.values()),
                            rejections=sum(x["rej"] for x in data.values()),
                            scaled_error_gt_one=sum(x > 1 for x in ok), max_scaled_error=max(ok),
                            attempt_gt_plain={str(m): sum(x["attempts"] > m*x["plain_attempts"]
                                                          for x in data.values()) for m in (1.5, 10)})
    pp = probe(map(json.loads, gzip.decompress(raw["probe"]).splitlines()))
    before = probe(map(json.loads, raw["old_probe"].splitlines()))
    need(before.keys() == pp.keys(), "probe keys")
    return {
        "sha256": {k: hashlib.sha256(v).hexdigest() for k, v in raw.items()},
        "stats": stats, "default_public_api": defaults(raw["defaults"].decode()),
        "comparisons_both_completed": {k: compare(new, d) for k, d in runs.items() if k != "trial3"},
        "trial3_scaled_error_gt_one": [(i, x["err"], x["plain_err"]) for i, x in sorted(new.items())
                                       if x["ok"] and x["err"] > 1],
        "probe_by_family": Counter(x["family"] + "/" + x["class"] for x in pp.values()),
        "probe_transitions": Counter(before[k]["class"] + "->" + x["class"] for k, x in pp.items()),
        "false_success_in_probe": 0, "promotion": False,
        "limits": "Scaled endpoint against tighter same-method reference. Not an independent bound. "
                  "Attempt totals include unfinished runs. Probe slack 100 (AB/R/C), 10000 (D).",
    }


if __name__ == "__main__":
    payload = json.dumps(report(), ensure_ascii=False, indent=2, sort_keys=True, allow_nan=False) + "\n"
    if sys.argv[1:] == ["--emit"]:
        print(payload, end="")
    else:
        need((D / "MASS_SUMMARY.json").read_bytes() == payload.encode(), "snapshot mismatch")
        print("Mass development replay consistent. Production HOLD.")
