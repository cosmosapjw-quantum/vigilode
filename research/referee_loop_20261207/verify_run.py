#!/usr/bin/env python3
"""Verifier of research/referee_loop_20261207 (stdlib only).

Checks: the machine-readable files parse and carry the unchanged governance flags; the
headline numbers of RUN.json are recomputed from the data files; the MathHarness ledger holds
the cited claims with their statuses; the data files match their recorded SHA-256; the frozen
benchmark tree is byte-identical to the base commit; the immutable-pin verifier passes.

Revision 2 (owner decisions of 2026-12-07): the decision record and the plan agree; the
revision-2 headline numbers (VR1-B lineage probe, D7 decomposition) are recomputed from their
data files; the promotion-gate pre-registration is still a draft and no confirmatory row
exists; no Epoch-v3 cutover artefact and no owner acknowledgement has been written by an
agent; every threshold marked UNGROUNDED or ANALOGY in the plan is on the question list.
Prints one JSON receipt; exit code 0 on PASS.
"""
import csv
import hashlib
import json
import statistics
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
GOVERNANCE = {
    "official_release": "HOLD",
    "original_G0_achieved": False,
    "production_default_changed": False,
    "no_wave07": True,
    "timing_authority": "diagnostic_only",
    "external_wins_substitute_for_G0": False,
}
FROZEN = ["benchmarks/adversarial_v03_exp2", "research/vigilode_release/20261206_adversarial_bench"]
checks = []


def check(name, ok, detail=""):
    checks.append({"check": name, "ok": bool(ok), "detail": str(detail)[:300]})


def tsv(name):
    lines = [l for l in (HERE / "data" / name).read_text().splitlines() if not l.startswith("#")]
    return list(csv.DictReader(lines, delimiter="\t"))


def close(a, b, rel=5e-3):
    return abs(a - b) <= rel * max(abs(a), abs(b), 1e-300)


def span(values):
    return [min(values), max(values)]


def recompute():
    out = {}
    # E1-E3: protected / fast, medians, per tolerance.
    rows = tsv("e_mass_interleaved_owner_host.tsv")
    mass = {}
    errs = []
    for case in sorted({r["case"] for r in rows}):
        ratios = []
        for rtol in sorted({r["rtol"] for r in rows if r["case"] == case}):
            pair = {r["arm"]: r for r in rows if r["case"] == case and r["rtol"] == rtol}
            if len(pair) != 2:
                continue
            ratios.append(float(pair["mass_protected"]["ms"]) / float(pair["mass_fast"]["ms"]))
            errs.append(abs(float(pair["mass_fast"]["err"]) / float(pair["mass_protected"]["err"]) - 1.0))
            assert pair["mass_fast"]["acc"] == pair["mass_protected"]["acc"], (case, rtol)
        mass[case.split("_")[0]] = span(ratios)
    out["mass_speedup_range"] = mass
    out["mass_error_max_relative_difference"] = max(errs)
    # Follow-up arms: minimum of 14 samples.
    rows = tsv("followup_abab_owner_host.tsv")
    t = {(r["case"], r["arm"], float(r["rtol"])): float(r["min_ms"]) for r in rows}
    e = {(r["case"], r["arm"], float(r["rtol"])): (r["err"], r["accepted"], r["rejected"]) for r in rows}
    rt = [1e-4, 1e-6, 1e-8]
    ratio = lambda c, a, b: [t[(c, a, r)] / t[(c, b, r)] for r in rt]
    out["c1_frozen_over_hoisted"] = span(ratio("C1", "frozen:vigilode_rodas5p_banded", "banded_hoisted"))
    out["c2_frozen_over_hoisted"] = span(ratio("C2", "frozen:vigilode_rodas5p_banded", "banded_hoisted"))
    out["c3_dense_over_sparse_dense"] = span(ratio("C3", "frozen:vigilode_rodas5p_dense", "sparse_dense_api"))
    out["d7_strict_over_fast_kernels"] = span(ratio("D7", "mfc_strict=0.01", "mfc=0.01"))
    out["d7_shipped_over_tested"] = t[("D7", "mf_shipped", 1e-6)] / t[("D7", "mf_tested", 1e-6)]
    out["d7_shipped_over_coupled_0.01"] = t[("D7", "mf_shipped", 1e-6)] / t[("D7", "mfc=0.01", 1e-6)]
    out["d7_shipped_over_coupled_0.1"] = t[("D7", "mf_shipped", 1e-6)] / t[("D7", "mfc=0.1", 1e-6)]
    same = all(
        e[(c, a, r)] == e[(c, b, r)]
        for c, a, b in [
            ("C1", "frozen:vigilode_rodas5p_banded", "banded_hoisted"),
            ("C2", "frozen:vigilode_rodas5p_banded", "banded_hoisted"),
            ("C3", "frozen:vigilode_rodas5p_dense", "sparse_dense_api"),
        ]
        for r in rt
    )
    out["paired_arms_same_error_and_steps"] = same
    # Inner tolerance sweep.
    runs = [json.loads(l) for l in (HERE / "data" / "inner_tolerance_sweep.jsonl").read_text().splitlines()]
    cell = {}
    for r in runs:
        factor = float(r["arm"].split("=")[1])
        cell[(r["case"], r["rtol"], factor)] = (r["endpoint_rel_error"], r["work"]["linear_iterations"])
    sweep = {}
    for factor in (0.01, 0.1, 1.0):
        for rtol in rt:
            keys = [(c, rr) for (c, rr, f) in cell if f == factor and rr == rtol]
            err = [cell[(c, rr, factor)][0] / cell[(c, rr, 1e-4)][0] for c, rr in keys]
            col = [1.0 - cell[(c, rr, factor)][1] / cell[(c, rr, 1e-4)][1] for c, rr in keys]
            sweep[f"{factor:g}@{rtol:g}"] = {
                "max_error_ratio": max(err),
                "median_column_saving": statistics.median(col),
            }
    out["inner_tolerance_sweep"] = sweep
    out["inner_tolerance_sweep_runs"] = len(runs)
    return out


