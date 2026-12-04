# VIGILODE repair003 — 계산량 profile·실제 API 선택 정책

2026-12-04 KST. 기준 commit `7479a6bad6d955fb45771c63af064d355b43da1d`, 작업 branch `research/vigilode-profile-policy-20261204`.

**③을 구현하고 실제로 검증했다.** 다섯 공개 실행 함수와 실제 profiler consumer를 추가했고, 750회 native profile 실행이 모두 유효했다. 출력 요구에 따른 API 선택은 opt-in 공개 계약으로 채택한다. 이번 결과에서 H04·IMEX-1의 history 제거 효과는 뚜렷했으며, H08은 선형 backend 비용이 크고 K1은 tested H04 pair에서 reset보다 느렸다. Numerical family의 기본값과 원래 G0/DAG 결론은 유지한다.

구현·수치 근거는 [RESULT.json](RESULT.json), 전체 수치 해석은 [PROFILE_INTERPRETATION.md](analysis/PROFILE_INTERPRETATION.md), 재현 명령·입력은 [CAMPAIGN_COMMAND.json](CAMPAIGN_COMMAND.json)과 [EXECUTION_INPUTS.json](EXECUTION_INPUTS.json)에 있다.

## 1. 실제 구현

새 `vigilode::api_policy`는 명시적 family 안에서 output·interior-control·derivative/resource 계약을 검사하고 native API를 호출한다. Case ID, 참조해 또는 과거 timing을 runtime 선택 입력으로 사용하지 않는다.

| 공개 함수 | 실제 실행 경로 |
|---|---|
| execute_dopri5 | endpoint / quartic requested sampling / explicit step landing |
| execute_imex | endpoint / requested-only dense sampling / retained continuous output |
| execute_rodas_sequential | native requested sampler 또는 retained-segment API |
| execute_rodas_facade | 기존 Rodas5p::solve와 실제 route/driver receipt |
| execute_prepared_sparse | caller PreparedSparseCache::solve; 지원하지 않는 요청은 cache take 전 거절 |

요청은 `ApiRequest`, 반환은 native 결과와 `ApiReceipt`를 담은 `ApiRun<T>`다. Receipt에는 실제 public/native entry, driver, observer, local-estimator 계약, backend authority, permission, cache 정보 및 요청/실행 dense flag가 들어간다. 실패 상태·관측 prefix·제공되는 partial state와 work를 보존한다. 사용 예와 정확한 지원 표는 [API_USAGE_KO.md](API_USAGE_KO.md), [api_policy/README.md](api_policy/README.md)에 있다.

### 발견한 control 불일치와 처리

기존 PreparedSparse retained dense는 실제 `Off`로 실행하면서 Stats의 Options에는 요청된 `WFilteredEnforce`가 남을 수 있었다. 새 정책은 이 경로에서 **Off만 허용하고 Enforce/WFiltered를 callback·cache take 전에 거절**한다. Options와 ApiRequest의 interior 설정 불일치도 거절한다.

일반 RODAS facade의 WFiltered는 별개다. 계약 테스트는 실제 interior RHS 11회와 backsolve 11회를 확인하고 direct facade state/work parity를 검증했다. 이번 profile은 모두 explicit Off이므로 이 시간을 default WFiltered 비용으로 읽으면 안 된다. **Legacy API를 직접 호출할 때의 기존 불일치 자체는 아직 바뀌지 않았다.**

Sequential nonband SparseJvp가 native Direct driver에 explicit Jacobian을 제공할 수 없는 경우는 `SequentialNeedsExplicitJacobian`으로 분류했다. Callback 전의 기존 refusal을 정확히 표현한 것이며 새로운 assembly 권한을 추가한 것이 아니다.

## 2. 실행·검증 범위

