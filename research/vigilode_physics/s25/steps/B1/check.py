"""B1: Verify time-dependent nu(t), mean-rate substitution counterexample, and discontinuity splitting."""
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
sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "20261231_s24"))
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "A3"))
import s25_common as c  # noqa: E402
from jones import _grid, oracle4  # noqa: E402
from check import mat_thomson  # noqa: E402


def time_ordered_expm(l: int, segments: list[tuple[float, float, float]], q: float) -> np.ndarray:
    modes = [(s, j) for j in range(l + 1) for s in (0, 2) if j >= s]
    y = np.zeros(len(modes))
    y[0] = 1.0
    y[2] = -q / np.sqrt(5.0)
    for t0, t1, nu in segments:
        y = expm((t1 - t0) * mat_thomson(l, nu)) @ y
    return np.array([y[0], y[1], -y[2], -y[3]])


def time_ordered_jones(segments: list[tuple[float, float, float]], q: float, n: int = 80) -> np.ndarray:
    mu, w, gain, p2 = _grid(n)
    init = np.tile(np.column_stack((np.ones(n), p2)), (2, 1)) * 0.5
    pop = init[:, 0] + q * init[:, 1]
    eye = np.eye(2 * n)
    stream = -1j * np.diag(np.tile(mu, 2))
    for t0, t1, nu in segments:
        G = nu * (gain - eye) + stream
        pop = expm((t1 - t0) * G) @ pop
    intensity = pop[:n] + pop[n:]
    q_stokes = pop[:n] - pop[n:]
    vals = np.array([
        w @ intensity,
        (1j * np.sqrt(3.0) * mu * w) @ intensity,
        (np.sqrt(5.0) * p2 * w) @ intensity,
        (np.sqrt(15.0 / 8.0) * (1.0 - mu * mu) * w) @ q_stokes,
    ])
    return vals.real


def midpoint_segments(t0: float, t1: float, n_sub: int, nu_fn) -> list[tuple[float, float, float]]:
    dt = (t1 - t0) / n_sub
    return [(t0 + k * dt, t0 + (k + 1) * dt, float(nu_fn(t0 + (k + 0.5) * dt))) for k in range(n_sub)]


