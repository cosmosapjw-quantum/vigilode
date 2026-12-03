# VIGILODE-RDI-v1.0: 독립 로컬 적대적 벤치마크 인계

게시한 최종 결론과 동결된 solver를 독립적으로 재현하고 반박 가능한 형태로 평가하라.
이 작업은 끝난 연구 DAG에 새 노드를 추가하는 작업이 아니다. 현재 후보를 튜닝하거나
새 solver를 탐색하는 작업도 아니다. 아래 계약에 따라 실제 코드를 읽고 빌드하고 실행하고
결과를 보존하라. 확인 또는 실행 계획만 작성하고 멈추지 마라.

## 실행 시점에 결합되는 identity

이 프롬프트를 담은 commit 자체의 SHA를 본문에 자기참조로 넣지 않는다.
말미의 `Invocation-bound runtime context`가 이번 실행의 정확한 source commit/tree,
worktree, branch, output directory, CPU를 제공한다. `git rev-parse HEAD`가 이 source
commit과 정확히 같은지 먼저 확인하라. 준비 스크립트의 `SOURCE_IDENTITY.json`,
`PREFLIGHT.json`, `PREPARATION.json`을 읽고 실제 현재 상태와 대조하라.

필수 권위 파일:

- `AGENTS.md`, `RDI_SSOT.json`, `RDI_SSOT.md`.
- `docs/ssot/vigilode-rdi-20261203/{VALIDATION.md,CORPUS.json,HANDOFF.md}`.
- `research/vigilode_rdi/H2/FROZEN_CANDIDATE.json`.
- `research/vigilode_rdi/V1/RESULT.json`, `research/vigilode_rdi/V2/RESULT.json`.
- `research/vigilode_rdi/Z1/FINAL_DECISION.json`와 Z1의 재현 안내.

node branch에 남아 있는 과거 coordinator state를 현재 노드 완료 여부로 오인하지 마라.
최종 결론과 exact terminal commits가 이 인계의 권위다. coordinator SHA가 별도로
제공되면 provenance로 기록하라.

## 평가 대상과 원래 목표

H2가 동결한 후보는 `RDI-K1-ARK43-TRANSPORT-FIXED-L`이다. 기존 ARK43 적분법에
고정 연산자의 물리적 image transport를 결합한 kernel이며 새 혼합 적분법으로 부르지
마라. 최종 채택·보류·기각 결정은 Z1 문서를 그대로 읽고 검증 대상으로 삼아라.
부정적 결론도 실제 결과이며, 성공을 만들기 위해 solver를 교체하지 마라.

고정된 `G(y)=Ly`, identity mass, 물리적 Euclidean 좌표, identity preconditioner,
dimension ≤8192라는 후보 범위를 유지하라. `F(t,y)`는 비선형·비자율일 수 있다.
고정되지 않은 `G`, nonlinear `G`, 허가하지 않은 Jacobian 조립, source epoch·좌표
변경 뒤 invalidation 누락을 지원되는 실행으로 숨기지 마라. H06/H10처럼 지원 범위
밖인 행도 전체 분모와 disposition에 남겨라.

frozen source pins는 `FROZEN_CANDIDATE.json.source_commit`에서 확인한다.
H2의 마지막 training example에는 측정 뒤 추가된 test-only 코드가 있으므로 terminal
commit의 그 파일을 measured source와 혼동하지 마라. 실제 후보 library source와
설정은 그대로 유지하고 평가 harness만 별도 검토하라.

원래 G0는 protected matrix-free RODAS5P 대비 같은 외부 global error에서의 범용
경제성 목표다. mandatory order ≥4.8, wall speedup ≥1.15, accepted steps ratio ≤1.2
등의 문턱을 보존하라. 좁은 fixed-L ARK43 결과를 원래 G0 성공으로 대체하지 마라.
원래 권위는 commit `8985ad6299ef34ca155b693302e801f69112b8ec`의
`research/generic_vectorized_jf_v1/00_SCOPE_LOCK_KO.md`이며 SHA-256은
`95e89f702882081e1e7b09a8ae93b42849a4d810bce19b70ece83e830db461dd`다.

## 실행 순서와 명령

1. exact source, clean tracked files, frozen pins, corpus, comparator source, toolchain을
   확인하고 `IDENTITY_CHECK.json`에 결과를 남겨라.
