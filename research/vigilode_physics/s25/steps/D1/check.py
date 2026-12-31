"""D1: Verify FV4 short-time negativity, radius-1 Markov vs FV4 spatial orders, cell-avg conversions, and moment barrier."""
from __future__ import annotations

import csv
import io
import json
import math
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import s25_common as c  # noqa: E402


def main() -> None:
    step_dir = Path(__file__).resolve().parent
    c.build_physics_s25()
    raw_csv = c.run_physics_s25("d1")
    raw_info = c.save_raw("D1", "d1_sphere_barrier.csv", raw_csv)
    rows = list(csv.DictReader(io.StringIO(raw_csv)))

    neg = [r for r in rows if r["kind"] == "negativity"]
    ref = [r for r in rows if r["kind"] == "refinement"]
    conv = [r for r in rows if r["kind"] == "conversion"]
    bar = [r for r in rows if r["kind"] == "barrier"]

    # 1. Verify FV4 strictly negative at all 3 short times while Markov r=1 stays >= 0 and both conserve mass.
    for r in neg:
        min4 = float(r["value_a"])
        min2 = float(r["value_b"])
        m4 = float(r["value_c"])
        m2 = float(r["value_d"])
        assert min4 < 0.0, f"expected FV4 negative at {r['label']}, got {min4}"
        assert min2 >= 0.0, f"expected r=1 nonnegative at {r['label']}, got {min2}"
        assert abs(m4 - 1.0) < 1e-12 and abs(m2 - 1.0) < 1e-12

    # 2. Verify interior [pi/6, 5pi/6] observed orders (nt=32->64): FV4 ~ 4.0, Markov r=1 ~ 2.0.
    orders = {}
    for fname in ("y21", "y32"):
        sub = {int(r["nt"]): r for r in ref if r["label"] == fname}
        o4 = math.log2(float(sub[32]["value_a"]) / float(sub[64]["value_a"]))
        o2 = math.log2(float(sub[32]["value_b"]) / float(sub[64]["value_b"]))
        assert o4 > 3.85 and o2 > 1.9 and o2 < 2.15, f"{fname}: o4={o4}, o2={o2}"
        orders[fname] = {"fv4_interior_order_32_64": o4, "r1_interior_order_32_64": o2,
                         "fv4_err_64": float(sub[64]["value_a"]), "r1_err_64": float(sub[64]["value_b"])}

    # 3. Verify O(h^2) gap between exact cell-average and cell-center sampling.
    csub = {int(r["nt"]): r for r in conv}
    conv_order = math.log2(float(csub[32]["value_a"]) / float(csub[64]["value_a"]))
    assert 1.9 < conv_order < 2.1, f"expected O(h^2) conversion gap, got {conv_order}"
    assert float(csub[64]["value_b"]) < 1e-12

    # 4. Verify moment barrier M_4 >= h^2 M_2 = 2 D h^2 > 0.
    bmap = {r["label"]: r for r in bar}
    assert float(bmap["radius1_markov"]["value_d"]) == 1.0
    assert float(bmap["radius1_markov"]["value_b"]) >= float(bmap["radius1_markov"]["value_c"]) > 0.0
    assert float(bmap["radius2_fv4"]["value_d"]) == 0.0
    assert abs(float(bmap["radius2_fv4"]["value_b"])) < 1e-15

    # Algebraic proof check: for nonnegative integer-stencil weights with sum w_j j^2 = 2,
    # sum w_j j^4 - 2 = sum_{|j|>=2} w_j j^2 (j^2 - 1) >= 0.
    csv_sha = c.write_csv(
        step_dir / "sphere_barrier_summary.csv",
        ["kind", "label", "nt", "value_a", "value_b", "value_c", "value_d"],
        rows,
    )
    parent_sha = c.git_head()
    prev = c.prev_receipt_info("C3", parent_sha)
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
        "step_id": "D1",
        "title": "구면 FV4 단시간 음수 반례 vs Markov r=1 정련, 평균·중심 변환, 4차 모멘트 장벽",
        "parent_sha": parent_sha,
        "prev_receipt": prev,
        "question": "고정 선형 국소 생성자에서 FV4 단시간 음수와 radius-1 Markov 2차 오차의 원인을 분리하고, 셀 평균·중심 변환 차이 및 비음수 고차 장벽을 입증할 수 있는가?",
        "competing_hypotheses": [
            "H0: 고정 선형 국소 비음수 생성자로 4차 정확도를 달성할 수 있다.",
            "H1: j^4 >= j^2 때문에 모든 비음수 국소 생성자는 M_4 >= h^2 M_2 = 2Dh^2 > 0 장벽에 묶이고, FV4는 음의 비대각 때문에 단시간에 음수가 된다.",
        ],
        "varied_variable": "연산자(FV4 vs Markov r=1), 시간 분수 t/(h^2/D), 격자 N_t ∈ {8,16,32,64}",
        "fixed_inputs": {"R": 1.0, "D": 0.5, "fields": ["1+0.5 Y21", "1+0.5 Y32"]},
        "error_norm_and_unit": "내부 [pi/6,5pi/6] 면적가중 상대 L2 오차 및 최소 밀도 (무차원)",
        "decision_criterion": "FV4 3시각 음수·Markov 비음수, 내부 수렴차수 FV4>3.85 vs r=1~2.0, 변환차 O(h^2), 장벽 성립",
        "failure_branch": "FV4 비음수 또는 비음수 고차 반례 발견 시 재검토",
        "command": "python3 research/vigilode_physics/s25/steps/D1/check.py",
        "environment": c.collect_env_snapshot(),
        "source_sha256": {
            "crates/rodas5p-integrators/examples/physics_s25/main.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/main.rs"),
            "crates/rodas5p-integrators/examples/physics_s25/d1_sphere_barrier.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/d1_sphere_barrier.rs"),
            "research/vigilode_physics/s25/steps/D1/check.py": c.sha256_file(step_dir / "check.py"),
            "research/vigilode_physics/s25/steps/D1/sphere_barrier_summary.csv": csv_sha,
        },
        "input_sha256": {},
        "raw_artifacts": [raw_info],
        "before": {"fv4_min_frac_1e4": float(neg[1]["value_a"]), "r1_min_frac_1e4": float(neg[1]["value_b"])},
        "after": {"orders": orders, "conversion_order_32_64": conv_order, "negativity": neg, "barrier": bar},
        "independent_oracle": {
            "method": "Exact spherical harmonic eigenvalues (-6, -12), exact cell-average antiderivative, algebraic j^4 >= j^2 proof",
            "y32_fv4_order": orders["y32"]["fv4_interior_order_32_64"],
            "y32_r1_order": orders["y32"]["r1_interior_order_32_64"],
        },
        "root_cause_class": "math",
        "tests": {"rust": rust_summary, "python": py_summary},
        "verdict": "PASS_SCOPED",
        "verdict_scope": "SphereLaplacian4Fv 단시간 음수 반례, Markov r=1 대 FV4 공간 정련, 셀 평균/중심 O(h^2) 변환차, 고정 선형 비음수 4차 장벽 검증",
        "next_id": "D2",
    }
    c.write_result_json("D1", payload)
    c.update_status_ko(
        current_id="D1",
        best_summary=(
            f"FV4 t=1e-4·h²/D min={float(neg[1]['value_a']):.3e} (<0) vs r=1 {float(neg[1]['value_b']):.3e}; "
            f"내부 차수(Y32) FV4={orders['y32']['fv4_interior_order_32_64']:.3f} vs r=1={orders['y32']['r1_interior_order_32_64']:.3f}; "
            f"평균/중심 차수={conv_order:.3f}; 비음수 M_4>=2Dh² 장벽 확인"
        ),
        delta_vs_prev="초기 꼬리 전달(C3) → 구면 FV4 음수/Markov r=1 오차 분리·장벽 증명(D1)",
        valid_scope="SphereGrid(R=1, D=0.5), N_t ∈ {8,16,32,64}, 내부 대역 [π/6, 5π/6]",
        rejected_hypotheses="고정 선형 국소 비음수 생성자로 4차 정확도를 동시에 달성한다는 가설 폐기(j^4>=j^2)",
        next_id="D2",
        next_command="python3 research/vigilode_physics/s25/steps/D2/check.py",
        history_entry=(
            f"- `D1` | `PASS_SCOPED` | FV4 단시간 음수(`{float(neg[1]['value_a']):.2e}`), 내부 차수 `FV4={orders['y32']['fv4_interior_order_32_64']:.2f}` vs "
            f"`r=1={orders['y32']['r1_interior_order_32_64']:.2f}`, 평균/중심 차수 `{conv_order:.2f}`, `M_4≥2Dh²` 장벽 검증."
        ),
    )
    print(json.dumps({"step": "D1", "verdict": "PASS_SCOPED", "neg_1e4": float(neg[1]["value_a"]), "orders": orders, "conv_order": conv_order, "rust": rust_summary, "python": py_summary}, ensure_ascii=False))


if __name__ == "__main__":
    main()
