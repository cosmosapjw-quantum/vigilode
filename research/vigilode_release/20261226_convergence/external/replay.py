"""Independent development replay of the frozen b18c53d benchmark. No solver calls."""
import argparse
import io
from collections import Counter, defaultdict
import hashlib
import json
import lzma
import math
from pathlib import Path
import statistics

HERE = Path(__file__).resolve().parent
INPUT = HERE.parents[1] / "20261215_adversarial_bench_rust1100"
RAW = "raw_evidence/RAW_RUNS.jsonl.xz"
PINS = {
    RAW: "0f1b02f39cc6aabb8edf92a062fec001a67f9ee174d9f1df9d90a7dd9b1ca0ef",
    "COUNTEREXAMPLE_LEDGER.json": "b35de32bde6716a6eb3d5d4e42d0894234956bd1a64b9196cf3b0828d507214c",
    "ENVIRONMENT.json": "fbfaa631f6e6b88311f517fab5afc8dff9354698f93f9826f057ac8570408763",
    "PROTOCOL_MANIFEST.json": "9125a9b5ba10dbdb94aa943ee7c9725aa70de93fdc40cfef4125d2abe574aeb5",
    "REF_DISPUTE_LEDGER.json": "7e9049dcd5f3c8f96c939f18a80bb695eb75924f38e1f3de4a50b244e0dcf209",
    "RESULT.json": "003eb007f95f479875f228a34708196e5615f2a57f7cc5dceeeff0bddbf55bbd",
}
BASE = "7f5ba96497eb9dc27a6551a2329e066c8f669d9b"
BASE_TREE = "f98a045b29317cfd4371ab3926ee73c2425f24cd"
CRATES = "cef5ae9fac44b10b5835c0b3e8a5319049d4a29d"
L1, L2 = "L1_blackbox", "L2_structured"
# Frozen aggregate.py L1_BLACKBOX_ARMS overrides raw labels on these arms.
OVERRIDES = set("dvode_mf24 dvode_mf25 radau5_band rodas_band julia_rodas5p_klu "
                "julia_fbdf_klu julia_rodas5p_gmres julia_fbdf_gmres".split())
E5 = "E5_grazing_double_root_events"
E4 = "E4_high_freq_oscillator_events"
T = "warm_single_solve_seconds"


def need(ok, message):
    if not ok:
        raise ValueError(message)


def pinned(name, root=INPUT):
    payload = (root / name).read_bytes()
    need(hashlib.sha256(payload).hexdigest() == PINS[name], "changed input " + name)
    return payload


def check_refs(protocol, ledger):
    meta = {x["id"]: x for x in protocol["cases"]}
    refs = {x["case_id"]: x for x in ledger["cases"]}
    need(len(meta) == protocol["case_count"] == len(protocol["cases"]), "protocol coverage")
    wanted = {k for k in meta if k[:2] not in ("D1", "D2", "D3", "D4", "D5")}
    need(set(refs) == wanted and len(refs) == len(ledger["cases"]) == 34, "reference coverage")
    for case, ref in refs.items():
        d = ref["dispute"]
        need(math.isfinite(d) and d >= 0 and ref["ref1_ok"] and ref["ref2_ok"], case)
        need(ref["quarantined_targets"] == [e for e in protocol["accuracy_targets"]
                                            if d > min(1e-9, e / 100)], "quarantine " + case)
        cap = meta[case]["wall_cap_s"]
        need(math.isfinite(cap) and cap > 0, "wall cap")
    return meta, refs


def e4_truth():
    # y' is proportional to -sin(w*t). Each open half-period is monotone.
    w = 3 * math.sqrt(1 - .05**2)

    def f(t):
        return math.exp(-.15*t) * (math.cos(w*t) + .15/w*math.sin(w*t)) - .25

    points = [j * math.pi / w for j in range(1 + int(20*w/math.pi))] + [20]
    roots = []
    for a, b in zip(points, points[1:]):
        if f(a)*f(b) >= 0:
            continue
        for _ in range(56):
            m = (a + b)/2
            if f(a)*f(m) <= 0:
                b = m
            else:
                a = m
        roots.append((a + b)/2)
    return roots


def e5_truth():
    maxima = [math.pi / 2, 5 * math.pi / 2]
    half_gap = math.acos(.9999)
    return maxima, [t + s*half_gap for t in maxima for s in (-1, 1)]


def complete(times, truth, tol=.05):
    return len(times) == len(truth) and all(
        math.isfinite(t) and abs(t - ref) <= tol for t, ref in zip(sorted(times), truth))


