#!/usr/bin/env python3
"""Verifier for unit VIGILODE-REFEREE-EXEC-FIX-20261208 (Python stdlib only)."""
import hashlib
import json
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
BASE_COMMIT = "af020d3eff7fa82bec8a1bbcf1e7403a71171d83"
GOVERNANCE = {
    "official_release": "HOLD",
    "original_G0_achieved": False,
    "production_default_changed": False,
    "no_wave07": True,
    "timing_authority": "diagnostic_only",
    "external_wins_substitute_for_G0": False,
}
VALID_CLAIM_STATUSES = {"D", "I", "A", "T", "N", "P", "C", "O"}
READONLY_PATHS = [
    "research/referee_exec_20261207",
    "research/referee_loop_20261207",
    "research/referee_exec_audit_20261208",
    "benchmarks/adversarial_v03_exp2",
    "research/vigilode_release/20261205_full_gate",
    "research/vigilode_release/20261206_blockers",
    "research/vigilode_release/20261206_owner_decisions",
    "research/vigilode_release/20261206_adversarial_bench",
    "research/vigilode_release/20261207_adversarial_r2",
    "crates/vigilode-bench",
    "crates/vigilode/src/fd.rs",
    "crates/vigilode/src/error.rs",
    "Cargo.lock",
    "benchmarks/adversarial_r2/rust_runner/Cargo.lock",
    "benchmarks/referee_20261207/runner/Cargo.lock",
    "rust-toolchain.toml",
    "CLAUDE.md",
    ".claude",
    ".github",
    "tools/agent_gate.py",
    "research/LEDGER.jsonl",
    "benchmarks/adversarial_r2/rust_runner/src/bin/rl_n16_stage_eval.rs",
    "benchmarks/adversarial_r2/rust_runner/src/bin/rl_n3_eval.rs",
    "benchmarks/adversarial_r2/rust_runner/src/bin/rl_n13_eval.rs",
    "benchmarks/adversarial_r2/rust_runner/src/bin/rl_n15_eval.rs",
    "benchmarks/referee_20261207/runner/src/bin/cusp1d_audit.rs",
    "crates/rodas5p-integrators/tests/alg01_coupled_stage_target.rs",
    "crates/rodas5p-integrators/tests/alg04_alg06.rs",
]

checks = []


def check(name, ok, detail=""):
    checks.append({"name": name, "ok": bool(ok), "detail": str(detail)[:400]})


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def run_cmd(cmd):
    return subprocess.run(cmd, cwd=str(ROOT), capture_output=True, text=True)