def jsonl(name):
    return [json.loads(l) for l in (HERE / "data" / name).read_text().splitlines() if l.strip()]


def recompute_r2():
    """Headline numbers of revision 2, from the three data files added with it."""
    out = {}
    # VR1-B lineage probe: 8 cases x 4 tolerances, the dense twin and six matrix-free arms.
    runs = [r for r in jsonl("vr1b_lineage_probe.jsonl") if r["record"] == "run"]
    err = {(r["case"], r["rtol"], r["arm"]): r["error"] for r in runs}
    jvp = {(r["case"], r["rtol"], r["arm"]): r["jvp"] for r in runs}
    att = {(r["case"], r["rtol"], r["arm"]): r["accepted"] + r["rejected"] for r in runs}
    cells = sorted({(c, t) for (c, t, _) in err})
    out["vr1b_cells"] = len(cells)
    out["vr1b_all_runs_ok"] = all(r["ok"] for r in runs)
    probe = {}
    for arm in ("S", "P1", "mfc=0.01", "mfc=0.1", "mfc=1", "mfcs=0.01"):
        twin = [err[(c, t, arm)] / err[(c, t, "dense")] for c, t in cells]
        p1 = [err[(c, t, arm)] / err[(c, t, "P1")] for c, t in cells]
        probe[arm] = {
            "cells_above_1.5x_dense_twin": sum(x > 1.5 for x in twin),
            "max_error_over_dense_twin": max(twin),
            "cells_above_3x_p1": sum(x > 3.0 for x in p1),
            "max_error_over_rtol": max(err[(c, t, arm)] / t for c, t in cells),
            "max_attempts_over_p1": max(att[(c, t, arm)] / att[(c, t, "P1")] for c, t in cells),
            "jvp_total": sum(jvp[(c, t, arm)] for c, t in cells),
        }
    out["vr1b_probe"] = probe
    out["vr1b_mfc_0.01_median_jvp_over_p1_by_rtol"] = {
        f"{t:g}": statistics.median(jvp[(c, tt, "mfc=0.01")] / jvp[(c, tt, "P1")] for c, tt in cells if tt == t)
        for t in sorted({t for _, t in cells})
    }
    # The column-tested policy at the routed inner tolerance, strict and reassociated kernels.
    runs = [r for r in jsonl("vr1b_lineage_probe_routed_kernels.jsonl") if r["record"] == "run"]
    rec = {(r["case"], r["rtol"], r["arm"]): (r["error"], r["jvp"], r["accepted"] + r["rejected"]) for r in runs}
    cells = sorted({(c, t) for (c, t, _) in rec})
    twin_fast = [rec[(c, t, "mfc=1e-8")][0] / rec[(c, t, "dense")][0] for c, t in cells]
    twin_p1 = [rec[(c, t, "P1")][0] / rec[(c, t, "dense")][0] for c, t in cells]
    over_p1 = [rec[(c, t, "mfc=1e-8")][0] / rec[(c, t, "P1")][0] for c, t in cells]
    out["vr1b_routed_kernels"] = {
        "strict_coupled_entry_identical_to_p1": all(rec[(c, t, "mfcs=1e-8")] == rec[(c, t, "P1")] for c, t in cells),
        "p1_cells_above_1.5x_dense_twin": sum(x > 1.5 for x in twin_p1),
        "fast_kernel_cells_above_1.5x_dense_twin": sum(x > 1.5 for x in twin_fast),
        "fast_kernels_fail_the_same_cells_as_p1": [x > 1.5 for x in twin_fast] == [x > 1.5 for x in twin_p1],
        "fast_kernel_max_error_over_p1": max(over_p1),
        "fast_kernel_cells_above_3x_p1": sum(x > 3.0 for x in over_p1),
        "p1_jvp_total": sum(rec[(c, t, "P1")][1] for c, t in cells),
        "fast_kernel_jvp_total": sum(rec[(c, t, "mfc=1e-8")][1] for c, t in cells),
    }
    # D7: minimum of the 14 samples of two passes, per arm and tolerance (container, diagnostic).
    tmin = {}
    for r in jsonl("d7_matrix_free_decomposition_container.jsonl"):
        row = r["row"]
        key = (row["arm"], row["rtol"])
        tmin[key] = min(tmin.get(key, float("inf")), min(row["samples"]))
    q = lambda a, b, rtol: tmin[(a, rtol)] / tmin[(b, rtol)]
    out["d7_decomposition_container"] = {
        "shipped_over_p1_strict@1e-06": q("mf_shipped", "mf_tested", 1e-6),
        "p1_strict_over_p1_fast_kernels@1e-06": q("mfc_strict=1e-6", "mfc=1e-6", 1e-6),
        "p1_fast_routed_over_coupled_0.01@1e-06": q("mfc=1e-6", "mfc=0.01", 1e-6),
        "shipped_over_p1_fast_routed@1e-06": q("mf_shipped", "mfc=1e-6", 1e-6),
        "shipped_over_coupled_0.01@1e-06": q("mf_shipped", "mfc=0.01", 1e-6),
        "p1_strict_over_p1_fast_kernels@0.0001": q("mf_tested", "mfc=1e-6", 1e-4),
        "p1_fast_routed_over_coupled_0.01@0.0001": q("mfc=1e-6", "mfc=0.01", 1e-4),
        "p1_strict_over_p1_fast_kernels@1e-08": q("mf_tested", "mfc=1e-6", 1e-8),
    }
    return out