def events(row):
    """Report legacy crossing and stricter joint-completeness flags."""
    case = row["case_id"]
    if case not in (E4, E5):
        return True, True
    e = row["events"]
    if case == E4:
        if isinstance(e, list):
            times = [u["t"] for u in e]
        elif "crossing_0p25" in e:
            times = e["crossing_0p25"]["times"]
        else:
            times = e["crossings"] if "crossings" in e else e["event_times"]
        ok = complete(times, e4_truth())
        return ok, ok
    if isinstance(e, list):
        need(all(u["index"] in (0, 1) for u in e), "unknown event")
        a, b = [[u["t"] for u in e if u["index"] == i] for i in (0, 1)]
    elif "event_A_tangent" in e:
        a, b = e["event_A_tangent"]["times"], e["event_B_double_crossing"]["times"]
    elif "event_a_tangent_times" in e:
        a, b = e["event_a_tangent_times"], e["event_b_double_times"]
    else:
        a, b = e["event_a_tangent_roots"], e["event_b_substep_double_roots"]
    ta, tb = e5_truth()
    # Tighter than half the B separation to rule out duplicates on the same side.
    strict = complete(a, ta) and complete(b, tb, math.acos(.9999)/2)
    return complete(b, tb), strict, len(a), len(b)


def block_map(row):
    blocks = row.get("block_schedule")
    if blocks and isinstance(blocks[0], dict) and "block" in blocks[0]:
        values = {v["block"]: v["wall_s"] for v in blocks}
    else:
        values = dict(enumerate(row["timed_samples_seconds"]))
    need(len(values) == 7 and all(v > 0 and math.isfinite(v) for v in values.values()), "blocks")
    return values


def eligible(rows, d, target, strict):
    selected = [row for row in rows if row["valid"][strict] and row["rel_error"] + d <= target]
    best = {}
    for row in selected:
        side = "vig" if row["arm"].startswith("vigilode_") else "ext"
        if side not in best or best[side][T] > row[T]:
            best[side] = row
    return best


def check_grid(row, cap):
    state = row["terminal_state"]
    if row["grid_compliance"] == "ENDPOINT_ONLY_NONCOMPLIANT":
        return "OUTPUT_GRID_UNSUPPORTED"
    if state != "COMPLETE_OK":
        return state
    need(row["grid_compliance"] == "GRID_COMPLIANT", "unknown grid")
    need(math.isfinite(row[T]) and row[T] > 0 and math.isfinite(row["rel_error"])
         and row["rel_error"] >= 0, "invalid timing/error")
    return "WALL_CAP_EXCEEDED" if row[T] > cap else state


