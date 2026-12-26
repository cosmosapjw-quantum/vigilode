# AS-P · 동일 달성 오차에서의 관측 JVP 비용

개발용 종점 지표의 최소 관측 비용을 구한다. 자동 solver 채택, 외부 솔버 우위, 절대 오차 인증, 전체 Pareto 승격은 이 실험의 판정 범위 밖이다.

| 단계 | 수학적 정의 및 반례 | 구현과 검증 |
|---|---|---|
| R1 / C1 | 서로 다른 적응 제어기는 같은 허용오차에서 서로 다른 오차에 도달한다. | `precision.py`가 `seed_candidates()`의 F01_G3FrgHybrid, G3CurrentW, FrgCurrentW, F05_Portfolio를 고정했다. 기존 논문·로그의 동명 후보와 동일하다고 가정하지 않는다. |
| R2 / C2 | 비교 단위는 문제와 크기의 쌍이다. | regular_stiff, osc_stiff, nonnormal 각각 n=24,64, 종점은 순서대로 0.5,0.5,0.3이다. 각 셀에서 rtol=1e-4,1e-6,1e-8,1e-10, atol=rtol×1e-3으로 총 96행을 요구한다. |
| R3 / C3 | 기준해의 유효성은 오차 정의의 전제다. | `autosim_evolution_bench.rs::ref_mf_solution`은 ProtectedJfRodas5p (1e-12,1e-14) 결과의 성공·종점·차원·유한성을 검사한다. 같은 계열이어서 공통 편향은 남는다. |
| R4 / C4 | E = maxᵢ abs(yᵢ−yᵣₑ𝒻,ᵢ)/(1+abs(yᵣₑ𝒻,ᵢ)). 작은 성분은 절대오차, 큰 성분은 상대오차에 가깝다. | `max_rel_err`의 종점 값만 사용한다. 이 ABI에서 peak는 종점 복사본이며 invariant·positivity는 0 상수다. 이들 물리량은 미검증이다. |
| R5 / C5 | 목표 τ에서 성공·거짓 성공 없음·E≤min(τ,25 rtol)인 행만 허용한다. | `check_response`로 식별자, 셀 전수성, 유한성, 계수 범위, 거짓 성공 집계를 확인하고 `select`로 필터링한다. |
| R6 / C6 | 각 문제에서 (JVP, E, rtol)의 사전식 최소를 취한다. 단조 수렴이나 보간을 가정하지 않는다. | τ=1e-6,1e-8,1e-10 각각에 대해 원행과 선택한 rtol·E·JVP·RHS·PC를 보존한다. F05는 probe 비용을 포함하는 Rust 반환 카운터를 그대로 쓰며 JVP≥2를 검사한다. |
| R7 / C7 | 누락을 0으로 대입하면 실패 후보가 유리하다. | `reduce_runs`는 목표 미달 셀을 null로 보존한다. 6개 모두 달성해야 합을 기록한다. 개별 성공 셀은 진단용이며 전체 실패 판정을 뒤집을 수 없다. |
| R8 / C8 | 더 엄격한 목표의 허용집합은 느슨한 목표의 부분집합이다. 최소 JVP는 양쪽 모두 존재하면 비감소한다. | 아래 합성 반례에서 값싼 실패·거짓 성공·목표 초과·허용오차 위반을 제거한다. 경계 등호와 목표 강화시 누락을 검사한다. |
| R9 / C9 | 호출 비용의 합은 시간·할당·메모리의 순위를 결정하지 않는다. | debug 실행은 최대 동시 2개, 작업당 300초, CPU 고정 없음, 내부 스레드 설정 1이다. 첫 50초 제한 예행은 재빌드와 겹쳐 중단했으며 근거에서 제외했다. |
| R10 / C10 | 이산 격자에서 사후 선택한 최솟값은 실사용 정책의 낙관적 하한이다. | `--verify`가 고정 후보 요청·suite·binary 일관성과 요약을 원행에서 재계산한다. 원행 진위와 컴파일 입력은 별도 저장소 manifest 및 실재실행으로 검증한다. |

## 재현

저장소 루트에서 새 출력 경로를 지정한다. 기존 결과를 덮어쓰지 않는다. `BIN`은 이 변경의 measurement 예제 실행 파일이다. 실행 중 빌드 변경이나 timeout은 결과 보류 사유다. `source_sha`는 실행 전 HEAD이며 미커밋 변경이 포함된 빌드의 식별에는 binary SHA-256과 별도 변경 기록도 필요하다.

```bash
D=research/vigilode_release/20261226_convergence
git research run 3000000 1000000 -- nice -n 15 python3 -B "$D/precision.py" --binary "$BIN" --out "$OUT"
python3 -B "$D/precision.py" --verify "$OUT"
```

## 합성 음성 대조와 경계

```bash
python3 -B - "$D/precision.py" <<'PY'
import runpy, sys
g = runpy.run_path(sys.argv[1])
select = g["select"]
r = dict(success=True, false_success=False, endpoint_error=1e-8, rtol=1e-6,
         jvp_calls=23, rhs_calls=9, pc_apps=2, invariant_drift=0., positivity_violation=0.)
cheap = dict(r, jvp_calls=1)
bad = [dict(cheap, success=False), dict(cheap, false_success=True),
       dict(cheap, endpoint_error=1.01e-8), dict(cheap, rtol=1e-10)]
assert all(select([x], 1e-8) is None for x in bad)
assert select([r] + bad, 1e-8)["jvp_calls"] == 23
assert select([r], 1e-10) is None
assert select([r, dict(cheap, endpoint_error=1e-7)], 1e-6)["jvp_calls"] == 1
print("7 selection controls passed")
PY
```