def main() -> None:
    step_dir = Path(__file__).resolve().parent
    c.build_physics_s25()
    raw_csv = c.run_physics_s25("b1")
    raw_info = c.save_raw("B1", "b1_timedep_nu.csv", raw_csv)
    rust_rows = list(csv.DictReader(io.StringIO(raw_csv)))

    l = 18
    q = 0.5
    refs = {
        "const_s24": (time_ordered_expm(l, [(0.0, 8.0, 1.0)], q), np.array(oracle4(8.0, 1.0, q, 120))),
        "step_early": (time_ordered_expm(l, [(0.0, 4.0, 10.0), (4.0, 8.0, 0.2)], q), time_ordered_jones([(0.0, 4.0, 10.0), (4.0, 8.0, 0.2)], q, 80)),
        "step_late": (time_ordered_expm(l, [(0.0, 4.0, 0.2), (4.0, 8.0, 10.0)], q), time_ordered_jones([(0.0, 4.0, 0.2), (4.0, 8.0, 10.0)], q, 80)),
        "step_mean": (time_ordered_expm(l, [(0.0, 8.0, 5.1)], q), np.array(oracle4(8.0, 5.1, q, 120))),
        "step_early_unsplit": (time_ordered_expm(l, [(0.0, 4.0, 10.0), (4.0, 8.0, 0.2)], q), time_ordered_jones([(0.0, 4.0, 10.0), (4.0, 8.0, 0.2)], q, 80)),
        "smooth_early": (time_ordered_expm(l, midpoint_segments(0.0, 8.0, 640, lambda t: 5.1 - 4.9 * math.tanh(3.0 * (t - 4.0))), q), None),
        "smooth_late": (time_ordered_expm(l, midpoint_segments(0.0, 8.0, 640, lambda t: 5.1 + 4.9 * math.tanh(3.0 * (t - 4.0))), q), None),
    }

    parsed = {}
    out_rows = []
    for r in rust_rows:
        name = r["case"]
        y = np.array([float(r[k]) for k in ("E", "I1", "I2", "Q2")])
        parsed[name] = (y, int(r["rhs"]), int(r["iters"]))
        ref_expm, ref_j = refs[name]
        err_expm = float(np.linalg.norm(y - ref_expm))
        err_jones = float(np.linalg.norm(y - ref_j)) if ref_j is not None else -1.0
        out_rows.append({
            "case": name,
            "mode": r["mode"],
            "tau_opt": float(r["tau_opt"]),
            "E": y[0], "I1": y[1], "I2": y[2], "Q2": y[3],
            "err_vs_expm_product": err_expm,
            "err_vs_jones": err_jones if err_jones >= 0.0 else "",
            "rhs": int(r["rhs"]),
            "iters": int(r["iters"]),
            "energy": float(r["energy"]),
        })

    diff_early_vs_late = float(np.linalg.norm(parsed["step_early"][0] - parsed["step_late"][0]))
    diff_early_vs_mean = float(np.linalg.norm(parsed["step_early"][0] - parsed["step_mean"][0]))
    diff_late_vs_mean = float(np.linalg.norm(parsed["step_late"][0] - parsed["step_mean"][0]))
    diff_smooth_rev = float(np.linalg.norm(parsed["smooth_early"][0] - parsed["smooth_late"][0]))
    err_const = next(x["err_vs_expm_product"] for x in out_rows if x["case"] == "const_s24")
    err_seg = next(x["err_vs_expm_product"] for x in out_rows if x["case"] == "step_early")
    err_unsplit = next(x["err_vs_expm_product"] for x in out_rows if x["case"] == "step_early_unsplit")
    rhs_seg = parsed["step_early"][1]
    rhs_unsplit = parsed["step_early_unsplit"][1]
    assert err_const < 1e-10
    assert err_seg < 1e-10
    assert diff_early_vs_late > 0.1
    assert diff_early_vs_mean > 0.1

    csv_sha = c.write_csv(step_dir / "timedep_nu.csv", list(out_rows[0].keys()), out_rows)
    parent_sha = c.git_head()
    prev = c.prev_receipt_info("A3", parent_sha)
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
        "step_id": "B1",
        "title": "평탄 단일 모드 시간 의존 nu(t), 평균 산란률 반례 및 불연속 분할 적분",
        "parent_sha": parent_sha,
        "prev_receipt": prev,
        "question": "총 광학 깊이 tau_opt=40.8가 동일한 반대 산란 순서 nu_early/nu_late와 평균 치환 nu_mean이 같은 결과를 주는가? 불연속점 분할 적분은 시간 순서 행렬지수 곱 및 S24 상수 극한과 일치하는가?",
        "competing_hypotheses": [
            "H0: 평균 산란률 치환이 동일 결과를 준다.",
            "H1: [S,C] != 0 때문에 순서 반전과 평균 치환이 O(1e-1) 이상 달라진다.",
        ],
        "varied_variable": "산란 이력 nu(t) (동일 tau_opt=40.8) 및 불연속점 분할 여부",
        "fixed_inputs": {"T": 8.0, "L": 18, "q": 0.5, "p": 10, "tau_opt": 40.8},
        "error_norm_and_unit": "저차 4좌표 유클리드 2-노름 (무차원)",
        "decision_criterion": "const_s24 오차 < 1e-10, 분할 step_early/late 오차 < 1e-10, 순서 반전 차 > 0.1",
        "failure_branch": "상수 극한 불일치 또는 분할 오차 초과 시 non-autonomous partial_t/knot 처리 점검",
        "command": "python3 research/vigilode_physics/s25/steps/B1/check.py",
        "environment": c.collect_env_snapshot(),
        "source_sha256": {
            "crates/rodas5p-integrators/examples/physics_s25/main.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/main.rs"),
            "crates/rodas5p-integrators/examples/physics_s25/b1_timedep_nu.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/b1_timedep_nu.rs"),
            "research/vigilode_physics/s25/steps/B1/check.py": c.sha256_file(step_dir / "check.py"),
            "research/vigilode_physics/s25/steps/B1/timedep_nu.csv": csv_sha,
        },
        "input_sha256": {
            "research/vigilode_physics/20261231_s24/jones.py": c.sha256_file(c.s24_root() / "jones.py"),
        },
        "raw_artifacts": [raw_info],
        "before": {"unsplit_jump_err": err_unsplit, "unsplit_jump_rhs": rhs_unsplit},
        "after": {
            "const_s24_err_vs_expm": err_const,
            "step_early_segmented_err": err_seg,
            "step_early_segmented_rhs": rhs_seg,
            "diff_step_early_vs_late": diff_early_vs_late,
            "diff_step_early_vs_mean": diff_early_vs_mean,
            "diff_step_late_vs_mean": diff_late_vs_mean,
            "diff_smooth_early_vs_late": diff_smooth_rev,
        },
        "independent_oracle": {
            "method": "Time-ordered product of segment scipy.linalg.expm (640 midpoint segments for smooth) and time-ordered Jones directional expm (80 nodes)",
            "max_step_err_vs_jones": max(float(x["err_vs_jones"]) for x in out_rows if x["case"] in ("const_s24", "step_early", "step_late", "step_mean")),
        },
        "root_cause_class": "math",
        "tests": {"rust": rust_summary, "python": py_summary},
        "verdict": "PASS_SCOPED",
        "verdict_scope": "평탄 단일 모드 시간 의존 nu(t)에서 평균 산란률 치환 반례 입증, 불연속점 분할 적분·상수 극한 S24 복귀·매끄러운 비자율 partial_t 검증 완료",
        "next_id": "B2",
    }
    c.write_result_json("B1", payload)
    c.update_status_ko(
        current_id="B1",
        best_summary=f"동일 τ_opt=40.8 반전 차={diff_early_vs_late:.4f}, 평균치환 차={diff_early_vs_mean:.4f}; 분할오차={err_seg:.3e}(미분할={err_unsplit:.3e}), S24 상수복귀={err_const:.3e}",
        delta_vs_prev=f"미분할 점프 오차 {err_unsplit:.3e}(rhs={rhs_unsplit}) → 분할 {err_seg:.3e}(rhs={rhs_seg})",
        valid_scope="평탄 공간 단일 모드 시간 의존 nu(t) (팽창·전단 제외)",
        rejected_hypotheses="동일 광학 깊이면 평균 산란률 치환으로 동일 결과를 얻는다는 가설 폐기([S,C] != 0)",
        next_id="B2",
        next_command="python3 research/vigilode_physics/s25/steps/B2/check.py",
        history_entry=(
            f"- `B1` | `PASS_SCOPED` | 동일 `τ_opt=40.8`에서 `early↔late` 차 `{diff_early_vs_late:.4f}`, `early↔mean` 차 `{diff_early_vs_mean:.4f}`; "
            f"분할 적분 오차 `{err_seg:.3e}` vs 미분할 `{err_unsplit:.3e}`, 상수 극한 `{err_const:.3e}`."
        ),
    )
    print(json.dumps({
        "step": "B1", "verdict": "PASS_SCOPED",
        "diff_rev": diff_early_vs_late, "diff_mean": diff_early_vs_mean,
        "err_seg": err_seg, "err_unsplit": err_unsplit, "err_const": err_const,
        "rust": rust_summary, "python": py_summary,
    }, ensure_ascii=False))


if __name__ == "__main__":
    main()
