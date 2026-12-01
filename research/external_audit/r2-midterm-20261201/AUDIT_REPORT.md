# VigilODE R2 중간 종결버전 — 독립 감사 보고서

감사 기준 commit `6dc321626720806ff659edc54bd583ee52dae460`(tree `6dad86c2…`), RC2 `efcad405…`. 감사 브랜치 `audit/r2-midterm-20261201`. 독자는 연구책임자다.

이 보고서는 기존 agent의 결론을 근거로 쓰지 않는다. 판정은 저장소 원자료·소스·git 이력과 감사 중에 직접 실행한 계산에서 나왔다. 실험 조건은 실행 전에 고정했고([PREREGISTRATION.md](PREREGISTRATION.md), commit `70fc8025`, `5cc2ae3f`, `dc73489b`), 그 뒤에 바꾸거나 추가한 것은 같은 파일의 변경 기록에 적었다.

연결 문서: 주장·근거 [CLAIM_AND_EVIDENCE_MATRIX.json](CLAIM_AND_EVIDENCE_MATRIX.json), gate [GATE_AND_OBJECTIVE_RECLASSIFICATION.md](GATE_AND_OBJECTIVE_RECLASSIFICATION.md), MathHarness [MATHHARNESS_AUDIT.md](MATHHARNESS_AUDIT.md), 릴리스 [RELEASE_READINESS_DECISION.md](RELEASE_READINESS_DECISION.md), 재현 [REPRODUCE.md](REPRODUCE.md).

근거 상태 표기: established(원문·소스로 확인) / derived(유도) / numerically checked(실행) / implementation-verified(호출 경로 확인) / literature-supported(검색 요약만) / conjectural / unresolved / blocked.

## 1. 요약 판정

1. **원래 질문은 "같은 오차에서 protected matrix-free RODAS5P보다 빠른가"였다**(2026-08-11 scope lock, established). 할당과 공간 차수는 그 조건 8개에 없다. 10월 17일 로컬 규칙(`AGENTS.md` VG-1)이 할당과 작업 카운터를 승격 하드 게이트로, wall time을 `diagnostic_only`로 바꾸면서 판정 지표가 목적에서 멀어졌다.
2. **실제 성과가 있다.** facade의 sparse direct 경로(opt-in)는 독립 reference 기준 네 행 모두 목표 오차를 만족하고, 같은 달성 오차에서 선언된 sparse pattern의 기본 경로(banded LU)보다 CPU 7.1~8.3배(64x128), 12.9~14.1배(96x192) 싸다. RC2식 matrix-free 팔(64x128@1e-6, 단일 실행)보다는 140배다. 이 값은 부하 2.8~6.9에서 잰 것이고 재실행해도 종점이 bit까지 같다(43/43).
3. **N06의 "0/70"은 성능 결과가 아니라 규칙의 구성 결과다.** 후보가 정의되지 않은 66행, 알려진 비용보다 짧은 120초 cap, 만족 불가능한 reference 한계, 이미 알려진 오차비(1,390배와 20,219배)와 충돌하는 [0.8, 1.25] 조건, 쓰이지 않은 capability 경로, `qualification=False`로 고정된 종결 코드가 겹쳤다.
4. **N06의 unmatched는 유지된다.** 할당 조항을 빼도 match는 0/4이고, 되살아나는 성능 승격은 없다. 되돌려야 할 것은 "할당 때문에 탈락(REJECT_RELEASE_MANDATORY_WARM_ALLOCATION)"이라는 사유와, 그 사유가 막은 "기능 확장으로서의 평가"다.
5. **할당은 이 커널에서 비용이 작다.** 낮은 부하에서 전체 호출 CPU의 5.5%(64x128), 1.6%(96x192), 명령 수 약 1%. 사전등록 기준 10% 미만이라 비물질적이다. 다만 `sparse_lu.rs:38`의 "모든 할당은 new에서"는 사실이 아니다.
6. **실제 결함**은 ① 선언된 sparse pattern의 기본값이 banded LU(7~14배 비쌈), ② JVP만 주는 matrix-free 기본 경로가 강성 구면에서 선형해 실패로 415스텝 중 204회를 거절하고 78초를 씀, ③ 선언에 없는 결합을 조용히 통과(오차 0.7~4.7 tolerance 단위, 스텝 1.1~52배), ④ 공개 API 소스 호환이 깨졌는데 버전이 0.2.0 그대로, ⑤ 문서 문장 1개 오류다. 틀린 값을 성공으로 보고하는 새 버그는 찾지 못했다.
7. **연구 관리가 solver보다 빨리 자랐다.** 라이브러리 src 218,264줄 가운데 facade 진입점에서 링크되는 것은 기본 31%, opt-in 8%, feature 16%이고 45%는 어느 진입점에서도 도달하지 않는다. V03이 만든 FRG 인증 모듈은 10개 중 9개(7,734줄)가 미도달이고, 그 안에 있는 R2-N02·N03 코드(`frg_inner_budget`)의 소비자는 test뿐이다.
8. **릴리스.** RC2 게시물은 유지할 수 있다. R2의 opt-in 범위는 문서·버전·검사만 고치면 되는 **CONDITIONAL**이다. 안정 정식 릴리스는 **INCONCLUSIVE**(근거 부족)이고, 원조 장기 목표 달성은 미확정이다. 할당은 blocker에서 뺀다.

