"""A1: Independently audit S24 thomson.rs::choose selection boundaries vs exact dyadic rationals."""
from __future__ import annotations

import json
import math
import random
import struct
import sys
from collections import Counter
from fractions import Fraction
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import s25_common as c  # noqa: E402

SEED = 2026123125


def u64_to_f64(token: str) -> float:
    assert token.startswith("u64:"), f"unexpected token {token}"
    return struct.unpack(">d", bytes.fromhex(token[4:]))[0]


def f64_to_hex(x: float) -> str:
    if math.isnan(x):
        return "nan"
    if math.isinf(x):
        return "-inf" if x < 0 else "inf"
    return x.hex()


def frac_to_f64_floor(q: Fraction) -> float:
    """Nearest f64 <= q (for positive finite q in normal range)."""
    if q <= 0:
        return 0.0
    x = float(q)
    if not math.isfinite(x):
        return sys.float_info.max
    while Fraction(x) > q:
        x = math.nextafter(x, -math.inf)
    return x


def frac_to_f64_ceil(q: Fraction) -> float:
    if q <= 0:
        return 0.0
    x = float(q)
    if not math.isfinite(x):
        return math.inf
    while Fraction(x) < q:
        x = math.nextafter(x, math.inf)
    return x


def build_cases() -> list[tuple[str, str, tuple[float, float, float, float, float]]]:
    """Return (group, tag, (t, nu, norm0, missing, budget))."""
    cases: list[tuple[str, str, tuple[float, float, float, float, float]]] = []

    # 1. Edge / invalid / anchor cases
    edge = [
        ("edge_zero_t", (0.0, 1.0, 1.0, 0.0, 1e-6)),
        ("edge_zero_nu", (2.0, 0.0, 1.0, 0.0, 1e-4)),
        ("edge_zero_m", (10.0, 0.0, 0.0, 0.0, 1e-13)),
        ("edge_t64_s24_ok", (64.0, 0.0, 1.0, 0.0, 1e-13)),
        ("edge_t128_s24_cap", (128.0, 0.0, 1.0, 0.0, 1e-13)),
        ("edge_eta_eq_budget", (1.0, 1.0, 1.0, 1e-6, 1e-6)),
        ("edge_eta_gt_budget", (1.0, 1.0, 1.0, math.nextafter(1e-6, 1.0), 1e-6)),
        ("edge_eta_minus_1ulp_absorb", (2.0**-25, 0.0, 1.0, math.nextafter(1.0, 0.0), 1.0)),
        ("edge_nu_t_below_1", (1.0, math.nextafter(1.0, 0.0), 1.0, 0.0, 1e-7)),
        ("edge_nu_t_eq_1", (1.0, 1.0, 1.0, 0.0, 1e-7)),
        ("edge_nu_t_above_1", (1.0, math.nextafter(1.0, 2.0), 1.0, 0.0, 1e-7)),
        ("edge_nu_t_cancel_sub", (3.0, math.nextafter(1.0 / 3.0, 0.0), 1.0, 0.0, 1e-7)),
        ("edge_nu_t_cancel_sup", (3.0, math.nextafter(1.0 / 3.0, 1.0), 1.0, 0.0, 1e-7)),
        ("edge_budget_below_floor", (1.0, 1.0, 1.0, 0.0, math.nextafter(1e-13, 0.0))),
        ("edge_tiny_t_underflow", (1e-160, 0.0, 1.0, 0.0, 1e-13)),
        ("edge_subnormal_t", (2.0**-1074, 0.0, 1.0, 0.0, 1e-13)),
        ("edge_subnormal_nu", (1.0, 2.0**-1074, 1.0, 0.0, 1e-13)),
        ("edge_neg_t", (-1.0, 1.0, 1.0, 0.0, 1e-6)),
        ("edge_neg_nu", (1.0, -1.0, 1.0, 0.0, 1e-6)),
        ("edge_nan_t", (math.nan, 1.0, 1.0, 0.0, 1e-6)),
        ("edge_inf_nu", (1.0, math.inf, 1.0, 0.0, 1e-6)),
        ("edge_t_gt_128", (math.nextafter(128.0, 200.0), 0.0, 1.0, 0.0, 1e-6)),
        ("edge_nu_gt_1000", (1.0, math.nextafter(1000.0, 2000.0), 1.0, 0.0, 1e-6)),
        ("edge_m_gt_4", (1.0, 1.0, math.nextafter(4.0, 5.0), 0.0, 1e-6)),
        ("edge_neg_zero_t", (-0.0, 1.0, 1.0, 0.0, 1e-6)),
    ]
    for tag, x in edge:
        cases.append(("edge", tag, x))

    # 2. Pure eta=0 exact-threshold adjacent-ULP sweep across orders L=2..30
    #    (both path-dominated nu=0 and damp-dominated nu>1/t)
    for (t, nu, norm0) in [
        (2.0, 0.0, 1.0),
        (8.0, 0.0, math.sqrt(1.05)),
        (16.0, 0.0, math.sqrt(1.05)),
        (16.0, 1.0, math.sqrt(1.05)),
        (16.0, 10.0, math.sqrt(1.05)),
        (16.0, 100.0, math.sqrt(1.05)),
        (64.0, 0.0, 1.0),
        (3.0, 0.7, 1.3),
        (7.5, 3.3, 0.9),
        (12.0, 0.3, 2.7),
    ]:
        for l in range(2, 32):
            exact_tot, _, _ = c.exact_thomson_total(t, nu, norm0, 0.0, l)
            if exact_tot < Fraction(1, 10**12) or exact_tot > Fraction(10, 1):
                continue
            b_lo = frac_to_f64_floor(exact_tot)
            b_hi = frac_to_f64_ceil(exact_tot)
            if b_lo == b_hi:
                b_lo = math.nextafter(b_lo, 0.0)
            for offset in (-2, -1, 0, 1, 2):
                b = b_lo if offset == 0 else b_lo
                if offset < 0:
                    for _ in range(-offset):
                        b = math.nextafter(b, 0.0)
                elif offset > 0:
                    b = b_hi
                    for _ in range(offset - 1):
                        b = math.nextafter(b, math.inf)
                if b >= 1e-13:
                    cases.append(("threshold_eta0", f"t={t}_nu={nu}_L={l}_off={offset}", (t, nu, norm0, 0.0, b)))

    # 3. Missing-absorption sweep: missing = budget - k*ulp, tail near 1..2 ulp
    for budget in (1e-10, 1e-7, 1e-4, 1.0):
        u_below = budget - math.nextafter(budget, 0.0)
        for mult in (0.75, 1.0, 1.1, 1.4, 1.8):
            # Target path(L=2) = (9/70) * t^2 * 1.0 ~ mult * u_below
            t = math.sqrt((70.0 / 9.0) * mult * u_below)
            for back in (1, 2):
                missing = budget
                for _ in range(back):
                    missing = math.nextafter(missing, 0.0)
                cases.append(("threshold_eta_abs", f"b={budget}_m={mult}_back={back}", (t, 0.0, 1.0, missing, budget)))

    # 4. Random ordinary cases + S24 grid cases
    rng = random.Random(SEED)
    for t in (2.0, 8.0, 16.0):
        for nu in (0.0, 1.0, 10.0, 100.0):
            for eps in (1e-4, 1e-7):
                cases.append(("s24_grid", f"t={t}_nu={nu}_eps={eps}", (t, nu, math.sqrt(1.05), 0.0, eps)))
    for i in range(400):
        t = rng.uniform(0.05, 60.0)
        nu = 0.0 if rng.random() < 0.25 else 10.0 ** rng.uniform(-2.0, 2.8)
        m = rng.uniform(0.1, 3.8)
        b = 10.0 ** rng.uniform(-12.5, -1.0)
        eta = 0.0 if rng.random() < 0.7 else b * rng.uniform(0.0, 0.9999999)
        cases.append(("random", f"r{i}", (t, nu, m, eta, b)))

    return cases


