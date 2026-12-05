"""Read-only reduction of the preserved, admitted five-block cache campaign.

No native solver, Cargo command or timing experiment is executed. The frozen
BENCHMARK_PLAN statistic is reused; heterogeneous-case summaries are descriptive.
"""
from pathlib import Path
import argparse
import hashlib
import itertools
import json
import math
import statistics
import struct

KEYS = ("route", "dimension", "interior_queries", "lifted", "iteration", "workspace_reused")
SEMANTIC = ("complete", "final_time_bits", "final_state_bits", "requested_times_bits",
            "sample_bits", "work_counters_debug", "stats", "max_absolute_error_named_riccati_reference")
ALLOC_FIELDS = ("alloc_calls", "alloc_zeroed_calls", "realloc_calls", "allocated_requested_bytes",
                "reallocated_old_bytes", "reallocated_new_bytes", "dealloc_calls", "allocation_failures")


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def typed_bits_equal(a, b):
    if type(a) is not type(b):
        return False
    if isinstance(a, float):
        return struct.pack(">d", a) == struct.pack(">d", b)
    if isinstance(a, dict):
        return a.keys() == b.keys() and all(typed_bits_equal(a[k], b[k]) for k in a)
    if isinstance(a, list):
        return len(a) == len(b) and all(typed_bits_equal(x, y) for x, y in zip(a, b))
    return a == b


def index(data):
    rows = {tuple(r[k] for k in KEYS): r for r in data["records"]}
    if len(rows) != len(data["records"]):
        raise ValueError("duplicate record key in previously admitted input")
    return rows