## 2. 감사 방법과 한계

- 실행 전 사전등록, 계획에 대한 독립 반박 검토 1회, 소스 검토자 2명(견고성, 수치; 테스트 품질 검토자는 중단되어 결과 없음), 최종 주장에 대한 독립 검토 1회(결과는 13절).
- 시간 측정은 1분 부하 8 이하에서만 결론에 썼다. 2차(2026-12-02) 측정은 부하 2.8~6.9, core 고정, 팔 교대, 5라운드다. 1차 측정은 부하 17~108이라 시간 결론에 쓰지 않았다. **명령 수(user mode)와 CPU 시간을 함께** 적는다.
- 한계: 같은 계열 모델이 감사했다. 확인하지 못한 것은 unresolved로 남겼다. 외부 solver 비교는 문제 하나·격자 둘의 CVODE(KLU)뿐이고 튜닝하지 않았다. 문헌 확인은 검색 요약 수준이며 본문을 읽지 않았다.

## 3. 감사 A — 원래 목적과 개발 역사

### 3.1 목적 (established)

2026-08-11 문서의 단일 질문: "RODAS5P 수준의 accepted-step economy를 유지하면서 … 명시적 Jacobian 조립과 fast-path Newton iteration 없이 … protected sequential matrix-free RODAS5P보다 **동일 external global error 기준으로 더 빠른** 범용 solver를 만들 수 있는가?" BDF/Radau는 "비교용으로만 유지"했다. README(08-19)는 "same-error, same-output, failure-preserving performance comparisons"를 적고 "Active method switching is treated as a research target rather than a completed production capability"라고 한다. 2026-11-08 문서는 동기를 "8개의 인과적 stage 때문에 BDF보다 wall time에서 불리해질 수 있다"로 적는다. **즉 목적은 계산경제(같은 오차에서의 속도)이며 인증·형식 조건은 수단이었다.** 외부 solver 우월은 원조 gate가 아니라 비교군이었다.

### 3.2 구성 요소는 어떤 역할로 들어왔나

| 요소 | 도입 근거 (commit) | 그때의 역할 | 현재 |
|---|---|---|---|
| 고차 Rosenbrock(RODAS5P) | `83d4405b9` parity port, `8985ad62` G0 | 비교 기준이자 보호된 정확도 기준 | 기본 경로. 실제 성능이 나는 커널 |
| stage 병렬화·저깊이 | `83d4405b9` `HOMOTOPY_BRANCH_HANDOFF_KO.md:37` "정확한 8-depth propagation을 소수의 batched approximate propagation round로 압축" | 원조 목적의 핵심 수단 | 10-21 계획은 "does not treat stage parallelism as a goal in itself". 11-17 V16은 "the owner asked for research on parallelising the eight sequential stages". 12-01 UC는 병목이 stage가 아니라 "매 스텝의 Jacobian과 인수분해"라고 정정. 제품 경로에 없음 |
| 구조적 선형대수 | 08-08 port design(GMRES 계열 공통 커널), 10-21 계획(구조별 경로) | 처음엔 도구, 10월 이후 성능 수단 | **실제 이득이 나온 자리**: banded, sparse direct, separable |
| 적응적 solver 선택 | `31153d7f2` README "event-conditioned method admission" | 연구 대상 | 10-26 측정에서 5개 코호트 중 4개에서 직접 방법보다 느렸음(`636cdc7a4`). RC2에는 명시적 replay 허가 범위로만 포함 |
| 수치적 안정성 | `83d4405b9` unified harness "oracle false acceptance count exactly zero" | 승격의 안전 조건 | typed 상태·bitwise test로 유지. 이 감사의 probe에서도 깨지지 않음 |
| 수학적 모듈화 | `83d4405b9` "layered Rust workspace" | 연구 코드 재사용 | 절반 가까이가 facade에서 도달하지 않음(4절) |

### 3.3 epoch

표의 수치는 git 원문이나 이 감사의 재현으로 확인한 것만 적었다.

