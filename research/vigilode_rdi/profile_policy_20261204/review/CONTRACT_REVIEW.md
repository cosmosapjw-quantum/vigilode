# 계산량 profile·실제 API 선택 정책: 독립 계약 검토

- 작성일: 2026-12-04 (Asia/Seoul).
- 검토 기준: `7479a6bad6d955fb45771c63af064d355b43da1d`.
- 작업 worktree: `/home/cosmosapjw/worktrees/vigilode-profile-policy-20261204`.
- 검토 범위: 기존 ① 외부 adapter·계측 수리와 ② dense 정확도·저장 결과가 정당화하는 정책 범위, 실제 API 의미, 공정한 profile 및 원래 G0 동일오차 조건.
- 상태: **읽은 baseline의 계약·소스 검토 완료. 새 api_policy/profile 구현과 새 실행 결과는 아직 검토 전이다.** 이 문서는 새 구현의 PASS 또는 성능 채택 판정이 아니다.
- 변경: 이 검토 문서만 신규 작성. solver 소스, 정본, 기본값, 기존 evidence를 변경하지 않았고 native 실험도 추가하지 않았다.

## 1. 결론과 근거 권위

현재 근거는 사용자가 명시한 family와 출력·저장·provider 계약에 따라 적격 API를 dispatch하는 opt-in 정책을 뒷받침한다. 빠른 solver를 학습하거나 benchmark 정답을 이용하는 selector의 근거는 아니다. family 선택을 사용자에게 남기고 실제 route와 거절 이유를 보존하면 holdout 학습 누수 없이 실행 가능한 API 선택을 제공할 수 있다.

①의 `external_adversarial_20261204/repair_001/README_KO.md`는 주 보존 packet 35행, 성공 34행, 검증된 timed repeat 79개를 보고한다. 이는 선택된 adapter의 측정·보존 계약에 대한 결과이며 새 전체 성능 순위가 아니다. Julia FFT H07은 completion과 측정 계약을 통과해도 공식 accuracy targets를 달성하지 못한다. 기존 외부 결과를 repaired 전체 campaign으로 재명명하면 안 된다.

②의 `dense_repair_20261204/corpus/RESULTS.json`과 `theory_review/CORPUS_REVIEW.md`는 96/96 completion, 24 storage pairs의 출력 bits/work/accepted·rejected·attempt counts 일치, 24 ARK548 pairs의 endpoint bits/counts 일치를 뒷받침한다. 이 corpus에는 전체 attempt mesh trace가 없으며 그 trace parity 근거는 별도 unit tests다. 단회 wall samples는 성능 순위 근거가 아니다.

ARK548 quartic은 24개 case–tolerance 셀 중 21개에서 interior error를 줄였으나 H03의 세 셀은 약 0.133%, 3.787%, 6.322% 악화했다. 동일 8문제의 tolerance 반복을 24개의 독립 문제 표본으로 세지 않는다. 이 결과와 bounded-J 유도는 명시 opt-in 정확도 경로의 근거이며 universal improvement나 stiff-uniform 보장을 주지 않는다.

Requested-only storage의 값·work 보존은 그 경로의 선택 근거다. 임의의 나중 시각에서 query할 필요가 있는 사용자는 full retention을 유지해야 한다. 메모리 절약을 전체 API peak/RSS 또는 정확도 개선으로 바꾸어 서술하지 않는다.

**이번 작업의 권위:** 비용 구조 진단 및 선언 계약에 따른 실행 경로 구현·검증. 원래 G0/release/default 권위는 불변이다.

## 2. 실제 API 계약을 구분해야 하는 이유

### 2.1 ProductionSolver와 benchmark portfolio

`crates/vigilode/src/production.rs:21–24,109–166,322–332`에서 production wrapper는 smooth forward identity-mass IVP와 endpoint/window observations를 지원한다. supplied JVP를 쓰는 selective profile은 replay-safe callbacks와 positive pilot/exact work 비교를 요구한다. FD나 state matrix를 이 wrapper가 자동 허용하지 않는다. `switching.rs:2952–2953`은 mass/events/dense 부적격을 거절한다.

따라서 기존 연구 benchmark의 composite/oracle portfolio를 실제 ProductionSolver의 선택 정책으로 기술하면 안 된다. 이번 명시적 family dispatch도 endpoint switcher의 기존 권한을 확대하지 않는다.

`ProductionSolver::solve`의 `Ok(solution)`은 completion을 보장하지 않는다. `success`, `final_time`, `accounting_complete`와 failure/partial prefix를 확인해야 한다. `solve_checked`는 이 distinction을 이미 명시한다. 새 wrapper가 실패 결과를 성공으로 바꾸거나 prefix를 완성된 trajectory처럼 채워서는 안 된다.

