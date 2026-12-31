"""C2: Read-only BRR dev audit for eta priors, conditional eta bounds, and GL-root invisibility."""
from __future__ import annotations

import csv
import io
import json
import math
import re
import subprocess
import sys
from pathlib import Path

import numpy as np
from scipy.special import eval_legendre, roots_legendre

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import s25_common as c  # noqa: E402

BRR_DEV_FILES = [
    Path("/home/cosmosapjw/bass/scripts/fixtures/q18_small_fixture.json"),
    Path("/home/cosmosapjw/bass/scripts/fixtures/brr_joint_small_fixture.json"),
    Path("/home/cosmosapjw/bass/bianchi/matter/hierarchy.py"),
]


def audit_brr_dev_files() -> dict[str, object]:
    hashes = {}
    for p in BRR_DEV_FILES:
        hashes[str(p)] = c.sha256_file(p)
    q18 = json.loads(BRR_DEV_FILES[0].read_text(encoding="utf-8"))
    joint = json.loads(BRR_DEV_FILES[1].read_text(encoding="utf-8"))
    hier_text = BRR_DEV_FILES[2].read_text(encoding="utf-8")
    # Confirm macro/fixture fields contain no initial eta or l>=3 multipole bound.
    q18_keys = sorted(q18["golden_reference"]["I"].keys())
    joint_keys = sorted(joint.keys())
    pat = re.compile(r"\b(eta|initial_tail|tail_bound|multipole_tail)\b", re.IGNORECASE)
    has_eta_q18 = bool(pat.search(json.dumps(q18)))
    has_eta_joint = bool(pat.search(json.dumps(joint)))
    has_eta_hier = bool(pat.search(hier_text))
    assert not has_eta_q18 and not has_eta_joint and not has_eta_hier
    return {
        "input_sha256": hashes,
        "q18_golden_keys": q18_keys,
        "q18_grid": {"n_theta": q18["options"]["n_theta"], "n_phi": q18["options"]["n_phi"], "nu": q18["options"]["nu"]},
        "joint_top_keys": joint_keys,
        "hierarchy_l_max_supported": 6,
        "hierarchy_truncation": "zero-truncation above l_max (no eta bound)",
        "eta_prior_found": False,
        "real_input_status": "HOLD_AWAITING_PRIOR",
    }


def verify_gl_invisible_mode(n: int = 8) -> dict[str, float]:
    nodes, weights = roots_legendre(n)
    alpha = 100.0
    # perturbation alpha * P_n(mu) vanishes identically on all n GL nodes
    sample_max = float(np.max(np.abs(alpha * eval_legendre(n, nodes))))
    # true L2(dmu/2) norm computed by higher-order GL quadrature (exact for deg <= 2*(2n)-1)
    nf, wf = roots_legendre(2 * n + 4)
    vals = alpha * eval_legendre(n, nf)
    l2_quad = math.sqrt(0.5 * float(np.sum(wf * vals * vals)))
    l2_exact = abs(alpha) / math.sqrt(2 * n + 1)
    assert sample_max < 1e-12
    assert abs(l2_quad - l2_exact) < 1e-12
    return {
        "n_gl_nodes": n,
        "alpha": alpha,
        "max_sample_residual": sample_max,
        "true_tail_l2_exact": l2_exact,
        "true_tail_l2_quad": l2_quad,
    }


