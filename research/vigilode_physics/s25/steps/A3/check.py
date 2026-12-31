"""A3: Decompose truncation, initial omission, temporal, roundoff, and angular-reference errors."""
from __future__ import annotations

import csv
import decimal
import io
import json
import math
import subprocess
import sys
from pathlib import Path

import numpy as np
from scipy.linalg import expm

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "20261231_s24"))
import s25_common as c  # noqa: E402
from jones import oracle4  # noqa: E402


def mat_thomson(l: int, nu: float) -> np.ndarray:
    modes = [(s, j) for j in range(l + 1) for s in (0, 2) if j >= s]
    mat = -float(nu) * np.eye(len(modes))
    v = np.zeros(len(modes))
    for k, (s, j) in enumerate(modes):
        if j > s:
            m = modes.index((s, j - 1))
            b = np.sqrt((j - s) * (j + s) / (4 * j * j - 1))
            mat[k, m] = b
            mat[m, k] = -b
        if j == 2:
            v[k] = 1.0 if s == 0 else -np.sqrt(6.0)
    mat[0, 0] = 0.0
    mat += (nu / 10.0) * np.outer(v, v)
    return mat


def proj4(l: int, nu: float, t: float, q: float, eta_i3: float = 0.0) -> np.ndarray:
    mat = mat_thomson(l, nu)
    y = np.zeros(mat.shape[0])
    y[0] = 1.0
    y[2] = -q / np.sqrt(5.0)
    if l >= 3 and eta_i3 != 0.0:
        modes = [(s, j) for j in range(l + 1) for s in (0, 2) if j >= s]
        y[modes.index((0, 3))] = eta_i3
    z = expm(t * mat) @ y
    return np.array([z[0], z[1], -z[2], -z[3]])


def hp_expm_vec_l4(nu: float, t: float, q: float) -> np.ndarray:
    """80-digit Decimal Taylor series for L=4 to isolate binary64 expm roundoff floor."""
    with decimal.localcontext() as ctx:
        ctx.prec = 80
        D = decimal.Decimal
        l = 4
        modes = [(s, j) for j in range(l + 1) for s in (0, 2) if j >= s]
        n = len(modes)
        A = [[D(0)] * n for _ in range(n)]
        nu_d = D(str(nu))
        t_d = D(str(t))
        for k in range(n):
            A[k][k] = -nu_d
        A[0][0] = D(0)
        sqrt6 = D(6).sqrt()
        v = [D(0)] * n
        for k, (s, j) in enumerate(modes):
            if j > s:
                m = modes.index((s, j - 1))
                b = (D((j - s) * (j + s)) / D(4 * j * j - 1)).sqrt()
                A[k][m] = b
                A[m][k] = -b
            if j == 2:
                v[k] = D(1) if s == 0 else -sqrt6
        for i in range(n):
            for j in range(n):
                A[i][j] += (nu_d / D(10)) * v[i] * v[j]
        # Scale by 2^s for fast Taylor convergence
        s_pow = 4
        scale = D(2 ** s_pow)
        dt = t_d / scale
        y = [D(0)] * n
        y[0] = D(1)
        y[2] = -D(str(q)) / D(5).sqrt()
        for _ in range(2 ** s_pow):
            acc = list(y)
            term = list(y)
            for k in range(1, 55):
                nxt = [D(0)] * n
                for i in range(n):
                    s = D(0)
                    row = A[i]
                    for j in range(n):
                        if row[j] != 0 and term[j] != 0:
                            s += row[j] * term[j]
                    nxt[i] = s * dt / D(k)
                term = nxt
                max_abs = max(abs(x) for x in term)
                for i in range(n):
                    acc[i] += term[i]
                if max_abs < D("1e-75"):
                    break
            y = acc
        return np.array([float(y[0]), float(y[1]), float(-y[2]), float(-y[3])])


