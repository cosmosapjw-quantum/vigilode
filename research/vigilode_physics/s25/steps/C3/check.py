"""C3: Verify initial-tail transfer gain against independent SciPy expm SVD, certified >= est, and short-circuit."""
from __future__ import annotations

import csv
import io
import json
import math
import subprocess
import sys
from pathlib import Path

import numpy as np
from scipy.linalg import expm

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import s25_common as c  # noqa: E402


def link_b(l: int, s: int) -> float:
    if l < s:
        return 0.0
    return math.sqrt(((l + 1) ** 2 - s * s) / ((2 * l + 1) * (2 * l + 3)))


def bianchi_matrix(top: int, kp: float, sp: float, nu: float) -> np.ndarray:
    n = 2 * top
    a = np.zeros((n, n), dtype=float)
    q_off = top + 1
    for i in range(n):
        a[i, i] -= nu
    a[0, 0] = 0.0
    a[2, 2] += 0.1 * nu
    a[2, q_off] -= 0.1 * math.sqrt(6.0) * nu
    a[q_off, 2] -= 0.1 * math.sqrt(6.0) * nu
    a[q_off, q_off] += 0.6 * nu
    for l in range(top):
        b = kp * link_b(l, 0)
        a[l, l + 1] -= b
        a[l + 1, l] += b
    for l in range(2, top):
        b = kp * link_b(l, 2)
        j = q_off + (l - 2)
        a[j, j + 1] -= b
        a[j + 1, j] += b
    if sp != 0.0:
        for s, start in ((0, 0), (2, q_off)):
            for l in range(s, top + 1):
                idx = start + (l - s)
                bl = link_b(l, s)
                blm1 = link_b(l - 1, s) if l > s else 0.0
                a[idx, idx] += sp * (-(1.5 * (l + 4) * bl * bl + 1.5 * (3 - l) * blm1 * blm1 - 2.0))
                if l + 2 <= top:
                    blp1 = link_b(l + 1, s)
                    a[idx + 2, idx] += sp * (1.5 * (l + 4) * bl * blp1)
                    a[idx, idx + 2] += sp * (1.5 * (1 - l) * bl * blp1)
    return a


def ref_transfer_gain(top_ref: int, cut: int, kp: float, sp: float, nu: float, t: float) -> float:
    a = bianchi_matrix(top_ref, kp, sp, nu)
    e = expm(t * a)
    q_off = top_ref + 1
    low_rows = [0, 1, 2, q_off]
    hi_cols = list(range(cut + 1, top_ref + 1)) + [q_off + (l - 2) for l in range(cut + 1, top_ref + 1)]
    sub = e[np.ix_(low_rows, hi_cols)]
    return float(np.linalg.svd(sub, compute_uv=False)[0])