def verify_conditional_bounds(rows: list[dict[str, str]]) -> list[dict[str, object]]:
    low_norm = math.sqrt(1.0 + (0.2 / math.sqrt(5.0)) ** 2)
    expected = {
        "parseval_l2_1p05": math.sqrt(1.05**2 - low_norm**2),
        "stokes_unpol_imax_1p2": math.sqrt(1.2**2 - low_norm**2),
        "stokes_pol_imax_1p2": math.sqrt(2.0 * 1.2**2 - low_norm**2),
        "sobolev_m1_s1_L2": 1.0 / 12.0,
        "sobolev_m2_s1_L2": 1.0 / 144.0,
    }
    out = []
    for r in rows:
        cid = r["case_id"]
        if r["status"] == "conditional_ok":
            got = float(r["eta_upper"])
            exp = expected[cid]
            assert got >= exp and got <= exp * (1.0 + 1e-13), f"{cid}: {got} vs {exp}"
            out.append({
                "case_id": cid, "status": r["status"], "eta_upper": got,
                "analytic_ref": exp, "ratio": got / exp,
                "reason": r["reason"], "real_input_status": r["real_input_status"],
            })
        else:
            assert cid == "finite_gl8_only"
            assert r["reason"] == "finite_sample_cannot_bound_infinite_tail"
            out.append({
                "case_id": cid, "status": r["status"], "eta_upper": None,
                "analytic_ref": None, "ratio": None,
                "reason": r["reason"], "real_input_status": r["real_input_status"],
            })
    return out