| 기간 | 선언 목적 | 실제 구현 | 유효한 성과 | 부정적 결과 | 방향 |
|---|---|---|---|---|---|
| 08-08~18 (현 이력 밖) | G0: 같은 오차 속도 + JF + 저깊이 | stage batch, 지수·homotopy gate | 실패·추측·fallback 작업을 모두 세는 비교 체계, G3 중앙 속도비 1.52 | G1 같은 오차 속도비 0.226/0.123, 깊이 16/16. G3 커버 11/12, T4 0.525 | 원조 질문 직접 |
| 08-19~26 (main) | 재현 가능한 연구 플랫폼 | 공통 GMRES 계열 | 커널 통합 | 승격 없음 | 유지 |
| 09-27~10-16 | 감사, 속도 | lean fast driver(attempt당 할당 1.44회, 이전 220회) | 94개 결함 발견·기록, 실측 속도 개선 | 다수 gate FAIL | 유지 |
| 10-17~10-22 | "production 자격" | VG-1 규칙, triage, production plan | 범위 있는 제품 약속 | 10-18 감사는 모든 승격 HOLD | **치환 시작**(하드 게이트 = 카운터 + 할당 0) |
| 10-23~11-16 | switcher, 재자격, 단일 프런트엔드 | registry, work model, lagged | 통합 facade | 사후 gate 변경 1건을 스스로 무효화(`d164d1168` → `e126287c9`) | 범위 확대 |
| 11-17~11-24 | 8단계 병렬화(책임자 요청 기록), 표준 탐색 | stage_clients, separable | 구조 경로 | depth 4 no-go 등 | 유지 |
| 11-25~11-28 | 기준해 정정, 사건·DAE·adjoint | m2 | 14개 기준 중 12개가 분쟁 상태임을 발견 | 공식 같은 오차 900행 보류 | 인증 중심 |
| 11-29 | 임무 재설정, RC2 | RC2 | 책임자가 한정 범위 수용, 재현 가능한 패키지 | 외부 최적 포락선 대비 P1 시간비 0.0163(0/6), 0.0476(0/21) | 복귀 시도 |
| 11-30 | 하나의 오차 계약(FRG) | frg 8,476줄 추가 | 인증 모듈 | NO_SOLVER_RELEASE, native 대비 2.79/2.70배 느림(재현) | **인증 자원 과다** |
| 12-01 UC, R2 | 같은 오차 경제성 | sparse direct facade, 구면 pattern, N01~N06 | **sparse opt-in(위 2항), 병목 자체 정정, 개수 gate 폐기** | N06 unmatched, 여러 gate 오설정 | 목적 일부 회복 |

### 3.4 목적이 치환된 자리

- **10-17 `AGENTS.md`(git 밖).** "승격 하드 게이트는 결정론적 WorkCounters와 `hot_loop_allocations == 0`", wall time은 `diagnostic_only`. 처음 근거는 10-02의 실측(작은 문제에서 malloc/free가 명령 수의 37~52%, 큰 문제 4.7%)이었는데 n과 무관한 "전 노드 공통 필수"로 일반화됐다. 이 규칙이 책임자의 지시라는 기록은 찾지 못했다(확인 불가).
- **11-30 이후.** 인증·FRG가 설계 중심이 됐고 N14는 solver release를 내지 않았다.
- **규칙의 작동 방식.** "no automatic new node", "one productive repair", "killed route는 재개하지 않음"은 사후 선별을 막지만, N06에서 reference 검사 결함을 확인한 뒤에도 장치를 고치지 못하게 했다.

### 3.5 연구 관리 코드는 얼마나 늘었나

main(08-26) → RC2 → 현재, src 40,927 → 258,752 → 271,377줄, tests 10,929 → 235,761 → 249,104줄, Python 7,940 → 242,391 → 254,444줄, Markdown 7,070 → 161,927 → 178,900줄. `research/` 추적 파일은 25,406개다([LOC.json](evidence/loc/LOC.json)). RC2→R2의 src 증가 12,870줄 중 frg 8,476줄(66%), sparse·공간·facade 2,153줄(17%)이고 R2 자체는 1,277줄이다. 기능·성능의 증가는 주로 후자 17% 안에서 나왔다. 테스트·문서의 양 자체로 과학적 진척을 판단하지 않는다. 문제는 **늘어난 코드의 절반 가까이에 소비자가 없다는 점**이다.

### 3.6 유한 범위 정책이 방향 전환을 막았나

부분적으로 막았다. (a) N06에서 측정 장치 결함을 고치는 길을 막았고, (b) "No default route changes"가 7~14배 이득이 있는 sparse 기본값 검토를 막았으며, (c) N04가 "다른 방법군을 배제하지 않는다"고 적어도 R2 DAG에는 새 구조 변형을 시작할 자리가 없다. 반대로 (d) 12-01 UC는 새 계획 안에서 병목을 자체 정정하고 sparse direct를 만들어 하루 만에 가장 큰 이득을 냈다. 즉 **정책이 막은 것은 "측정 장치 수리"와 "기본값 변경"이고, 완전히 새로운 계획을 만드는 길까지 닫은 것은 아니다.**

## 4. 감사 B — 수학·알고리즘의 실제 소비

### 4.1 측정 방법

최적화를 끈 probe binary 세 개(기본 진입점, opt-in 포함, feature 포함)에 공개 진입점 주소를 묶고 링크 뒤 남은 함수로 모듈 도달을 셌다(implementation-verified, [REACHABILITY.json](evidence/s/REACHABILITY.json)). 도달 비율은 상한이다(한 함수만 써도 모듈 전체를 센다, 실행 시 선택되지 않는 가지도 포함). 사용자가 직접 만드는 공개 연산자(예: `mol::reaction`)는 진입점이 참조하지 않으므로 미도달로 나온다.

| crate | 기본 진입점 | opt-in | feature | 미도달 | src 줄 |
|---|---|---|---|---|---|
| rodas5p-core | 14.0% | 14.9% | 6.4% | 64.7% | 27,059 |
| rodas5p-krylov | 87.0% | 3.5% | 0 | 9.5% | 9,344 |
| rodas5p-integrators | 27.7% | 4.5% | 14.8% | 53.1% | 128,600 |
| vigilode | 49.2% | 15.5% | 29.3% | 6.1% | 42,800 |
| vigilode-coupled | 0 | 0 | 25.5% | 74.5% | 10,461 |
| 전체 | **31.4%** | **7.7%** | **16.5%** | **44.5%** | 218,264 |