def main():
    run_doc = json.loads((HERE / "RUN.json").read_text())
    corr_doc = json.loads((HERE / "CORRECTIONS.json").read_text())

    # 1. Governance checks
    check("RUN.json governance unchanged", run_doc.get("governance") == GOVERNANCE, run_doc.get("governance"))
    check("CORRECTIONS.json governance unchanged", corr_doc.get("governance") == GOVERNANCE, corr_doc.get("governance"))
    check("RUN.json unit identity", run_doc.get("unit") == "VIGILODE-REFEREE-EXEC-FIX-20261208")
    check("RUN.json base_commit", run_doc.get("base_commit") == BASE_COMMIT)

    # 2. Immutable pins check (60/60)
    pin_res = run_cmd([
        sys.executable,
        "research/vigilode_release/20261206_owner_decisions/scripts/verify_immutable_pins.py",
    ])
    pin_ok = False
    pin_detail = pin_res.stderr or pin_res.stdout
    if pin_res.returncode == 0:
        try:
            pin_json = json.loads(pin_res.stdout)
            pin_ok = pin_json.get("all_match") is True and pin_json.get("total_checked_unique_files") == 60
            pin_detail = f"{pin_json.get('total_checked_unique_files')}/60 mismatch={pin_json.get('mismatch_count')}"
        except Exception as exc:
            pin_detail = str(exc)
    check("immutable_pins 60/60", pin_ok, pin_detail)

    # 3. Read-only paths untouched relative to BASE_COMMIT
    existing_ro = [p for p in READONLY_PATHS if (ROOT / p).exists()]
    diff_res = run_cmd(["git", "diff", BASE_COMMIT, "--name-only", "--", *existing_ro])
    changed_ro = [line for line in diff_res.stdout.splitlines() if line.strip()]
    check("readonly paths untouched vs base", diff_res.returncode == 0 and not changed_ro, changed_ro)

    # 3b. Owner-approved OQ-6 edit to AGENTS.md preserves entire prior AGENTS.md byte-for-byte
    agents_text = (ROOT / "AGENTS.md").read_text()
    base_agents = run_cmd(["git", "show", f"{BASE_COMMIT}:AGENTS.md"])
    oq6_header = "# Standing holdout and independent-review rule (2026-12-08 Asia/Seoul, OQ-6)"
    oq6_rule = "A `BLOCKER` or `MAJOR` finding of an independent review that bears on an owner approval goes back to the owner before any holdout"
    agents_suffix_ok = (
        base_agents.returncode == 0
        and "\n---\n\n" in agents_text
        and agents_text.split("\n---\n\n", 1)[1] == base_agents.stdout
    )
    check(
        "AGENTS.md OQ-6 standing rule prepended with byte-identical prior content",
        agents_text.startswith(oq6_header) and (oq6_rule in agents_text) and agents_suffix_ok,
    )

    # 3c. Owner follow-up decision records
    od_path = HERE / "OWNER_DECISIONS_20261208_FOLLOWUP.json"
    od_ok = False
    if od_path.is_file():
        od = json.loads(od_path.read_text())
        od_ok = od.get("governance") == GOVERNANCE and all(
            k in od.get("decisions", {}) for k in ("OQ-1", "OQ-2", "OQ-5", "OQ-6")
        )
    check("OWNER_DECISIONS_20261208_FOLLOWUP.json valid and governance unchanged", od_ok)

    oq7_path = HERE / "OWNER_DECISIONS_20261208_OQ7.json"
    oq7_ok = False
    if oq7_path.is_file():
        oq7 = json.loads(oq7_path.read_text())
        oq7_ok = (
            oq7.get("governance") == GOVERNANCE
            and oq7.get("decisions", {}).get("OQ-7_fix", {}).get("selected_option") == "a_recommended"
            and oq7.get("decisions", {}).get("default_mass_route_promotion_timing", {}).get("deferred_until")
            == "post_adversarial_benchmarking"
        )
    check("OWNER_DECISIONS_20261208_OQ7.json valid and governance unchanged", oq7_ok)

    # 4. CORRECTIONS.json structural & verbatim checks
    seen_ids = set()
    for entry in corr_doc.get("entries", []):
        eid = entry.get("id", "<missing>")
        check(f"correction {eid} unique id", eid not in seen_ids, eid)
        seen_ids.add(eid)
        status = entry.get("claim_status")
        check(f"correction {eid} valid claim_status", status in VALID_CLAIM_STATUSES, status)
        target = entry.get("target", {})
        tpath = ROOT / target.get("file", "")
        orig = entry.get("original", "")
        t_exists = tpath.is_file()
        verbatim_ok = t_exists and bool(orig) and (orig in tpath.read_text())
        check(f"correction {eid} verbatim original in target", verbatim_ok, target)
        ev = entry.get("evidence", [])
        ev_ok = isinstance(ev, list) and len(ev) > 0 and all((ROOT / p).exists() for p in ev)
        check(f"correction {eid} evidence paths exist", ev_ok, ev)

    # 5. Per-item data file SHA-256 & claim status checks
    items = run_doc.get("items", {})
    for item_id, block in items.items():
        for claim in block.get("claims", []):
            cid = claim.get("id", "<missing>")
            st = claim.get("status")
            check(f"{item_id} claim {cid} valid status", st in VALID_CLAIM_STATUSES, st)
        for rel_path, expected_sha in block.get("data_files", {}).items():
            fpath = ROOT / rel_path
            actual_sha = sha256_file(fpath) if fpath.is_file() else None
            check(f"{item_id} sha256 {rel_path}", actual_sha == expected_sha, actual_sha or "missing")

    # 6. Headline number recomputations per completed item
    if "AF-7" in items:
        af7 = items["AF-7"]
        cm_path = ROOT / "research/referee_exec_fix_20261208/AF-7/clippy_multiset_check.json"
        if cm_path.is_file():
            cm = json.loads(cm_path.read_text())
            check(
                "AF-7b clippy 84 baseline multiset match",
                cm.get("after_total") == 84
                and cm.get("after_sparse_bdf_reuse") == 0
                and cm.get("baseline_multiset_equal") is True,
                cm,
            )
        p_path = ROOT / "research/referee_exec_fix_20261208/AF-7/rl_n3_deterministic_parity.json"
        if p_path.is_file():
            parity = json.loads(p_path.read_text())
            check("AF-7b rl_n3 deterministic parity exact", parity.get("exact_match") is True, parity.get("mismatches"))
        fe_text = (ROOT / "crates/vigilode/src/selection/frontend.rs").read_text()
        check(
            "AF-7d METHOD_CATALOG_VERSION updated",
            'pub const METHOD_CATALOG_VERSION: &str = "rl-exec-2026-12-07";' in fe_text,
        )
        check("AF-7 counts match", af7.get("counts", {}).get("clippy_after_total") == 84, af7.get("counts"))

    if "AF-1" in items:
        r2_path = ROOT / "research/referee_exec_fix_20261208/AF-1/STAGE_EVAL_SUMMARY_R2.json"
        r1_path = ROOT / "research/referee_exec_20261207/RL-N16/STAGE_EVAL_SUMMARY.json"
        if r2_path.is_file() and r1_path.is_file():
            r2 = json.loads(r2_path.read_text())
            r1 = json.loads(r1_path.read_text())
            r1_arms = {a["arm"]: a for a in r1["arms"]}
            r2_arms = {a["arm"]: a for a in r2["arms"]}
            driver_diff = []
            for arm, a1 in r1_arms.items():
                if arm == "RL_N2_REG":
                    continue
                if r2_arms.get(arm) != a1:
                    driver_diff.append(arm)
            check("AF-1 driver-level arms field-for-field equal to RL-N16", not driver_diff, driver_diff)
            reg2 = r2_arms.get("RL_N2_REG", {})
            reg1 = r1_arms.get("RL_N2_REG", {})
            unchanged_keys = [
                k for k in reg1.keys()
                if k.startswith(("vr1b_", "d7_", "d6_"))
            ]
            reg_vr_eq = all(reg2.get(k) == reg1.get(k) for k in unchanged_keys)
            check("AF-1 RL_N2_REG VR1-B/D6/D7 equal committed RL-N16", reg_vr_eq)
            check(
                "AF-1 RL_N2_REG cusp1d_ok and JVPs recomputed",
                reg2.get("cusp1d_ok") is True
                and reg2.get("cusp1d_jvps") == 161454
                and reg2.get("passes_all_registered_accuracy_and_budget") is True,
                {k: reg2.get(k) for k in ("cusp1d_ok", "cusp1d_jvps", "cusp1d_attempts", "passes_all_registered_accuracy_and_budget")},
            )
            probe_path = ROOT / "research/referee_exec_fix_20261208/AF-1/CUSP1D_REG_PROBE.json"
            if probe_path.is_file():
                probe = json.loads(probe_path.read_text())
                check(
                    "AF-1 cusp1d probe matches RL_N2_REG counters and budget_exhausted <= 11",
                    probe.get("accepted_steps") == 547
                    and probe.get("rejected_steps") == 306
                    and probe.get("jvp_evaluations") == 161454
                    and isinstance(probe.get("budget_exhausted_solves"), int)
                    and probe["budget_exhausted_solves"] <= 11,
                    probe,
                )

    if "AF-2" in items:
        d67_path = ROOT / "research/referee_exec_fix_20261208/AF-2/D6_D7_ERRORS_R2.json"
        alg04_path = ROOT / "research/referee_exec_fix_20261208/AF-2/ALG04_LINEAGE_RESULTS.json"
        if d67_path.is_file():
            d67 = json.loads(d67_path.read_text())
            check("AF-2 D6_D7_ERRORS_R2 has D6 and D7", "D6_c5_fisher_kpp_n200" in d67.get("problems", {}) and "D7_adr_2d_mf_n4096" in d67.get("problems", {}))
        if alg04_path.is_file():
            alg04 = json.loads(alg04_path.read_text())
            l2_wp = alg04.get("reported", {}).get("arms", {}).get("l2_coupled", {}).get("would_pass", {})
            repro_fail = any(l2_wp.get(k) is False for k in ("2_accuracy", "3_ladders", "4_robustness"))
            check("AF-2 ALG04 L2Coupled lineage verdict consistent with RUN.json", items["AF-2"].get("lineage_failure_reproduced") == repro_fail, l2_wp)

    if "AF-5" in items:
        alloc_path = ROOT / "research/referee_exec_fix_20261208/AF-5/POST_EDIT_ALLOC_PARITY_RECEIPT.json"
        if alloc_path.is_file():
            ap = json.loads(alloc_path.read_text())
            zero_ok = all(
                row.get("alloc_requests") == 0 and row.get("alloc_bytes") == 0
                for row in ap.get("mass_dense_steady_cycles", [])
            )
            check("AF-5 mass_dense 0/0 allocs at n=65,128,256", zero_ok, ap.get("mass_dense_steady_cycles"))
            check("AF-5 bit-identity all pass", ap.get("all_bit_identical") is True, ap.get("bit_identity_summary"))
        draft_path = ROOT / "research/referee_exec_fix_20261208/AF-5/prereg_draft/MASS_FAST_PROMOTION_GATE_R2_DRAFT.json"
        if draft_path.is_file():
            draft = json.loads(draft_path.read_text())
            check(
                "AF-5 draft gate DRAFT_NOT_FROZEN and governance preserved",
                draft.get("status") == "DRAFT_NOT_FROZEN" and draft.get("governance") == GOVERNANCE,
                draft.get("status"),
            )

        # Frozen Attempt 2 gate & holdout hygiene verification
        prereg_r2_path = HERE / "AF-5/prereg_r2/MASS_FAST_PROMOTION_GATE_R2.json"
        verdict_r2_path = HERE / "AF-5/prereg_r2/VERDICT_R2.json"
        runs_r2_path = HERE / "AF-5/prereg_r2/confirmatory/CONFIRMATORY_RUNS.jsonl"
        verdict_script = HERE / "AF-5/prereg_r2/verdict_mass_gate_r2.py"
        if prereg_r2_path.is_file():
            pr2 = json.loads(prereg_r2_path.read_text())
            hashes_ok = all(
                (ROOT / entry["path"]).is_file() and sha256_file(ROOT / entry["path"]) == entry["sha256"]
                for entry in pr2.get("frozen_script_hashes", {}).values()
            )
            check(
                "AF-5 Attempt 2 gate FROZEN, governance preserved, and 5 frozen script hashes match",
                pr2.get("status") == "FROZEN"
                and pr2.get("governance") == GOVERNANCE
                and pr2.get("confirmatory_dir_absent_at_freeze") is True
                and hashes_ok,
                pr2.get("status"),
            )
            freeze_sha = items["AF-5"].get("confirmatory_gate_freeze_commit", "")
            exec_sha = items["AF-5"].get("confirmatory_gate_execution_commit", "")
            if freeze_sha and exec_sha:
                has_prereg = run_cmd([
                    "git", "cat-file", "-e",
                    f"{freeze_sha}:research/referee_exec_fix_20261208/AF-5/prereg_r2/MASS_FAST_PROMOTION_GATE_R2.json",
                ])
                has_conf = run_cmd([
                    "git", "cat-file", "-e",
                    f"{freeze_sha}:research/referee_exec_fix_20261208/AF-5/prereg_r2/confirmatory",
                ])
                crates_unchanged = run_cmd(["git", "diff", "--quiet", freeze_sha, exec_sha, "--", "crates/"])
                check(
                    "AF-5 Attempt 2 freeze commit had gate JSON, lacked confirmatory/, and crates/ stayed unchanged through exec commit",
                    has_prereg.returncode == 0 and has_conf.returncode != 0 and crates_unchanged.returncode == 0,
                    f"prereg={has_prereg.returncode} conf={has_conf.returncode} crates_diff={crates_unchanged.returncode}",
                )
        if verdict_r2_path.is_file() and runs_r2_path.is_file() and verdict_script.is_file():
            committed_v = json.loads(verdict_r2_path.read_text())
            with tempfile.TemporaryDirectory() as td:
                tmp_out = Path(td) / "VERDICT_RECOMPUTED.json"
                re_res = run_cmd([
                    sys.executable,
                    str(verdict_script),
                    "--prereg", str(prereg_r2_path),
                    "--runs", str(runs_r2_path),
                    "--output", str(tmp_out),
                    "--root", str(ROOT),
                ])
                recomputed_v = json.loads(tmp_out.read_text()) if re_res.returncode == 0 and tmp_out.is_file() else None
            check(
                "AF-5 VERDICT_R2 recomputed identically by frozen script with G-MF-10/REF-DISPUTE PASS",
                recomputed_v == committed_v
                and committed_v.get("governance") == GOVERNANCE
                and committed_v.get("items", {}).get("G-MF-10", {}).get("status") == "PASS"
                and committed_v.get("items", {}).get("REF-DISPUTE", {}).get("status") == "PASS"
                and committed_v.get("overall_verdict") == items["AF-5"].get("confirmatory_overall_verdict"),
                committed_v.get("overall_verdict"),
            )
        rc_path = HERE / "AF-5/prereg_r2/G_MF_5_N192_ROOT_CAUSE.json"
        if rc_path.is_file():
            rc = json.loads(rc_path.read_text())
            check("AF-5 G-MF-5 root cause receipt valid and governance unchanged", rc.get("governance") == GOVERNANCE)
        qt_path = HERE / "AF-5/prereg_r2/QUIET_PAIRED_TIMING_ATTEMPTS.json"
        if qt_path.is_file():
            qt = json.loads(qt_path.read_text())
            check(
                "AF-5 quiet paired timing receipt governance unchanged and 0 processes touched",
                qt.get("governance") == GOVERNANCE
                and qt.get("precondition", {}).get("processes_stopped_or_reniced") == 0
                and len(qt.get("attempts", [])) >= 1,
                qt.get("overall_status"),
            )

        # OQ-7(a) faer/rayon feature-unified zero-alloc receipt & Attempt 3 gate checks
        fr_path = HERE / "AF-5/FAER_RAYON_UNIFIED_ZERO_ALLOC_RECEIPT.json"
        if fr_path.is_file():
            fr = json.loads(fr_path.read_text())
            fr_ok = (
                fr.get("governance") == GOVERNANCE
                and fr.get("all_zero_alloc") is True
                and str(fr.get("runner_faer_global_parallelism", "")).startswith("Rayon(")
                and len(fr.get("pencils", [])) == 6
                and len(fr.get("integrations", [])) == 6
                and all(r.get("alloc_requests") == 0 and r.get("alloc_bytes") == 0 for r in fr.get("pencils", []))
                and all(r.get("alloc_requests") == 0 and r.get("alloc_bytes") == 0 for r in fr.get("integrations", []))
            )
            check("AF-5 OQ-7(a) faer/rayon feature-unified 0/0 alloc receipt at n=65,128,256", fr_ok, fr.get("runner_faer_global_parallelism"))

        prereg_r3_path = HERE / "AF-5/prereg_r3/MASS_FAST_PROMOTION_GATE_R3.json"
        verdict_r3_path = HERE / "AF-5/prereg_r3/VERDICT_R3.json"
        runs_r3_path = HERE / "AF-5/prereg_r3/confirmatory/CONFIRMATORY_RUNS.jsonl"
        verdict_r3_script = HERE / "AF-5/prereg_r3/verdict_mass_gate_r3.py"
        if prereg_r3_path.is_file():
            pr3 = json.loads(prereg_r3_path.read_text())
            hashes3_ok = all(
                (ROOT / entry["path"]).is_file() and sha256_file(ROOT / entry["path"]) == entry["sha256"]
                for entry in pr3.get("frozen_script_hashes", {}).values()
            )
            check(
                "AF-5 Attempt 3 gate FROZEN, governance preserved, and 5 frozen script hashes match",
                pr3.get("status") == "FROZEN"
                and pr3.get("governance") == GOVERNANCE
                and pr3.get("confirmatory_dir_absent_at_freeze") is True
                and hashes3_ok,
                pr3.get("status"),
            )
            freeze3_sha = items["AF-5"].get("attempt3_gate_freeze_commit", "")
            if freeze3_sha:
                has_prereg3 = run_cmd([
                    "git", "cat-file", "-e",
                    f"{freeze3_sha}:research/referee_exec_fix_20261208/AF-5/prereg_r3/MASS_FAST_PROMOTION_GATE_R3.json",
                ])
                has_conf3 = run_cmd([
                    "git", "cat-file", "-e",
                    f"{freeze3_sha}:research/referee_exec_fix_20261208/AF-5/prereg_r3/confirmatory",
                ])
                crates3_unchanged = run_cmd(["git", "diff", "--quiet", freeze3_sha, "--", "crates/"])
                check(
                    "AF-5 Attempt 3 freeze commit had gate JSON, lacked confirmatory/, and crates/ stayed unchanged",
                    has_prereg3.returncode == 0 and has_conf3.returncode != 0 and crates3_unchanged.returncode == 0,
                    f"prereg={has_prereg3.returncode} conf={has_conf3.returncode} crates_diff={crates3_unchanged.returncode}",
                )
        if verdict_r3_path.is_file() and runs_r3_path.is_file() and verdict_r3_script.is_file():
            committed_v3 = json.loads(verdict_r3_path.read_text())
            with tempfile.TemporaryDirectory() as td:
                tmp_out3 = Path(td) / "VERDICT_R3_RECOMPUTED.json"
                re_res3 = run_cmd([
                    sys.executable,
                    str(verdict_r3_script),
                    "--prereg", str(prereg_r3_path),
                    "--runs", str(runs_r3_path),
                    "--output", str(tmp_out3),
                    "--root", str(ROOT),
                ])
                recomputed_v3 = json.loads(tmp_out3.read_text()) if re_res3.returncode == 0 and tmp_out3.is_file() else None
            all_11_pass = all(
                v.get("status") == "PASS" for v in committed_v3.get("items", {}).values()
            ) and len(committed_v3.get("items", {})) == 11
            check(
                "AF-5 VERDICT_R3 recomputed identically by frozen script with 11/11 PASS and promotion deferred",
                recomputed_v3 == committed_v3
                and committed_v3.get("governance") == GOVERNANCE
                and committed_v3.get("overall_verdict") == "PASS"
                and all_11_pass
                and committed_v3.get("promotion_decision_status") == "DEFERRED_UNTIL_POST_ADVERSARIAL_BENCHMARKING_PER_OQ7"
                and committed_v3.get("overall_verdict") == items["AF-5"].get("attempt3_overall_verdict"),
                committed_v3.get("overall_verdict"),
            )
        qt3_path = HERE / "AF-5/prereg_r3/QUIET_PAIRED_TIMING_ATTEMPTS_R3.json"
        if qt3_path.is_file():
            qt3 = json.loads(qt3_path.read_text())
            check(
                "AF-5 Attempt 3 quiet paired timing receipt governance unchanged and 0 processes touched",
                qt3.get("governance") == GOVERNANCE
                and qt3.get("precondition", {}).get("processes_stopped_or_reniced") == 0
                and len(qt3.get("attempts", [])) >= 1,
                qt3.get("overall_status"),
            )

    if "AF-3" in items:
        att_path = ROOT / "research/referee_exec_fix_20261208/AF-3/QUIET_PRECONDITION_ATTEMPTS.json"
        if att_path.is_file():
            att = json.loads(att_path.read_text())
            check("AF-3 quiet precondition attempts recorded", len(att.get("attempts", [])) >= 1)
        sc_path = ROOT / "research/referee_exec_fix_20261208/AF-3/DETERMINISTIC_PARITY_SELFCHECK.json"
        if sc_path.is_file():
            sc = json.loads(sc_path.read_text())
            check(
                "AF-3 deterministic parity selfcheck PASS and governance unchanged",
                sc.get("governance") == GOVERNANCE and sc.get("all_deterministic_checks_pass") is True,
                sc.get("rl_n15_single_arm_r2", {}).get("peer_1t_vs_6t_bit_identical"),
            )

    post_oq7 = run_doc.get("post_oq7_adversarial_r2")
    if isinstance(post_oq7, dict):
        check("post_oq7_adversarial_r2 governance unchanged", post_oq7.get("governance") == GOVERNANCE)
        for rel_path, expected_sha in post_oq7.get("data_files", {}).items():
            fpath = ROOT / rel_path
            actual_sha = sha256_file(fpath) if fpath.is_file() else None
            check(f"post_oq7_adversarial_r2 sha256 {rel_path}", actual_sha == expected_sha, actual_sha or "missing")

        sel_path = HERE / "ADV_R2_POST_OQ7/POST_OQ7_R2_SELFTEST_AND_PARITY.json"
        if sel_path.is_file():
            sel = json.loads(sel_path.read_text())
            check(
                "post_oq7 R2 selftest and 5-ecosystem parity all_pass",
                sel.get("governance") == GOVERNANCE and sel.get("all_pass") is True,
                {k: v.get("ok") for k, v in sel.get("checks", {}).items()},
            )

        mass_path = HERE / "ADV_R2_POST_OQ7/MASS_DAE_CROSS_SOLVER_DETERMINISTIC.json"
        if mass_path.is_file():
            mass = json.loads(mass_path.read_text())
            ms = mass.get("summary", {})
            check(
                "post_oq7 9-arm Mass-DAE deterministic audit valid, no wall claims, 12/12 complete, alloc reduced, G-MF-3/4 work PASS",
                mass.get("governance") == GOVERNANCE
                and mass.get("wall_clock_claims_included") is False
                and ms.get("all_12_vigilode_reg_mass_fast_complete_ok") is True
                and ms.get("all_12_cells_end_to_end_alloc_strictly_reduced_vs_default") is True
                and ms.get("all_8_e1_e2_cells_strict_work_le_default") is True
                and ms.get("all_12_cells_within_g_mf_3_4_work_bounds") is True,
                ms,
            )

        qt_adv_path = HERE / "ADV_R2_POST_OQ7/QUIET_MASS_ADVERSARIAL_TIMING.json"
        if qt_adv_path.is_file():
            qt_adv = json.loads(qt_adv_path.read_text())
            check(
                "post_oq7 quiet mass adversarial timing receipt governance unchanged and 0 processes touched",
                qt_adv.get("governance") == GOVERNANCE
                and qt_adv.get("precondition", {}).get("processes_stopped_or_reniced") == 0
                and len(qt_adv.get("attempts", [])) >= 1,
                qt_adv.get("overall_status"),
            )

    concise = run_doc.get("concise_cross_solver_bench_20261208")
    if isinstance(concise, dict):
        check("concise_cross_solver_bench_20261208 governance unchanged", concise.get("governance") == GOVERNANCE)
        for rel_path, expected_sha in concise.get("data_files", {}).items():
            fpath = ROOT / rel_path
            actual_sha = sha256_file(fpath) if fpath.is_file() else None
            check(f"concise_cross_solver_bench sha256 {rel_path}", actual_sha == expected_sha, actual_sha or "missing")

        cs_path = HERE / "CONCISE_CROSS_SOLVER_BENCH_20261208/CONCISE_CROSS_SOLVER_SUMMARY.json"
        if cs_path.is_file():
            cs = json.loads(cs_path.read_text())
            css = cs.get("summary", {})
            non_conflation_ok = (cs.get("live_quiet_timing_admitted") is True) or (
                cs.get("busy_host_wall_clock_ranking_claimed") is False
            )
            check(
                "concise_cross_solver_bench valid, 10 cases, all VigilODE arms COMPLETE_OK, E4 9/9 events, no busy-host wall claims",
                cs.get("governance") == GOVERNANCE
                and non_conflation_ok
                and css.get("total_cases") == 10
                and css.get("all_vigilode_arms_complete_ok") is True
                and css.get("e4_vigilode_9_of_9_events_ok") is True,
                css,
            )

    head_qual = run_doc.get("full_suite_and_primary_gates_head_20261208")
    if isinstance(head_qual, dict):
        check(
            "full_suite_and_primary_gates_head_20261208 governance unchanged",
            head_qual.get("governance") == GOVERNANCE,
        )
        for rel_path, expected_sha in head_qual.get("data_files", {}).items():
            fpath = ROOT / rel_path
            actual_sha = sha256_file(fpath) if fpath.is_file() else None
            check(
                f"full_suite_head_20261208 sha256 {rel_path}",
                actual_sha == expected_sha,
                actual_sha or "missing",
            )

        pg_path = HERE / "FULL_SUITE_HEAD_20261208/PRIMARY_GATES_HEAD_RECEIPT.json"
        if pg_path.is_file():
            pg = json.loads(pg_path.read_text())
            check(
                "head primary gates 14/14 PASS and governance unchanged",
                pg.get("governance") == GOVERNANCE
                and pg.get("all_passed") is True
                and pg.get("passed_count") == 14
                and pg.get("total_checks") == 14,
                {"passed": pg.get("passed_count"), "total": pg.get("total_checks"), "status": pg.get("status")},
            )

        fs_path = HERE / "FULL_SUITE_HEAD_20261208/FULL_LABELED_SUITE_HEAD_RECEIPT.json"
        if fs_path.is_file():
            fs = json.loads(fs_path.read_text())
            check(
                "head full labeled suite 6/6 entries PASS, exact 5/5 expected-red match, 0 unexpected, 0 compile errors",
                fs.get("governance") == GOVERNANCE
                and fs.get("status") == "PASS"
                and fs.get("exact_expected_red_match") is True
                and fs.get("unexpected_reds") == []
                and fs.get("missing_expected_reds") == []
                and len(fs.get("crates", [])) == 6
                and fs.get("totals", {}).get("any_compile_error") is False
                and fs.get("totals", {}).get("expected_reds_count") == 5,
                fs.get("totals"),
            )

        sp_path = HERE / "FULL_SUITE_HEAD_20261208/SPATIAL_58_HEAD_RECEIPT.json"
        if sp_path.is_file():
            sp = json.loads(sp_path.read_text())
            check(
                "head OD-3 sharded spatial_adjoint_contracts 58/58 PASS and bijection_ok",
                sp.get("status") == "PASS_58_OF_58_MEASUREMENT_SHARDED"
                and sp.get("all_58_passed") is True
                and sp.get("bijection_check", {}).get("bijection_ok") is True
                and sp.get("counts", {}).get("passed") == 58,
                {"status": sp.get("status"), "counts": sp.get("counts")},
            )

        hs_path = HERE / "FULL_SUITE_HEAD_20261208/HEAD_QUALIFICATION_SUMMARY.json"
        if hs_path.is_file():
            hs = json.loads(hs_path.read_text())
            live_crates_tree = run_cmd(["git", "rev-parse", "HEAD:crates"]).stdout.strip()
            check(
                "head qualification summary valid, B-P1 closed, primary gates & OD-3 reverified, worktree clean, crates tree matches HEAD:crates",
                hs.get("governance") == GOVERNANCE
                and hs.get("b_p1_closed") is True
                and hs.get("primary_gates_head_reverified") is True
                and hs.get("od3_spatial_58_head_reverified") is True
                and hs.get("worktree_tracked_files_clean") is True
                and hs.get("official_release_qualified") is False
                and hs.get("crates_tree_sha") == head_qual.get("tested_crates_tree_sha")
                and live_crates_tree == head_qual.get("tested_crates_tree_sha"),
                {"crates_tree_sha": hs.get("crates_tree_sha"), "live_crates_tree": live_crates_tree},
            )

    qcamp = run_doc.get("quiet_host_campaign_20261209")
    if isinstance(qcamp, dict):
        check(
            "quiet_host_campaign_20261209 governance unchanged",
            qcamp.get("governance") == GOVERNANCE,
        )
        for rel_path, expected_sha in qcamp.get("data_files", {}).items():
            fpath = ROOT / rel_path
            actual_sha = sha256_file(fpath) if fpath.is_file() else None
            check(
                f"quiet_host_campaign_20261209 sha256 {rel_path}",
                actual_sha == expected_sha,
                actual_sha or "missing",
            )

        q_af5_path = HERE / "QUIET_HOST_CAMPAIGN_20261209/AF5_S8_PAIRED_IDLE_HOST.json"
        if q_af5_path.is_file():
            q_af5 = json.loads(q_af5_path.read_text())
            check(
                "quiet campaign AF-5 S=8 strict R1 8/8 PASS, 5/5 >= 1.15x LCL, governance unchanged",
                q_af5.get("governance") == GOVERNANCE
                and q_af5.get("strict_r1_all_8_quiet_pass") is True
                and q_af5.get("sessions_executed_count") == 8
                and q_af5.get("summary", {}).get("valid_sessions") == 8
                and q_af5.get("summary", {}).get("cells_passing_1_15_lcl") == 5,
                q_af5.get("summary", {}).get("corpus_geo_mean_median_speedup"),
            )

        q_adv_path = HERE / "QUIET_HOST_CAMPAIGN_20261209/ADV_R2_MASS_9ARM_IDLE_HOST.json"
        if q_adv_path.is_file():
            q_adv = json.loads(q_adv_path.read_text())
            check(
                "quiet campaign ADV_R2 9-arm Mass-DAE 9/9 cells recorded with E3 dispute quarantine",
                q_adv.get("governance") == GOVERNANCE
                and q_adv.get("cells_count") == 9
                and q_adv.get("protocol", {}).get("e3_reference_dispute_quarantined") is True,
                q_adv.get("cells_count"),
            )

        q_n13_path = HERE / "QUIET_HOST_CAMPAIGN_20261209/AF3_RL_N13_IDLE_HOST.json"
        if q_n13_path.is_file():
            q_n13 = json.loads(q_n13_path.read_text())
            check(
                "quiet campaign RL-N13 parity <= 1e-11 and L-0331 >= 1.5x on D1 and D7",
                q_n13.get("governance") == GOVERNANCE
                and q_n13.get("all_parity_ok_le_1e11") is True
                and q_n13.get("all_meets_l0331_1_5x_vs_fast_1t") is True,
                {k: v.get("speedup_6t_over_fast_1t") for k, v in q_n13.get("cases", {}).items()},
            )

        q_n15_path = HERE / "QUIET_HOST_CAMPAIGN_20261209/AF3_RL_N15_IDLE_HOST.json"
        if q_n15_path.is_file():
            q_n15 = json.loads(q_n15_path.read_text())
            check(
                "quiet campaign RL-N15 Peer 1T==6T bit-identical FNV-1a and 8-rtol WPD recorded",
                q_n15.get("governance") == GOVERNANCE
                and q_n15.get("peer_1t_vs_6t_fnv1a_match") is True
                and len(q_n15.get("wpd_peer_6t", [])) == 8
                and len(q_n15.get("wpd_rodas5p_1t", [])) == 8,
                q_n15.get("peer_6t_over_1t_median_speedup"),
            )

        q_n1_path = HERE / "QUIET_HOST_CAMPAIGN_20261209/AF3_RL_N1_IDLE_HOST.json"
        if q_n1_path.is_file():
            q_n1 = json.loads(q_n1_path.read_text())
            check(
                "quiet campaign RL-N1 14/14 cells recorded with provisional threshold label",
                q_n1.get("governance") == GOVERNANCE
                and q_n1.get("cells_recorded") == 14
                and q_n1.get("verdict") == "NUMBERS_REPORTED_PROVISIONAL_THRESHOLD",
                {"q8": q_n1.get("q8_quotable_cells"), "w5": q_n1.get("within_5pct_of_frozen_median_cells")},
            )

        q_par_path = HERE / "QUIET_HOST_CAMPAIGN_20261209/r2_model_cost/MODEL_PARITY_R2.json"
        if q_par_path.is_file():
            q_par = json.loads(q_par_path.read_text())
            check(
                "quiet campaign R2 5-ecosystem model parity 34/34 PASS",
                q_par.get("governance") == GOVERNANCE
                and q_par.get("all_pass") is True
                and q_par.get("cases_checked") == 34,
                q_par.get("max_f_probe_rel_err"),
            )

        q_sum_path = HERE / "QUIET_HOST_CAMPAIGN_20261209/IDLE_HOST_CAMPAIGN_SUMMARY.json"
        if q_sum_path.is_file():
            q_sum = json.loads(q_sum_path.read_text())
            live_crates_tree = run_cmd(["git", "rev-parse", "HEAD:crates"]).stdout.strip()
            check(
                "quiet campaign summary PASS, governance unchanged, crates tree matches HEAD:crates",
                q_sum.get("governance") == GOVERNANCE
                and q_sum.get("status") == "PASS"
                and q_sum.get("crates_tree_sha") == qcamp.get("tested_crates_tree_sha")
                and live_crates_tree == qcamp.get("tested_crates_tree_sha"),
                q_sum.get("status"),
            )

    failed = [c for c in checks if not c["ok"]]
    out = {
        "schema": "vigilode.referee-exec-fix-20261208.verify.v1",
        "status": "PASS" if not failed else "FAIL",
        "checks": len(checks),
        "failed": failed,
    }
    print(json.dumps(out, indent=2))
    sys.exit(0 if not failed else 1)


if __name__ == "__main__":
    main()
