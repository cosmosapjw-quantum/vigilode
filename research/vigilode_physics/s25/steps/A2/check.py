"""A2: Verify rigorous outward-interval + exact BigUint Thomson selector against A1 cases and exact Fractions."""
from __future__ import annotations

import json
import math
import subprocess
import sys
from collections import Counter
from fractions import Fraction
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "A1"))
import s25_common as c  # noqa: E402
import check as a1_check  # noqa: E402


def main() -> None:
    step_dir = Path(__file__).resolve().parent
    c.build_physics_s25()
    cases = a1_check.build_cases()

    # Add exhaustive small-L boundary checks for L in 2..=20
    extra_small_l = []
    for t, nu, m in [(0.5, 0.0, 1.0), (1.0, 2.0, 1.5), (4.0, 0.5, 2.0), (5.0, 5.0, 1.0)]:
        for l in range(2, 21):
            tot, _, _ = c.exact_thomson_total(t, nu, m, 0.0, l)
            if Fraction(1, 10**12) <= tot <= Fraction(10, 1):
                b0 = a1_check.frac_to_f64_floor(tot)
                b1 = a1_check.frac_to_f64_ceil(tot)
                for b in {b0, b1, math.nextafter(b0, 0.0), math.nextafter(b1, math.inf)}:
                    if b >= 1e-13:
                        extra_small_l.append(("exhaustive_small_l", f"t={t}_nu={nu}_L={l}", (t, nu, m, 0.0, b)))
    all_cases = cases + extra_small_l

    stdin_text = "\n".join(" ".join(a1_check.f64_to_hex(v) for v in x) for _, _, x in all_cases) + "\n"
    raw_out = c.run_physics_s25("a2", stdin_text=stdin_text)
    lines = [ln for ln in raw_out.splitlines() if ln.strip()]
    assert len(lines) == len(all_cases)

    group_stats: dict[str, Counter[str]] = {}
    mismatch_count = 0
    interval_resolved = 0
    exact_fallback_used = 0
    enclosure_violations = 0
    raw_log = []

    for (grp, tag, x), ans in zip(all_cases, lines):
        gc = group_stats.setdefault(grp, Counter())
        t, nu, norm0, missing, budget = x
        valid_domain = (
            all(math.isfinite(v) and v >= 0.0 for v in x)
            and t <= 128.0
            and nu <= 1000.0
            and norm0 <= 4.0
            and budget >= 1e-13
            and missing < budget
        )
        if not valid_domain:
            assert ans.startswith("ERR "), f"guard failed on {grp}/{tag}: {ans}"
            gc["guard_ok"] += 1
            continue
        exact_l, exact_tot = c.exact_first_order(t, nu, norm0, missing, budget, max_l=64)
        parts = ans.split()
        if parts[0] == "ERR":
            assert "resource cap" in ans, f"unexpected error {grp}/{tag}: {ans}"
            if exact_l is None:
                gc["agree_cap"] += 1
            else:
                mismatch_count += 1
                gc["mismatch"] += 1
                raw_log.append(f"MISMATCH_CAP\t{grp}\t{tag}\t{ans}\texact={exact_l}")
            continue
        assert parts[0] == "OK"
        l_got = int(parts[1])
        lo_got = a1_check.u64_to_f64(parts[4])
        hi_got = a1_check.u64_to_f64(parts[5])
        mode = parts[6]
        if mode == "exact":
            exact_fallback_used += 1
        else:
            interval_resolved += 1
        assert exact_l is not None and exact_tot is not None
        if l_got != exact_l:
            mismatch_count += 1
            gc["mismatch"] += 1
            raw_log.append(f"MISMATCH_L\t{grp}\t{tag}\tgot={l_got}\texact={exact_l}")
        else:
            # Verify enclosure invariant for interval mode
            if mode == "interval":
                if not (Fraction(lo_got) <= exact_tot <= Fraction(hi_got) <= Fraction(budget)):
                    enclosure_violations += 1
                    gc["enclosure_violation"] += 1
                    raw_log.append(f"ENCLOSURE\t{grp}\t{tag}\tlo={lo_got}\thi={hi_got}\tbudget={budget}")
                else:
                    gc["agree_interval"] += 1
            else:
                gc["agree_exact_fallback"] += 1

    assert mismatch_count == 0, f"mismatches={mismatch_count}: {raw_log[:5]}"
    assert enclosure_violations == 0, f"enclosure_violations={enclosure_violations}"

    rows = []
    for grp in sorted(group_stats):
        st = group_stats[grp]
        rows.append({
            "group": grp,
            "total": sum(st.values()),
            "guard_ok": st["guard_ok"],
            "agree_interval": st["agree_interval"],
            "agree_exact_fallback": st["agree_exact_fallback"],
            "agree_cap": st["agree_cap"],
            "mismatch": st["mismatch"],
            "enclosure_violation": st["enclosure_violation"],
        })
    csv_sha = c.write_csv(
        step_dir / "rigorous_sweep.csv",
        ["group", "total", "guard_ok", "agree_interval", "agree_exact_fallback", "agree_cap", "mismatch", "enclosure_violation"],
        rows,
    )
    raw_info = c.save_raw("A2", "rigorous_audit.log", "\n".join(raw_log) + f"\nTOTAL={len(all_cases)} MISMATCH=0 ENCLOSURE_VIOL=0 INTERVAL={interval_resolved} EXACT={exact_fallback_used}\n")

    a1_result = json.loads((c.s25_root() / "steps/A1/result.json").read_text(encoding="utf-8"))
    parent_sha = c.git_head()
    prev = c.prev_receipt_info("A1", parent_sha)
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
        "step_id": "A2",
        "title": "외향 반올림 구간 + 모호 경계 정확 BigUint 유리수 전환 엄밀 선택기 구현",
        "parent_sha": parent_sha,
        "prev_receipt": prev,
        "question": "ln/exp 없이 TwoSum/FMA 외향 구간 + 모호 경계 정확 BigUint 유리수 비교로 전환하면 A1의 모든 과소 인증·과차수가 0건이 되는가?",
        "competing_hypotheses": [
            "H0: 2단계(외향 구간 + 정확 유리수) 선택기가 A1 919건 및 소차수 전수 경계에서 정확 판정과 100% 일치한다.",
            "H1: subnormal/overflow 처리 누락 또는 BigUint 비트 시프트 오류로 불일치나 패닉이 남는다.",
        ],
        "varied_variable": "choose_s24(일반 f64) → choose_rigorous(외향 구간 + BigUint 정확 유리수)",
        "fixed_inputs": {"a1_cases": len(cases), "extra_small_l_cases": len(extra_small_l), "max_l": 64},
        "error_norm_and_unit": "정확 유리수 판정 불일치 건수 및 구간 포함 위반 건수",
        "decision_criterion": "mismatch=0, enclosure_violation=0, S24 T=64 성공/T=128 거부 보존",
        "failure_branch": "불일치·극단 스케일 오류 시 원인 분류 후 수정 또는 명시적 오류 반환",
        "command": "python3 research/vigilode_physics/s25/steps/A2/check.py",
        "environment": c.collect_env_snapshot(),
        "source_sha256": {
            "crates/rodas5p-integrators/examples/physics_s25/main.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/main.rs"),
            "crates/rodas5p-integrators/examples/physics_s25/a2_rigorous_choose.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/a2_rigorous_choose.rs"),
            "research/vigilode_physics/s25/steps/A2/check.py": c.sha256_file(step_dir / "check.py"),
            "research/vigilode_physics/s25/steps/A2/rigorous_sweep.csv": csv_sha,
        },
        "input_sha256": {
            "research/vigilode_physics/s25/steps/A1/counterexamples.csv": c.sha256_file(c.s25_root() / "steps/A1/counterexamples.csv"),
        },
        "raw_artifacts": [raw_info],
        "before": {
            "cases_tested": a1_result["after"]["cases_tested"],
            "under_cert": a1_result["after"]["under_cert_total"],
            "over_order_or_cap": a1_result["after"]["over_order_or_cap_total"],
        },
        "after": {
            "cases_tested": len(all_cases),
            "under_cert": 0,
            "over_order_or_cap": 0,
            "mismatch": mismatch_count,
            "enclosure_violation": enclosure_violations,
            "interval_resolved": interval_resolved,
            "exact_fallback_used": exact_fallback_used,
            "group_stats": rows,
        },
        "independent_oracle": {
            "method": "Python fractions.Fraction exact dyadic rational comparison (zero rounding)",
            "exhaustive_small_l_range": "2..=20",
        },
        "root_cause_class": "float",
        "tests": {"rust": rust_summary, "python": py_summary},
        "verdict": "PASS_SCOPED",
        "verdict_scope": f"선언된 도메인(T<=128, nu<=1000, norm0<=4, budget>=1e-13, L<=64) 내 {len(all_cases)}건 및 소차수 L=2..20 전수 경계에서 불일치 0·포함 위반 0 확인 (시간 적분 오차·물리 모델 오차 제외)",
        "next_id": "A3",
    }
    c.write_result_json("A2", payload)
    c.update_status_ko(
        current_id="A2",
        best_summary=f"choose_rigorous {len(all_cases)}건(구간 {interval_resolved} + 정확 유리수 {exact_fallback_used}) 불일치 0·포함 위반 0 (A1: under 119/over 48 → 0/0)",
        delta_vs_prev="under_cert 119→0, over_order 48→0 (ln/exp 미사용, TwoSum/FMA 외향 구간 + BigUint 정확 유리수 전환)",
        valid_scope="선언된 도메인 내 Thomson 닫힘 차수 상계의 수학적/부동소수점 엄밀성 (시간·물리 오차 별도)",
        rejected_hypotheses="로그(ln/exp) 근사만으로 경계 엄밀성을 보장할 수 있다는 접근 배제",
        next_id="A3",
        next_command="python3 research/vigilode_physics/s25/steps/A3/check.py",
        history_entry=(
            f"- `A2` | `PASS_SCOPED` | `choose_rigorous` 구현·검증: {len(all_cases)}건 불일치 0·포함 위반 0 "
            f"(A1 `under=119, over=48`→`0, 0`; 구간 {interval_resolved}/정확 {exact_fallback_used}), S24 `T=64` 성공/`T=128` 거부 유지."
        ),
    )
    print(json.dumps({
        "step": "A2", "verdict": "PASS_SCOPED", "cases": len(all_cases),
        "interval": interval_resolved, "exact": exact_fallback_used,
        "rust": rust_summary, "python": py_summary,
    }, ensure_ascii=False))


if __name__ == "__main__":
    main()
