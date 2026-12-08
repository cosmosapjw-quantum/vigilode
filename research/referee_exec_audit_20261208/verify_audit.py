#!/usr/bin/env python3
"""Verifier for audit unit VIGILODE-REFEREE-EXEC-AUDIT-20261208 (stdlib only).

Evidence checks hold on any later commit. The scope check runs where it means something: on the
audited head before the audit commit (working tree) and at the audit commit itself; on later
commits it reports itself as skipped.
"""
import hashlib
import json
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
AUDITED_HEAD = "0aa5022f4c2ddb1e35111a8a971923691c25c816"
AUDITED_BASE = "1767df2f130884644b079cd5b91c7aa3756bd510"
EXEC = ROOT / "research" / "referee_exec_20261207"
GOVERNANCE = {
    "official_release": "HOLD",
    "original_G0_achieved": False,
    "production_default_changed": False,
    "no_wave07": True,
    "timing_authority": "diagnostic_only",
    "external_wins_substitute_for_G0": False,
}
SELECTED = ["AF-1", "AF-2", "AF-3", "AF-5", "AF-7"]
ALLOWED_SCOPE = (
    "research/referee_exec_audit_20261208/",
    "benchmarks/referee_20261207/runner/src/bin/cusp1d_audit.rs",
    "benchmarks/referee_20261207/runner/Cargo.toml",
)
FIVE_REDS = {
    ("mol_cartesian_contracts", "c1_helmholtz_solution_converges_at_second_order_for_every_boundary"),
    ("mol_reaction_contracts", "c7_reaction_diffusion_right_hand_sides_converge_at_second_order"),
    ("mol_sphere_contracts", "c2_second_order_away_from_the_poles_and_first_order_pole_rings"),
    ("ppsw1_6b_contracts", "g3_protected_sources_are_byte_identical"),
    ("ptsw2b_contracts", "h2_protected_sources_are_byte_identical"),
}
CUSP_ARMS = {
    "facade_S",
    "facade_P1",
    "coupled_strict_routed",
    "coupled_fast_routed_default",
    "registry_MatrixFreeRegistered",
}

checks = []


def check(name, ok, detail=""):
    checks.append({"name": name, "ok": bool(ok), "detail": str(detail)[:400]})


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def git(*args):
    return subprocess.run(["git", "-C", str(ROOT), *args], capture_output=True, text=True)


def jsonl(path):
    return [json.loads(line) for line in Path(path).read_text().splitlines() if line.strip()]


def close(a, b, rel=1e-12):
    return abs(a - b) <= rel * max(abs(a), abs(b), 1e-300)


