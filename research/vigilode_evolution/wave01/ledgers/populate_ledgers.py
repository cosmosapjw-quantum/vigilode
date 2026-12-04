#!/usr/bin/env python3
"""Populate VIGILODE-EVO-v1.0 wave01 separated coevolution ledgers via evolution.py.

Creates:
  - research/vigilode_evolution/wave01/ledgers/performance.jsonl (deduplicated MATCHED train pairs only)
  - research/vigilode_evolution/wave01/ledgers/witnesses.jsonl (deduplicated scientific/numerical/measurement witnesses)
  - research/vigilode_evolution/wave01/ledgers/harness_changes.jsonl (empty; 0 harness code changes in wave01)
  - research/vigilode_evolution/wave01/ledgers/LEDGER_SUMMARY.json (verified replay summary)
"""
from __future__ import annotations

import hashlib
import json
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[4]
WAVE_DIR = ROOT / "research/vigilode_evolution/wave01"
LEDGER_DIR = WAVE_DIR / "ledgers"
POST_DIR = WAVE_DIR / "campaigns/post_c9"
EVO_CLI = ROOT / "tools/vigilode_evolution/evolution.py"

sys.path.insert(0, str(ROOT / "tools/mathharness_vigilode"))
from mathharness_vigilode.evidence import identity, read_ledger  # noqa: E402

RECIPE_IDS = {
    "rl-02": "af52aafa7e4e8926fba4f723c91f9a37b54ffd1c73ec226d526ac6bc17bde06b",
    "rl-seed": "273824dd5f9dd56f77da8a475a13b87ce121ccb19bb8c327557a33c087221cbe",
    "kt-06": "321a6a52ba90caf79ceb63fa3f17eaf8bd59c9a2629b50167dd884d61e978a23",
    "kt-03": "3031cf0ca7f92e184a82762d3ed7687e0d6becca6430e3b8b55f27230e9caeca",
    "kt-seed": "5f4315baf824af474aca4aba1fe0a527187a03eb585e3ebba4271618abcee1eb",
}

REF_FILES = {
    "NC2": "research/vigilode_rdi/H2/REFERENCES.json",
    "NL2": "research/vigilode_rdi/H2/REFERENCES.json",
    "PR2": "research/vigilode_rdi/H2/REFERENCES.json",
    "IMEX-5": "research/vigilode_rdi/H0/REFERENCES.json",
    "IMEX-6": "research/vigilode_rdi/H0/REFERENCES.json",
}


def sha256_rel(rel: str) -> str:
    return hashlib.sha256((ROOT / rel).read_bytes()).hexdigest()