core·krylov·integrators의 미도달 85,721줄은 연구 실행기(cli, fair-ab 등)만 쓰는 것 25.6%, 도달한 모듈이 이름으로 참조하는 것(타입·죽은 가지) 24.1%, 다른 미도달 모듈만 쓰는 것 21.0%, example만 17.3%, test만 10.6%, 참조 없음 1.3%다([CONSUMERS.json](evidence/s/CONSUMERS.json), 이름 기준 근사).

### 4.2 분야별 판정

| 분야 | 정의·정당성 | 구현 | 실제 호출 | 이번 감사의 독립 확인 | 경제·기능 기여 |
|---|---|---|---|---|---|
| Rosenbrock(RODAS5P) | 공개 계수 snapshot | `rodas5p_fast`, `rodas5p_matrix_free_fast` | 기본 경로 | 작업-정밀도 24점, 43개 지점 bitwise 재현 | 기본 |
| Rosenbrock-W, frozen W | W-tree 차수 증명(저장소) | `w5_frozen`(929줄) | example·test만(미도달) | UC-W1 비율 재현 | 음성 결과 |
| Cayley 전달(lagged) | `I − ωP⁻¹W = −κC` | `resolvent_transport` | registry opt-in | 항등식을 MathHarness로 증명(scalar) | 개수는 통과, wall 7.8~14.3배 느림 |
| stage coupling, SABR, homotopy | 블록 시스템 | `block`, `sabr`, `homotopy`(1,843) 등 | 블록·SABR는 링크되나 facade는 Sequential만 선택; homotopy·causal_majorant 미도달 | 소스 확인 | 없음 |
| Peer, collocation | PPSW1, Radau IIA | `ppsw1`, `radau`, `bdf` | registry opt-in; `ptsw2b`·Krylov backend 미도달 | 소스 확인 | 기준 구현 |
| Krylov, recycling, forcing | GMRES 계열 | `gmres_into`(기본), `gmres_staged`, `gcrodr`·`lgmres`(링크되나 미선택), `secant_preconditioner`(미도달) | 기본은 GMRES-into, 나머지는 opt-in·연구 | N06·E4에서 선형 실패 확인 | 기본 경로의 병목 |
| 전처리(UC-P2) | 상수계수 분리 연산자 우측 전처리 | `spatial::preconditioner` | opt-in | E4L, 나쁜 선언 probe 12건 | 실질(메모리 1/3, 시간 1.2~1.9배) |
| Shifted system, low-rank | Cayley·bordered·Woodbury | `low_rank_bordered`(opt-in), `complex_shift_jet`·`shared_shift_jet`·`polynomial_resolvent`(미도달) | 일부만 opt-in | 소스 확인 | `LowRankLinearSource`만 사용자 경로 |
| Affine·nonlinear enclosure | 인증 이론 | `frg_*` 10모듈, `retro_*`(feature), `outward_certificate` | 9/10 frg 미도달, `frg_attempt`는 관찰자 타입 | E8d: bidiagonal 상계가 정확한 가중 역행렬 노름(2,400건, 반례 0) | 구조 범위의 인증 개선(N03), 사용자 경로 없음 |
| Adjoint, residual transport, 목표 오차 | 반이산 adjoint 인증 | `spatial/adjoint`·`shifted_adjoint`·`primal_replay` | opt-in API. residual transport는 상계 필드와 함수(`raw_residual_transport_bound`, test만)뿐이고 solver 구동부는 없음 | 소스 확인 | 연구 API |
| 1D/2D/3D·구면 적분, MOL | 유한 부피 | `mol::{cartesian,sphere,line}`, `DiffusionGrid` | opt-in | pattern 15격자, 공간 차수 재현(E12b) | 범위 있음 |
| Sparse direct | 색칠 JVP + faer LU | `stage_clients::sparse_lu`, `sparse_direct` | opt-in(`solve_sparse`), 기본에서는 선택 안 됨 | E3·E4·E5·E9 | **실질적** |
| banded·separable·matrix-free·modal | | `rodas5p_fast`(banded), `spatial::separable`, modal | banded는 선언 시 기본, 나머지 opt-in | E4L | banded는 정확하지만 비쌈 |
| 고등수학 Rust 모듈 | 인증·닫힌 형식·유한 전개 | `leja_action`(3,462), `taylor_phi_total`, `nonnormal_observers`, `laguerre_adjoint`, `warp_cubic`, `retro_*` 등 | 대부분 미도달(example·test만) 또는 feature | 소비자 집계 | 확인된 사용자 기여 없음 |

### 4.3 이론의 정확성과 적용 가치는 별개다