| 검증 | 실제 결과 |
|---|---|
| API 계약 | 최초 source001에서 10 PASS; 최종 source002에서 추가 regression 1 PASS, 기존 10 filtered |
| Consumer 집중 검사 | native 명령 53회, 검사 항목 295 PASS / 0 FAIL, frozen fixture4 identity |
| Parent 독립 validator | 최종 9 tests PASS; 정상 focused record48개의 schema/수치 형식 재검사 |
| Profile campaign | native profile750 / 750 유효, 별도 fixture4 일치 |
| Primary timing | 17pair × (3warmup+15timed) × 2leg = 612 plain calls |
| 나머지 profile | route plain42, callback48, allocation48 |
| 동일 numerical/output work | ARK output-policy16pair의 timed block에서 state bits·clock·native work 일치 |
| Instrumentation parity | 96 audit/plain 비교에서 state·work·API 일치 |
| 실제 동일 객체 재사용 | prime와 second 결과를 보존한 reuse record325개 |
| 보존 provenance | Mathbox v2 run completed, exit0, --root 입력/결과 hash 검사 유효 |
| Frozen SSOT | 30파일 byte identity 유지 |

API의 전체11개 검사를 최종 revision에서 한꺼번에 재실행했다는 뜻은 아니다. 최초 source와 로그, 최종 refusal 보완의 별도 검사, 수정 전후 validator source를 모두 보존했다. Consumer build001의 module import 실패와 build003의 JSON macro recursion 실패도 그대로 남아 있다. 최종 build004는 source 변경 없이 성공했다.

실행 환경은 Ryzen9 5900X, core2 고정, numerical thread1, measurement/offline build, native call120초·주소공간8GiB 제한이다. 실제 campaign은 2026-12-04 03:22:19 UTC에 시작해 약52.84초에 끝났다. Raw stdout/stderr는 **310,400,739 bytes**를 모두 보존했다. 공유 host이고 SMT sibling은 예약하지 않았다.

## 3. 동일오차에서의 실제 API 시간

시간 경계는
`Tsolver = charged caller setup + integration API + post-output`이다. Model 구성, numerical validation, metadata/JSON, process 수명은 별도다. Reuse는 동일 mutable backend/workspace를 prime한 뒤 두 번째 호출을 측정하며, 첫 출력도 보존한다. Fresh와 reuse는 별도 strata이므로 두 중앙값의 비를 cache speedup으로 해석하지 않는다.

아래 R은 **full / requested-only**의 paired log ratio 중앙값이다. R>1이면 requested-only가 빠르다. 각 pair는 실행 순서를 번갈아 측정했고, CI는 10,000회 bootstrap(seed20261203)이다.

| q12 case | Fresh R [95% CI] | Reuse R [95% CI] |
|---|---:|---:|
| H01 | 1.049108 [1.042204, 1.110085] | 1.024021 [0.990269, 1.104876] |
| H04 | 1.173980 [1.161426, 1.185825] | 1.170268 [1.162812, 1.183765] |
| H08 | 1.014933 [1.012066, 1.016413] | 1.002551 [0.999893, 1.004453] |
| IMEX-1 | 1.213201 [1.149829, 1.835242] | 1.244931 [1.236835, 1.281460] |

![q12 paired ratios](analysis/Q12_PAIRED_RATIOS.png)

Fresh 네 case는 CI가 1보다 크다. Reuse H01/H08은 1을 포함하므로 그 조건에서 명확한 시간 이득을 주장하지 않는다. IMEX-1 fresh의 CI는 넓다. 이 case의 개별 arm 중앙시간 비는 약1.806이지만 올바른 paired ratio는1.213이며, 더 큰 수치로 바꾸어 보고하지 않는다.

Endpoint-only(q2)에서는 full / endpoint R이 fresh H01/H04/H08/IMEX-1 순서로 **1.0642 / 1.1710 / 1.0136 / 1.2268**, reuse에서는 **1.0631 / 1.2030 / 1.0034 / 1.3148**이었다. H01 양 lifecycle과 H08 reuse의 CI는 1을 포함한다. q2는 endpoint-only 오차 계약으로 q12와 섞지 않았다. 모든 exact CI와 case-balanced hierarchy bootstrap은 campaign RESULTS에 있다.

## 4. 오차 조건의 실제 의미

E는 요청 시각에서의 최대 상대 L2 오차다. 원래 조건인 양쪽 E+d≤τ, d≤τ/100, min(E−d)>0, max(E+d)/min(E−d)≤1.25를 유지했다. d는 frozen tight-reference 차이에서 얻은 경험적 proxy이며 인증된 enclosure가 아니다. 비교 허용 여부는 시간과 무관하게 오차로 결정했다.