def revision_2(run, plan):
    """Checks added with handoff revision 2."""
    r2 = run.get("revision_2", {})
    check("RUN.json carries revision_2", bool(r2), "")
    compare(r2.get("headline", {}), recompute_r2(), "r2.")
    for name, digest in r2.get("data_files", {}).items():
        actual = hashlib.sha256((HERE / name).read_bytes()).hexdigest()
        check(f"sha256 {name}", actual == digest, actual)
    decisions = json.loads((HERE / "OWNER_DECISIONS_20261207.json").read_text())
    check("OWNER_DECISIONS governance unchanged", decisions.get("governance") == GOVERNANCE, decisions.get("governance"))
    decided = {d["id"]: d for d in decisions["decisions"]}
    check("four owner decisions recorded", sorted(decided) == ["OD-R1", "OD-R2", "OD-R3", "OD-R4"], sorted(decided))
    check("plan revision 2", plan.get("revision") == 2, plan.get("revision"))
    check(
        "plan carries the owner's words",
        all(d.get("decision") == decided.get(d["id"], {}).get("answer_verbatim") for d in plan["owner_decisions"]),
        [(d["id"], d.get("decision")) for d in plan["owner_decisions"]],
    )
    gate = json.loads((HERE / "prereg" / "MASS_FAST_PROMOTION_GATE.json").read_text())
    check("promotion-gate pre-registration is a draft", gate.get("status") == "DRAFT_NOT_FROZEN", gate.get("status"))
    check("no confirmatory rows before the freeze", not (HERE / "prereg" / "confirmatory").exists(), "")
    tracked = subprocess.run(
        ["git", "ls-files", "*SELECTED_EPOCH_V3_BASELINE.json", "*epoch_v3_source_baseline_contracts.rs"],
        cwd=ROOT, capture_output=True, text=True,
    )
    check("no Epoch-v3 cutover artefact", tracked.stdout.strip() == "", tracked.stdout[:200])
    spec = (HERE / "epoch_v3" / "EPOCH_V3_OPENING_SPEC.md").read_text()
    check("epoch spec holds no owner acknowledgement", '"acknowledged": true' not in spec, "")
    questions = (HERE / "handoff_r2" / "OPEN_QUESTIONS.md").read_text()
    for name in ("CODE_TASK.md", "SCIENTIFIC_CONTRACT.md", "VALIDATION_MATRIX.md", "OPEN_QUESTIONS.md"):
        check(f"handoff_r2/{name} present", (HERE / "handoff_r2" / name).is_file(), "")
    open_thresholds = [
        (n["id"], t.get("what"), t.get("question"))
        for n in plan["nodes"]
        for t in n.get("threshold_basis", [])
        if t.get("class") in ("UNGROUNDED", "ANALOGY")
    ]
    missing = [x for x in open_thresholds if not x[2] or f"**{x[2]}**" not in questions]
    check("every ungrounded threshold is on the question list", not missing, missing[:4])
    check("every node states its threshold basis and prior results", all("threshold_basis" in n and "prior_results" in n for n in plan["nodes"]), "")