- **정확한 것:** N04 정리(재유도, Sturm, 정확 계산 일치), N03의 bidiagonal 상계(2,400건 정확 일치), Cayley 항등식(MathHarness 증명).
- **아직 쓰이지 않는 것:** N03은 facade에서 호출되지 않고 소비자가 test뿐이다. N04는 실행 구현이 없다.
- **과도한 일반화는 하지 않는다.** N04의 정리는 "공통 shift, 6-sweep, 마지막 두 sweep 혼합, θ = 4/5"에 한정된다. 같은 계산으로 g = 8/25에서는 θ ∈ [43/50, 2]일 때 |R_θ(−∞)| ≤ 1임을 MathHarness로 증명했다(C9c6fd1ff9f, Cddad7c35d6-215a0e). 즉 growth가 제한된 refresh 정책에는 이 장애가 적용되지 않는다(성능 근거 아님). 프로젝트 문서도 다른 방법군을 배제하지 않는다고 적었으므로 문서 자체의 과잉 일반화는 아니다. 문제는 그 결과를 이어받을 자리가 DAG에 없다는 것이다.

## 5. 연구방식에 대한 핵심 비판

1. **성능 측정이 카운터·할당으로 바뀌었다.** 그래서 R2 후반의 과제가 "할당 0"이 됐고, 실제 이득이 나온 sparse direct는 자격 심사에서 측정되지 못했다.
2. **자격 심사 설계가 결과를 먼저 정했다.** 종결 코드는 matched·timed가 모두 완료돼도 `qualification=False`였다. N06이 할당을 통과했더라도 자격을 얻을 수 없었다.
3. **비교군 선택이 약했다.** RC2 팔은 JVP만 준 문제로 구성되어 RC2 자신의 선언 pattern 경로(banded)와 경쟁하지 않았다. 오차가 이미 일치하는 것으로 기록된 p2-separable과 외부 기준은 비교군에 없었다.
4. **"기록"이 "진척"으로 바뀌었다.** 120개 단계 이벤트 중 112개는 변화 없음이고, N06의 2,678 assertions 중 2,445개(91%)는 파일 hash 확인이다. 20칸 원장은 종결 스크립트의 정적 문구다.
5. **class 단위 학습.** MathHarness의 팔은 광범위한 class이고 시행은 구현 하나여서, 색 변형 하나의 실패가 sparse 계열 전체의 실패로 적혔다.
6. **규율의 장점도 있다.** 사전등록과 동결 원자료, 실패 보존, 무효 판정 공개, 재현 가능한 binary hash는 이 감사에서 그대로 통했다(E0b bitwise, E11 무결).

## 6. 감사 C — N02~N06 재판정

과거 판정은 그대로 둔다. 감사 판정은 별도다.

| 노드 | 과거 판정 | 감사 판정 | 이유 |
|---|---|---|---|
| N02 workspace 재사용 | VALID_NEGATIVE_TRAINING, 연구 기반으로 유지 | **UPHELD** | 시간: legacy/reuse 1.002 [0.996, 1.008], native/reuse 0.376 [0.20, 0.76](문제 단위). 할당 9,320→0은 시간으로 이어지지 않았다. 이상 상한 1.0656이 문턱 1.15 미만이라 승격은 애초에 불가능했다. **기반으로서의 가치는 Pareto 우위(이전 인증 경로 지배)로 남는다**: 이 결과가 다른 알고리즘의 기반으로 쓰이는 것을 막을 이유가 없다 |
| N03 affine 경제 | 두 변형 VALID_NEGATIVE | **UPHELD (전체 native 비교), 구조 범위 유지** | native/B 12행 1.082, 문제 단위 구간 [0.72, 1.65]로 native 우위 근거 없음. affine 8행(문제 4개) 1.21 [1.02, 1.71]. N02 경로 대비 3.39배(affine 4.17배)로 "인증 경로의 개선"은 확실하다. fallback은 전체 0.39, affine만 0.176. 구조 class는 저장된 행렬로 **사전에** 정의할 수 있으나 문제 4개·n ≤ 8이라 성능 주장에 부족하다. 사전에 정의한 affine-only 후속 실험은 정당하고, 결과를 보고 고르는 것은 부당하다 |
| N04 저깊이 | 실행 없음, 범위 한정 장애 | **UPHELD_NARROWER_SCOPE** | 정확 계산으로 재확인(θ = 4/5에서 4개 표 모두 R(−∞) < −1). MathHarness로 g = 8/25의 두 사실(θ = 4/5에서 불만족, θ ∈ [43/50, 2]에서 만족)을 증명. "일반 저깊이 불가능"으로 쓰지 않는다 |
| N05 6색/구조 | sparse-old 선택, six 탈락 | **PROCEDURE_ERROR(규칙과 구현 불일치)** + 효과는 사실상 없음 | 코드가 "setup 제외" 문구를 구현하지 않았다. hot 할당은 두 팔이 같고(E5c), 속도 구간 [0.995, 1.051]은 어느 쪽에도 이득이 아니다. 다시 판정해도 실익이 없다 |
| N06 sparse 자격 | NO_ELIGIBLE, 0/70 | **분류 unmatched는 UPHELD, 탈락 사유(필수 할당)는 RESTORED** | 아래 7절. 분류를 matched로 바꾸지 않는다. 되돌리는 것은 "할당 때문에 탈락"이라는 사유뿐이고, 새로 인정하는 것은 성능 우위가 아니라 **기능 확장과 감사 실험의 작업-정밀도 결과**다 |

## 7. N06 심층