2. Rust 1.94.1과 기존 offline vendor를 사용해 동결된 measurement profile로 빌드하라.
   새 의존성을 설치하거나 Cargo.lock을 바꾸지 마라. `CARGO_TARGET_DIR`는 runtime
   context의 worktree 내부 target 경로를 사용하라. build jobs는 최대4다.
   먼저 보존된 두 실행파일의 SHA-256을 아래 값과 대조하고 첫 literal replay에 사용하라.
   정본 값은 `Z1/FINAL_DECISION.json.reproducibility`의
   `native_binary_sha256`와 `external_binary_sha256`다. observer 정정 전 binary를
   현재 동결 평가 binary로 사용하지 마라.
   재빌드한 실행파일은 그 hash와 source pins를 별도로 기록하라. hash가 다르면
   byte-identical이라고 부르지 말고, 별도 Rust 재빌드 재현의 `run.py` 호출에만
   `--allow-rebuilt-binary`를 명시적으로 사용하라. 이 flag는 C 실행파일을 인증하지
   않는다. C를 재빌드한 경우 실제 hash·compiler/library version과 adapter/include
   source hash를 `EXTERNAL_SOURCE_PINS.json`에 대조하고 별도 preflight에 기록하라.
   원래 실행과 다른 실행파일 결과를 한 campaign에 섞지 마라.
3. 제공된 focused smoke를 먼저 실제 실행하고 출력 clock, 완주 여부, 배열 shape,
   finite values, 원래 tolerance를 검사하라.
4. 사전 고정된 calibration grid·run caps·target·짝 선택을 그대로 사용하여 전체
   평가와 timing을 실행하라. 기존 결과 파일을 덮어쓰지 말고 runtime results 아래
   별도 campaign directory를 만들라.
5. 저장한 raw outputs에서 metric과 strict match를 독립적으로 다시 계산하고 timing
   authority, coverage, worst harm, 부정 사례와 기존 결론의 일치 여부를 보고하라.

실제 V2 재현 명령:

```bash
set -euo pipefail
export PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 RAYON_NUM_THREADS=1
export RDI_VALIDATION_BIN=/home/cosmosapjw/vigilode-preserved/20261203-rdi-v2/rdi_validation
export RDI_SUNDIALS_BIN=/home/cosmosapjw/vigilode-preserved/20261203-rdi-v2/sundials_single
export RDI_BENCH_CONTEXT="$PWD/research/vigilode_rdi/local_benchmark/runtime/RUNTIME_CONTEXT.json"
export RDI_BENCH_SOURCE="$(python3 -c 'import json; from pathlib import Path; print(json.loads(Path("research/vigilode_rdi/local_benchmark/runtime/SOURCE_IDENTITY.json").read_text())["source_commit"])')"
export RDI_BENCH_CPU="$(python3 -c 'import json, os; from pathlib import Path; print(json.loads(Path(os.environ["RDI_BENCH_CONTEXT"]).read_text())["timing_cpu"])')"
export RDI_BENCH_RESULTS="$(python3 -c 'import json, os; from pathlib import Path; print(json.loads(Path(os.environ["RDI_BENCH_CONTEXT"]).read_text())["results_dir"])')"
export RDI_BENCH_GRID="$RDI_BENCH_RESULTS/calibration_001"
export RDI_BENCH_REPLAY="$RDI_BENCH_RESULTS/replay_001"
# 이미 존재하면 지우거나 덮어쓰지 말고 새 이름을 정해 기록한다.
test ! -e "$RDI_BENCH_GRID" && test ! -e "$RDI_BENCH_REPLAY" && test ! -e "$RDI_BENCH_RESULTS/smoke_001"
python3 research/vigilode_rdi/Z1/local_smoke.py --binary "$RDI_VALIDATION_BIN" --source-commit "$RDI_BENCH_SOURCE" --output "$RDI_BENCH_RESULTS/smoke_001" --core "$RDI_BENCH_CPU"
python3 research/vigilode_rdi/V2/run.py calibrate --hours 3 --core "$RDI_BENCH_CPU" --output-dir "$RDI_BENCH_GRID"
python3 research/vigilode_rdi/V2/external.py --hours 1 --core "$RDI_BENCH_CPU" --output-dir "$RDI_BENCH_GRID"
python3 research/vigilode_rdi/V2/analyze.py calibration --data-dir "$RDI_BENCH_GRID"
# 주 판정은 게시된 PAIRS.json의 정확한 짝 집합을 재현한다. 새 calibration의 짝으로 바꾸지 않는다.
python3 research/vigilode_rdi/V2/run.py replay --pairs research/vigilode_rdi/V2/PAIRS.json --hours 2 --core "$RDI_BENCH_CPU" --output-dir "$RDI_BENCH_REPLAY"
python3 research/vigilode_rdi/V2/analyze.py timing --data-dir "$RDI_BENCH_REPLAY"
```

위 두 campaign은 서로 다른 폴더에 저장한다. 새 calibration은 전체 오차·coverage를
독립 확인하는 자료이며, 주 timing 판정에는 원래 동결된 PAIRS.json을 사용한다.
실행 시작 시 전체8시간 deadline을 만들고 두 campaign에 걸쳐 누적 예산을 관리하라.
각 폴더의 실행기가 제공하는8시간 한도를 합산해16시간 권한으로 해석하지 마라.
명령 실패 시 shell이 다음 단계로 넘어가지 않도록 exit code를 확인하라.