격자 전수성과 실패 분류도 실제 데이터와 분리해서 검산한다. 이 테스트에 사용한 인공 값은 실측 표에 포함하지 않는다.

```bash
python3 -B - "$D/precision.py" <<'PY'
from copy import deepcopy
import runpy, sys
g = runpy.run_path(sys.argv[1])
runs, digest = {}, "0"*64
for family in g["FAMILIES"]:
    seed = g["SEEDS"][family]
    req = g["build_eval_request"](seed, g["RTOLS"])
    cases = [dict(case_id=key, category=kind, rtol=t, success=True, false_success=False,
                  endpoint_error=t, peak_error=t, dense_error=None, wall_seconds=1.,
                  jvp_calls=17, rhs_calls=5, pc_apps=1, linear_solves=3, rejected_steps=0,
                  constraint_defect=0., invariant_drift=0., positivity_violation=0.)
             for key, kind, t in g["expected_cells"](family, g["RTOLS"])]
    suite = g["suite_digest"](seed, g["RTOLS"])
    raw = dict(candidate_id=req["candidate_id"], mode=req["mode"], family=family,
               cases=cases, false_success_total=0, binary_sha=digest, suite_sha=suite,
               request_sha=g["sha256_obj"]({k:v for k,v in req.items() if k != "candidate_id"}))
    runs[family] = dict(binary_sha=digest, suite_sha=suite, raw=raw, disposition="ADMITTED",
                        native_launched=True)
reduce = g["reduce_runs"]
f = g["FAMILIES"][0]
assert reduce(runs, digest)[f]["targets"]["1e-10"]["sum_jvp_if_complete"] == 102
for change in ("drop", "duplicate", "negative", "binary", "request", "timeout"):
    trial = deepcopy(runs)
    raw = trial[f]["raw"]
    if change == "drop": raw["cases"].pop()
    if change == "duplicate": raw["cases"][0] = raw["cases"][1]
    if change == "negative": raw["cases"][0]["jvp_calls"] = -1
    if change == "binary": raw["binary_sha"] = "f"*64
    if change == "request": raw["request_sha"] = "a"*64
    if change == "timeout": trial[f]["disposition"] = "TIMEOUT"
    try: reduce(trial, digest)
    except (ValueError, RuntimeError): continue
    raise AssertionError(change)
runs[f]["raw"]["cases"][3]["endpoint_error"] = 2e-10
res = reduce(runs, digest)[f]["targets"]["1e-10"]
assert res["hit"] == 5 and res["sum_jvp_if_complete"] is None
print("6 malformed trials rejected, full and incomplete coverage checked")
PY
```

## 실측 판독

`PRECISION.json`은 이 분기의 실측 원행을 포함할 때만 근거로 사용한다. 파일 누락·요약 누락·검증 실패는 보류다. 아래 검산은 τ 감소에 따른 비감소성과 셀별 선택 행의 실재·최소성을 확인한다. 각 줄은 family, case, 목표별 JVP 순이며 미달은 None이다. 별도 성능 판정에서는 최소한 동일 예산의 독립 기준해 오차 경계, 배포 전 고정한 허용오차 선택 정책, 실패·fallback 비용, 분리된 시간 및 할당 측정이 필요하다.

```bash
set -e
python3 -B "$D/precision.py" --verify "$OUT"
python3 -B - "$OUT" <<'PY'
import json, sys
with open(sys.argv[1]) as f:
    rec = json.load(f)
for family, summary in rec["summary"].items():
    data = rec["runs"][family]["raw"]["cases"]
    for case in sorted(set(r["case_id"] for r in data)):
        costs = []
        for target in (1e-6, 1e-8, 1e-10):
            choice = summary["targets"][str(target)]["cells"][case]
            cohort = [r for r in data if r["case_id"] == case and r["success"]
                      and not r["false_success"] and r["endpoint_error"] <= target
                      and r["endpoint_error"] <= 25 * r["rtol"]
                      and r["invariant_drift"] <= 1e-11 and r["positivity_violation"] <= 1e-12]
            best = min((r["jvp_calls"] for r in cohort), default=None)
            assert best == (choice and choice["jvp_calls"])
            assert choice is None or any(all(r[k] == v for k,v in choice.items()) for r in cohort)
            costs.append(best)
        assert all(y is None or (x is not None and x <= y) for x,y in zip(costs, costs[1:]))
        print(family, case, *costs)
PY
```

## 실측과 실패 보존

측정 소스는 956e80c7a, rustc 1.100.1이다. dev 4개 작업은 각각 300초 시간 제한에 걸려 PRECISION_DEV_TIMEOUT.json에 별도로 보존했다. measurement는 96행 모두 완료했고 4개 후보의 고정 조건을 통과했다. CPU 고정 및 독립 시간 블록이 없으므로 시간 순위를 사용하지 않는다.

| 후보 | 1e−6 | 1e−8 | 1e−10 |
|---|---:|---:|---:|
|F01|15617|30165|86071|
|G3CurrentW|17181|30906|86793|
|FrgCurrentW|15833|28034|75417|
|F05|29740|43254|미완전 5/6|

F05가 1e−10에서 놓친 셀은 osc_stiff_n64다. 원행에서 목표별로 골라 합한 최소 JVP이며 온라인 정책의 실제 실행비는 따로 측정해야 한다.