### 2.2 Output clipping, interpolation, retention

`crates/rodas5p-integrators/src/imex_rosenbrock.rs:1806–1827`의 `integrate_dense_observed`는 입력 OutputSchedule을 내부 collector에 넘긴다. 내부 `collector.limit_step`은 1940행이다. 따라서 full dense retention API에도 전체 requested schedule을 넘기면 관측시각 clipping이 발생할 수 있다.

②에서 검증된 parity는 아래 두 경로다.

1. `integrate_dense_observed`에 **endpoint-only schedule**을 전달하고 모든 accepted segment를 보존한 뒤 요청 시각을 평가.
2. `integrate_sampled_dense_observed`가 **내부 endpoint-only schedule**로 적분하고 요청 시각 값만 sampling.

새 정책/profile에서 이 둘을 비교할 때 위 호출 의미를 유지해야 한다. Full-retention API에 full requested schedule을 넘긴 결과와 sampled API를 단순 storage ablation으로 묶으면 mesh 변경까지 섞인다.

Sampled API는 O(q n) requested values와 O(n) scratch를 보존하고 arbitrary later query를 제공하지 않는다. 정확도는 같은 cubic extension이다. 정상 result의 unsuccessful 경로는 accepted requested prefix를 반환하지만 typed interpolation `CoreResult::Err`는 partial result 자체를 반환하지 않는다. 모든 failure가 prefix를 반환한다고 일반화하지 않는다.

SciPy 1.17.0 `solve_ivp`는 solver step 뒤 해당 interval의 `t_eval`을 지역 dense output으로 평가한다. `dense_output=True`일 때 전체 interpolants를 보존한다. 따라서 `dense_output=False`가 interpolation 계산도 없다는 뜻은 아니다. SUNDIALS 6.4.1 `CV_NORMAL` 역시 내부 step이 requested time을 지날 수 있고 그 시각에서 보간해 반환한다. [P1–P3]

## 3. 독립 확인한 baseline finding: PreparedSparse interior control 기록 불일치

**상태: implementation-verified by source inspection.** 이번 검토에서는 native 재현을 추가하지 않았다. 이 finding은 dense-output 요청에 관한 것이며, endpoint-only 실행에서 비활성 interior option의 기록과 혼동하지 않는다.

### 관측 경로

| 단계 | baseline 소스와 동작 |
|---|---|
| Prepared cache 진입 | `crates/vigilode/src/routing_a2.rs:220–240`: `PreparedSparseCache::solve`가 요청 Options를 `Rodas5p::solve_prepared_sparse`에 그대로 전달 |
| 허용되는 dense client 경로 | `crates/vigilode/src/solve.rs:1103–1110`: `solve_stage_client_internal(..., allow_dense=true)` |
| 실제 dense 호출 | `solve.rs:1317–1325`: `opts.dense_output`이면 `integrate_rodas5p_fast_client_dense_observed` 호출. 요청 interior_error는 인자로 전달되지 않음 |
| 실제 control | `crates/rodas5p-integrators/src/rodas5p_fast_dense.rs:1046–1059`: ninth backsolve의 client contract가 달라 W-filtered path를 지원하지 않는다고 명시; `DenseSink::new(FastInteriorControl::Off,...)`로 고정 |
| 요청 옵션 기록 | `solve.rs:1428–1431`: `Stats.options = opts.clone()` |
| validation gap | `solve.rs:2610–2631`: 허용된 JVP/SparseJvp dense 경로에서 scalar-atol WFiltered 요청을 거절하는 검사가 없음 |
| 기본 요청 값 | `crates/vigilode/src/options.rs:61–81`: 기본 InteriorError는 `WFilteredEnforce`; `Off`는 endpoint만 error-control하는 별도 계약 |

이 경로에서는 `dense_output=true, interior_error=WFilteredEnforce`인 scalar-atol 요청이 하위에서 실제 `Off`로 실행되면서 상위 `stats.options`에는 요청값이 남을 수 있다. 실제 선택 정책이 상위 options만 보고 W-filtered control을 실행했다고 보고하면 잘못이다.

### 영향과 이번 범위의 조치