## 관측 의미론의 필수 확인

K1/reset/ARK43의 적응형 관측은 H2의 실제 경로와 같아야 한다.
`integrate_dense_observed`에 endpoint schedule `[0,T]`를 전달하고, accepted
interval의 cubic dense representation을 12개 요청 시각에서 평가한다. 전체 requested
clock을 `integrate_observed`에 넘기면 출력시각으로 스텝을 끊어 다른 실행이 된다.
현재 후보의 정정 전 `OBSERVATION_CLIPPED` 데이터·짝·timing을 현재 결과에 섞지 마라.
endpoint만 일치하거나 저장된 metric을 다시 계산한 사실만으로 이 의미론을 검증했다고
말하지 마라. 수정된 native regression과 `OBSERVER_REPAIR` 기록을 직접 읽어라.

서로 다른 comparator의 출력 구현은 별도 표기한다. ARK548/SBDF는 cubic Hermite,
RODAS는 해당 native dense expansion, DOPRI endpoint API는 output clipping을 쓴다.
Composite는 선택 경로에 따라 DOPRI dense와 Current-W endpoint clipping이 달라진다.
모두 같은 물리적 문제·요청 clock·외부 오차를 사용하고 각 경로의 전체 비용을 계산한다.

위 명령 블록은 `SOURCE_IDENTITY.json`의 정확한 source commit과 runtime context의
CPU를 사용해 focused smoke부터 실행한다. 네 실제 호출은 H01 K1 dense 정확도,
H01 ARK548 정확도, H06 typed unsupported, singular shifted solve의 typed rejection을
확인한다. K1 호출은 native integration clock `[0,T]`와 cubic dense policy도 검사한다.
이 smoke는 재현성과 제한된 정확도·실패 동작을 확인하며 성능 결론을 내리지 않는다.

## 비교와 통계 계약

신규 corpus 10 cases × targets `[1e-4,1e-6,1e-8]` =30행, 역사적 adversarial
10 cases × 같은3targets =30행을 따로 집계하라. 과거 내부 A20/G84/IMEX18과
원래 G0 cohort도 구분하라. 이미 본 사례를 unseen이라고 부르지 마라.

신규 요청 clock은 `t/T = [0,.037,.119,.207,.331,.419,.557,.683,.771,.863,.947,1]`이다.
역사적 평가의 clock은 현재 V1/V2 계약의 정확한 배열을 따르고, 이전57-arm 자료의
다른 clock과 섞지 마라. 모든 대조군에는 같은 물리적 IVP와 같은 requested outputs를
주어야 한다. endpoint와 dense error를 분리하라.

$$E=\max_{t\in T_{\rm requested}}
\frac{\|y(t)-y_{\rm ref}(t)\|_2}{\max(\|y_{\rm ref}(t)\|_2,10^{-30})}.$$

독립적으로 tightened reference들 사이의 최대 차이를 empirical proxy `d`로 둔다.
이는 엄밀한 enclosure가 아니다. 후보와 대조군의 strict match는 모두

- `E+d <= target`, `d <= target/100`,
- 두 하한의 최솟값 `min(E-d) > 0`,
- 두 상한의 최댓값/두 하한의 최솟값 `<= 1.25`

를 충족해야 한다. 짝은 error만으로 선택한다: 가장 큰 minimum lower error,
그다음 가장 작은 error ratio, 그다음 고정 parameter order. timing을 짝 선택에
사용하지 마라. best-under-ceiling frontier는 별도 표로 보고하라. tolerance grid를
늘리거나 기준을 완화하지 마라.

먼저 same-backend K1 vs reset을 비교하고, ARK548/SBDF3/ARK43/Current-W/composite/
허용된 sparse 등 강한 native 대조군을 포함하라. 외부 ecosystem·backend 비교는
별도 계층으로 보고하라. 설치되지 않은 외부 도구는 unavailable로 기록하고 자동
설치하지 마라. 후보가 불리한 사례, 미완주, missing reference, unmatched, timeout,
OOM, unsupported를 지우지 마라.

timing은 동결된 core에서 single-thread, same profile,3 warmups와15 alternating
paired blocks를 수행하라. setup·probe·reject·rollback·output을 빠짐없이 포함하고
cold와 warm을 구분하라. CPU affinity뿐 아니라 SMT sibling과 busy host도 기록하라.
동시에 다른 연구 작업이 돌거나 host 통제가 부족하면 timing을 diagnostic으로
분류하라. unrelated process를 종료하거나 다른 사용자의 affinity를 변경하지 마라.