def compare(recorded, computed, path=""):
    if isinstance(computed, dict):
        for key, value in computed.items():
            if key not in recorded:
                check(f"headline {path}{key} recorded", False, "missing")
                continue
            compare(recorded[key], value, f"{path}{key}.")
    elif isinstance(computed, list):
        check(f"headline {path[:-1]}", len(recorded) == len(computed) and all(close(a, b) for a, b in zip(recorded, computed)), f"{recorded} vs {computed}")
    elif isinstance(computed, bool) or isinstance(computed, int):
        check(f"headline {path[:-1]}", recorded == computed, f"{recorded} vs {computed}")
    else:
        check(f"headline {path[:-1]}", close(recorded, computed), f"{recorded} vs {computed}")


def main():
    run = json.loads((HERE / "RUN.json").read_text())
    for name in ("AUDIT.json", "PLAN.json", "STEPS.json", "IDEA_SOLVER_MATRIX.json", "LINEAGE.json", "OWNER_DECISIONS_20261207.json", "prereg/MASS_FAST_PROMOTION_GATE.json"):
        try:
            json.loads((HERE / name).read_text())
            check(f"{name} parses", True)
        except Exception as error:  # noqa: BLE001
            check(f"{name} parses", False, error)
    for name in ("RUN.json", "AUDIT.json", "PLAN.json"):
        doc = json.loads((HERE / name).read_text())
        check(f"{name} governance unchanged", doc.get("governance") == GOVERNANCE, doc.get("governance"))
    compare(run["headline"], recompute())
    for name, digest in run["data_files"].items():
        actual = hashlib.sha256((HERE / name).read_bytes()).hexdigest()
        check(f"sha256 {name}", actual == digest, actual)
    ledger = json.loads((HERE / "mathharness" / "ledger" / "ledger.json").read_text())["claims"]
    for claim, status in run["mathharness"]["claims"].items():
        check(f"mathharness {claim} {status}", ledger.get(claim, {}).get("status") == status, ledger.get(claim, {}).get("status"))
    plan = json.loads((HERE / "PLAN.json").read_text())
    ids = {n["id"] for n in plan["nodes"]}
    decisions = {d["id"] for d in plan["owner_decisions"]}
    check("plan order covers every node once", sorted(plan["order"]) == sorted(ids), "")
    check("plan dependencies resolve", all(d in ids | decisions for n in plan["nodes"] for d in n["depends"]), "")
    revision_2(run, plan)
    base = run["base"]["sha"]
    diff = subprocess.run(["git", "diff", "--quiet", base, "HEAD", "--", *FROZEN], cwd=ROOT)
    check("frozen benchmark tree identical to base", diff.returncode == 0, f"git diff exit {diff.returncode}")
    dirty = subprocess.run(["git", "status", "--porcelain", "--", *FROZEN], cwd=ROOT, capture_output=True, text=True)
    check("frozen benchmark tree clean", dirty.stdout.strip() == "", dirty.stdout[:200])
    pins = subprocess.run(
        [sys.executable, "research/vigilode_release/20261206_owner_decisions/scripts/verify_immutable_pins.py"],
        cwd=ROOT, capture_output=True, text=True,
    )
    try:
        receipt = json.loads(pins.stdout)
        check("immutable pins", receipt.get("all_match") is True, f"{receipt.get('total_checked_unique_files')} files, {receipt.get('mismatch_count')} mismatches")
    except Exception as error:  # noqa: BLE001
        check("immutable pins", False, error)
    status = "PASS" if all(c["ok"] for c in checks) else "FAIL"
    print(json.dumps({"schema": "vigilode.referee-loop-20261207.verify.v2", "status": status, "checks": len(checks), "failed": [c for c in checks if not c["ok"]]}, indent=1))
    return 0 if status == "PASS" else 1


if __name__ == "__main__":
    sys.exit(main())
