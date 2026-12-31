"""E1: Verify periodic R<1/6 obstruction with exact Fractions, [1/6, 1/5) sub-regimes, and target enum."""
from __future__ import annotations

import csv
import fractions
import io
import json
import math
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import s25_common as c  # noqa: E402


def verify_exact_rational_moments() -> dict[str, str]:
    F = fractions.Fraction
    # Exact check of 5pt moments at R = 1/6, 7/40 (=0.175), 19/100 (=0.19)
    for r in (F(1, 6), F(7, 40), F(19, 100), F(1, 5)):
        w2 = r * (6 * r - 1) / 12
        w1 = r * (4 - 6 * r) / 3
        w0 = 1 - 2 * (w1 + w2)
        assert w0 + 2 * (w1 + w2) == 1
        assert 2 * (w1 * 1 + w2 * 4) == 2 * r
        assert 2 * (w1 * 1 + w2 * 16) == 12 * r * r
        assert min(w0, w1, w2) >= 0

    # Exact check of 7pt moments at R = 19/100 and R = 1/5 and R = 1/6
    for r in (F(1, 6), F(7, 40), F(19, 100), F(1, 5), F(1, 4), F(2, 5)):
        w0 = (18 - 49 * r + 84 * r * r - 60 * r * r * r) / 18
        w1 = r * (6 - 13 * r + 10 * r * r) / 4
        w2 = r * (r - r * r - F(3, 20))
        w3 = r * (2 - 15 * r + 30 * r * r) / 180
        assert w0 + 2 * (w1 + w2 + w3) == 1
        assert 2 * (w1 + 4 * w2 + 9 * w3) == 2 * r
        assert 2 * (w1 + 16 * w2 + 81 * w3) == 12 * r * r
        assert 2 * (w1 + 64 * w2 + 729 * w3) == 120 * r * r * r
        if r == F(1, 6) or r == F(7, 40):
            assert w2 < 0
        else:
            assert min(w0, w1, w2, w3) >= 0

    # Universal LP / algebraic obstruction proof: for r < 1/6, 12*r^2 - 2*r = 2*r*(6*r - 1) < 0.
    r_bad = F(1, 6) - F(1, 10**6)
    assert 12 * r_bad * r_bad < 2 * r_bad
    return {"r_one_sixth": "1/6", "r_7pt_minus": "(1-sqrt(2/5))/2", "s24_floor": "1/5"}