def main() -> None:
    step_dir = Path(__file__).resolve().parent
    c.build_physics_s25()
    raw_csv = c.run_physics_s25("a3")
    raw_info = c.save_raw("A3", "rodas5p_a3.csv", raw_csv)
    rust_rows = list(csv.DictReader(io.StringIO(raw_csv)))

    # Separate roundoff floor measurement at L=4 (binary64 expm vs 80-digit Decimal)
    roundoff_floor_f64_l4 = float(np.linalg.norm(proj4(4, 1.0, 8.0, 0.5) - hp_expm_vec_l4(1.0, 8.0, 0.5)))

    out_rows = []
    temporal_dom_found = False
    balanced_found = False
    max_trunc_violation = 0.0
    for r in rust_rows:
        t = float(r["t"])
        nu = float(r["nu"])
        q = float(r["q"])
        eta_i3 = float(r["eta_i3"])
        budget = float(r["budget"])
        p = int(r["p"])
        l = int(r["L"])
        bound_hi = float(r["bound_hi"])
        regime = r["regime"]
        y_rust = np.array([float(r[k]) for k in ("E", "I1", "I2", "Q2")])
        y_expm_l = proj4(l, nu, t, q, eta_i3)
        y_expm_64_no_eta = proj4(64, nu, t, q, 0.0)
        y_expm_64_with_eta = proj4(64, nu, t, q, eta_i3)
        j80 = np.array(oracle4(t, nu, q, 80))
        j120 = np.array(oracle4(t, nu, q, 120))
        j160 = np.array(oracle4(t, nu, q, 160))

        trunc_err = float(np.linalg.norm(proj4(l, nu, t, q, 0.0) - y_expm_64_no_eta))
        init_omit_err = float(np.linalg.norm(y_expm_64_with_eta - y_expm_64_no_eta))
        temporal_err = float(np.linalg.norm(y_rust - y_expm_l))
        ang_gap_80_120 = float(np.linalg.norm(j80 - j120))
        ang_gap_120_160 = float(np.linalg.norm(j120 - j160))
        total_vs_j120 = float(np.linalg.norm(y_rust - j120)) if eta_i3 == 0.0 else float(np.linalg.norm(y_rust - y_expm_64_with_eta))
        max_trunc_violation = max(max_trunc_violation, trunc_err - bound_hi)
        if regime == "temporal_dominated":
            temporal_dom_found = True
        if regime == "balanced":
            balanced_found = True

        out_rows.append({
            "t": t, "nu": nu, "q": q, "eta_i3": eta_i3, "budget": budget, "p": p, "L": l,
            "regime": regime, "recommended_p": int(r["recommended_p"]),
            "a_priori_bound_hi": bound_hi,
            "measured_truncation": trunc_err,
            "initial_omission_effect": init_omit_err,
            "temporal_error_vs_expm": temporal_err,
            "temporal_probe_diff": float(r["temporal_probe_diff"]),
            "roundoff_floor_l4_ref": roundoff_floor_f64_l4,
            "jones_gap_80_120": ang_gap_80_120,
            "jones_gap_120_160": ang_gap_120_160,
            "total_error_ref": total_vs_j120,
            "rhs": int(r["rhs"]), "iters": int(r["iters"]),
        })

    assert temporal_dom_found and balanced_found
    assert max_trunc_violation <= 1e-13, f"trunc exceeded bound: {max_trunc_violation}"

    csv_sha = c.write_csv(step_dir / "error_decomposition.csv", list(out_rows[0].keys()), out_rows)
    parent_sha = c.git_head()
    prev = c.prev_receipt_info("A2", parent_sha)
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

    p4_row = next(x for x in out_rows if x["t"] == 16.0 and x["nu"] == 0.0 and x["eta_i3"] == 0.0 and x["p"] == 4)
    p10_row = next(x for x in out_rows if x["t"] == 16.0 and x["nu"] == 0.0 and x["eta_i3"] == 0.0 and x["p"] == 10)
    eta_row = next(x for x in out_rows if x["eta_i3"] > 0.0 and x["p"] == 10)

    payload = {
        "step_id": "A3",
        "title": "저차 네 좌표 5종 오차 분해 및 시간 오차 지배 진단·차수 상승 중단 분기",
        "parent_sha": parent_sha,
        "prev_receipt": prev,
        "question": "저차 4좌표 오차를 절단·초기 누락·시간 적분·반올림·각도 기준 해상도로 분리하고, 시간 오차 지배 시 차수 L 상승 대신 rtol 축소를 강제할 수 있는가?",
        "competing_hypotheses": [
            "H0: 5종 오차원이 분리되며 시간 지배 구간(p=4, budget=1e-7)에서 L 증가 없이 temporal_dominated로 분기된다.",
            "H1: 상계와 실측 오차 혼동 또는 단순 합/제곱합 가정이 필요하다.",
        ],
        "varied_variable": "RODAS5P 허용오차 지수 p ∈ {4,6,8,10,12} 및 초기 고차 누락 eta_i3 ∈ {0, 5e-8}",
        "fixed_inputs": {"cases": "(t,nu,q,budget) 4종", "reference_high_L": 64, "jones_nodes": [80, 120, 160]},
        "error_norm_and_unit": "저차 4좌표 (E, I1_norm, I2_norm, Q2_norm) 유클리드 2-노름 (무차원)",
        "decision_criterion": "실측 절단 오차 <= A2 상계, p=4에서 temporal_dominated 분기, 각 오차원 독립 열 기록(합/제곱합 동일시 금지)",
        "failure_branch": "절단 상계 초과 또는 진단 오분류 시 원인 분석 후 수정",
        "command": "python3 research/vigilode_physics/s25/steps/A3/check.py",
        "environment": c.collect_env_snapshot(),
        "source_sha256": {
            "crates/rodas5p-integrators/examples/physics_s25/main.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/main.rs"),
            "crates/rodas5p-integrators/examples/physics_s25/a3_error_decomposition.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/a3_error_decomposition.rs"),
            "research/vigilode_physics/s25/steps/A3/check.py": c.sha256_file(step_dir / "check.py"),
            "research/vigilode_physics/s25/steps/A3/error_decomposition.csv": csv_sha,
        },
        "input_sha256": {
            "research/vigilode_physics/20261231_s24/jones.py": c.sha256_file(c.s24_root() / "jones.py"),
        },
        "raw_artifacts": [raw_info],
        "before": {"error_decomposition_present": False, "temporal_dominance_guard": False},
        "after": {
            "rows": len(out_rows),
            "max_truncation_minus_bound": max_trunc_violation,
            "roundoff_floor_l4_decimal80": roundoff_floor_f64_l4,
            "sample_p4_t8_nu1": {
                "L": p4_row["L"], "regime": p4_row["regime"],
                "a_priori_bound_hi": p4_row["a_priori_bound_hi"],
                "measured_truncation": p4_row["measured_truncation"],
                "temporal_error_vs_expm": p4_row["temporal_error_vs_expm"],
            },
            "sample_p10_t8_nu1": {
                "L": p10_row["L"], "regime": p10_row["regime"],
                "a_priori_bound_hi": p10_row["a_priori_bound_hi"],
                "measured_truncation": p10_row["measured_truncation"],
                "temporal_error_vs_expm": p10_row["temporal_error_vs_expm"],
            },
            "sample_eta_i3_5e8": {
                "eta_i3": eta_row["eta_i3"],
                "initial_omission_effect": eta_row["initial_omission_effect"],
                "contraction_ratio": eta_row["initial_omission_effect"] / eta_row["eta_i3"],
            },
        },
        "independent_oracle": {
            "method": "scipy.linalg.expm (L and L=64), 80-digit Decimal Taylor (L=4), S24 jones.py (80/120/160 nodes)",
            "max_jones_gap_120_160": max(x["jones_gap_120_160"] for x in out_rows),
        },
        "root_cause_class": "time",
        "tests": {"rust": rust_summary, "python": py_summary},
        "verdict": "PASS_SCOPED",
        "verdict_scope": "4조건 × p∈{4..12} 20행에서 5종 오차원 독립 분리 및 시간 오차 지배 진단/분기 확인 (총오차를 개별 오차 합/제곱합으로 대체하지 않음)",
        "next_id": "B1",
    }
    c.write_result_json("A3", payload)
    c.update_status_ko(
        current_id="A3",
        best_summary=f"20행 5종 오차 분리 완료; t=16,ν=0,p=4 시간오차={p4_row['temporal_error_vs_expm']:.3e}(temporal_dominated)→p=10에서 {p10_row['temporal_error_vs_expm']:.3e}(balanced), 절단상계 초과={max_trunc_violation:.3e}",
        delta_vs_prev="시간 오차 지배 진단 미구현 → diagnose_and_select_thomson 분기 도입(L 상승 억제)",
        valid_scope="정지 전자 평탄 단일 모드 4관측량 (독립 오차 합/제곱합 동일시 금지)",
        rejected_hypotheses="오차 예산 초과 시 무조건 절단 차수 L만 높이면 총오차가 줄어든다는 가정 폐기",
        next_id="B1",
        next_command="python3 research/vigilode_physics/s25/steps/B1/check.py",
        history_entry=(
            f"- `A3` | `PASS_SCOPED` | 20행 5종 오차 분해(`expm`·80자리 `Decimal`·Jones 80/120/160·RODAS5P), "
            f"`p=4` 시간오차 `{p4_row['temporal_error_vs_expm']:.3e}` → `temporal_dominated` 분기(L 유지, rtol 축소 권고)."
        ),
    )
    print(json.dumps({
        "step": "A3", "verdict": "PASS_SCOPED", "rows": len(out_rows),
        "p4_temp": p4_row["temporal_error_vs_expm"], "p10_temp": p10_row["temporal_error_vs_expm"],
        "roundoff_l4": roundoff_floor_f64_l4, "rust": rust_summary, "python": py_summary,
    }, ensure_ascii=False))


if __name__ == "__main__":
    main()