- **영향:** dense 정확도/control 및 추가 RHS/backsolve 비용을 서로 다른 실제 경로 사이에서 잘못 비교할 수 있다. 단순 metadata 차이에 그치지 않는다. W-filtered interior control은 거절/mesh를 바꿀 수 있는 설정이다.
- **이 문서가 단정하지 않는 것:** prepared-sparse 수치 kernel이 잘못된 식을 푼다는 주장, 기존 모든 실행의 error가 잘못됐다는 주장, 새 policy 구현이 이미 수정됐다는 주장.
- **이번 policy의 최소 해법:** prepared sparse dense는 실제 지원하는 `Off` 계약을 명시적으로 요청하게 하거나 unsupported interior control을 callback 전에 거절한다. Requested/effective 설정을 분리해 기록한다. 기존 kernel 및 default의 의미를 조용히 변경하지 않는다.
- **구현 후 최소 확인:** dense+Off 실제 실행 receipt가 lower route와 일치하는지, dense+WFiltered/Enforce 요청이 정책에서 조용히 무시되지 않는지, rejection-before-callback을 확인한다.

추가로 PreparedSparseCache는 symbolic/CSC/CPR 상태를 보존하지만 numeric state는 solve 전후 reset한다(`routing_a2.rs:122–125,213–237`; `solve.rs:1037,1049,1118`). Warm symbolic reuse를 numeric-factor reuse로 보고하면 안 된다.

## 4. Profile의 비용·메모리·계측 계약

### 4.1 Total wall과 phase 진단

최종 비교용 기본 범위는 ①과 같은 `solver_setup_integration_requested_output`이다. Algorithm-specific workspace/backend 준비, integration, 요청 physical values의 materialization을 포함한다. 공통 fixture/reference load 또는 결과 JSON 직렬화를 제외하면 그 exclusion을 명시한다. 다른 arm에서 동일한 exclusion이어야 한다.

Uninstrumented whole solve wall과 instrumented phase timing을 분리한다. Allocation-enabled binary의 시간을 plain binary의 순위 증거로 사용하지 않는다. Phase timing의 목적은 원인 진단이다. 계측 overhead를 0으로 가정하지 않으며 측정하지 못한 잔여 비용은 unknown/unattributed로 남긴다.

Nested timing은 inclusive인지 exclusive인지 기록한다. Linear solve 안의 JVP와 preconditioner timer를 solve 시간에 다시 더해 전체 비율로 만들면 안 된다. Distinct phase 합이 아닌 nested 항목은 breakdown 합계로 표시하지 않는다. 국소 timer의 합을 process cold time으로 대체하지 않는다.

최소 구분 대상은 setup/prepare, model full RHS·nonlinear RHS·L apply, Jacobian/JVP/FD, symbolic/numeric factor, linear solve/Krylov/preconditioner, adapt/reject/pilot/rollback, dense/probe/preflight/output copy/retention이다. 새 bounded protocol에서 실제 측정하지 않는 항목은 0이 아니라 미계측으로 남긴다.

### 4.2 Cold, warm, reuse

- Fresh-process launch+runtime/import/JIT+first solve와 process 내 first solve는 다른 측정량이다.
- Warmup은 compile만의 시간이 아니다. Solver 실행·library setup도 포함할 수 있다.
- Process cold를 측정하지 않으면 `cold_wall_seconds=null`을 유지한다. Warmup+median을 합쳐 합성 cold라고 부르지 않는다.
- One-shot fresh backend setup와 caller-owned reusable workspace는 별도 strata다.
- Reuse는 workspace allocation, symbolic analysis, numeric factor, Jacobian/operator, recycled basis 각각의 실제 invalidation과 함께 기록한다.
- `CVodeReInit`은 동일 크기의 메모리를 재사용하지만 integration history를 지운다. 재초기화가 모든 numerical state 재사용을 뜻하지 않는다. [P3]

단순 amortization 모형 `T_bar(N)=T_setup/N+T_run`은 N회 반복과 invalidation 조건이 실제로 같을 때에만 해석 가능하다. 이는 직접 유도한 회계식이며 이번 데이터가 임의 N에 대한 speedup을 검증한 것은 아니다.

### 4.3 Work counter

Native `WorkCounters`는 callback calls/vectors, explicit-matrix matvec/user-JVP, factorization/solve 등을 구별한다. `operator_state_vectors()`는 vector-unit coverage가 없는 legacy counts를 unknown으로 처리한다(`crates/rodas5p-core/src/work.rs:62–81,128–170`). Profile에서 이 구분을 손실시키지 않는다.

현재 `switching.rs:1197–1217`의 `integer_work`는 count objective이고 v2는 instruction units(`1240–1243`)다. Checked integer arithmetic으로 정확히 비교한다는 사실은 wall-time cost model이 정확하다는 뜻이 아니다. 서로 다른 backend의 work를 무조건 단일 scalar로 합산해 성능 채택 근거로 삼지 않는다.