1. **Reference 거부는 solver 실패가 아니다.** 행렬 형태의 도달 가능한 바닥은 64x128에서 상수 방향 JVP 2.3e-10·RHS 3.7e-10, 96x192에서 1.16e-9·1.85e-9이고 한계는 5e-12·5e-10이었다. 실패한 검사는 64x128에서 JVP만, 96x192에서 RHS와 JVP다. 성분별 backward error(`|A||v|` 대비)는 약 0.6~1.3 eps로 안정적이다. 같은 식을 face-flux로 쓰면 native와 1e-14~1e-16으로 일치한다. **기존 진단은 타당하다.** 이 감사의 두 독립 적분은 최종 해가 1.7e-12 / 1.0e-12로 일치해 semidiscrete reference가 확립됐다(시간적분만 독립이고 면 계수·y0·면적은 공유한다).
2. **달성 오차.** candidate: 64x128 7.95e-7 / 3.21e-8 (목표 1e-4 / 1e-6), 96x192 7.03e-7 / 2.82e-8. 네 행 모두 목표 만족. RC2·P1(64x128 @1e-6): 2.76e-11(candidate보다 1,163배 정확).
3. **세 규칙.** 규칙 A(N06): 네 행 모두 unmatched. 규칙 B(Pareto, 사후): 64x128@1e-6은 "RC2가 더 정확, candidate가 더 빠름". 규칙 C(목표 달성, 사후): 두 팔 모두 목표 이내. 이 보고서는 N06을 matched로 재분류하지 않는다.
4. **비교군 timeout.** −9 4건은 `RLIMIT_CPU` 120초(soft=hard)와 일치하고, cap은 UC-S1의 168초보다 짧았다. "끝나지 않음"은 성능 증거도 실패 증거도 아니다.
5. **같은 달성 오차(E4L).** banded/sparse CPU 중앙값은 오차 수준(1e-6~1e-9)마다 64x128에서 7.1~8.3배, 96x192에서 12.9~14.1배(라운드 범위 5.1~8.7, 11.5~14.5). p2-separable/sparse는 1.2~1.9배(2배 미만이라 시간 결론을 쓰지 않음; 모든 라운드에서 1보다 큼). matrix-free/sparse는 같은 달성 오차 2.76e-11에서 140배(CPU)·123배(명령 수), 같은 요청 rtol에서는 414배(오차가 다르므로 동일 오차 비교가 아님). **이 값은 감사 실험이며 N06의 비교를 대신하지 않는다.**
6. **RC2 팔은 RC2의 자격 범위 밖이다.** RC2 노트는 opaque JVP·generic MOL을 범위 밖으로 적었고, pattern을 선언하면 RC2 기본은 banded LU가 된다(같은 코드). "RC2 대비"는 RC2의 지원 범위 성능이 아니다.

## 8. 감사 D — 벤치마크 방법

| 항목 | 확인 결과 |
|---|---|
| 같은 요청 tolerance 대 같은 달성 오차 | N06은 같은 rtol을 썼고 비교군의 달성 오차가 1,163배(N06)·1,390배(UC-S1) 더 정확했다. N02·N03·N05는 같은 방법·같은 스텝이라 오차비가 1 근처(구조상 match) |
| reference 정확성·독립성 | N06 reference는 거부됐다. 이 감사가 두 방법으로 독립 적분했으나 공간 이산화(면 계수·y0·면적)는 공유한다. N02·N03은 정확 유리수 해(폭 명시), N05는 SciPy Radau/BDF 경험 proxy 1.5e-11 |
| 오차 바닥·작은 분모 | 감사 reference의 불일치 1.7e-12는 RC2 오차 2.76e-11의 6%라 1,163배에 ±6% 불확실성이 있다. N06 reference 검사의 상대 오차는 작은 분모가 아니라 상쇄(상수 방향에서 확산항이 0이 됨)가 원인이다 |
| forward·backward·residual·WRMS | 구분했다. N06·E3의 값은 가중 최대 forward error, solver 내부 제어는 WRMS(`norms.rs`), E1은 성분별 backward error, 인증 경로는 residual·구간 상계다. 같은 이름을 섞어 쓰는 문서는 찾지 못했다 |
| wall time 대 내부 작업 | N05는 JVP 25% 감소·시간 2.3%(미유의), N02는 할당 100% 감소·시간 0.2%, UC-C3는 개수 통과·wall 7.8~14.3배, UC-W1은 step 1.45~1.97배와 wall 1.45~5.9배. **카운터는 시간의 대리 지표로 쓸 수 없었다.** E4L에서 명령 수 비와 CPU 비의 차이는 2~27%였다 |
| setup·거절·fallback·출력 비용 포함 | N02·N03은 workspace 생성·drop까지 포함(Pilot 준비는 제외). N05는 pattern·색·전처리기 설정 포함, Solution drop 제외, 할당 probe는 전체 호출. E4L은 전처리기 설정을 시간에서 제외(명령 수에는 포함). 문서마다 경계가 달라 노드 간 비교에는 쓰지 않는다 |
| 하드웨어·컴파일·warmup·반복·캐시 | CPU 0 고정, `measurement` profile(LTO 없음, codegen 16), warmup 3(N05는 0), 교대 30블록(N05는 5회). **N02~N06에 부하·governor 기록이 없다.** 시간 측정 동안 counting allocator가 켜져 있었다(비활성 상태지만 원자 변수 읽기 비용이 있음) |
| 통계·작은 표본 | 행 단위 bootstrap은 12행을 썼지만 문제는 6개다. 문제 단위로 다시 묶으면 N03 native/B [0.72, 1.65], N02 [0.20, 0.76], N05는 격자 2개뿐이라 구간을 신뢰할 수 없다(E6b). 한 문제씩 빼도 N03 중앙값은 1.01~1.16 |
| 분모 70행 유지 | 사전등록 규율로는 타당하나 66행은 후보가 정의되지 않은 행이다. "0/70"은 성능 지표가 아니다 |
| 대표성 | N02·N03은 n ≤ 8 대각·Jordan 인공 문제, N05·N06은 구면 확산+로지스틱 하나의 계열(4~5크기). 이류 우세, 3D, 비자율, 강한 비선형, DAE는 없다 |
| 비교군의 공정성 | RC2는 JVP만, p2-separable 제외, 외부 solver 없음, N06 candidate는 1회씩(0회 시간 반복) |