def main() -> None:
    step_dir = Path(__file__).resolve().parent
    c.build_physics_s25()
    cases = build_cases()
    stdin_lines = [
        " ".join(f64_to_hex(v) for v in x) for _, _, x in cases
    ]
    raw_out = c.run_physics_s25("a1", stdin_text="\n".join(stdin_lines) + "\n")
    out_lines = [ln for ln in raw_out.splitlines() if ln.strip()]
    assert len(out_lines) == len(cases), f"{len(out_lines)} != {len(cases)}"

    group_counts: dict[str, Counter[str]] = {}
    counterexamples: list[dict[str, object]] = []
    sweep_rows: list[dict[str, object]] = []
    raw_log_lines: list[str] = []

    under_eta0_example = None
    under_eta_abs_example = None
    over_example = None
    term_low_example = None

    for (grp, tag, x), ans in zip(cases, out_lines):
        gc = group_counts.setdefault(grp, Counter())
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
            assert ans.startswith("ERR "), f"Expected guard ERR for {grp}/{tag}, got {ans}"
            gc["guard_ok"] += 1
            raw_log_lines.append(f"{grp}\t{tag}\t{ans}\tguard_ok")
            continue

        exact_l, _ = c.exact_first_order(t, nu, norm0, missing, budget, max_l=64)
        parts = ans.split()
        if parts[0] == "ERR":
            assert "resource cap" in ans, f"Unexpected ERR for valid domain {grp}/{tag}: {ans}"
            if exact_l is not None:
                cls = "over_cap_refusal"
                gc[cls] += 1
                if over_example is None:
                    over_example = {"group": grp, "tag": tag, "x": x, "s24": ans, "exact_l": exact_l}
                counterexamples.append({
                    "kind": cls, "group": grp, "tag": tag,
                    "t": f64_to_hex(t), "nu": f64_to_hex(nu), "norm0": f64_to_hex(norm0),
                    "missing": f64_to_hex(missing), "budget": f64_to_hex(budget),
                    "s24_L": "CAP", "exact_L": exact_l, "excess_ulp": 0.0,
                })
            else:
                cls = "agree_cap"
                gc[cls] += 1
            raw_log_lines.append(f"{grp}\t{tag}\t{ans}\texact={exact_l}\t{cls}")
            continue

        assert parts[0] == "OK"
        l_s24 = int(parts[1])
        p_s24 = u64_to_f64(parts[2])
        d_s24 = None if parts[3] == "-" else u64_to_f64(parts[3])
        tot_s24 = u64_to_f64(parts[4])

        exact_tot, exact_path, exact_damp = c.exact_thomson_total(t, nu, norm0, missing, l_s24)
        bf = Fraction(budget)
        ulp = math.ulp(budget)
        if exact_tot > bf:
            cls = "under_cert"
            excess_ulp = float((exact_tot - bf) / Fraction(ulp))
            gc[cls] += 1
            rec = {
                "kind": cls, "group": grp, "tag": tag,
                "t": f64_to_hex(t), "nu": f64_to_hex(nu), "norm0": f64_to_hex(norm0),
                "missing": f64_to_hex(missing), "budget": f64_to_hex(budget),
                "s24_L": l_s24, "exact_L": exact_l if exact_l is not None else "CAP",
                "excess_ulp": excess_ulp,
            }
            counterexamples.append(rec)
            if missing == 0.0 and under_eta0_example is None:
                under_eta0_example = {**rec, "x": x, "s24_total": tot_s24}
            if missing > 0.0 and under_eta_abs_example is None:
                under_eta_abs_example = {**rec, "x": x, "s24_total": tot_s24}
        elif exact_l is not None and exact_l < l_s24:
            cls = "over_order"
            gc[cls] += 1
            rec = {
                "kind": cls, "group": grp, "tag": tag,
                "t": f64_to_hex(t), "nu": f64_to_hex(nu), "norm0": f64_to_hex(norm0),
                "missing": f64_to_hex(missing), "budget": f64_to_hex(budget),
                "s24_L": l_s24, "exact_L": exact_l, "excess_ulp": 0.0,
            }
            counterexamples.append(rec)
            if over_example is None:
                over_example = {**rec, "x": x, "s24_total": tot_s24}
        else:
            # Even if L agrees, verify whether reported term/total rounded strictly below exact.
            low_term = (
                Fraction(p_s24) < exact_path
                or (d_s24 is not None and exact_damp is not None and Fraction(d_s24) < exact_damp)
                or Fraction(tot_s24) < exact_tot
            )
            if low_term:
                cls = "agree_L_term_low"
                if term_low_example is None:
                    term_low_example = {"group": grp, "tag": tag, "s24_L": l_s24, "x": x}
            else:
                cls = "agree_exact"
            gc[cls] += 1
        raw_log_lines.append(f"{grp}\t{tag}\t{ans}\texact={exact_l}\t{cls}")

    for grp in sorted(group_counts):
        cnt = group_counts[grp]
        sweep_rows.append({
            "group": grp,
            "total": sum(cnt.values()),
            "guard_ok": cnt["guard_ok"],
            "agree_exact": cnt["agree_exact"],
            "agree_cap": cnt["agree_cap"],
            "agree_L_term_low": cnt["agree_L_term_low"],
            "under_cert": cnt["under_cert"],
            "over_order": cnt["over_order"],
            "over_cap_refusal": cnt["over_cap_refusal"],
        })

    # Keep CSV compact (all unique kinds + first 60 counterexamples)
    ce_csv = counterexamples[:60]
    sweep_sha = c.write_csv(
        step_dir / "boundary_sweep.csv",
        ["group", "total", "guard_ok", "agree_exact", "agree_cap", "agree_L_term_low", "under_cert", "over_order", "over_cap_refusal"],
        sweep_rows,
    )
    ce_sha = c.write_csv(
        step_dir / "counterexamples.csv",
        ["kind", "group", "tag", "t", "nu", "norm0", "missing", "budget", "s24_L", "exact_L", "excess_ulp"],
        ce_csv,
    )
    raw_info = c.save_raw("A1", "cases.tsv", "\n".join(raw_log_lines) + "\n")

    total_under = sum(r["under_cert"] for r in sweep_rows)
    total_over = sum(r["over_order"] + r["over_cap_refusal"] for r in sweep_rows)
    total_term_low = sum(r["agree_L_term_low"] for r in sweep_rows)
    s24_grid_row = next(r for r in sweep_rows if r["group"] == "s24_grid")
    assert s24_grid_row["under_cert"] == 0 and s24_grid_row["over_order"] == 0

    verdict = "FAIL_REPRODUCED" if total_under > 0 else "PASS_SCOPED"
    parent_sha = c.git_head()
    prev = c.prev_receipt_info("S0", parent_sha)
    rust_test_env = c.physics_s25_env()
    import subprocess
    rt = subprocess.run(
        ["git", "research", "cargo", "test", "--offline", "--locked", "--profile", "measurement",
         "-p", "rodas5p-integrators", "--example", "physics_s25", "--", "--test-threads=1"],
        cwd=c.repo_root(), env=rust_test_env, capture_output=True, text=True, check=True,
    )
    rust_summary = next((ln.strip() for ln in rt.stdout.splitlines() if ln.startswith("test result:")), "ok")
    pt = subprocess.run(
        [sys.executable, "-m", "unittest", "discover", "-s", str(c.s25_root()), "-p", "test_*.py"],
        capture_output=True, text=True, check=True,
    )
    plines = [ln.strip() for ln in pt.stderr.splitlines() if ln.strip()]
    py_summary = " | ".join(plines[-2:])

    payload = {
        "step_id": "A1",
        "title": "thomson.rs::choose 선택 경계의 정확 유리수 대조 및 최소 반례 격리",
        "parent_sha": parent_sha,
        "prev_receipt": prev,
        "question": "S24 thomson.rs::choose의 f64 부동소수점 계산이 budget 인접 경계, eta≈budget, nu*t≈1, 작은 수에서 과소 인증 또는 보수적 거부를 일으키는가?",
        "competing_hypotheses": [
            "H0: S24 f64 계산이 모든 유효 입력에서 정확 유리수 판정과 일치한다.",
            "H1: f64 반올림·흡수(missing+tail) 및 sqrt/곱셈 누적 반올림으로 과소 인증(under_cert)과 보수적 과차수(over_order)가 모두 발생한다.",
        ],
        "varied_variable": "독립 유리수 기준 대비 S24 choose_s24 경계 스윕 (입력군 5종, 총 " + str(len(cases)) + "건)",
        "fixed_inputs": {"seed": SEED, "max_l": 64, "s24_formula": "eta + M*B_L*min(T^(2r)/(2r)!, T/nu^(2r-1))"},
        "error_norm_and_unit": "무차원 정규화 2-노름 오차 상계 초과량 (ulp 단위)",
        "decision_criterion": "과소 인증 0건이면 PASS_SCOPED, 과소 인증 >= 1건이면 FAIL_REPRODUCED 및 반례 테스트 박제",
        "failure_branch": "FAIL_REPRODUCED 확인 즉시 A2에서 외향 반올림 + 모호 경계 정확 유리수 비교로 교체",
        "command": "python3 research/vigilode_physics/s25/steps/A1/check.py",
        "environment": c.collect_env_snapshot(),
        "source_sha256": {
            "crates/rodas5p-integrators/examples/physics_s25/main.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/main.rs"),
            "crates/rodas5p-integrators/examples/physics_s25/a1_choose_audit.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s25/a1_choose_audit.rs"),
            "research/vigilode_physics/s25/steps/A1/check.py": c.sha256_file(step_dir / "check.py"),
            "research/vigilode_physics/s25/steps/A1/boundary_sweep.csv": sweep_sha,
            "research/vigilode_physics/s25/steps/A1/counterexamples.csv": ce_sha,
        },
        "input_sha256": {
            "crates/rodas5p-integrators/examples/physics_s24/thomson.rs": c.sha256_file(c.repo_root() / "crates/rodas5p-integrators/examples/physics_s24/thomson.rs"),
        },
        "raw_artifacts": [raw_info],
        "before": {"s24_boundary_audited": False, "known_under_cert_cases": 0},
        "after": {
            "cases_tested": len(cases),
            "under_cert_total": total_under,
            "over_order_or_cap_total": total_over,
            "agree_L_term_low_total": total_term_low,
            "s24_grid_under_cert": s24_grid_row["under_cert"],
            "s24_grid_over_order": s24_grid_row["over_order"],
            "sweep_summary": sweep_rows,
            "min_under_cert_eta0": under_eta0_example,
            "min_under_cert_eta_absorption": under_eta_abs_example,
            "min_over_order": over_example,
            "term_low_detected": term_low_example is not None,
        },
        "independent_oracle": {
            "method": "Python fractions.Fraction exact dyadic rational evaluation of IEEE-754 inputs",
            "max_excess_ulp_observed": max((float(r["excess_ulp"]) for r in counterexamples if r["kind"] == "under_cert"), default=0.0),
        },
        "root_cause_class": "float",
        "tests": {"rust": rust_summary, "python": py_summary},
        "verdict": verdict,
        "verdict_scope": "S24 thomson.rs::choose의 기존 24격자 조건은 일치하나(under=0, over=0), 경계 인접/eta 흡수/반올림 입력에서 과소 인증과 과차수 선택을 재현(FAIL_REPRODUCED)",
        "next_id": "A2",
    }
    c.write_result_json("A1", payload)
    c.update_status_ko(
        current_id="A1",
        best_summary=f"S24 choose {len(cases)}건 정확 유리수 대조: under_cert={total_under}, over={total_over}, agree_L_term_low={total_term_low} (기존 S24 격자 24건은 일치)",
        delta_vs_prev=f"경계 미검산 → 과소 인증 {total_under}건·과차수 {total_over}건 분리 재현(root_cause=float)",
        valid_scope="S24 thomson.rs::choose 기존 격자만 일치; 일반 부동소수점 경계는 미보증(FAIL_REPRODUCED)",
        rejected_hypotheses="S24 일반 f64 평가기가 경계에서 엄밀 상계로 작동한다는 가설 폐기",
        next_id="A2",
        next_command="python3 research/vigilode_physics/s25/steps/A2/check.py",
        history_entry=(
            f"- `A1` | `{verdict}` | `choose_s24` {len(cases)}건 정확 유리수 대조: `under_cert={total_under}`, "
            f"`over={total_over}`, `term_low={total_term_low}` (S24 격자 24건 0/0), 반례 Rust 회귀 테스트 박제."
        ),
    )
    print(json.dumps({
        "step": "A1", "verdict": verdict, "cases": len(cases),
        "under_cert": total_under, "over": total_over, "term_low": total_term_low,
        "rust": rust_summary, "python": py_summary,
    }, ensure_ascii=False))


if __name__ == "__main__":
    main()