SciPy 1.17.0 `OdeSolver`의 관례는 FD Jacobian에 필요한 RHS 평가를 `nfev`에서 제외한다. 실제 callback wrapper의 총 calls와 vectorized column/evaluation 수, library `nfev/njev/nlu`를 구별해야 한다. Native total callbacks와 SciPy nfev를 같은 단위로 비교하면 FD 비용을 누락할 수 있다. [P4]

### 4.4 메모리

Cumulative allocated bytes, peak traced bytes, retained buffer length/capacity, process RSS는 다른 측정량이다. 미관측 값을 0으로 기록하지 않는다. Kernel zero allocation을 전체 API zero allocation이라고 확대하지 않는다.

②의 IMEX-1 n=8192, rtol=1e-8 예시는 full segment capacity 8,519,952 B, sampled requested values 786,528 B, scratch 196,608 B, row metadata 288 B다. Full-retention 쪽의 별도 요청 output arrays, shared workspace, endpoint collector, allocator overhead, serialization copies를 모두 합친 whole API total/RSS가 아니다. 이 숫자의 의미를 새로운 profile 문서에서도 유지한다.

## 5. 원래 G0 동일오차 조건은 그대로 유지

정본 `docs/ssot/vigilode-rdi-20261203/VALIDATION.md:17–36`:

- Physical requested times에서 E=max ||y-y_ref||_2/max(||y_ref||_2,1e-30); endpoint와 dense error를 별도 기록.
- Tightened independent references의 empirical difference proxy d를 사용.
- Strict pair는 양쪽 E+d<=target, d<=target/100, min(E-d)>0, max(E+d)/min(E-d)<=1.25.
- Proxy interval이며 rigorous error certificate가 아님.
- Error-only pair selection; best-under-ceiling frontier와 혼동하지 않음.
- Calibration ladder를 freeze하고 heldout 결과로 재조정하지 않음.
- Match 부재, unsupported, timeout, OOM을 분모에 보존.
- 3 warmups, 15 alternating paired blocks, setup/probe/reject/rollback/output 포함.
- Paired log ratios, case median, seed 20261203의 10000회 hierarchical bootstrap; family coverage와 worst harm; host pooling 금지.
- Host/repeat control이 부족하면 timing은 diagnostic.
- Strongest supported native fixed arm와 기존 composite 비교, same-backend와 cross-backend를 분리.

SciML 공식 benchmark 방법 문서는 endpoint(:final), 시간 구간(:L2), 실제 step 지점(:l2)의 error metric을 구별한다. 외부 기본 error 옵션이 RDI requested-grid norm과 같다고 가정하면 안 된다. 이 문서를 현재 solver 순위 또는 현재 library default의 실증 근거로 사용하지 않는다. [P5]

`research/vigilode_rdi/Z1/G0_DISPOSITION.json`의 원래 authority는 commit `8985ad6299ef34ca155b693302e801f69112b8ec`, `research/generic_vectorized_jf_v1/00_SCOPE_LOCK_KO.md`다. Global order>=4.8, protected sequential matrix-free RODAS5P 대비 same-error median wall speedup>=1.15, accepted-step ratio<=1.2, median common-W critical depth<=8, protected fallback fraction<=0.1, explicit Jacobian builds=0, fast-path Newton iterations=0을 유지한다. p95 depth<=6은 기존 optional target이다.

새 family dispatch와 진단 profile은 이 원 cohort/control을 대체하지 않는다. 기존 ①/② 증거를 재사용하며 이번 root의 bounded protocol을 넘어 재시험하거나 새로운 G0 campaign을 실행하지 않는다.

## 6. 새 구현이 준비되었을 때의 한 번의 review 기준

1. 명시 family와 output/provider contract에서 실제 route가 정해지며 method/driver/reason/requested·effective options가 일치하는가.
2. Capability 부적격은 callback 전에 거절되는가. FD, assembly, replay permission이 자동 승격되지 않는가.
3. 선택 route와 직접 API의 trajectory/work/completion/failure 의미가 일치하는가.
4. Requested-only/full retention은 endpoint-only integration mesh를 비교하는가. Clipped output과 섞이지 않는가.
5. Prepared sparse dense의 effective Off가 request/receipt에 정직하게 드러나는가.
6. Plain timing, allocation, phase instrumentation, cold/warm, symbolic/numeric reuse가 구분되는가.
7. Failed/timeout/unknown 항목과 discarded work를 보존하는가. Counter 단위와 nested phase 합산이 명확한가.
8. Corpus ID/reference/heldout 정답을 runtime policy 입력으로 사용하지 않는가. 이번 결과를 G0 또는 release 승격으로 바꾸지 않는가.