| Case, rtol=1e-8 | q2 E | q12 E | 가장 작은 허용 q12 target |
|---|---:|---:|---:|
| H01 | 2.2933e-9 | 5.8373e-8 | 1e-6 |
| H04 | 3.0611e-7 | 3.6707e-7 | 1e-6 |
| H08 | 1.3288e-8 | 3.3747e-8 | 1e-6 |
| IMEX-1 | 3.0910e-9 | 1.2786e-8 | 1e-6 |

따라서 **q12 네 case 모두 global target1e-8은 충족하지 않았다.** 17pair가 admission된다는 말은 각 pair가 사전 지정 target 중 적어도 하나에서 조건을 통과한다는 뜻이다. Nominal tolerance가 global requested-time 정확도를 보장하지 않는다. 기존 ②의 dense/stiff 문제 범위는 그대로 남는다.

DOPRI의 실제 경로도 이 구분을 보여준다. H01 q12에서 clipped는 accepted18/RHS109/E=1.0703e-9, dense-sampled는 accepted15/RHS91/E=1.1160e-8이었다. Step mesh와 오차가 달라지는 두 경로를 같은 정확도의 storage 최적화 쌍으로 취급하지 않는다. RODAS는 실제 sequential-dense, fast-banded-dense, fast-client-dense 경로를 각각 실행했다. Family 사이의 승자는 이 3회 route 진단으로 정하지 않았다.

## 5. 계산량 profile이 보여주는 남은 비용

### H04 K1: 적은 iteration이 빠른 실행을 뜻하지 않는다

rtol1e-6/q12에서 K1/reset R은 **1.145612 [1.143601,1.148364]**다. K1이 reset보다 약14.56% 긴 시간이며, reset은 K1 대비 약12.71% 짧다. 두 오차는 4.78669e-5/4.78535e-5로 target1e-4에서만 strict admission된다.

| Native work | K1 | Reset |
|---|---:|---:|
| Accepted steps | 251 | 251 |
| Linear iterations | 2327 | 2999 |
| Orthogonalization inner products | 27730 | 18010 |
| Orthogonalization vector updates | 44085 | 24285 |
| Cross-operator refreshes | 232 | 0 |

단일 callback audit의 prepare 시간은0.810959ms/0.006792ms, solve 시간은4.119600ms/3.987254ms였다. Recycling·refresh·orthogonalization 추가 작업이 iteration 감소의 이득을 상쇄한다는 구체적 설명과 일치한다. 하위 orthogonalization timer가 없으므로 인과 기여율까지 확정하지 않는다. Reset도 within-step projection을 사용한다.

### H08: 출력보다 선형 backend 비용이 크다

Sampled q12의 callback audit에서 prepare는 API 시간의 약70.80%, solve는21.14%였다. Sampled reuse에도 Rust allocator 요청4,902회가 남았다. 이 관측은 작은 시간 개선과 부합하며, 다음 최적화의 우선 대상을 shifted-system 준비·solve·그 내부 할당으로 좁힌다. IMEX-1의 residual 약75.01%는 내부 초기화·stage/vector·norm/controller·observer·계측을 모두 포함하므로 observer 비용75%라고 분해할 수 없다.

## 6. 저장량과 allocator 결과

Full IMEX dense history의 initialized f64 payload는 n차원, m accepted steps에서
Bhistory=8[(4m+1)n+m+1] bytes다. Requested-only output은8q(n+1), 계수 scratch는24n bytes다. 같은 output과 공유 workspace를 제외한 차이는8[(4m−2)n+m+1]>0(m,n≥1)이다. 직접 유도·Wolfram exact check·Python 정수 교차검산을 [THEORY_CONTRACT.md](THEORY_CONTRACT.md)에 남겼다. 이 식은 Vec capacity·metadata·RSS를 뜻하지 않는다.

다음은 실제 charged caller/API/post-output의 **누적 Rust allocation 요청 byte volume**이다. alloc/alloc_zeroed bytes에 realloc의 새 요청 bytes를 더했고 old bytes를 빼지 않았다.

| q12 Case | Fresh full → sampled | Reuse full → sampled |
|---|---:|---:|
| H01 | 75,911 → 26,447 B | 54,495 → 5,031 B |
| H04 | 4,293,527 → 51,327 B | 4,251,583 → 9,383 B |
| H08 | 15,043,245 → 14,543,237 B | 7,632,125 → 7,132,117 B |
| IMEX-1 | 15,552,471 → 2,969,247 B | 13,698,015 → 1,114,791 B |