## 9. 감사 E — MathHarness

상세는 [MATHHARNESS_AUDIT.md](MATHHARNESS_AUDIT.md). 요지: UCT 32회 중 실행 후보를 바꾼 호출 0, Beta 시행 4건 모두 실패, 할당 조항이 결정한 실패 0건. 왜곡은 탐색 우선순위(q = 시간과 할당 byte의 평균)에서 일어나 이상 상한 1.02배인 단계가 1위가 됐다. 오프라인 재계산에서 효과 크기·Pareto 벡터로 보면 N02·N05는 "한 비용만 좋아짐", N03 B는 "이전 경로 지배, native와 trade-off", N05 sparse 대 P2-separable은 "시간 대 메모리" trade-off로 나뉜다. 이 감사에서 N04 관련 부등식 2건과 Cayley 항등식을 정확 증명으로 원장에 남겼다.

## 10. 감사 F — R2 중간 버전의 가치

| # | 항목 | 판정 | 근거 |
|---|---|---|---|
| 1 | 연구 snapshot의 가치 | **높음** | 원자료·hash·재현 스크립트 무결(E11), N06 binary 재실행 bitwise 일치(E0b), 이 감사의 E4L 43개 지점 bitwise 일치 |
| 2 | 실제 구현·API 사용 가능성 | **조건부** | `vigilode` 전체 test 717 통과·0 실패·7 ignored(고정 toolchain, 기본 feature), 실패 입력은 typed. 소스 호환 파괴와 문서 오류는 고칠 것 |
| 3 | 수학·수치 신뢰성 | **이 범위에서 높음** | sparse direct는 독립 reference 대비 목표 만족, N04·N03·Cayley 정확 확인, pattern 완전성 15격자 |
| 4 | RC2 대비 기능 확장 | **있음** | sparse direct, 구면·상자 pattern, p2-separable 전처리, registry adapter |
| 5 | RC2 대비 성능 근거 | **제한적** | N06 match 0. 감사 E4L에서 RC2 기본 경로(banded) 대비 7~14배, matrix-free 대비 140배(단일). "RC2 범위 성능"은 재지 않음 |
| 6 | 제한적 중간 릴리스 | **조건부 가능** | [RELEASE_READINESS_DECISION.md](RELEASE_READINESS_DECISION.md) 3절의 네 가지를 고친 뒤 |
| 7 | 안정 정식 릴리스 | **근거 부족** | 전체 workspace·release profile·여러 문제군·외부 검증 없음 |
| 8 | 장기 목표(G0) | **미달·미확정** | 같은 오차 자격 0/70, 깊이·차수 재검 없음 |

## 11. 실제 결함과 남은 불확실성

**결함 (재현 또는 소스로 확인)**

| # | 내용 | 확인 | 영향 |
|---|---|---|---|
| D1 | `Rodas5p::solve`의 sparse pattern 기본이 banded LU(`coloring.rs:66-73` `lower+upper < n-1`, 비용 모델 없음) | E4L 실행 | 사용자가 opt-in 경로를 모르면 7~14배 손해. RC2와 같은 코드 |
| D2 | matrix-free 기본 경로의 선형해 실패(강성 구면) | E4L: 204/415 거절, 78초 | 강성 격자에 부적합. 결과는 정확 |
| D3 | 선언 밖 결합·틀린 부호 JVP를 조용히 통과 | 통제 probe 28행 | 오차 0.7~5.9 tolerance 단위, 스텝 1.1~52배. 오차가 tolerance를 넘어도 `success` |
| D4 | `sparse_lu.rs:38` 할당 문장 오류 | factor당 2,866/6,475회 실측 | 문서 신뢰 |
| D5 | API 소스 호환 파괴, 버전 0.2.0 동일 | `cargo check`로 재현 | 기존 사용자 코드 compile 실패 |
| D6 | `solve_sparse_coloured`의 잘못된 색 계획이 `InvalidInput`이 아니라 `Driver`로 나옴 | probe | 사소 |
| D7 | 전처리기 문서 "costs iterations"는 선형률 부호가 크게 틀리면 스텝 거절(27회)도 생김 | probe | 사소 |