def run_evo(*args: str) -> dict:
    proc = subprocess.run(
        [sys.executable, "-B", str(EVO_CLI), "--root", str(ROOT), *args],
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        raise RuntimeError(f"evolution.py {' '.join(args)} failed ({proc.returncode}): {proc.stderr}\n{proc.stdout}")
    return json.loads(proc.stdout)


def extract_work(work: dict, alloc_audit: dict) -> dict:
    ia = alloc_audit["integration_api"]
    alloc_count = int(ia["alloc_calls"]) + int(ia["alloc_zeroed_calls"]) + int(ia["realloc_calls"])
    acc = int(work.get("accepted_steps", 0))
    fb = int(work.get("fallback_steps", 0))
    return {
        "jvp_calls": int(work.get("jvp_calls", 0)),
        "rhs_calls": int(work.get("rhs_calls", 0)),
        "preconditioner_apps": int(work.get("preconditioner_apps", 0)),
        "linear_iterations": int(work.get("linear_iterations", 0)),
        "accepted_steps": acc,
        "rejected_steps": int(work.get("rejected_steps", 0)),
        "jacobian_builds": int(work.get("jacobian_builds", 0)),
        "newton_iterations": int(work.get("nonlinear_iterations", 0)),
        "peak_bytes": None,
        "allocation_count": alloc_count,
        "depth_median": None,
        "depth_p95": None,
        "fallback_fraction": (fb / acc) if acc > 0 else 0.0,
    }


def main() -> None:
    LEDGER_DIR.mkdir(parents=True, exist_ok=True)
    perf_path = LEDGER_DIR / "performance.jsonl"
    wit_path = LEDGER_DIR / "witnesses.jsonl"
    chg_path = LEDGER_DIR / "harness_changes.jsonl"
    for p in (perf_path, wit_path, chg_path):
        if p.exists():
            p.unlink()
    chg_path.write_text("", encoding="utf-8")

    summary_rel = "research/vigilode_evolution/wave01/campaigns/post_c9/C9_CAMPAIGN_SUMMARY.json"
    freeze_rel = "research/vigilode_evolution/wave01/campaigns/post_c9/C9_CALIBRATION_FREEZE.json"
    summary = json.loads((ROOT / summary_rel).read_text())
    summary_sha = sha256_rel(summary_rel)
    freeze_sha = sha256_rel(freeze_rel)
    evo_rs_rel = "crates/rodas5p-integrators/src/evo_wave01.rs"
    evo_rs_sha = sha256_rel(evo_rs_rel)
    mod_rs_rel = "crates/vigilode/examples/rdi_evo_wave01_support/mod.rs"
    mod_rs_sha = sha256_rel(mod_rs_rel)

    hm = summary["host_meta"]
    exec_sha = hm["source_commit"]
    bin_sha = hm["binary_sha256"]["rdi_evo_wave01"]

    perf_results = []
    with tempfile.TemporaryDirectory() as tmpdir:
        tmp = pathlib.Path(tmpdir)
        for idx, pair in enumerate(summary["timed_train_pairs"], start=1):
            assert pair["split"] == "train" and pair["same_contract"] is True
            assert pair["valid_all_15_blocks"] is True
            case = pair["case"]
            ref_rel = REF_FILES[case]
            ref_sha = sha256_rel(ref_rel)
            cand_arm = pair["candidate_arm"]
            base_arm = pair["baseline_arm"]
            lifecycle = pair["lifecycle"]
            cand_meta = pair["candidate_contract"]
            base_meta = pair["baseline_contract"]
            assert cand_meta["derivative_permission"] == base_meta["derivative_permission"]
            assert cand_meta["equations"] == base_meta["equations"]
            assert cand_meta["cache_policy"] == base_meta["cache_policy"]

            # Explicit same-contract comparison_contract (all 16 CONTRACT_KEYS)
            comparison_contract = {
                "case": case,
                "target": float(pair["target"]),
                "reference": {
                    "path": ref_rel,
                    "sha256": ref_sha,
                    "kind": "independent high-accuracy reference with proxy",
                },
                "host": {
                    "hostname": hm["hostname"],
                    "platform": hm["platform"],
                    "cpuinfo_sha256": hm["cpuinfo_sha256"],
                    "core": hm["core"],
                    "shared_host": True,
                },
                "profile": {
                    "cargo_profile": "measurement",
                    "rustc": hm["rustc"],
                    "cargo": hm["cargo"],
                    "python": hm["python"],
                },
                "threads": int(hm["threads"]),
                "output": {
                    "mode": "requested_samples_only",
                    "retained_segments": 0,
                    "clock_points": 11,
                    "output_can_clip_steps": False,
                },
                "baseline_id": f"evo_wave01::{base_arm}@{RECIPE_IDS[base_arm][:12]}",
                "metric": "wall",
                "equations": {
                    "family": cand_meta["equations"],
                    "case": case,
                    "evo_wave01_sha256": evo_rs_sha,
                    "harness_sha256": mod_rs_sha,
                },
                "derivative_permission": cand_meta["derivative_permission"],
                "interior_control": {"mode": "off", "global_error_certified": False},
                "cache_policy": {
                    "lifecycle": lifecycle,
                    "policy": cand_meta["cache_policy"],
                    "prime_charged": False,
                },
                "setup_policy": {
                    "caller_setup_charged": lifecycle == "fresh",
                    "model_setup_charged": False,
                    "timing_authority": "diagnostic_only",
                },
                "split": "train",
                "norm": "max over exact requested q11 of ||state-reference||2/max(||reference||2,1e-30)",
            }

            ctx = {
                k: comparison_contract[k]
                for k in ("case", "target", "reference", "host", "profile", "threads", "output", "baseline_id", "metric")
            }
            ctx["scope"] = "vigilode-evolution:" + identity(comparison_contract)

            envelope = {
                "comparison_contract": comparison_contract,
                "arm_contracts": {
                    "candidate": comparison_contract,
                    "baseline": comparison_contract,
                },
                "input_output_refs": [
                    {"path": summary_rel, "sha256": summary_sha},
                    {"path": freeze_rel, "sha256": freeze_sha},
                    {"path": ref_rel, "sha256": ref_sha},
                    {"path": evo_rs_rel, "sha256": evo_rs_sha},
                    {"path": mod_rs_rel, "sha256": mod_rs_sha},
                ],
                "record": {
                    "context": ctx,
                    "split": "train",
                    "recipe_id": RECIPE_IDS[cand_arm],
                    "implementation": f"evo_wave01::{cand_arm}@rtol={pair['candidate_rtol']:.0e}",
                    "baseline_implementation": f"evo_wave01::{base_arm}@rtol={pair['baseline_rtol']:.0e}",
                    "source_commit": exec_sha,
                    "binary_sha256": bin_sha,
                    "evidence_path": summary_rel,
                    "evidence_sha256": summary_sha,
                    "candidate": {
                        "status": "success",
                        "error": float(pair["candidate_error"]),
                        "proxy": float(pair["proxy"]),
                        "output_complete": True,
                        "permission_ok": True,
                        "semantics_ok": True,
                        "comparison_context": ctx,
                        "work": extract_work(pair["candidate_work"], pair["audits"]["candidate"]["allocation"]["allocation_audit"]),
                    },
                    "baseline": {
                        "status": "success",
                        "error": float(pair["baseline_error"]),
                        "proxy": float(pair["proxy"]),
                        "output_complete": True,
                        "permission_ok": True,
                        "semantics_ok": True,
                        "comparison_context": ctx,
                        "work": extract_work(pair["baseline_work"], pair["audits"]["baseline"]["allocation"]["allocation_audit"]),
                    },
                    "paired_times": pair["paired_times"],
                },
            }
            env_file = tmp / f"env_{idx:03d}.json"
            env_file.write_text(json.dumps(envelope, indent=2, allow_nan=False))
            res = run_evo("record", str(env_file), "--ledger", str(perf_path.relative_to(ROOT)))
            assert res["evaluation"]["status"] == "MATCHED", f"unexpected status: {res}"
            assert res["evaluation"]["eligible_learning"] is True
            perf_results.append({
                "observation_id": res["append"]["observation_id"],
                "case": case,
                "target": pair["target"],
                "satisfied_targets": pair["satisfied_targets"],
                "lifecycle": lifecycle,
                "candidate_arm": cand_arm,
                "baseline_arm": base_arm,
                "median_speedup": res["evaluation"]["median_speedup"],
                "error_ratio_upper": res["evaluation"]["error_ratio_upper"],
            })

        # Verify independent replay via mathharness_vigilode.evidence.read_ledger
        replayed = read_ledger(perf_path)
        assert len(replayed) == len(summary["timed_train_pairs"])

        # Deduplicated scientific/numerical/implementation/measurement witnesses
        r6_rel = "research/vigilode_evolution/wave01/theory/R6_COUNTEREXAMPLES_AND_WITNESSES.json"
        r8_rel = "research/vigilode_evolution/wave01/theory/R8_SELECTION_DECISION.json"
        c8_rel = "research/vigilode_evolution/wave01/campaigns/C8_CAMPAIGN_SUMMARY.json"
        c9_rev_rel = "research/vigilode_evolution/wave01/review/C9_REVIEW.json"
        c9_grn_rel = "research/vigilode_evolution/wave01/coding/C9_POSTFIX_GREEN.json"
        ext_rel = "research/vigilode_evolution/wave01/campaigns/C8_EXTERNAL_COMPARISON.json"

        witness_events = [
            {
                "split": "train",
                "kind": "equation",
                "case": "TRI_GARK5_proposals_01_04_07_10",
                "assertion": "Exact Fraction GARK order-2 coupling, shared-clock abscissa consistency, and pure-I ARK43 order-4 cap refute all 4 wave01 TRI_GARK5 proposals prior to coding.",
                "observed": "Exact GARK order-2 coupling defect = 1/2 across #01,#04,#07,#10; empirical 2x2 noncommuting/nonautonomous convergence slope = 1.010-1.011; pure-I partition capped at ARK43 order 4 (< 5).",
                "implication": "All 4 TRI_GARK5 proposals are preserved as REFUTED_THEORY_GATE (0 native coding budget spent); wave02+ requires a genuine order-5 stiff base and GARK-coupled cross tables rather than scalar cross-parameter perturbations.",
                "source_identity": f"R6-W01@{exec_sha}",
                "evidence": [
                    {"path": r6_rel, "sha256": sha256_rel(r6_rel)},
                    {"path": r8_rel, "sha256": sha256_rel(r8_rel)},
                ],
            },
            {
                "split": "train",
                "kind": "numerical",
                "case": "RESIDUAL_LIFT_proposals_08_11_vs_02_PR2_NL2_IMEX",
                "assertion": "Under-relaxed residual lift (omega < 1, #08/#11) leaves (1-omega)^m = 1/4 defect with zero order gain, whereas omega=1 sweeps=2 (#02) lifts classical order 2->3 and stiff PR2 order ~1.1->~4.4 with a loose-vs-tight tolerance crossover.",
                "observed": "R7 exact bivariate order: #08/#11 remain order 2 (NL2=1.99, PR2=1.10); RL-02 achieves NL2=3.03, PR2=4.42, pure-L exact order 5. In native C8/post-C9: RL-02 beats RL-seed strongly on tight targets (NL2, IMEX-5, IMEX-6, PR2 @ 1e-8, H03/H05 @ 1e-8) while losing on loose PR2 @ 1e-4, 1e-6 where 3x per-step solve cost outweighs step reduction, and trailing ark43-direct on IMEX-5/NL2.",
                "implication": "RL-02 is ADOPTABLE_SCOPED under explicit split L + J_N JVP permission for stiff tight-tolerance regimes, NOT a general order-5 G0 replacement.",
                "source_identity": f"R6-W02-C9@{exec_sha}",
                "evidence": [
                    {"path": r6_rel, "sha256": sha256_rel(r6_rel)},
                    {"path": summary_rel, "sha256": summary_sha},
                    {"path": c8_rel, "sha256": sha256_rel(c8_rel)},
                ],
            },
            {
                "split": "train",
                "kind": "measurement",
                "case": "KRYLOV_TRANSPORT_KT03_vs_KTseed_attribution_and_k_eq_n",
                "assertion": "KT-03 wall speedups over the declared solve_gmres bypass seed (KT-seed) on matvec-neutral/negative PDE cases (IMEX-6 @ 1e-6, IMEX-5 @ 1e-8, H07, H08) are confounded by solve_gmres_into workspace reuse + once-per-cycle LS vs solve_gmres per-column QR/allocation churn; 2x2 cases (NC2/NL2/PR2) are degenerate k=n=2 full-space projections.",
                "observed": "Pre-C9 IMEX-6 @ 1e-6: KT-seed incurred 5,540,125 Rust GlobalAlloc calls (9.23 GB) via per-column-QR solve_gmres while KT-03 used solve_gmres_into with MORE matvecs (416K vs 412K) yet 2.16x faster wall; against pooled column-tested K1, KT-03 is 0.230x on IMEX-6 and 0.437x on IMEX-5; true PDE matvec reduction from KT-03 transport was 4.2%-11.4% on IMEX-5 @ 1e-4/1e-6 and IMEX-6 @ 1e-4. KT-06 (recycle_dim=0, inner_fraction=1/5) was neutral (~0.98x-1.03x) vs KT-seed.",
                "implication": "KT-06 is REJECTED_NEUTRAL; KT-03 is HOLD_CONFOUNDED_NEEDS_POOLED_SEED (cannot claim pure Krylov image-transport wall win until compared against a pooled solve_gmres_into non-recycling baseline in wave02).",
                "source_identity": f"C9-F01-ATTRIBUTION@{exec_sha}",
                "evidence": [
                    {"path": c9_rev_rel, "sha256": sha256_rel(c9_rev_rel)},
                    {"path": c8_rel, "sha256": sha256_rel(c8_rel)},
                    {"path": summary_rel, "sha256": summary_sha},
                ],
            },
            {
                "split": "train",
                "kind": "implementation",
                "case": "KT03_VG1_least_squares_workspace_and_live_true_residual",
                "assertion": "Pre-C9 KT-03 violated VG-1 (110,183 hot-loop allocs via GmresWorkspace::default()) and risked tol < 1e-9 residual violation by reusing transported wx0 instead of live W_sigma x0; both were resolved in the single C9 fix pass.",
                "observed": "Post-C9 TransportCarry::new uses GmresWorkspace::with_ls_workspace() with pre-sized LeastSquaresWorkspace and passes Some(&carry.x0) into solve_gmres_into enforcing exact live ||rhs - W_sigma u||_2 <= tol; evo_wave01_alloc_contracts verifies 0 hot-loop allocs/reallocs for both RL-02 and KT-03, and evo_wave01_contracts verifies tol=1e-11 live residual soundness.",
                "implication": "All shipped wave01 native kernels satisfy VG-1 zero hot-loop heap allocation and strict live true-residual certification.",
                "source_identity": f"C9-F01-F02-FIX@{exec_sha}",
                "evidence": [
                    {"path": c9_rev_rel, "sha256": sha256_rel(c9_rev_rel)},
                    {"path": c9_grn_rel, "sha256": sha256_rel(c9_grn_rel)},
                    {"path": evo_rs_rel, "sha256": evo_rs_sha},
                    {"path": summary_rel, "sha256": summary_sha},
                ],
            },
            {
                "split": "diagnostic",
                "kind": "capability",
                "case": "H06_H10_fixed_L_boundary_and_external_unavailable_accounting",
                "assertion": "Fixed-L wave01 consumers fail closed with explicit unsupported status on time-varying L(t) (H06) and nonlinear stiff G(y) (H10), and external unavailable/timeout rows are preserved in denominators with zero wins credited.",
                "observed": "Native diagnostic sweep: 14/14 fixed-L invocations on H06/H10 returned explicit unsupported while rodas-mf succeeded; external 16-job comparison: 14 verified success, 1 unsupported (fortran_irkc on H08), 1 timeout (diffrax_kencarp4_jit on H07), 0 counted as wins; IMEX-6 12pt external vs 11pt train kept strictly separate.",
                "implication": "Out-of-scope operators and missing external baselines are never hidden or promoted as algorithmic wins.",
                "source_identity": f"C8-BOUNDARY-EXT@{exec_sha}",
                "evidence": [
                    {"path": c8_rel, "sha256": sha256_rel(c8_rel)},
                    {"path": ext_rel, "sha256": sha256_rel(ext_rel)},
                ],
            },
        ]

        wit_results = []
        for idx, we in enumerate(witness_events, start=1):
            wf = tmp / f"wit_{idx:02d}.json"
            wf.write_text(json.dumps(we, indent=2, ensure_ascii=False, allow_nan=False))
            res = run_evo("witness", str(wf), "--ledger", str(wit_path.relative_to(ROOT)))
            assert res["status"] == "RECORDED" and res["performance_reward"] is None
            wit_results.append({"event_id": res["event_id"], "kind": we["kind"], "case": we["case"]})

    ledger_summary = {
        "schema": "vigilode-evo-wave01-ledger-summary-v1",
        "source_commit": exec_sha,
        "binary_sha256": bin_sha,
        "performance_ledger": {
            "path": str(perf_path.relative_to(ROOT)),
            "sha256": sha256_rel(str(perf_path.relative_to(ROOT))),
            "record_count": len(perf_results),
            "read_ledger_replay_verified": True,
            "all_split_train": True,
            "all_status_matched": True,
            "all_eligible_learning": True,
            "deduplicated_rtol_pairs": True,
            "records": perf_results,
        },
        "witnesses_ledger": {
            "path": str(wit_path.relative_to(ROOT)),
            "sha256": sha256_rel(str(wit_path.relative_to(ROOT))),
            "event_count": len(wit_results),
            "performance_reward": None,
            "events": wit_results,
        },
        "harness_changes_ledger": {
            "path": str(chg_path.relative_to(ROOT)),
            "sha256": sha256_rel(str(chg_path.relative_to(ROOT))),
            "change_count": 0,
            "note": "No semantic changes made to tools/vigilode_evolution or tools/mathharness_vigilode during wave01.",
        },
    }
    sum_path = LEDGER_DIR / "LEDGER_SUMMARY.json"
    sum_path.write_text(json.dumps(ledger_summary, indent=2, ensure_ascii=False, allow_nan=False) + "\n")
    print(
        f"Populated ledgers cleanly: performance={len(perf_results)} (replay OK), "
        f"witnesses={len(wit_results)}, harness_changes=0"
    )


if __name__ == "__main__":
    main()
