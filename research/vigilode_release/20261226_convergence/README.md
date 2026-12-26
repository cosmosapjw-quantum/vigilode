# VigilODE 수렴 연구 및 production 전환 계획

2026-12-26 KST · **개발 후보만 제한 수용. 0.3.0-exp.2 공식 릴리스 HOLD. P21 HALT/MAJOR. OQ-6 LOCKED. original_G0_achieved=false.**

코드 기준 956e80c7a55de48670ab271cbbc0b1be7e432de2, crates tree a3faa913bf263265222f27380157c0d9fc139fc4. 통합 e7c730ff618cf916add46e0d473cee551e040b51의 부모는 AutoSim f8653d524f76b90b465388387b981203d9bfa34f, 외부 벤치 b18c53d2d0e3b3c121091719169709afbd813182, 실행 감사 68893d12cdae3349e1d88da41fc3af3ab5793c55다. 이전 7f5ba964 조사와 이 통합 부모에서의 신규 실패 재현은 별개다.

## 판정과 증거

| 범위 | 이번에 실행한 내용 | 유효 범위 |
|---|---|---|
| [Mass](MASS.md) | 기본 SafeDefault 대각 경로에서 거부 후 1회 LU 보정과 본검사. 246개 미완주 32→0, 적대 1,314개 분류 보존 | 시도 1.5배 초과 7건, 양쪽 완주한 기존 214건 중 오차 2배 초과 9건. 목표 미달 |
| [단계·배치·출처](RDI.md) | 수식 및 native H1, DAE 15건, F06 비대칭 공개 callback 적분 추가 | 투영 의존성, dense 내삽 및 기본 경로 할당 미검증 |
| [AutoSim](AS.md) | 제안→실행 계약, 캐시, 해시, 미측정 비용 처리. 고정 문제군 22셀 및 변이 거부 재생 | 원장 1,040행 중 결과가 있는 107행의 82행은 고정 ABI로 귀속 불가 |
| [구조 탐침](F05.md) | 같은 부호로 상쇄되던 열 쌍을 조건부 JVP로 구분 | 5차원 잔여 반례, 오선택률·실행시간 미결 |
| [달성 오차](PRECISION.md) | 실제 measurement 네 가족 × 6문제 × 4허용오차, JVP 최소 비용 검산 | 동일 계열 기준해, 진단 전용. dev 4개 작업 300초 시간 초과 보존 |
| [공간](SPATIAL.md) | 주기 1D DFT와 독립 모멘트, r=1·2 비교 | 다차원·반응·구면 기존 실패 유지 |
| [외부](EXT.md) | 3,176행·549쌍·212셀 재계산과 분류 민감도 | 과거 원자료. 최신 외부 solver 재실행 및 승격 없음 |

각 문서의 R1–R10, C1–C10은 해당 유한 실험의 단계다. 43개 후속 노드는 계획이며 실행 완료를 나타내지 않는다. [노드 명세](DAG_KO.md), [기계 판독 계획](DAG.json), [로컬 인계문](HANDOFF_PROMPT_KO.txt)을 함께 사용한다. 소유자 선택이 필요한 공간 범위, RC 동결과 접근, 배포 권한을 분리한다.

## 재현

저장소 루트에서 시작한다. check.sh는 오프라인 증거·대조군·하네스 재생이며 Cargo 실행과 별개다. 12월 14일 로컬 SQLite는 별도 영수증으로만 참조하고 AS_audit.py로 선택 재감사한다. 동결 확인자료에 접근하지 않는다.

```bash
set -euo pipefail
D=research/vigilode_release/20261226_convergence
bash "$D/check.sh"
# 아래는 격리된 개발 작업 트리 안에서만 실행한다. 새 target, 새 결과 디렉터리를 쓴다.
: "${CARGO_TARGET_DIR:?new absolute target}" "${OUT:?new absolute output}"
mkdir "$OUT"
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=1 RAYON_NUM_THREADS=1
for p in dev measurement; do
  PROFILE="$p" bash "$D/regression.sh" >"$OUT/$p.log" 2>&1
  PROFILE="$p" bash "$D/run_mass.sh" "$OUT/$p"
done
python3 -B "$D/repeat.py" "$OUT" dev measurement
bash "$D/endpoint.sh" >"$OUT/endpoint.log" 2>&1
bash "$D/run_dae.sh" >"$OUT/DAE.csv"
cmp "$D/DAE.csv" "$OUT/DAE.csv"
cargo build --locked --offline -p vigilode --example rdi_h1 --example autosim_evolution_bench
PYTHONPATH=tools/mathharness_vigilode python3 -B -m mathharness_vigilode rdi-audit --native-binary "$CARGO_TARGET_DIR/debug/examples/rdi_h1" >"$OUT/H1.json"
PYTHONPATH=tools/autosim_vigilode python3 -B "$D/AS_smoke.py" "$CARGO_TARGET_DIR/debug/examples/autosim_evolution_bench" "$(git rev-parse HEAD)" "$(rustc -V)" >"$OUT/AS.json"
cargo build --locked --offline -p vigilode --profile measurement --example autosim_evolution_bench
python3 -B "$D/precision.py" --binary "$CARGO_TARGET_DIR/measurement/examples/autosim_evolution_bench" --out "$OUT/cost.json"
python3 -B "$D/precision.py" --verify "$OUT/cost.json"
```

기준 도구는 x86_64 Linux rustc 1.100.1이다. test 12개 타깃과 mass_dense 필터를 선택했다. TESTS.txt는 host 경로를 제거한 발췌다. 일회성 사전 기준 기록기 1건은 실행하지 않았다. workspace 전수·MSRV·외부 캠페인·release 프로필·독립 holdout·신규 전역 최적 후보 증명은 포함하지 않는다. 미사용 workspace authors와 기존 packet_trajectory의 deprecated 경고가 남아 있다. 개발 체크는 게시 승인에 쓰지 않는다.
