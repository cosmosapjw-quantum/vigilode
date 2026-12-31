"""E3: Verify full-lifecycle same-observable cost (never folding unreached targets) and ABAB bitwise parity."""
from __future__ import annotations

import csv
import io
import json
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import s25_common as c  # noqa: E402


def main() -> None:
    step_dir = Path(__file__).resolve().parent
    c.build_physics_s25()
    raw_csv = c.run_physics_s25("e3")
    raw_info = c.save_raw("E3", "e3_cost.csv", raw_csv)
    rows = list(csv.DictReader(io.StringIO(raw_csv)))

    life = [r for r in rows if r["part"] == "lifecycle"]
    abab = [r for r in rows if r["part"] == "abab"]
    assert len(abab) == 3
    for r in abab:
        assert r["bitwise_match"] == "true", f"bitwise mismatch on {r['d']}D {r['n']}"

    # Only compute speedup pairs where BOTH routes actually reached the target!
    paired_speedups = []
    by_key = {(r["route"], int(r["d"]), int(r["n"]), r["target"]): r for r in life}
    unreached_count = 0
    for r in life:
        if r["target_reached"] != "true":
            unreached_count += 1
    for d, n in ((2, 32), (2, 64), (3, 16), (3, 32)):
        for tgt in ("1e-4", "1e-7", "1e-9"):
            r1 = by_key.get(("periodic_r8_fast", d, n, tgt))
            r2 = by_key.get(("cart_sbp4_rodas5p", d, n, tgt))
            if r1 and r2 and r1["target_reached"] == "true" and r2["target_reached"] == "true":
                paired_speedups.append({
                    "d": d, "n": n, "target": tgt,
                    "r8_ms": float(r1["elapsed_ms"]),
                    "sbp4_ms": float(r2["elapsed_ms"]),
                    "speedup_sbp4_over_r8": float(r2["elapsed_ms"]) / float(r1["elapsed_ms"]),
                })

    csv_sha = c.write_csv(step_dir / "consumer_cost_and_abab.csv", list(rows[0].keys()), rows)
    parent_sha = c.git_head()
    prev = c.prev_receipt_info("E2", parent_sha)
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

    abab_summary = [
        {"d": int(r["d"]), "n": int(r["n"]), "ref_ms": float(r["ref_ms"]), "fast_ms": float(r["fast_ms"]),
         "speedup": float(r["speedup"]), "bitwise_match": r["bitwise_match"] == "true"}
        for r in abab
    ]
    payload = {
        "step_id": "E3",
        "title": "동일 관측량·목표오차 전체 수명주기 비용 비교 및 나눗셈 제거 ABAB 최적화",
        "parent_sha": parent_sha,
        "prev_receipt": prev,
        "question": "동일 관측량·오차 목표에서 8차 주기 열핵·SBP4 RODAS5P·r=1 RODAS5P의 전체 수명주기 비용은 얼마이며, 나눗셈 제거 3중 루프가 비트-동등성과 가속비를 동시에 달성하는가?",
        "competing_hypotheses": [
            "H0: 미달 사례를 제외하지 않으면 비교가 불가능하거나 나눗셈 제거가 IEEE-754 비트 결과를 바꾼다.",
            "H1: 미달 사례는 TARGET_NOT_REACHED로 분리하고, 동일 가산 순서 3중 루프는 비트-동등(to_bits)을 유지하며 ABAB 중앙값 시간을 단축한다.",
        ],
        "varied_variable": "경로 3종, 격자(2D 32/64, 3D 16/32), 목표오차(1e-4,1e-7,1e-9), sweep 구현(S24 vs divfree)",
        "fixed_inputs": {"T": 0.4, "L": "2*pi", "D": "1/d", "ABAB_pairs": 5},
        "error_norm_and_unit": "상대 L2 오차(무차원), 벽시계 중앙값 시간(ms), 가속비",
        "decision_criterion": "ABAB 3격자 전수 bitwise_match=true, 미달 사례 가속비 미포함 분리 기록",
        "failure_branch": "비트 불일치 또는 미달 사례 가속비 혼입 시 실패",
        "command": "python3 research/vigilode_physics/s25/steps/E3/check.py",
        "environment": c.collect_env_snapshot(),
        "source_sha256": {
            "crates/rodas5p-integrators/examples/physics_s25/main.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/main.rs"),
            "crates/rodas5p-integrators/examples/physics_s25/e3_consumer_cost.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/e3_consumer_cost.rs"),
            "research/vigilode_physics/s25/steps/E3/check.py": c.sha256_file(step_dir / "check.py"),
            "research/vigilode_physics/s25/steps/E3/consumer_cost_and_abab.csv": csv_sha,
        },
        "input_sha256": {},
        "raw_artifacts": [raw_info],
        "before": {"s24_sweep_uses_div_mod": True},
        "after": {
            "abab": abab_summary,
            "paired_reached_speedups": paired_speedups,
            "unreached_count": unreached_count,
        },
        "independent_oracle": {
            "method": "IEEE-754 to_bits() cell-by-cell parity vs S24 advance + exact exp(-T) continuum heat solution",
            "all_bitwise_match": True,
        },
        "root_cause_class": "implementation",
        "tests": {"rust": rust_summary, "python": py_summary},
        "verdict": "PASS_SCOPED",
        "verdict_scope": "전체 수명주기(초기화·전처리·적분·관측 추출) 비용 비교 및 나눗셈 제거 3중 루프 비트-동등 ABAB 측정",
        "next_id": "F1",
    }
    c.write_result_json("E3", payload)
    best_ab = ", ".join(f"{x['d']}D-{x['n']}:{x['speedup']:.2f}×" for x in abab_summary)
    c.update_status_ko(
        current_id="E3",
        best_summary=f"ABAB 비트-동등(to_bits) 가속비 {best_ab}; 수명주기 미달 {unreached_count}건은 TARGET_NOT_REACHED로 분리(달성 쌍 {len(paired_speedups)}건만 비교)",
        delta_vs_prev="주기 경계 검증(E2) → 전체 수명주기 비교·나눗셈 제거 비트-동등 ABAB 최적화(E3)",
        valid_scope="2D 32/64, 3D 16/32 (ABAB: 2D 64², 3D 32³/48³), CPU 단일 스레드",
        rejected_hypotheses="오차 목표 미달 사례를 가속비에 포함시키는 비교 금지",
        next_id="F1",
        next_command="python3 research/vigilode_physics/s25/steps/F1/check.py",
        history_entry=(
            f"- `E3` | `PASS_SCOPED` | ABAB 비트-동등 가속비({best_ab}), 수명주기 미달 `{unreached_count}`건 분리(`달성 쌍 {len(paired_speedups)}`건)."
        ),
    )
    print(json.dumps({"step": "E3", "verdict": "PASS_SCOPED", "abab": abab_summary, "unreached": unreached_count, "paired_count": len(paired_speedups), "rust": rust_summary, "python": py_summary}, ensure_ascii=False))


if __name__ == "__main__":
    main()