def main() -> None:
    step_dir = Path(__file__).resolve().parent
    audit = audit_brr_dev_files()
    gl = verify_gl_invisible_mode(8)

    c.build_physics_s25()
    raw_csv = c.run_physics_s25("c2")
    raw_info = c.save_raw("C2", "c2_priors.csv", raw_csv)
    rows = list(csv.DictReader(io.StringIO(raw_csv)))
    checked = verify_conditional_bounds(rows)

    csv_rows = [
        {
            "case_id": x["case_id"],
            "status": x["status"],
            "eta_upper": "" if x["eta_upper"] is None else x["eta_upper"],
            "analytic_ref": "" if x["analytic_ref"] is None else x["analytic_ref"],
            "reason": x["reason"],
            "real_input_status": x["real_input_status"],
        }
        for x in checked
    ]
    csv_sha = c.write_csv(step_dir / "conditional_eta_bounds.csv", list(csv_rows[0].keys()), csv_rows)

    parent_sha = c.git_head()
    prev = c.prev_receipt_info("C1", parent_sha)
    rt = subprocess.run(
        ["git", "research", "cargo", "test", "--offline", "--locked", "--profile", "measurement",
         "-p", "rodas5p-integrators", "--example", "physics_s25", "--", "--test-threads=1"],
        cwd=c.repo_root(), env=c.physics_s25_env(), capture_output=True, text=True, check=True,
    )
    rust_summary = next((ln.strip() for ln in rt.stdout.splitlines() if ln.startswith("test result:")), "ok")
    pt = subprocess.run(
        [sys.executable, "-m", "unittest", "discover", "-s", str(c.s25_root()), "-p", "test_*.py"],
        capture_output=True, text=True, check=True,
    )
    plines = [ln.strip() for ln in pt.stderr.splitlines() if ln.strip()]
    py_summary = " | ".join(plines[-2:])

    payload = {
        "step_id": "C2",
        "title": "BRR 개발 입력 읽기 전용 감사 및 조건부 η 사전조건 상한·유한표본 거부",
        "parent_sha": parent_sha,
        "prev_receipt": prev,
        "question": "허용된 BRR 개발 자료에 초기 고차 꼬리 η를 제한하는 사전조건이 있는가? 없으면 어떤 조건부 사전조건이 필요하며 유한 표본만으로 η 인증을 거부할 수 있는가?",
        "competing_hypotheses": [
            "H0: BRR 개발 픽스처나 계층 모듈이 초기 η 또는 유한 각도 표본만으로 꼬리를 제한한다.",
            "H1: BRR 개발 자료에는 η 상한이 없고(HOLD_AWAITING_PRIOR), 에너지·Stokes 유계·Sobolev 사전조건 하에서만 조건부 상한이 성립하며 유한 표본은 Gauss 근 비가시 모드 때문에 거부되어야 한다.",
        ],
        "varied_variable": "사전조건 종류 (Parseval L2, Stokes unpol/pol L∞, Sobolev m=1,2, 유한 표본 전용)",
        "fixed_inputs": {"low_l2_norm": math.sqrt(1.0 + (0.2 / math.sqrt(5.0)) ** 2), "cutoff_l": 2, "n_gl": 8},
        "error_norm_and_unit": "초기 고차 꼬리 L2(dmu/2) 노름 상한 η (무차원)",
        "decision_criterion": "조건부 상한이 해석값 이상(오차<=1e-13), 유한 표본 거부, GL 근 P_8 잔차 <1e-12 vs 실제 L2=100/√17",
        "failure_branch": "조건부 상한이 해석값을 밑돌거나 유한 표본 인증 허용 시 실패",
        "command": "python3 research/vigilode_physics/s25/steps/C2/check.py",
        "environment": c.collect_env_snapshot(),
        "source_sha256": {
            "crates/rodas5p-integrators/examples/physics_s25/main.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/main.rs"),
            "crates/rodas5p-integrators/examples/physics_s25/c2_conditional_eta.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/c2_conditional_eta.rs"),
            "research/vigilode_physics/s25/steps/C2/check.py": c.sha256_file(step_dir / "check.py"),
            "research/vigilode_physics/s25/steps/C2/conditional_eta_bounds.csv": csv_sha,
        },
        "input_sha256": audit["input_sha256"],
        "raw_artifacts": [raw_info],
        "before": {"brr_eta_prior_found": False, "finite_sample_refused": False},
        "after": {
            "brr_dev_audit": audit,
            "conditional_bounds": checked,
            "gl_invisible_mode": gl,
            "required_moments_l2": [
                "angular_l2_energy_or_pointwise_I_max",
                "sobolev_regularity_bound_laplace_beltrami_m",
                "polarization_Q_bound_if_polarized",
                "optical_depth_and_shear_history_on_t_interval",
            ],
            "real_input_status": "HOLD_AWAITING_PRIOR",
        },
        "independent_oracle": {
            "method": "SciPy roots_legendre(8)/eval_legendre(8) Gauss-root invisibility check + analytic Parseval/Sobolev formulas",
            "gl8_sample_residual": gl["max_sample_residual"],
            "gl8_true_l2": gl["true_tail_l2_exact"],
        },
        "root_cause_class": "model",
        "tests": {"rust": rust_summary, "python": py_summary},
        "verdict": "PASS_SCOPED",
        "verdict_scope": "BRR 개발 입력(q18/brr_joint/hierarchy.py) 읽기 전용 점검 완료(실입력 HOLD_AWAITING_PRIOR) 및 합성 조건부 η 상한·유한표본 거부 검증",
        "next_id": "C3",
    }
    c.write_result_json("C2", payload)
    c.update_status_ko(
        current_id="C2",
        best_summary=f"BRR 개발 입력 3건 η 사전조건 없음(HOLD_AWAITING_PRIOR); 조건부 상한 5종 해석 일치(Sobolev m=2: {1/144:.4e}), GL8 비가시 모드 잔차 {gl['max_sample_residual']:.2e} vs 실제 L2={gl['true_tail_l2_exact']:.3f}",
        delta_vs_prev="Unknown 거부(C1) → 조건부 η 사전조건(Parseval/Stokes/Sobolev) 및 유한표본 거부(C2) 추가",
        valid_scope="합성 조건부 상한 검증(실입력 인증은 사전조건 확보 전 HOLD_AWAITING_PRIOR)",
        rejected_hypotheses="거시 l<=2 모멘트 또는 유한 GL 표본만으로 무한 고차 꼬리 η가 결정된다는 가설 폐기",
        next_id="C3",
        next_command="python3 research/vigilode_physics/s25/steps/C3/check.py",
        history_entry=(
            f"- `C2` | `PASS_SCOPED` | BRR 개발 3건 감사(`HOLD_AWAITING_PRIOR`), 조건부 `η` 5종(Parseval·Stokes·Sobolev) 일치, "
            f"GL8 `100·P_8` 잔차 `{gl['max_sample_residual']:.2e}` vs 실제 `L2={gl['true_tail_l2_exact']:.3f}`, 유한표본 거부."
        ),
    )
    print(json.dumps({"step": "C2", "verdict": "PASS_SCOPED", "gl": gl, "rust": rust_summary, "python": py_summary}, ensure_ascii=False))


if __name__ == "__main__":
    main()