def main():
    audit = json.loads((HERE / "AUDIT.json").read_text())
    plan = json.loads((HERE / "FIX_PLAN.json").read_text())
    derived = json.loads((HERE / "data" / "derived_numbers.json").read_text())

    # 1. Governance and documents
    check("AUDIT.json governance unchanged", audit.get("governance") == GOVERNANCE, audit.get("governance"))
    check("FIX_PLAN.json governance unchanged", plan.get("governance") == GOVERNANCE, plan.get("governance"))
    for name in ("REPORT_KO.md", "CODING_AGENT_PROMPT.txt", "OWNER_QUESTIONS.md", "data/README.md"):
        check(f"{name} present", (HERE / name).is_file())
    oq = (HERE / "OWNER_QUESTIONS.md").read_text()
    check("OWNER_QUESTIONS.md defines OQ-1..OQ-6", all(f"**OQ-{i}**" in oq for i in range(1, 7)))
    prompt = (HERE / "CODING_AGENT_PROMPT.txt").read_text()
    check("prompt names every selected item", all(i in prompt for i in SELECTED))

    # 2. Evidence hashes, and the host copies equal the host files
    for rel, expected in audit["evidence_sha256"].items():
        path = HERE / rel if rel.startswith("data/") else ROOT / rel
        check(f"sha256 {rel}", path.is_file() and sha(path) == expected, sha(path) if path.is_file() else "missing")
    copies = {
        "audit_suite_receipt.json": "data/host_suite_receipt_0aa5022f.json",
        "audit_progress.log": "data/host_audit_progress.log",
        "audit_exec.sh": "data/host_audit_exec.sh",
    }
    for host_path, expected in audit["host_side_sha256"].items():
        local = copies[Path(host_path).name]
        check(f"{local} is a byte copy of the host file", sha(HERE / local) == expected)

    # 3. Selection is consistent across the records
    selected = sorted(f["id"] for f in audit["findings"] if f["selected_for_fix"])
    check(
        "selected findings agree (AUDIT findings, owner_selection, FIX_PLAN)",
        selected == sorted(plan["selected"]) == sorted(audit["owner_selection"]["selected_findings"]) == SELECTED,
        selected,
    )
    check("FIX_PLAN items cover the selection", sorted(i["id"] for i in plan["items"]) == SELECTED)

    # 4. Node table against the audited unit's RUN.json
    run = json.loads((EXEC / "RUN.json").read_text())
    recorded = {n["node_id"]: n["verdict"] for n in run["nodes"]}
    table = {r["node"]: r["exec_verdict"] for r in audit["node_table"]}
    check("node table: 18 nodes with their recorded verdicts", table == recorded and len(table) == 18)

    # 5. Host suite receipt
    rec = json.loads((HERE / "data" / "host_suite_receipt_0aa5022f.json").read_text())
    reds = {(t["binary"], t["test"]) for c in rec["crates"] for t in c["failed_tests"]}
    check(
        "suite at the audited head: PASS on 1.94.1, exactly the five labelled reds",
        rec["status"] == "PASS"
        and rec["exact_expected_red_match"] is True
        and rec["rustc_version"].startswith("rustc 1.94.1")
        and reds == FIVE_REDS
        and rec["governance"] == GOVERNANCE,
        sorted(reds),
    )

    # 6. cusp1d experiment (AF-1)
    committed = jsonl(HERE / "data" / "cusp1d_as_committed_harness.jsonl")
    recov = {r["arm"]: r for r in jsonl(HERE / "data" / "cusp1d_recoverable_callback.jsonl")}
    check(
        "cusp1d as committed: all five facade arms fail at t = 2e-4 on the Ok-with-nonfinite contract",
        {r["arm"] for r in committed} == CUSP_ARMS
        and all(
            not r["success"]
            and "CallbackFailed" in r["status"]
            and "t: 0.0002" in r["status"]
            and "returned Ok with unwritten or nonfinite output" in r["status"]
            for r in committed
        ),
    )
    check(
        "cusp1d with Recoverable: all five succeed, 547 accepted, 306 rejected",
        set(recov) == CUSP_ARMS
        and all(r["success"] and r["accepted"] == 547 and r["rejected"] == 306 for r in recov.values()),
    )
    s16 = {a["arm"]: a for a in json.loads((EXEC / "RL-N16" / "STAGE_EVAL_SUMMARY.json").read_text())["arms"]}
    check(
        "facade S and P1 with Recoverable reproduce RL-N16's driver-level cusp1d counts",
        recov["facade_S"]["jvp"] == s16["S"]["cusp1d_jvps"]
        and recov["facade_P1"]["jvp"] == s16["P1"]["cusp1d_jvps"]
        and 547 + 306 == s16["S"]["cusp1d_attempts"] == s16["P1"]["cusp1d_attempts"],
    )
    reg = s16["RL_N2_REG"]
    check(
        "RL-N16 record: RL_N2_REG cusp1d failed with the fatal-callback signature",
        reg["cusp1d_ok"] is False and "fatal callback" in (reg["cusp1d_refused"] or ""),
    )
    check(
        "RL-N16 summary equals the audit's rerun (sha256)",
        sha(EXEC / "RL-N16" / "STAGE_EVAL_SUMMARY.json")
        == "87af3586a093650a9710ac621fc268897e307985723f27659cf233c2947132c8",
    )
    for arm, value in derived["cusp1d_recoverable_jvp_over_facade_P1"].items():
        check(f"derived cusp1d ratio {arm}", close(recov[arm]["jvp"] / recov["facade_P1"]["jvp"], value))

    # 7. L2Coupled (AF-2)
    lc, p1 = s16["L2Coupled"], s16["P1"]
    check(
        "L2Coupled record has no D6/D7 error field",
        not any(k.startswith(("d6", "d7")) and "err" in k for k in lc),
    )
    for key, value in derived["rl_n16_L2Coupled_over_P1"].items():
        check(f"derived L2Coupled/P1 {key}", close(float(lc[key]) / float(p1[key]), value))
    alg01 = (ROOT / "research/alg01_coupled_stage_target_20261008/PREREGISTRATION.md").read_text()
    alg04 = (ROOT / "research/alg04_coupled_target_v2_20261010/PREREGISTRATION.md").read_text()
    check("lineage: ALG01 records L2Coupled's slope and item-2 failures", "`L2Coupled` fails the semilin64 slope item" in alg01)
    check("lineage: ALG04 records 'L2Coupled fails items 2, 3 and 4'", "`L2Coupled` fails items 2, 3 and 4." in alg04)

    # 8. RL-N11 verdict recomputed by the committed script (AF-5)
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp) / "VERDICT.json"
        res = subprocess.run(
            [
                sys.executable,
                "-B",
                str(EXEC / "prereg" / "verdict_mass_gate.py"),
                "--prereg",
                str(EXEC / "prereg" / "MASS_FAST_PROMOTION_GATE.json"),
                "--runs",
                str(EXEC / "prereg" / "confirmatory" / "CONFIRMATORY_RUNS.jsonl"),
                "--output",
                str(out),
            ],
            capture_output=True,
            text=True,
            cwd=ROOT,
        )
        same = res.returncode == 0 and out.is_file() and out.read_bytes() == (EXEC / "prereg" / "VERDICT.json").read_bytes()
        check("RL-N11 verdict recompute is byte-identical", same, res.stderr[-300:])
    verdict = json.loads((EXEC / "prereg" / "VERDICT.json").read_text())
    alloc = [r for r in verdict["items"]["G-MF-5"]["records"] if r["alloc_requests"] or r["alloc_bytes"]]
    check(
        "G-MF-5 fails only at CM4b n=256 (7 requests, 1,579,048 B)",
        verdict["overall_verdict"] == "FAIL"
        and verdict["items"]["G-MF-4"]["status"] == "INCONCLUSIVE"
        and [(r["case"], r["n"], r["alloc_requests"], r["alloc_bytes"]) for r in alloc]
        == [("CM4b_rd_dirichlet_alg_n256", 256, 7, 1579048)],
        alloc,
    )

    # 9. RL-N2 summary recomputed from its rows
    rows = [r for r in jsonl(EXEC / "RL-N2" / "VR1B_REGISTERED_MF.jsonl") if r.get("record") == "run"]
    by = {(r["arm"], r["case"], r["rtol"]): r for r in rows}
    cells = sorted({(r["case"], r["rtol"]) for r in rows})
    summ = json.loads((EXEC / "RL-N2" / "VR1B_REGISTERED_MF_SUMMARY.json").read_text())
    above = sorted((c, t) for c, t in cells if by[("reg_mf", c, t)]["error"] > 1.5 * by[("dense", c, t)]["error"])
    over_p1 = [by[("reg_mf", c, t)]["error"] / by[("P1", c, t)]["error"] for c, t in cells]
    check(
        "RL-N2 VR1-B summary recomputed from the rows",
        len(cells) == 32
        and above == sorted((x["case"], x["rtol"]) for x in summ["reg_mf_cells_above_1_5x_twin"])
        and sum(v > 3.0 for v in over_p1) == summ["reg_mf_cells_above_3x_p1"] == 0
        and close(max(over_p1), summ["reg_mf_max_error_over_p1"])
        and sum(by[("reg_mf", c, t)]["jvp"] for c, t in cells) == summ["reg_mf_jvp_total"] == 163999
        and sum(by[("P1", c, t)]["jvp"] for c, t in cells) == summ["p1_jvp_total"] == 164026,
        above,
    )

    # 10. RL-N3 cells (AF-7c)
    n3 = json.loads((EXEC / "RL-N3" / "RL_N3_EVAL.json").read_text())["c4_c6_reuse_cells"]
    within = [(c["case_id"], c["rtol"]) for c in n3 if c["frozen_best_external"]["bdf_wall_ratio_vs_frozen_best"] <= 1.25]
    claim = next(n for n in run["nodes"] if n["node_id"] == "RL-N3")["claims"][0]["statement"]
    check(
        "RL-N3: the cells within 1.25x are the 1e-6 cells of C5 and C6; the claim names the 1e-8 cells",
        within == [("C5_brusselator_2d_sparse_n2048", 1e-06), ("C6_brusselator_2d_sparse_n4096", 1e-06)]
        and "C5 1e-8 1.251x" in claim
        and "C6 1e-8 1.2503x" in claim,
        within,
    )
    err = [c["sparse_bdf_reuse"]["nominal_rel_l2_err"] / c["same_process_rodas5p_prepared_sparse"]["nominal_rel_l2_err"] for c in n3]
    lo, hi = derived["rl_n3_bdf_over_rodas5p_err_range"]
    check("derived RL-N3 error-ratio range", close(min(err), lo) and close(max(err), hi), (min(err), max(err)))

    # 11. Lint summary and the provenance of the ten new lints (AF-7b)
    lint = json.loads((HERE / "data" / "host_lint_summary.json").read_text())
    new = lint["clippy"]["rodas5p-integrators"]["new_at_head"]
    absent_at_base = git("cat-file", "-e", f"{AUDITED_BASE}:{new['file']}").returncode != 0
    check(
        "ten new lints, all in a file the audited unit added",
        new["count"] == 10 == len(new["items"]) and absent_at_base
        and lint["clippy"]["rodas5p-integrators"]["errors_lib"] == 94
        and lint["clippy"]["rodas5p-integrators"]["baseline"]["errors_lib"] == 84,
    )

    # 12. No #[ignore] added or removed by the audited unit
    diff = git("diff", AUDITED_BASE, AUDITED_HEAD, "--", "*.rs").stdout.splitlines()
    added = [d for d in diff if d.startswith("+") and "#[ignore" in d]
    removed = [d for d in diff if d.startswith("-") and "#[ignore" in d]
    check("audited unit adds or removes no #[ignore]", not added and not removed, (len(added), len(removed)))

    # 13. Failure-signature scan of the audited unit's records (AC-12)
    scan = git(
        "grep", "-l", "-e", "unwritten or nonfinite", "-e", "fatal callback", AUDITED_HEAD, "--",
        "research/referee_exec_20261207", "research/vigilode_release/20261207_adversarial_r2", "benchmarks/adversarial_r2",
    )
    hits = sorted({line.split(":", 1)[1] for line in scan.stdout.splitlines() if ":" in line})
    check(
        "failure signature appears only in RL-N16's records",
        hits == ["research/referee_exec_20261207/RL-N16/STAGE_EVAL_SUMMARY.json", "research/referee_exec_20261207/RL-N16/STAGE_EVAL_TABLE.md"],
        hits,
    )

    # 14. The diagnostic binary is declared
    cargo = (ROOT / "benchmarks/referee_20261207/runner/Cargo.toml").read_text()
    check("cusp1d_audit is a declared [[bin]]", 'name = "cusp1d_audit"' in cargo and "src/bin/cusp1d_audit.rs" in cargo)

    # 15. Scope, where it can be judged
    head = git("rev-parse", "HEAD").stdout.strip()
    parent = git("rev-parse", "HEAD^").stdout.strip()
    if head == AUDITED_HEAD:
        changed = git("diff", "--name-only", AUDITED_HEAD).stdout.split()
        changed += git("ls-files", "--others", "--exclude-standard").stdout.split()
        scope = "working tree on the audited head"
    elif parent == AUDITED_HEAD:
        changed = git("diff", "--name-only", AUDITED_HEAD, "HEAD").stdout.split()
        scope = "audit commit"
    else:
        changed, scope = None, "skipped: HEAD is a later commit"
    if changed is not None:
        outside = [p for p in changed if not p.startswith(ALLOWED_SCOPE)]
        check(f"scope ({scope}): only this unit and the cusp1d binary", bool(changed) and not outside, outside)

    status = "PASS" if all(c["ok"] for c in checks) else "FAIL"
    print(json.dumps({
        "schema": "vigilode.referee-exec-audit-20261208.verify.v1",
        "status": status,
        "checks": len(checks),
        "scope": scope,
        "failed": [c for c in checks if not c["ok"]],
    }, indent=1))
    return 0 if status == "PASS" else 1


if __name__ == "__main__":
    sys.exit(main())