H04 full history capacity는2,138,624B, IMEX-1은8,519,952B였다. Sampled의 output+scratch+row metadata는 각각8,064B/983,424B이고 retained_segments=0이다. Full에는 별도 requested output도 있으므로 이것은 저장 구조의 항목별 측정이지 전체 process 메모리 비교가 아니다. **Foreign allocation·peak live memory·RSS는 미측정(null)**이다. 8GiB resource limit를 RSS 측정값으로 대신하지 않았다.

## 7. Solver API 비용과 전체 workflow 비용

IMEX-1 q12 sampled/fresh의 개별 중앙값은 model 구성5.826ms, JSON3.698ms, Tsolver15.861ms, outer process38.404ms였다. 비용이 작지 않으므로 API kernel 성능과 전체 workflow 지연을 구분해야 한다. Reuse에는 prime와 measured trajectory가 모두 저장·직렬화되고 outer 수명에는 prime도 포함된다. 이를 단순한 cache overhead로 해석하지 않는다.

Callback audit, allocator audit의 wall time은 plain speed ratio에 넣지 않았다. Top-level L, prepare, solve를 배타적으로 계측하고 Krylov 내부 연산을 solve 시간에 다시 더하지 않았다. 내부 LU의 세부시간과 residual 안의 개별 단계는 미분리 상태다.

외부 counter도 그대로 등치하면 안 된다. SciPy1.17.0 OdeSolver는 FD Jacobian용 RHS를 nfev에서 제외한다. SUNDIALS6.4.1 CVodeReInit은 allocation reuse와 integration history 재시작을 구분한다. 이번 phase/counter 규칙의 근거로 primary API 문서를 확인했으며, 이번 unit에서 외부 solver 전체 성능표를 다시 실행했다는 뜻은 아니다.

- https://docs.scipy.org/doc/scipy-1.17.0/reference/generated/scipy.integrate.OdeSolver.html
- https://docs.scipy.org/doc/scipy-1.17.0/reference/generated/scipy.integrate.solve_ivp.html
- https://sundials.readthedocs.io/en/v6.4.1/cvode/Usage/index.html

## 8. 채택 판정과 남은 작업

**채택:** caller-selected family에 대한 명시적 Endpoints / RequestedSamples / RetainedContinuous / StepLandings 계약, 실제 execute_* 호출, callback 전 unsupported refusal, 실행 receipt, 분리된 profile 경계를 사용한다. Endpoint만 필요하면 Endpoints, 요청 시각이 미리 정해져 있으면 지원되는 RequestedSamples, 사후 임의 시각 질의가 필요하면 RetainedContinuous를 사용한다.

**유지:** production solver default·main/release/tag authority·tableau와 원래 G0. 이 output/API 최적화를 새로운 solver의 G0 통과나 universal fastest selector로 승격하지 않는다.

남은 우선순위는 (1) legacy PreparedSparse 직접 진입점의 control 계약 정리와 caller migration, (2) H08 prepare/solve의 상세 할당·factorization 비용, (3) K1 refresh/orthogonalization 비용을 줄이는 제한된 수정, (4) 고정된 실제 API와 동일 output/lifecycle 계약을 적용한 외부 solver 재벤치마크다. 원래 DAG는 Z1에서 닫힌 채 next=null이다. 다음 보수를 자동 실행하지 않았다.

## 9. 보존·재개

이전 ② evidence archive를 재검증한 PRE_REPAIR_IDENTITY가 있고, 이전 worktree의 ignored target 전체도1,618 tar members로 검증 보존했다. 정상 commit 이후의 incremental bundle과 exact executed-input/evidence archive는 `preservation/preserve_release.py`가 생성·내용 검증한다. Incremental restore에는 기준7479 commit과 그 reachable objects가 필요하다. 최종 commit·push·remote readback·worktree cleanup의 관측 receipt는 원격 보존 디렉터리 `/home/cosmosapjw/vigilode-preserved/20261204-profile-policy/`에 둔다.

재개·재현 지점은 [RESUME.md](RESUME.md), 계약 추적성은 [TRACEABILITY.md](TRACEABILITY.md)다.