paired log time ratios, case median, coverage, worst harm을 보고하고 계층형 bootstrap
10,000회, seed20261203을 사용하라. 여러 tolerance/target 행이 같은 case에 속한다는
상관을 보존하고 독립 case인 것처럼 표본 수를 부풀리지 마라. 이전 speedup들을
서로 곱하지 마라. counter 의미가 다른 RHS/JVP 수는 같은 비용처럼 비교하지 마라.

## 자원·실패·종료

이번 동결 V2의 실제 per-call cap을 그대로 유지하라. Outer process cap은120s,
native callback 내부 cap은105s, C peer의 기존 inner cap은3s다. 이 campaign에
300s 예외를 추가하지 마라. Address space8GiB, build jobs≤4, timing single-thread다.
이번 독립 재현의 총 wall cap은8시간으로 두고, 시작·소비·남은 시간을 기록하라.
캡은 censoring이고 수학적 불가능성의 증거가 아니다. 같은 상태의 실패 재시도는
최대1회이며 생산적인 harness 수정은 원래 raw failure와 변경 이유를 보존하라.
후보 source/config 수정이 필요한 발견은 현재 동결 campaign을 그대로 실패로 남기고
별도 패치 제안으로 제시하라. 기존 결론을 덮어쓰거나 heldout으로 재튜닝하지 마라.

외부 FFTW 실행은 같은 수치 계약을 지키면서도 계획 선택에 따라 binary64 궤적 hash가
달라질 수 있다. hash 일치와 의미론적 정확도 검증을 구분하고, 차이가 난 새 실행은
원시 궤적을 보존해 독립 재계산하라. `OBSERVATION_CLIPPED`에는 정정 전 실험과
원시 벡터가 남지 않은57개 inline-metric-only 관측이 보존되어 있다. 그 campaign은
최종 frozen-candidate 판정에서 제외되었다. 새 witness를 그 과거 벡터의 복원이라고
표시하지 마라. 새 campaign이 중단되면 기존 기록을 보존하고 명시적으로 지정한
영향받은 pair block의 양쪽만 재실행하라. 일반적인 마지막 중복 행 우선 규칙으로
데이터를 조용히 바꾸지 마라.

각 실행은 exact argv, environment versions, code/tree/binary SHA-256, input hashes,
실행시간, exit code, stdout/stderr, peak memory, counters와 output completeness를
기록하라. process exit0과 scientific acceptance를 구분하라. 확인된 이론·수치해석·
구현·실행환경·권한 문제를 따로 분류하라. 실제 확인하지 않은 PASS를 쓰지 마라.

반환 파일은 runtime results 아래에 둬라:

- `IDENTITY_CHECK.json`, `EXECUTIONS.jsonl`, raw observations와 logs.
- 독립 재계산한 errors/strict pairs, timing blocks/CI/coverage/worst-harm summary.
- `REPORT.md`: 결론, 범위, 재현 또는 반례, 남은 의무, 정확한 재실행 명령.
- `RESULT.json`: actual execution status, scientific verdict, source identity, artifact manifest.

작업이 끝나면 변경한 파일과 실제 실행 결과를 보고하라. main/default solver, release,
tag, force push, 다른 프로젝트/worktree를 변경하지 마라. 이 인계는 agent의 자동 push
권한을 부여하지 않는다. 데이터·코드는 지정한 연구 branch에 보존하고 게시 요청은
구체적인 결과가 있는 상태로 보고하라.


## Invocation-bound runtime context

```json
{
  "source_commit": "71f474088370cec3e75c4262ae48e2b3e6dab5c8",
  "source_tree": "0fd6dbcf807cf885b7130110998fb55c4cf48ce3",
  "source_repo": "/home/cosmosapjw/worktrees/vigilode-rdi-20261203",
  "worktree": "/home/cosmosapjw/worktrees/vigilode-rdi-local-bench-20261203",
  "branch": "research/vigilode-rdi-local-bench-20261203",
  "runtime_dir": "/home/cosmosapjw/worktrees/vigilode-rdi-local-bench-20261203/research/vigilode_rdi/local_benchmark/runtime",
  "results_dir": "/home/cosmosapjw/worktrees/vigilode-rdi-local-bench-20261203/research/vigilode_rdi/local_benchmark/runtime/results",
  "cargo_target_dir": "/home/cosmosapjw/worktrees/vigilode-rdi-local-bench-20261203/target/rdi-local-benchmark",
  "timing_cpu": 0,
  "frozen_source_commit": "b3522ac3fc9e72c213e883e52099519c9e662078",
  "candidate_id": "RDI-K1-ARK43-TRANSPORT-FIXED-L",
  "coordinator_identity": "14cf8483dc3e0bdf907f5061ff496020455618e2",
  "execution": "No agent has been launched. Owned checkout recovered after preparation timeout.",
  "permissions": "Normal workspace-write; no approval bypass or config/rules changes."
}
```