def descriptor(rows):
    values = [row["S"] for row in rows]
    return {"case_count": len(rows), "min_S": min(values), "max_S": max(values),
            "median_S_descriptive_only": statistics.median(values),
            "S_above_1": sum(x > 1 for x in values), "S_below_1": sum(x < 1 for x in values),
            "S_equal_1": sum(x == 1 for x in values),
            "min_cases": [r["case"] for r in rows if r["S"] == min(values)],
            "max_cases": [r["case"] for r in rows if r["S"] == max(values)]}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default=str(Path(__file__).resolve().parents[4]))
    parser.add_argument("--out-json")
    parser.add_argument("--out-md")
    args = parser.parse_args()
    root = Path(args.root).resolve()
    folder = root / "research/vigilode_release/20261206_frg/cache"
    output_json = Path(args.out_json) if args.out_json else folder / "COST_RESULT.json"
    output_md = Path(args.out_md) if args.out_md else folder / "CAMPAIGN_FINDINGS_KO.md"
    if output_json.exists() or output_md.exists():
        raise FileExistsError("summary outputs already exist; preserved records must not be replaced")
    inputs = {}

    def read(path, expected=None):
        path = Path(path)
        if not path.is_absolute():
            path = root / path
        data = path.read_bytes(); digest = hashlib.sha256(data).hexdigest()
        if expected is not None and digest != expected:
            raise ValueError(f"input changed: {path}")
        inputs[str(path)] = {"sha256": digest, "bytes": len(data)}
        return json.loads(data)

    analysis = read(folder / "PAIRED_ANALYSIS.json")
    campaign = read(folder / "raw/CAMPAIGN.json")
    plan_path = root / "research/vigilode_release/20261206_frg/BENCHMARK_PLAN.json"
    plan = read(plan_path, campaign["plan_sha256"])
    assert analysis["admission"] == "ADMITTED_EXACT_FROZEN_CAMPAIGN"
    assert analysis["all_native_semantics_equal"] is True and analysis["independent_blocks"] == 5
    assert campaign["status"] == "COMPLETE" and len(campaign["runs"]) == 14
    raw = {run["label"]: read(run["output"], run["output_sha256"]) for run in campaign["runs"]}
    rows = {label: index(data) for label, data in raw.items()}
    expected_cases = set(itertools.product(["C2", "C3"], [32, 128], [0, 1, 16], [False, True], [False, True]))
    published = {tuple(r["case"]): r for r in analysis["summary"]}
    assert len(published) == 48 and set(published) == expected_cases
    case_results = []
    for case in sorted(expected_cases):
        route, n, m, lifted, reuse = case
        metric = "integration_output_ns" if reuse else "solver_setup_plus_integration_output_ns"
        deltas = []
        for block in range(1, 6):
            a, b = rows[f"block{block:02d}_baseline"], rows[f"block{block:02d}_candidate"]
            logs = []
            for technical in range(3):
                key = (route, n, m, lifted, technical, reuse)
                logs.append(math.log(a[key][metric] / b[key][metric]))
            deltas.append(statistics.median(logs))
        speed = math.exp(statistics.median(deltas))
        low, high = math.exp(min(deltas)), math.exp(max(deltas))
        original = published[case]
        assert speed == original["speed_ratio_exp_median_block_log"]
        assert low == original["min_block_speed_ratio"] and high == original["max_block_speed_ratio"]
        case_results.append({"case": list(case), "route": route, "dimension": n,
                             "interior_queries": m, "lifted": lifted, "workspace_reused": reuse,
                             "metric": metric, "independent_blocks": 5, "technical_repetitions_per_block": 3,
                             "S": speed, "candidate_to_baseline_time_ratio": 1 / speed,
                             "candidate_time_change_percent": 100 * (1 / speed - 1),
                             "min_block_S": low, "max_block_S": high,
                             "block_log_ratios": deltas,
                             "all_five_block_S_above_1": low > 1,
                             "all_five_block_S_below_1": high < 1})
    groups = {"all": descriptor(case_results),
              "by_route": {route: descriptor([x for x in case_results if x["route"] == route]) for route in ["C2", "C3"]},
              "by_m": {str(m): descriptor([x for x in case_results if x["interior_queries"] == m]) for m in [0, 1, 16]},
              "by_route_m": {f"{route}_m{m}": descriptor([x for x in case_results if x["route"] == route and x["interior_queries"] == m])
                             for route in ["C2", "C3"] for m in [0, 1, 16]}}

    semantic_groups, semantic_mismatches = {}, []
    for group in ["warmup"] + [f"block{b:02d}" for b in range(1, 6)] + ["allocation"]:
        a, b = rows[group + "_baseline"], rows[group + "_candidate"]
        assert a.keys() == b.keys()
        scalar_samples = 0
        for key in sorted(a):
            scalar_samples += sum(len(row) for row in a[key]["sample_bits"])
            for field in SEMANTIC:
                if not typed_bits_equal(a[key][field], b[key][field]):
                    semantic_mismatches.append({"group": group, "case": list(key), "field": field})
        semantic_groups[group] = {"paired_records": len(a), "sample_state_scalars_compared": scalar_samples}
    assert not semantic_mismatches

    allocation_cases = []
    a, b = rows["allocation_baseline"], rows["allocation_candidate"]
    assert len(a) == len(b) == 48
    for key in sorted(a):
        x, y = a[key]["allocations"], b[key]["allocations"]
        integration_delta = {k: y["integration_output"][k] - x["integration_output"][k] for k in ALLOC_FIELDS}
        both_zero = all(x["integration_output"][k] == y["integration_output"][k] == 0 for k in ALLOC_FIELDS)
        reuse = key[-1]
        if reuse:
            assert x["setup"] is None and y["setup"] is None
            setup_delta = None; expected_setup = True
        else:
            setup_delta = {k: y["setup"][k] - x["setup"][k] for k in ALLOC_FIELDS}
            expected = {k: 0 for k in ALLOC_FIELDS}
            expected.update(alloc_zeroed_calls=1, allocated_requested_bytes=24 * key[1])
            expected_setup = setup_delta == expected
        allocation_cases.append({"case": list(key), "setup_delta": setup_delta,
                                 "expected_setup_delta_matches": expected_setup,
                                 "integration_delta": integration_delta,
                                 "both_arm_integration_counters_all_zero": both_zero})
    assert all(x["expected_setup_delta_matches"] and x["both_arm_integration_counters_all_zero"] for x in allocation_cases)

    error_observations = [(record["max_absolute_error_named_riccati_reference"], label, key)
                          for label, arm_rows in rows.items() for key, record in arm_rows.items()]
    maximum_error = max(x[0] for x in error_observations)
    maximum_cases = sorted({x[2][:4] + (x[2][5],) for x in error_observations if x[0] == maximum_error})
    error_by_route = {route: max(x[0] for x in error_observations if x[2][0] == route) for route in ["C2", "C3"]}

    manifests = {}
    for role in ["baseline", "candidate"]:
        identity = campaign["binary_identity"][role]
        receipt = read(identity["build_receipt"], identity["build_receipt_sha256"])
        manifests[role] = read(receipt["source_manifest"], identity["source_manifest_sha256"])
    source_diffs = [{"path": path, "baseline_sha256": manifests["baseline"].get(path),
                     "candidate_sha256": manifests["candidate"].get(path)}
                    for path in sorted(set(manifests["baseline"]) | set(manifests["candidate"]))
                    if manifests["baseline"].get(path) != manifests["candidate"].get(path)]
    assert [x["path"] for x in source_diffs] == ["crates/vigilode-bench/Cargo.lock", "crates/vigilode/src/evo_wave06.rs"]
    # These are source/configuration observations, not another Cargo invocation.
    for filename in ["Cargo.toml", "crates/vigilode/Cargo.toml", "crates/vigilode-bench/Cargo.toml"]:
        path = root / filename; inputs[str(path)] = {"sha256": sha(path), "bytes": path.stat().st_size}
    bench_manifest = (root / "crates/vigilode-bench/Cargo.toml").read_text()
    root_manifest = (root / "Cargo.toml").read_text()
    vigilode_manifest = (root / "crates/vigilode/Cargo.toml").read_text()
    assert "[workspace]" in bench_manifest and '"crates/vigilode-bench"' not in root_manifest
    assert "vigilode-bench" not in vigilode_manifest

    result = {"schema": "vigilode.frg-cache-cost-result.v1", "date_kst": "2026-12-06",
              "scope": "Read-only descriptive reduction of the actual preserved campaign; no new timing, Cargo or solver changes.",
              "campaign_status": campaign["status"], "campaign_wall_seconds": campaign["total_wall_seconds"],
              "actual_runs": 14, "timing_arms": 10, "timing_records": 1440,
              "warmup_and_allocation_records": 192, "independent_blocks_per_case": 5,
              "statistic": plan["statistics"], "case_key": ["route", "n", "m", "lifted", "workspace_reused"],
              "case_count": 48, "case_results": case_results, "descriptive_groups_only": groups,
              "extrema": {"minimum_S": min(case_results, key=lambda x: x["S"]),
                          "maximum_S": max(case_results, key=lambda x: x["S"])},
              "semantic_comparison": {"all_fields_typed_and_bit_equal": True, "fields": list(SEMANTIC),
                                      "groups": semantic_groups, "paired_timing_records": 720,
                                      "paired_control_records": 96, "total_paired_records": 816,
                                      "mismatches": [],
                                      "scope": "Native f64 bit-vector fields compare as u64; parsed float metadata compare by packed binary64, containers by shape/type, and counter strings byte-for-byte. Timing, allocation and labels are excluded."},
              "allocation": {"case_count": 48, "fresh_cases": 24, "reused_cases": 24,
                             "all_fresh_setup_delta_matches_one_zeroed_allocation_plus_24n_bytes": True,
                             "n32_added_requested_bytes": 768, "n128_added_requested_bytes": 3072,
                             "all_48_cases_both_arm_integration_counters_zero": True,
                             "reused_setup_is_null_not_a_fresh_setup_measurement": True,
                             "scope": "Existing Rust GlobalAlloc counters; not peak/live/RSS bytes, foreign malloc, teardown or model construction.",
                             "cases": allocation_cases},
              "named_analytic_error": {"maximum_absolute_error_all_14_runs": maximum_error,
                                       "by_route": error_by_route,
                                       "cases_attaining_maximum": [list(x) for x in maximum_cases],
                                       "scope": "f64 evaluation of the named Riccati analytic expression at requested times only; not a rigorous continuous-error enclosure."},
              "build_source_comparison": {"same_path_set": manifests["baseline"].keys() == manifests["candidate"].keys(),
                                          "baseline_file_count": len(manifests["baseline"]),
                                          "candidate_file_count": len(manifests["candidate"]),
                                          "changed_entries": source_diffs,
                                          "probe_dependency_closure_note": "The independent vigilode-bench crate declares its own [workspace], is absent from root workspace members and is not a vigilode dependency. Its separate Cargo.lock is outside the root -p vigilode --example probe closure. Whole source manifests nevertheless differ in both recorded entries."},
              "claim_limits": ["The timing grid is shared-host diagnostic evidence only.",
                               "Case/group medians do not estimate a pooled or universal speedup.",
                               "Unfavorable cells are retained without deletion or remeasurement.",
                               "No G0, default solver or release qualification promotion follows."],
              "generator_sha256": sha(Path(__file__)), "bound_inputs": inputs}
    # Verify that this read-only reduction did not alter any bound raw/config input.
    assert all(sha(path) == info["sha256"] for path, info in inputs.items())
    text = make_markdown(result)
    with output_json.open("x") as stream:
        json.dump(result, stream, indent=2); stream.write("\n")
    output_md.write_text(text, encoding="utf-8")
    print(json.dumps({"case_count": 48, "independent_blocks": 5,
                      "all_semantic_fields_typed_and_bit_equal": True,
                      "all_allocation_cases_verified": True,
                      "maximum_named_analytic_error": maximum_error,
                      "outputs": {str(output_json): sha(output_json), str(output_md): sha(output_md)}}))


