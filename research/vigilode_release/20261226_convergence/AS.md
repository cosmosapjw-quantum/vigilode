# AutoSim의 후보와 실행 증거 대조

판정은 개발용 고정 문제군 평가기 수리 완료, 비용 순위와 신규 계수 채택 보류다.
e7c730ff618cf916add46e0d473cee551e040b51 통합 기반에서 Rust 실행 파일 SHA-256은
e25db56e48c43c7f0fa39786993e2ce1f20518391cb826a9989a359dbb4dfd97였다.
이 해시는 테스트 당시 디버그 바이너리의 관측값이다. source_sha 필드는 호출자가 넘긴 기반 커밋이며
동시 작업 중의 모든 소스와 바이너리 간 바이트 동등성을 입증하지 않는다.

## 이론 R1–R10

|단계|검증 내용과 결론|
|---|---|
|R1|제안 수, 실행 수, 비교 가능한 비용의 정의를 분리했다.|
|R2|f8653d524의 grammar.py, scheduler.py, native_runner.py와 Rust handle_eval_candidate 및 12월 14일 SQLite 원장을 대조했다.|
|R3|Rust 고정 tableau는 제안된 임의의 embedded 가중치 변경을 소비하지 않는다. 기존의 110은 고유 실행 수로 사용할 수 없다.|
|R4|요청을 그대로 수용하는 방법, 선언적 동치 축약, 바인딩 없는 변이 거부를 비교했다. 동치 증거가 없는 축은 거부한다.|
|R5|가족 f의 seed와 비교한 의미 차이를 Δ, 해당 Rust 요청이 소비하는 변경 가능 축을 A_f라 하면 Δ ⊆ A_f가 실행 필요조건이다. 실제 효과를 보장하는 충분조건은 아니다.|
|R6|F03의 대칭 가중치 b_hat=(1/4,1/4,1/4,1/4)는 합이 1이고 c=(0,1/3,2/3,1)에 대해 내적이 1/2이다. 정확 검사 통과 후에도 Rust 고정값과 달라 UNBOUND가 맞다.|
|R7|이전 원장 1,040행 중 36행만 보수적 고정 ABI 범위에 있다. cases가 있는 107행 중 25행이 범위 내이며 82행은 추가 바인딩 증거가 필요하다. AS_audit.json에 원장 해시와 결과를 기록했다.|
|R8|종전 기록의 유효한 실행 결과는 그대로 보존한다. 82행의 수치가 틀렸다고 단정할 수 없고 그 제안의 특정 변경 효과로 귀속할 증거가 부족하다.|
|R9|고정 목표 E_i의 유한 격자 비용은 Σ_i min{t_ij : e_ij ≤ E_i}다. 측정된 성공 셀만 사용하고 공통 목표 미도달·누락·실패 시 비용을 미정으로 둔다. 보간 및 외삽은 하지 않는다.|
|R10|실제 달성 오차 블록, 후보별 할당, fallback과 최악 블록의 측정 증거가 없는 과거 후보는 13목적 순위에서 제외한다.|

## 구현 C1–C10

|단계|실행과 검증|
|---|---|
|C1|수정 전 Python 9건 통과를 확인했다. 이전 원장의 binary_sha 1,040건이 모두 bound였다.|
|C2|실행 전 대수 기각 3건, 케이스 포함 107건, 캐시 772건, 예산 제한 158건의 경로를 추적했다.|
|C3|임의 계수와 지원되지 않는 모듈 변경을 분리해 UNBOUND로 기록한다. 후보 float ID의 15자리 반올림을 제거했다.|
|C4|과거 원장은 해시 확인 후 읽기 전용으로 접근했다. 기존 CTXC 및 REC는 변경하지 않았다.|
|C5|Python v3_fixed_suite에서 새 프로세스 실행과 동일 조건 SQLite 재사용을 구분했다. source·binary·suite·rustc·CPU·경로·버전·후보를 대조하고, 다른 후보 간 재사용을 제거했다.|
|C6|14개 단위 테스트 통과. 잘못된 응답 ID, 누락·중복, NaN, false_success 합계, 빌드 변경 및 예산 재개를 포함한다. 프로세스 계수 단위 테스트에는 모의 응답을 사용했다.|
|C7|실제 Rust 디버그 실행 4회에서 F02의 DAE 제약 실패와 F03·F04·F06의 고정 문제군 통과를 관측했다. 다섯 번째 b_hat 변이는 실행 전 UNBOUND다.|
|C8|수정 중 AS_smoke.json과 최종 AS_smoke_v3.json에서 22셀의 시간 제외 전 필드와 다섯 판정이 일치했다. 독립 재빌드 및 성능 측정은 포함하지 않는다.|
|C9|실행 전후 바이너리 해시 대조, 기존 107개 결과의 응답 셀 집합 확인, git diff --check 및 회귀를 실시했다.|
|C10|기존 v2 기록과 신규 v3 판정을 구분한다. 향후 Rust가 실제로 사용한 tableau, stage/estimator 및 모듈 활성화 기록을 반환한 뒤 신규 계수 범위를 재개한다.|

## 재현 방법

저장소 루트에서 BIN은 해당 소스로 컴파일된 autosim_evolution_bench 경로다.

```bash
export PYTHONPATH=tools/autosim_vigilode
D=research/vigilode_release/20261226_convergence
python3 -B -m unittest discover -s tools/autosim_vigilode/tests -v
python3 -B "$D/AS_audit.py" "$HOME/vigilode-preserved/20261214-autosim-evolution/db/provenance.sqlite"
python3 -B "$D/AS_smoke.py" "$BIN" "$(git rev-parse HEAD)" "$(rustc -V)"
```

Pareto 입력은 공통 목표와 비교 조건을 가리키는 comparison_sha와 측정된 목적함수 전부가 필요하다.
v3_fixed_suite는 이 증거를 생성하지 않으며 고정 허용오차·고정 스텝·마이크로벤치 비용을 fixed_suite_wall_seconds로만 보존한다.
해시의 외부 신뢰성과 실험 블록 집계는 후속 검증 대상이다.
변이 DSL의 타입 검사가 모든 입력을 포괄한다는 주장이나 1,040개 전체 네이티브 재실행 주장은 하지 않는다.