def main() -> None:
    step_dir = Path(__file__).resolve().parent
    exact_info = verify_exact_rational_moments()
    c.build_physics_s25()
    raw_csv = c.run_physics_s25("e1")
    raw_info = c.save_raw("E1", "e1_moments.csv", raw_csv)
    rows = list(csv.DictReader(io.StringIO(raw_csv)))

    # Validate regime separation and target enum tagging
    regimes_seen = {r["regime"] for r in rows}
    assert regimes_seen == {
        "universal_impossible_lt_1_6",
        "5pt_ok_7pt_neg_w2",
        "7pt_ok_below_s24_floor",
        "s24_impl_admissible",
        "requires_substepping",
    }
    for r in rows:
        if r["regime"] == "universal_impossible_lt_1_6":
            assert r["target"] == "SemidiscreteRadiusOneMarkov"
            assert float(r["m4_minus_m2"]) < 0.0
            assert float(r["w5_min"]) < 0.0 and float(r["w7_min"]) < 0.0
        elif r["regime"] == "5pt_ok_7pt_neg_w2":
            assert float(r["w5_min"]) >= 0.0 and float(r["w7_min"]) < 0.0
        elif r["regime"] == "7pt_ok_below_s24_floor":
            assert float(r["w5_min"]) >= 0.0 and float(r["w7_min"]) >= 0.0
            assert float(r["r"]) < 0.2

    csv_sha = c.write_csv(step_dir / "periodic_moment_obstruction.csv", list(rows[0].keys()), rows)
    parent_sha = c.git_head()
    prev = c.prev_receipt_info("D4", parent_sha)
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

    rm = 0.5 * (1.0 - math.sqrt(0.4))
    payload = {
        "step_id": "E1",
        "title": "주기 격자 R<1/6 비음수 4차 모멘트 장애, [1/6,1/5) 구간 판정, 목표 열거형 분리",
        "parent_sha": parent_sha,
        "prev_receipt": prev,
        "question": "R=DT/h²<1/6에서의 비음수 4차 모멘트 불가능성(j^4>=j^2)과 [1/6,1/5) 구간(5점 vs 7점 부호)을 S24 구현 하한 1/5와 구분하고 반환 목표를 명시할 수 있는가?",
        "competing_hypotheses": [
            "H0: S24의 R>=1/5가 모든 비음수 4차 정합의 수학적 필요조건이다.",
            "H1: 수학적 하한은 1/6이고, [1/6, r_-)에서는 5점만 비음수·7점은 w_2<0이며, [r_-, 1/5)에서는 m=1 7점도 비음수다.",
        ],
        "varied_variable": "무차원 확산수 R ∈ [0.05, 0.5] (경계 1/6, r_-, 1/5, 2/5 양측)",
        "fixed_inputs": exact_info,
        "error_norm_and_unit": "모멘트 차 m_4-m_2 및 스텐실 최소 가중치 (무차원)",
        "decision_criterion": "정확 유리수 모멘트 일치, 5구간 전수 분리, 목표 열거형 태깅",
        "failure_branch": "유리수 모멘트 불일치 또는 구간 오분류 시 수정",
        "command": "python3 research/vigilode_physics/s25/steps/E1/check.py",
        "environment": c.collect_env_snapshot(),
        "source_sha256": {
            "crates/rodas5p-integrators/examples/physics_s25/main.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/main.rs"),
            "crates/rodas5p-integrators/examples/physics_s25/e1_moment_obstruction.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/e1_moment_obstruction.rs"),
            "research/vigilode_physics/s25/steps/E1/check.py": c.sha256_file(step_dir / "check.py"),
            "research/vigilode_physics/s25/steps/E1/periodic_moment_obstruction.csv": csv_sha,
        },
        "input_sha256": {},
        "raw_artifacts": [raw_info],
        "before": {"floor_1_5_vs_1_6_separated": False},
        "after": {"r_minus_7pt": rm, "regimes_seen": sorted(regimes_seen), "exact_check": exact_info},
        "independent_oracle": {
            "method": "Exact fractions.Fraction moment verification (m0,m2,m4,m6) and algebraic j^4 >= j^2 proof",
            "r_minus_7pt": rm,
        },
        "root_cause_class": "math",
        "tests": {"rust": rust_summary, "python": py_summary},
        "verdict": "PASS_SCOPED",
        "verdict_scope": "1D 주기 격자 모멘트 장애(1/6), 7점 부호 경계(r_-), S24 구현 하한(1/5) 분리 및 목표 열거형 검증",
        "next_id": "E2",
    }
    c.write_result_json("E1", payload)
    c.update_status_ko(
        current_id="E1",
        best_summary=f"주기 모멘트 5구간 정확 유리수 검산 완료: 보편 불가 <1/6, 5점만 비음수 [1/6, {rm:.6f}), 7점 비음수 [{rm:.6f}, 1/5), S24 구현 [1/5, 2/5]",
        delta_vs_prev="구면 6장족(D4) → 주기 R<1/6 장애·[1/6,1/5) 분리·목표 열거형(E1)",
        valid_scope="정수 격자 Z 기반 대칭 국소 스텐실 및 S24 7점 열핵 커널",
        rejected_hypotheses="R>=1/5가 수학적 필요조건이라는 오해 폐기(필요조건 1/6, 7점 경계 r_-≈0.183772)",
        next_id="E2",
        next_command="python3 research/vigilode_physics/s25/steps/E2/check.py",
        history_entry=(
            f"- `E1` | `PASS_SCOPED` | 정확 유리수 검산: `R<1/6` 보편 불가, `[1/6,{rm:.5f})` 5점만 비음수(`w_2<0`), "
            f"`[{rm:.5f},1/5)` 7점 `m=1` 비음수, 목표 열거형 분리."
        ),
    )
    print(json.dumps({"step": "E1", "verdict": "PASS_SCOPED", "r_minus": rm, "rust": rust_summary, "python": py_summary}, ensure_ascii=False))


if __name__ == "__main__":
    main()