이는 구현 후 source와 root의 bounded 결과를 한 번 확인할 기준이다. 지금 새 구현의 통과를 주장하지 않으며 새로운 검증 wave를 요구하지 않는다.

## 7. 최소 primary sources와 확인 방법

2026-12-04에 기존 Exa 검색 및 Parallel focused extraction 결과를 재사용했다. 이번 문서 작성에 새 문헌 조사나 외부 solver 실행은 추가하지 않았다.

- **[P1] SciPy 1.17.0 solve_ivp documentation**  
  https://docs.scipy.org/doc/scipy-1.17.0/reference/generated/scipy.integrate.solve_ivp.html  
  t_eval, dense_output, jac=None 의미. Versioned docs. nominal tolerance는 local control이며 서로 다른 solver의 measured global error를 같게 만들지 않는다.

- **[P2] SciPy tag v1.17.0 actual solve_ivp source**  
  https://github.com/scipy/scipy/blob/v1.17.0/scipy/integrate/_ivp/ivp.py  
  Parallel로 실제 `solver.step()`, `solver.dense_output()`, t_eval evaluation, interpolants retention 분기를 읽었다. Tagged source이며 최신 master의 구현을 가정하지 않았다.

- **[P3] SUNDIALS 6.4.1 CVODE usage documentation**  
  https://sundials.readthedocs.io/en/v6.4.1/cvode/Usage/index.html  
  CV_NORMAL interpolation과 CVodeReInit의 memory reuse/history reset. 이전 external campaign의 SUNDIALS 버전과 맞췄다.

- **[P4] SciPy 1.17.0 OdeSolver documentation**  
  https://docs.scipy.org/doc/scipy-1.17.0/reference/generated/scipy.integrate.OdeSolver.html  
  구현 지침 6–9에서 FD RHS를 nfev에 넣지 않는 관례, raw callback와 library counter 차이를 확인했다.

- **[P5] SciML official benchmark-method documentation**  
  https://github.com/SciML/DiffEqDevDocs.jl/blob/master/docs/src/alg_dev/benchmarks.md  
  Exa 및 직접 원전 확인. 이 URL은 archived repository의 master 경로이며 version-pinned installed runtime evidence가 아니다. WorkPrecision과 error_estimate 의미를 설명하는 방법론 근거로만 사용했다.

연결하지 않은 SciSpace 논문이나 Wolfram 계산을 이번 source/API contract의 근거로 주장하지 않는다. ②의 exact algebra와 native tests는 그때 보존된 별도 증거다.

## 8. Baseline source identity

아래 hash는 이 문서 작성 시 읽은 baseline 파일의 SHA-256이다. 파일의 line reference는 기준 commit 7479a6bad에 대한 것이며 이후 새 policy 파일의 구현 검증은 별도다.

| Path | SHA-256 | HEAD bytes 일치 |
|---|---|---|
| `crates/vigilode/src/production.rs` | `f786c7c34108240d7dfbb64f23aba88dbe7c550935906aa2ab6c88173bcd4649` | True |
| `crates/vigilode/src/switching.rs` | `16103eadeb32bbbe98d93cc9c40c1d0f7d1d987750f02bda8f1e0758aa6d7b40` | True |
| `crates/vigilode/src/routing_a2.rs` | `ac1d026f396dad55250ffc47745df1d6d9ee172041239af1f7ee3117cb90b2e3` | True |
| `crates/vigilode/src/solve.rs` | `41f1aa0d4c2ad465002263b2901905b89bbabf0c4ff30c5e2069006215ba12d2` | True |
| `crates/vigilode/src/options.rs` | `7aaee1320ef76034191072a6e0250657c4e45619e8ee93a68947656015addf0a` | True |
| `crates/rodas5p-integrators/src/rodas5p_fast_dense.rs` | `2b2ce2e6d11e1fb742b045f1a2184d4daf626afb8bfe4ebabe1379e072f28d6b` | True |
| `crates/rodas5p-integrators/src/imex_rosenbrock.rs` | `14f50ee0e7bf9338a41b191ec384360e7813070edce321429939d39d88e73a95` | True |
| `crates/rodas5p-core/src/work.rs` | `8e45d23ac8d07bf2d7fa857a94e57453807c6832711363b627c8376ea0f899f0` | True |
| `docs/ssot/vigilode-rdi-20261203/VALIDATION.md` | `413356d4e6db030b1a656e5eb733d3b1d3d01d8b38d2d06f10a011322c166c1e` | True |
| `research/vigilode_rdi/Z1/G0_DISPOSITION.json` | `e47e100b84c79c5f4ce82744f1675cda956ebb012610d5f951c06befdf9587be` | True |