def main() -> None:
    step_dir = Path(__file__).resolve().parent
    c.build_physics_s25()
    raw_csv = c.run_physics_s25("c3")
    raw_info = c.save_raw("C3", "c3_gain.csv", raw_csv)
    rows = list(csv.DictReader(io.StringIO(raw_csv)))

    t_map = {
        "free_stream_nu0": (2, 1.0, 0.0, 0.0, 2.0),
        "moderate_nu1": (2, 1.0, 0.0, 1.0, 2.0),
        "strong_nu10": (2, 1.0, 0.0, 10.0, 2.0),
        "very_strong_nu100": (2, 1.0, 0.0, 100.0, 2.0),
        "sheared_pos_nu1": (2, 0.8, 0.3, 1.0, 1.5),
        "moderate_nu1_eta1e6": (2, 1.0, 0.0, 1.0, 2.0),
    }
    checked = []
    for r in rows:
        cid = r["case_id"]
        cut, kp, sp, nu, t = t_map[cid]
        ref_g = ref_transfer_gain(32, cut, kp, sp, nu, t)
        est_g = float(r["estimated_gain"])
        cert_g = float(r["certified_gain_upper"])
        assert cert_g >= est_g, f"{cid}: cert {cert_g} < est {est_g}"
        assert cert_g >= ref_g, f"{cid}: cert {cert_g} < ref {ref_g}"
        assert abs(est_g - ref_g) <= 1e-9 + 1e-7 * ref_g or (nu >= 100.0 and abs(est_g - ref_g) < 1e-10), (
            f"{cid}: est {est_g} vs ref {ref_g}"
        )
        checked.append({
            "case_id": cid,
            "nu": nu,
            "sigma_par": sp,
            "estimated_gain": est_g,
            "certified_gain_upper": cert_g,
            "oracle_expm_L32_gain": ref_g,
            "adj_tail_err": float(r["adj_tail_err"]),
            "eta_max_est": float(r["eta_max_est"]),
            "eta_max_cert": float(r["eta_max_cert"]),
            "test_eta": float(r["test_eta"]),
            "decision": r["decision"],
            "reintegration_skipped": r["reintegration_skipped"] == "true",
            "required_reduction": float(r["required_reduction"]),
        })

    # Sanity check strong-scattering attenuation and short-circuit behavior
    by_id = {x["case_id"]: x for x in checked}
    assert by_id["strong_nu10"]["certified_gain_upper"] < 1e-3
    assert by_id["very_strong_nu100"]["certified_gain_upper"] < by_id["strong_nu10"]["certified_gain_upper"]
    assert by_id["moderate_nu1"]["decision"] == "tail_dominated_refusal" and by_id["moderate_nu1"]["reintegration_skipped"]
    assert by_id["moderate_nu1_eta1e6"]["decision"] == "admissible"

    csv_sha = c.write_csv(step_dir / "tail_transfer_gain.csv", list(checked[0].keys()), checked)
    parent_sha = c.git_head()
    prev = c.prev_receipt_info("C2", parent_sha)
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
        "step_id": "C3",
        "title": "초기 꼬리 전달 이득 γ_est / γ_cert 분리, 허용 η_max, 재적분 단락 거부",
        "parent_sha": parent_sha,
        "prev_receipt": prev,
        "question": "초기 고차 꼬리(l>2)가 저차 관측량(l<=2)에 미치는 전달 이득을 수반 행렬로 추정·보증하고, 초기 오차가 예산을 지배할 때 재적분 없이 입력 개선량을 반환할 수 있는가?",
        "competing_hypotheses": [
            "H0: 강산란에서도 초기 꼬리 전달 이득은 전역 성장 인자 G(T,0)=1 수준으로만 제한된다.",
            "H1: 수반 행렬과 인증 꼬리 여백을 쓰면 nu=10, 100에서 γ_cert << 1이 입증되며, 지배 사례는 재적분 없이 단락 거부된다.",
        ],
        "varied_variable": "산란률 ν ∈ {0, 1, 10, 100}, 전단 σ_∥ ∈ {0, 0.3}, 시험 η ∈ {1e-3, 1e-6}",
        "fixed_inputs": {"cutoff_l": 2, "budget": 1e-4, "top_adj": "18..20"},
        "error_norm_and_unit": "초기 꼬리 → 저차 4좌표 유도 2-노름 전달 이득 (무차원)",
        "decision_criterion": "전 6조건 cert >= est 및 cert >= expm(L=32), nu=10/100 γ_cert < 1e-3, 지배 사례 단락 거부",
        "failure_branch": "보증 상계가 참조해를 하회하거나 단락 거부 실패 시 수정",
        "command": "python3 research/vigilode_physics/s25/steps/C3/check.py",
        "environment": c.collect_env_snapshot(),
        "source_sha256": {
            "crates/rodas5p-integrators/examples/physics_s25/main.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/main.rs"),
            "crates/rodas5p-integrators/examples/physics_s25/c3_tail_gain.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/c3_tail_gain.rs"),
            "research/vigilode_physics/s25/steps/C3/check.py": c.sha256_file(step_dir / "check.py"),
            "research/vigilode_physics/s25/steps/C3/tail_transfer_gain.csv": csv_sha,
        },
        "input_sha256": {},
        "raw_artifacts": [raw_info],
        "before": {"tail_gain_short_circuit": False},
        "after": {"rows": checked},
        "independent_oracle": {
            "method": "SciPy expm(T*A_{L=32}) subblock SVD on l>2 -> l<=2",
            "nu10_oracle": by_id["strong_nu10"]["oracle_expm_L32_gain"],
            "nu100_oracle": by_id["very_strong_nu100"]["oracle_expm_L32_gain"],
        },
        "root_cause_class": "model",
        "tests": {"rust": rust_summary, "python": py_summary},
        "verdict": "PASS_SCOPED",
        "verdict_scope": "일정 파라미터 Bianchi I에서 γ_est/γ_cert 분리, 강산란 감쇠, η_max 및 재적분 단락 거부 검증",
        "next_id": "D1",
    }
    c.write_result_json("C3", payload)
    c.update_status_ko(
        current_id="C3",
        best_summary=(
            f"전달 이득 ν=10 γ_cert={by_id['strong_nu10']['certified_gain_upper']:.3e}, "
            f"ν=100 γ_cert={by_id['very_strong_nu100']['certified_gain_upper']:.3e} (<< 1); "
            f"초기 오차 지배 시 재적분 단락 거부 및 필요 감축 배수({by_id['moderate_nu1']['required_reduction']:.2f}×) 반환"
        ),
        delta_vs_prev="조건부 η 상한(C2) → 수반 전달 이득 γ_est/γ_cert 분리 및 재적분 단락 거부(C3)",
        valid_scope="상수 파라미터 Bianchi I, cutoff_l=2, L_adj >= cutoff_l + 6",
        rejected_hypotheses="강산란에서도 초기 꼬리가 전역 성장인자 G=1만큼만 감쇠한다는 보수적 가정 완화(수반 보증으로 입증)",
        next_id="D1",
        next_command="python3 research/vigilode_physics/s25/steps/D1/check.py",
        history_entry=(
            f"- `C3` | `PASS_SCOPED` | 전 6조건 `γ_cert≥γ_est,expm(L=32)`, 강산란 `ν=10: {by_id['strong_nu10']['certified_gain_upper']:.2e}`·"
            f"`ν=100: {by_id['very_strong_nu100']['certified_gain_upper']:.2e}`, 지배 시 재적분 단락 거부."
        ),
    )
    print(json.dumps({"step": "C3", "verdict": "PASS_SCOPED", "nu10": by_id["strong_nu10"]["certified_gain_upper"], "nu100": by_id["very_strong_nu100"]["certified_gain_upper"], "rust": rust_summary, "python": py_summary}, ensure_ascii=False))


if __name__ == "__main__":
    main()