def make_markdown(result):
    g = result["descriptive_groups_only"]
    lo, hi = result["extrema"]["minimum_S"], result["extrema"]["maximum_S"]
    lines = ["# 실제 cache campaign 비용 결과 — 2026-12-06", "",
             "실제 보존된 5개 AB/BA block을 읽어 요약했다. 새 timing, Cargo, solver 변경, 재측정은 수행하지 않았다. 14회 실행은 모두 완료되었으며 전체 campaign wall time은 " + f"{result['campaign_wall_seconds']:.9f}초다.", "",
             "## 통계와 전체 결과", "",
             "각 cell과 block에서 세 technical repetition의 log(T_baseline/T_candidate)의 median을 구하고, 다섯 block median의 exponential을 S로 정의했다. S>1이면 해당 정의에서 candidate 시간이 작고, S<1이면 크다. 독립 단위는 5개 block이며 15개 반복으로 부풀리지 않는다.", "",
             f"48 cell의 S 범위는 **{lo['S']:.12f}–{hi['S']:.12f}**다. S>1은 {g['all']['S_above_1']}개, S<1은 {g['all']['S_below_1']}개다. 48 cell의 단순 descriptive median은 {g['all']['median_S_descriptive_only']:.12f}이며, 서로 다른 문제·API 조건을 합친 speedup 추정량이나 통계적 우월성 판정이 아니다.", "",
             "| Route | m | Cell 수 | S 최솟값 | S 최댓값 | Descriptive median | S>1 / S<1 |",
             "|---|---:|---:|---:|---:|---:|---:|"]
    for route in ["C2", "C3"]:
        for m in [0, 1, 16]:
            z = g["by_route_m"][f"{route}_m{m}"]
            lines.append(f"| {route} | {m} | {z['case_count']} | {z['min_S']:.9f} | {z['max_S']:.9f} | {z['median_S_descriptive_only']:.9f} | {z['S_above_1']} / {z['S_below_1']} |")
    lines += ["", "전체 route 범위와 m별 범위, 48개 cell의 원래 S·block extrema·log ratio는 COST_RESULT.json에 모두 남겼다.", "",
              "## 불리한 cell을 포함한 판정", "",
              f"최솟값은 C3, n=32, m=1, lift on, reused workspace의 S={lo['S']:.12f}다. 이에 대응하는 candidate/baseline 시간비는 {1/lo['S']:.12f}, 즉 약 {100*(1/lo['S']-1):.4f}% 증가다. 다섯 block의 S 범위도 {lo['min_block_S']:.12f}–{lo['max_block_S']:.12f}로 모두 1보다 작았다.", ""]
    other = next(r for r in result["case_results"] if r["case"] == ["C2", 32, 16, False, False])
    lines += [f"C2, n=32, m=16, lift off, fresh workspace도 S={other['S']:.12f}로, 해당 시간비 기준 약 {other['candidate_time_change_percent']:.4f}% 증가했다. 그 block 범위는 {other['min_block_S']:.12f}–{other['max_block_S']:.12f}다. 이 불리한 결과를 삭제하거나 재측정하지 않았다.", "",
              f"최댓값은 C2, n=128, m=16, lift off, reused workspace의 S={hi['S']:.12f}이고 block 범위는 {hi['min_block_S']:.12f}–{hi['max_block_S']:.12f}다. C3의 m=16 cell 8개는 모두 S>1이었지만, 전체 grid는 명백히 혼재한다. row arithmetic 감소가 전체 elapsed time 개선을 보장한다는 주장은 이 자료로 성립하지 않는다. 원인별 비용 분해나 일반적 우월성도 추론하지 않는다.", "",
              "## 동일한 의미 출력의 범위", "",
              "720개 timing record 쌍과 warmup/allocation의 96개 control record 쌍, 총 816개 쌍을 확인했다. final_time_bits, final_state_bits, requested_times_bits, sample_bits는 저장된 u64 bit pattern이 모두 같다. complete, WorkCounters debug 문자열, 전체 stats와 named analytic error도 동일하다. stats/error의 JSON float는 packed binary64로 비교해 signed zero를 포함한 bit 차이까지 검사했고, 배열 길이·자료형도 함께 비교했다. timing·allocation·arm label·source identity가 같다는 뜻은 아니다.", "",
              "## 전체 48개 allocation cell", "",
              "별도 allocator binary의 baseline/candidate 48쌍을 모두 확인했다. fresh workspace 24 cell 모두 setup alloc_zeroed_calls가 정확히 1 증가하고 allocated_requested_bytes가 정확히 24n 증가했다: n=32는 +768 bytes, n=128은 +3,072 bytes다. 나머지 setup counter 차이는 모두 0이다.", "",
              "reused workspace 24 cell의 setup은 양쪽 모두 null이며, 새 setup 측정이 없다는 뜻이다. 양 arm의 모든 48 cell에서 integration/output 구간의 allocation counter가 절대값으로 모두 0이었다. 이는 기존 Rust GlobalAlloc 관측 범위이며 peak/live/RSS bytes, 외부 malloc, model construction 또는 object teardown 계측으로 확대해 읽으면 안 된다.", "",
              "## Named analytic error와 측정 범위", "",
              f"전체 14회 실행에서 requested times의 최대 절대오차는 {result['named_analytic_error']['maximum_absolute_error_all_14_runs']:.17g}다. Route별 최댓값은 C2={result['named_analytic_error']['by_route']['C2']:.17g}, C3={result['named_analytic_error']['by_route']['C3']:.17g}다. 이는 명시한 Riccati 해를 f64로 평가한 reference와의 finite sample 차이이며, 전체 연속 구간의 rigorously enclosed ODE error가 아니다. 이 grid는 rtol=atol=1.0의 동일 옵션 비교이며 G0 정확도 qualification을 대신하지 않는다.", "",
              "Fresh cell의 시간은 workspace/backend/output buffer setup + integration/output materialization이고 reused cell은 integration/output이다. immutable model construction은 별도로 기록했으며 JSON/reference 검사와 teardown은 이 solver phase clock 밖에 있다.", "",
              "## Build source identity", "",
              "두 build의 source manifest는 정확히 두 entry에서 다르다. 따라서 whole-tree byte identity가 같다고 말하지 않는다.", "",
              "| 경로 | Baseline SHA-256 | Candidate SHA-256 |", "|---|---|---|"]
    for diff in result["build_source_comparison"]["changed_entries"]:
        lines.append(f"| {diff['path']} | {diff['baseline_sha256']} | {diff['candidate_sha256']} |")
    lines += ["", "vigilode-bench는 자체 [workspace]를 선언한 별도 crate이며 root workspace member 목록과 vigilode dependency에 포함되지 않는다. 그 별도 Cargo.lock 변화는 root에서 -p vigilode --example probe를 빌드한 dependency closure 밖이다. root probe closure 안에서 관측된 source 변화는 evo_wave06.rs의 cache 구현이다. 이 구분과 두 manifest의 실제 차이를 함께 보존한다.", "",
              "## 결론", "",
              "구현은 이 finite grid의 stored outputs·work·stats를 보존했고 integration allocation을 추가하지 않았다. setup에는 24n bytes와 zeroed allocation 1회가 추가되며 비용 결과는 mixed다. 이 결과를 solver qualification, production default 승격, 원래 G0 달성 또는 일반적 속도 우월성으로 바꾸지 않는다. 모든 불리한 cell과 원 raw 자료를 유지한다.", ""]
    return "\n".join(lines)


if __name__ == "__main__":
    main()