def audit():
    protocol, ledger, env, result, failure = [
        json.loads(pinned(f + ".json")) for f in
        ("PROTOCOL_MANIFEST", "REF_DISPUTE_LEDGER", "ENVIRONMENT", "RESULT", "COUNTEREXAMPLE_LEDGER")
    ]
    check_env = (env["parent_commit"], env["crates_tree"], env["crates_diff_lines"])
    need(check_env == (BASE, CRATES, 0), "environment")
    mismatches = {name: {k: obj[k] for k, v in
                         (("baseline_commit", BASE), ("baseline_tree", BASE_TREE), ("unit", env["unit"]))
                         if obj[k] != v}
                  for name, obj in (("protocol", protocol), ("result", result))}
    meta, refs = check_refs(protocol, ledger)
    declared = {(c, group) for c in refs for group in meta[c]["leagues"]}
    valid, labelled = defaultdict(list), defaultdict(list)
    observed = set()
    failures, renames, tangent = Counter(), Counter(), Counter()
    seen = set()
    runs = {}
    with lzma.open(io.BytesIO(pinned(RAW)), "rt") as stream:
        for count, row in enumerate(map(json.loads, stream), 1):
            arm, c = row["arm"], row["case_id"]
            if row["timing_mode"] != "warm" or row.get("mol_case") or "iopt0" in arm:
                continue
            key = (c, arm, row["rtol"])
            need(key not in seen, "duplicate run")
            seen.add(key)
            league = row.get("league")
            if league is None:
                need(row["terminal_state"] == "TIMEOUT_INCOMPLETE", "missing league")
                league = {"vigilode_rodas5p_mf": L1, "vigilode_w6_c3_jvp": L2}[arm]
                renames["missing_timeout"] += 1
            if arm in OVERRIDES and league != L1:
                renames[arm] += 1
                league = L1
            need((c, league) in declared, "undeclared group")
            observed.add((c, league))
            state = check_grid(row, meta[c]["wall_cap_s"])
            if state != "COMPLETE_OK":
                if arm.startswith("vigilode_"):
                    failures[c, arm, row["rtol"], state] += 1
                continue
            flags = events(row)
            if c == E5:
                tangent[arm, "rows"] += 1
                tangent[arm, "A_roots_found"] += flags[2]
                tangent[arm, "B_complete"] += int(flags[0])
                tangent[arm, "joint_complete"] += int(flags[1])
            runs[key] = rec = dict(arm=arm, valid=flags[:2], league=league,
                                   rel_error=row["rel_error"], blocks=block_map(row),
                                   warm_single_solve_seconds=row[T])
            valid[c, league].append(rec)
            labelled[c, row['league']].append(rec)
    need(count == result["total_raw_records"] and len(seen) == 2916, "raw coverage")
    need(failures == Counter((x["case_id"], x["arm"], x["rtol"], x["terminal_state"])
                             for x in failure["all_incomplete_or_failed_runs"]
                             if x["arm"].startswith("vigilode_")), "failure mismatch")
    slots = result["lens_b_pareto_cells"] + result["lens_b_no_arm_passed_cells"]
    index = {(x["case_id"], x["league"], x["target"]): x for x in slots}
    targets = protocol["accuracy_targets"]
    need(len(index) == len(slots) and set(index) ==
         {(c, l, t) for c, l in observed for t in targets}, "slot mismatch")
    lens_b = {}
    external_winners = defaultdict(Counter)
    for scope, groups, strict in (("published", valid, False), ("joint_events", valid, True),
                                  ("raw_labels", labelled, False), ("raw_labels_joint", labelled, True)):
        tally = defaultdict(Counter)
        for (c, league, target), slot in index.items():
            ref = refs[c]
            best = {}
            if target in ref["quarantined_targets"]:
                status = "REFERENCE_DISPUTED"
            else:
                best = eligible(groups[c, league], ref["dispute"], target, strict)
                status = "EVALUATED" if best else "NO_ARM_PASSED"
            if scope == 'published':
                need(slot["status"] == status, f"status {c} {target}")
                if best:
                    for side, k in (("ext", "best_external"), ("vig", "best_vigilode")):
                        need((side in best) == (slot[k] is not None), "winner coverage")
                        if side in best:
                            need(slot[k][T] == best[side][T], f"winner {c} {league} {target}")
            if league == L2 and len(best) == 2 and best["ext"][T] < best["vig"][T]:
                external_winners[scope][best["ext"]["arm"]] += 1
            for key in (league, f"{target:g}", "total"):
                tally[key][status] += 1
                if len(best) == 2:
                    tally[key]["both"] += 1
                    tally[key]["vig_faster"] += int(best["vig"][T] < best["ext"][T])
                elif best:
                    tally[key][next(iter(best)) + "_only"] += 1
        lens_b[scope] = tally
    lens_a = defaultdict(Counter)
    matched = set()
    for pair in result["lens_a_strict_matched_pairs"]:
        c, league = pair["case_id"], pair["league"]
        ix = (c, league, pair["vigilode_arm"], pair["external_arm"], pair["err_decade"])
        need(ix not in matched, "duplicate matched pair")
        matched.add(ix)
        a, b = [runs[c, pair[s + "_arm"], pair[s + "_rtol"]] for s in ("vigilode", "external")]
        need(a["league"] == b["league"] == league and a["valid"][0] and b["valid"][0], "pair")
        lo, hi = sorted([a["rel_error"], b["rel_error"]])
        need(0 < lo <= hi <= .001 and hi <= 1.25*lo and
             refs[c]["dispute"] <= min(1e-9, lo/100), "pair error")
        need(math.floor(math.log10(hi)) == pair["err_decade"], "wrong decade")
        need(set(a["blocks"]) == set(b["blocks"]), "unpaired")
        ratio = statistics.median(t / b["blocks"][i] for i, t in a["blocks"].items())
        need(ratio == pair["median_ratio"], "ratio mismatch")
        for strict, scope in enumerate(("published", "joint_events")):
            if a["valid"][strict] and b["valid"][strict]:
                lens_a[league][scope + "_pairs"] += 1
                lens_a[league][scope + "_wins"] += int(ratio < 1)
    return {
        "evidence_commit": "b18c53d2d0e3b3c121091719169709afbd813182",
        "input_sha256": PINS, "environment_parent": BASE, "crates_tree": CRATES,
        "stale_labels": mismatches, "promotion": False, "timing_authority": "diagnostic_only",
        "total_rows": count, "non_mol_primary": len(seen), "reference_cases": len(refs),
        "declared_targets": len(declared)*len(targets),
        "unrepresented_groups": sorted(declared - observed), "league_overrides": renames,
        "vig_failures": Counter(c.split("_")[0] + "/" + s for c, _, _, s in failures.elements()),
        "e5": {arm: {k: tangent[arm, k] for a, k in tangent if a == arm} for arm, _ in tangent},
        "lens_a_replayed_selected_pairs": lens_a, "lens_b_recomputed": lens_b,
        "lens_b_l2_faster_external_arm_counts": external_winners,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--emit", action="store_true", help="write deterministic JSON to stdout")
    parser.add_argument("--require-promotion", action="store_true", help="HOLD exits 1")
    args = parser.parse_args()
    report = audit()
    text = json.dumps(report, sort_keys=True, indent=2, allow_nan=False) + "\n"
    if args.emit:
        print(text, end="")
    else:
        need((HERE / "REPLAY.json").read_bytes() == text.encode(), "replay differs")
        print("Benchmark replay consistent. Production HOLD.")
    if args.require_promotion and not report["promotion"]:
        raise SystemExit(1)