독립 소스 검토 2명(견고성, 수치)은 critical·major 결함을 보고하지 않았다.

**unresolved**: 3D·다른 문제군의 sparse direct 성능(프로젝트 기록에서는 3D에서 P2가 더 빠름), N03 affine 효과의 n > 8 유지 여부, 기본 경로를 sparse로 바꿨을 때의 전체 회귀, N05 효과(격자 2개), 10-17 VG-1 규칙의 지시 주체, VR3D 원자료 재계산(읽기만 함), feature 전용 코드(polynomial-events·structured)의 test 전체.

## 12. 후속 연구 우선순위 (근거 순)

1. **API 계약·문서·버전 정리 후 opt-in 범위의 중간 릴리스 여부 결정.** 알고리즘 변경 없음. 근거: D3·D4·D5, 네 가지 조건.
2. **선언된 sparse pattern의 기본값을 크기·구조로 고르는 규칙**(책임자 결정). 근거: D1, E4L 7~14배. 3D는 P2가 더 빠르다는 기록이 있으므로 크기뿐 아니라 차원·충전도를 함께 봐야 한다.
3. **같은 오차 작업-정밀도 자격 심사.** 부하 낮은 호스트, sparse·p2-separable·banded·전처리 matrix-free·RC2 기본, CVODE(KLU 외 supernodal/ILU 포함)를 한 harness에서, 오차 구간이 겹치는 곳만 비교하고 cap은 기록된 비용의 1.5배로. 근거: GATE 3·4번, N06.
4. **3D와 다른 문제군에서 sparse direct 측정.** 근거: 대표성 부족(8절), UC 기록.
5. **JVP만 주는 강성 경로.** 선형 실패를 조기 감지해 전처리기나 sparse를 권고하거나, 실패 횟수를 상태에 노출. 근거: D2.
6. **N04 refresh 실험 1개** 또는 종료. 근거: g = 8/25에서 증명한 θ 창. **N03 affine은 n > 8**에서 효과 유지 여부만 확인하고, 안 되면 닫는다.
7. **gate 교체.** 할당은 목표·측정으로, 성능은 작업-정밀도로, "후보·목표를 바꾸지 않는 측정 장치 수리 1회"를 허용, 종결 스크립트가 판정을 고정하지 않도록. 근거: GATE 1·3·14·18.
8. **미도달 코드 정리.** 10-21 계획이 약속한 "research crate를 feature 뒤나 두 번째 workspace로"를 실행하거나, 소비자를 정하거나, 보존 자산으로 동결한다. 근거: 44.5%.
9. **MathHarness 보상 교체.** 효과 크기·벡터·censoring, class 전가 금지, q는 시간 기준. 근거: MATHHARNESS_AUDIT 5절.

## 13. 수행한 독립 검산·실험

| 실험 | 결과 |
|---|---|
| E0b | N06 candidate 4행 + RC2 1행 재실행: endpoint·counter·원장 bitwise/식 일치 |
| E1 | reference 검사 한계의 원인: 상수 방향 JVP의 반올림 바닥, RHS는 96x192만 |
| E2 | 독립 reference 2종(차이 1.7e-12, 1.0e-12) |
| E3 | 달성 오차와 규칙 A/B/C |
| E4·E4L | 작업-정밀도, 같은 오차 비율(명령 수·CPU), 43개 지점 bitwise 재현 |
| E5·E5b·E5L·E5c | 할당의 비용: 명령 약 1%, 낮은 부하 CPU 5.5%/1.6%; N05 setup/hot 분리 |
| E6·E6b·E7·E7b | 노드 수치·구간(문제 단위 포함), MathHarness 부기, 대안 보상 |
| E8 | N04 정리·θ 구간, N03 상계(2,400건), MathHarness 정확 증명 4건 |
| E9 | `vigilode` 전체 test 717/0/7, 선택 test 118, 실패·통제 probe 24+28, 추가 probe(pattern·전처리·색 계획) |
| E11·E12·E12b·E12c | 동결 증거 무결, 과거 주장 5개 중 4개 재현: N11 시간비(2.788/2.698), UC-W1 비율(원자료에서 보간, 네 크기 모두 일치; 2D m=160은 bracket에 따라 1.15~1.74배), mid-adversarial(0.0163/0.0476), 공간 최소 차수(bit 일치). VR3D는 읽기만 |
| K1 | RC2 archive 무결성·offline build·quickstart·계약 test 19건 |
| S | 도달성(3 probe)·소비자 집계 |
| 최종 주장 검토 | 12개 주장에 대한 관점이 다른 독립 검토 결과는 이 절의 끝(아래)에 요약 |

### 13.1 최종 주장 검토 (독립 검토자)

검토 결과와 그에 따라 고친 것은 `evidence/review/WAVE_B.json`에 있다. 요약은 커밋 시점에 채운다.

## 14. 미수행과 blocker

전체 workspace release test(release profile, feature 전용 test 포함), RC2의 정확도 전 범위 재검, 3D·다른 문제군, VR3D 재계산(읽기만), 외부 solver의 공정 비교 튜닝, N06의 새 분류(하지 않음), 문헌 본문 정독. push는 승인된 한 브랜치에만 수행한다.
