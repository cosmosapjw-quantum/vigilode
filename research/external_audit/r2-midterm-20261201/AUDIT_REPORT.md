# VigilODE R2 중간 종결버전 — 독립 감사 보고서

감사 기준 commit `6dc321626720806ff659edc54bd583ee52dae460`(tree `6dad86c2…`), RC2 `efcad405…`. 감사 브랜치 `audit/r2-midterm-20261201`. 독자는 연구책임자다.

이 보고서는 기존 agent의 결론을 근거로 쓰지 않는다. 판정은 저장소 원자료·소스·git 이력과 감사 중에 직접 실행한 계산에서 나왔다. 실험 조건은 실행 전에 고정했고([PREREGISTRATION.md](PREREGISTRATION.md); 사전등록 commit `70fc8025`, `5cc2ae3f`, `dc73489b`, `811c5d75`), 그 뒤에 바꾸거나 추가한 것은 같은 파일의 변경 기록에 적었다.

연결 문서: 주장·근거 [CLAIM_AND_EVIDENCE_MATRIX.json](CLAIM_AND_EVIDENCE_MATRIX.json), gate [GATE_AND_OBJECTIVE_RECLASSIFICATION.md](GATE_AND_OBJECTIVE_RECLASSIFICATION.md), MathHarness [MATHHARNESS_AUDIT.md](MATHHARNESS_AUDIT.md), 릴리스 [RELEASE_READINESS_DECISION.md](RELEASE_READINESS_DECISION.md), 재현 [REPRODUCE.md](REPRODUCE.md).

근거 상태 표기: established(원문·소스로 확인) / derived(유도) / numerically checked(실행) / implementation-verified(호출 경로 확인) / literature-supported(검색 요약만, [기록](evidence/literature/SEARCH_RECORD.md)) / conjectural / unresolved / blocked.

## 1. 요약 판정

1. **원래 질문(2026-08-11 scope lock, established).** "RODAS5P 수준의 accepted-step economy를 유지하면서 8-stage sequential critical path를 batching/vectorization으로 줄이고, 명시적 Jacobian 조립과 fast-path Newton iteration 없이 … **동일 external global error 기준으로** protected sequential matrix-free RODAS5P보다 **더 빠른** 범용 solver를 만들 수 있는가?" 할당과 공간 차수는 조건 8개에 없다. (이 질문의 중심을 "계산경제"로 요약하는 것은 감사의 해석이다. 저깊이·Jacobian-free도 질문의 일부다.) 로컬 규칙(10-17, 할당을 전 노드 공통 하드 게이트로)과 시간 통계 보류(09-30 이후)가 겹치며 판정 지표가 목적에서 멀어졌다.
2. **실제 성과.** sparse direct 경로(opt-in)가 독립 reference 기준 네 행 모두 목표 오차를 만족하고, **RC2 배포 소스 빌드의 지원 범위 경로(선언된 pattern → banded LU)와 같은 달성 오차(비 1.000000)에서 CPU가 1/6.9~1/13.2**다(네 행, 부하 6.1~7.8). 명령 수로는 1/7.7~1/14.0이다. HEAD의 같은 경로와의 비교는 1/7.1~1/14.1이다. 이 경로는 Jacobian을 조립하므로 **원조 Jacobian-free 질문에 대한 답은 아니다.** 그 질문에 가장 가까운 비교(p2-separable 대 matrix-free)는 약 100배지만 달성 오차가 겹치지 않고(8.3e-11 대 2.8e-11) 단일 실행이다.
3. **N06의 "0/70"은 규칙의 구성 결과다.** 후보가 정의되지 않은 66행, 같은 nominal tolerance 한 점으로 고정(`PROTOCOL.json`, 12-01 19:53)했는데 비교군의 달성 오차가 1,163배(독립 확인) 더 정확하다는 자료가 이미 있었던 점, 알려진 비용보다 짧은 120초 cap(네 행 중 세 행), 상수 방향 JVP에서 도달할 수 없는 reference 한계, RC2 지원 경로를 쓰지 않은 비교군이 겹쳤다. N06은 스스로 "0/70이 성능 결과"라고 주장하지 않았다.
4. **N06의 unmatched는 유지된다.** 할당 조항을 빼도 match는 0/4다. 되돌리는 것은 "필수 할당이 탈락 사유(REJECT_RELEASE_MANDATORY_WARM_ALLOCATION)"라는 문구뿐이다. 2번의 감사 실험은 N06의 재분류가 아니다.
5. **할당은 이 커널에서 비용이 작다.** 낮은 부하에서 전체 호출 CPU의 5.5%[3.0, 9.4] (64x128), 1.6%[−1.3, 9.2] (96x192, 0과 구분되지 않음), 명령 수 약 1%. 라운드 하나에서는 10~13%까지 올랐다. 첫 측정(부하 62~108)에서는 15.5%/7.1%(E5b)와 26.6%/15.9%(E5)였으나 부하 규칙에 따라 결론에 쓰지 않았다. arena 대조군은 해제하지 않아 실제 재사용 이득을 과소평가한다. 사전등록 10% 기준으로는 비물질적이다. `sparse_lu.rs:38`의 "모든 할당은 new에서"는 사실이 아니다.
6. **찾은 문제.** 결함: ① 선언에 없는 결합·틀린 JVP를 조용히 통과(오차 0.73~4.73, 틀린 부호 JVP 0.74~5.89 tolerance 단위), ② 문서 문장 오류(`sparse_lu.rs:38`), ③ 공개 API 소스 호환 파괴와 같은 버전 0.2.0. 성능·기본값 문제: ④ 띠 모양으로 판정되는 pattern의 기본이 banded LU라 sparse direct보다 CPU 7~14배, ⑤ 그렇지 않은 선언 pattern이나 JVP만 주는 기본은 전처리 없는 matrix-free이고 강성 구면에서 선형해 실패로 절반 가까운 스텝을 거절하며 64x128@1e-6에 기본 정책은 약 94초, opt-in `ColumnTested`는 78~81초를 쓴다(단일 실행, 일부는 부하 상태). 틀린 값을 성공으로 보고하는 새로운 구현 버그는 찾지 못했다.
7. **코드 성장과 소비.** 라이브러리 src 218,264줄 중 solve 계열 진입점(기본 3, opt-in 54, feature 포함 75)에서 링크되지 않는 것은 44.5%다. 그중 9.7%p는 기본 빌드에서 컴파일조차 되지 않는 연구 feature(프로젝트가 11-24에 분리), 4.4%p는 선언·solve가 아닌 공개 API·feature 전용·test 전용 파일이라, **컴파일되지만 어떤 solve 계열 진입점도 쓰지 않는 부분은 30.4%(66,456줄)**다. V03 FRG 모듈은 10개 중 9개가 여기에 든다. R2-N02·N03의 인증 코드 대부분(`frg_inner_budget`)의 소비자는 test다.
8. **릴리스.** RC2 게시물은 유지할 수 있다(무결성·빌드·계약 test 재현). R2 opt-in 범위는 문서·버전·검사만 고치면 되는 **CONDITIONAL**, 안정 정식 릴리스는 **INCONCLUSIVE**다. 다만 **R2-N07 계약은 "N06에 자격 후보가 없으면 solver를 게시하지 않는다"고 적고 있고 이 판단은 그 계약의 문구와 충돌한다.** 책임자가 N07을 그대로 실행할지, 고칠지, DAG 밖에서 범위 한정으로 정할지 선택해야 한다.

## 2. 감사 방법과 한계

- 실행 전 사전등록, 계획에 대한 독립 반박 검토 1회, 소스 검토자 2명(견고성, 수치; 테스트 품질 검토자는 중단되어 결과 없음; [WAVE_A.json](evidence/review/WAVE_A.json)), 최종 주장 검토 7명([WAVE_B.json](evidence/review/WAVE_B.json), 처리는 [RESPONSES.md](evidence/review/RESPONSES.md)). 검토에서 **검토 전 초안(commit `477cc0de`의 문서)의 오류 20건 남짓이 확인돼 고쳤다**(주요 내용은 RESPONSES 1절). 이 보고서의 '초안'은 그 문서를 말한다.
- 시간 결론은 1분 부하 8 이하에서만 썼다. 2차 측정은 부하 2.8~7.8, core 고정, 팔 교대다. 반복은 팔마다 다르다: sparse·p2-separable 5라운드 × 3회, banded·CVODE 3라운드 × 1회, matrix-free 1회. 이 비대칭 때문에 banded/sparse CPU의 하한은 6.5배까지 내려갈 수 있다(첫 sparse 실행만 쓰면 64x128 6.5~8.2배, 96x192 12.4~14.4배).
- binary는 `measurement` profile(LTO 없음, codegen 16)이다. 배포 profile(`release`, fat LTO)과 다르다. 43/43 bitwise 일치는 같은 binary의 결정성이지 독립 재현이 아니다.
- 한계: 같은 계열 모델이 감사했다. 확인하지 못한 것은 unresolved로 남겼다. 외부 solver 비교는 문제 하나·격자 둘의 CVODE(KLU)뿐이고 튜닝하지 않았다. 문헌은 검색 요약 수준이다. **gate 표는 N02~N06에 영향을 준 것과 원조 G0 사슬, 그리고 V03·UC의 주요 gate로 좁혔다**(모든 gate를 전수 조사하지 않았다; 14절).

## 3. 감사 A — 원래 목적과 개발 역사

### 3.1 목적

문서의 위 질문과 함께, README(08-19)는 "same-error, same-output, failure-preserving performance comparisons"를 적고 "Active method switching is treated as a research target rather than a completed production capability"라고 한다. 2026-11-08 문서는 동기를 "8개의 인과적 stage 때문에 BDF보다 wall time에서 불리해질 수 있다"로 적는다. BDF/Radau는 "비교용으로만 유지"했다. 2026-11-11 **소유자 기록 OD-14**는 "G0 targets (zero explicit J / Newton in fast lane) take priority; on problems fall back to the method's W-tolerance limit"라고 한다. 즉 원래 목적은 **같은 오차에서의 속도**이되 저깊이·Jacobian-free 제약 아래의 것이다. 외부 solver를 이기는 것은 원조 gate가 아니라 비교군이었다. (scope lock은 한 연구 branch의 agent 작성 문서이고, 이후 소유자 결정 OD-L1-4·OD-14가 권위를 부여했다.)

### 3.2 구성 요소는 어떤 역할로 들어왔나

| 요소 | 도입 근거 (commit) | 그때의 역할 | 현재 |
|---|---|---|---|
| 고차 Rosenbrock(RODAS5P) | `83d4405b9` parity port, `8985ad62` G0 | 비교 기준이자 보호된 정확도 기준 | 기본 경로. 실제 성능이 나는 커널 |
| stage 병렬화·저깊이 | `83d4405b9` `research/HOMOTOPY_BRANCH_HANDOFF_KO.md:37` "정확한 8-depth propagation을 소수의 batched approximate propagation round로 압축" | 원조 질문의 핵심 수단 | 10-21 계획(`PRODUCTION_PLAN_20261020.md:27`)은 "does not treat stage parallelism as a goal in itself", 11-17 V16은 책임자의 요청 기록("the owner asked for research on parallelising the eight sequential stages"). 12-01 UC는 병목을 "매 스텝의 Jacobian과 인수분해"로 정정. 제품 경로에 없음 |
| 구조적 선형대수 | 08-08 port design(GMRES 계열 공통 커널), 10-21 계획(구조별 경로) | 처음엔 도구, 10월 이후 성능 수단 | **실제 이득이 나온 자리**: banded, sparse direct, separable |
| 적응적 solver 선택 | `31153d7f2` README:14,19 "event-conditioned method admission" | 연구 대상 | 10-26 측정에서 5개 코호트 중 4개에서 직접 방법보다 느렸음(`636cdc7a4`). RC2에는 명시적 replay 허가 범위로만 포함 |
| 수치적 안정성 | `83d4405b9` unified harness "oracle false acceptance count exactly zero" | 승격의 안전 조건 | typed 상태·bitwise test로 유지. 이 감사의 probe에서 깨지지 않음 |
| 수학적 모듈화 | `83d4405b9` "layered Rust workspace" | 연구 코드 재사용 | 30%가 어떤 solve 진입점도 쓰지 않음(4절) |

### 3.3 epoch

"근거" 열은 git object 또는 문서 경로다. 적힌 수치는 그 원문에서 읽었거나 이 감사가 재현했다.

| 기간 | 선언 목적 | 실제 구현 | 유효한 성과 | 부정적 결과 | 방향 | 근거 |
|---|---|---|---|---|---|---|
| 08-08~18 (현 이력 밖) | G0: 같은 오차 속도 + JF + 저깊이 | stage batch, 지수·homotopy gate | 실패·추측·fallback을 모두 세는 비교 체계, G3 중앙 속도비 1.52 | G1 같은 오차 속도비 0.226/0.123, 깊이 16/16. G3 커버 11/12, T4 0.525 | 원조 질문 직접 | `8985ad62`, `44917293c:research/generic_vectorized_jf_g1/closeout/PROMOTE_HOLD.md`, `ffc595bdf:…v13/closeout/PROMOTE_HOLD.md` |
| 08-19~26 (main) | 재현 가능한 연구 플랫폼 | 공통 GMRES 계열 | 커널 통합 | 승격 없음 | 유지 | `31153d7f2` README, PR#19(`8d0c79184`) |
| 09-27~10-16 | 감사, 속도 | lean fast driver(Robertson attempt당 할당 1.44회, 순차 driver 220회) | 94개 결함 발견·기록 | 다수 gate FAIL(ledger) | 유지 | `1aa3d715b`, `7d25d19e5`, `docs/REAUDIT_R3_CLOSURE_20261001.md` |
| 10-17~10-22 | production 자격 | VG-1 규칙, triage, production plan | 범위 있는 제품 약속 | 10-18 감사 "모든 최적화 승격 자격 미충족" | **치환 시작**(하드 게이트 = 카운터 + 할당 0) | 로컬 `AGENTS.md`, `6c067105f`, `PRODUCTION_PLAN_20261020.md` |
| 10-23~11-16 | switcher, 재자격, 단일 프런트엔드 | registry, work model, lagged | 통합 facade | 사후 gate 변경을 스스로 무효화 | 범위 확대 | `d164d1168` → `e126287c9` |
| 11-17~11-24 | 8단계 병렬화(책임자 요청 기록), 표준 탐색 | stage_clients, separable | 구조 경로 | depth 4 no-go(두 프로세서) | 유지 | `050ec4cf1:research/production_loop_20261116/PREREGISTRATION.md:62` |
| 11-25~11-28 | 기준해 정정, 사건·DAE·adjoint | m2 | 14개 기준 중 12개가 분쟁 상태임을 발견 | 같은 오차 900행 보류 | 인증 중심 | `7cbbede5a:…/RESEARCH_PLAN.md:6` |
| 11-29 VR0~VR5 | "User directs convergence rather than new tableaus"(VR5-A) | VR1-A/B 기준 측정, VR2-A 현재 W 투영, VR2-B/C line 전처리, VR3-A~E 저깊이·W5·Peer(exact 구성), VR4-A~C 목표 지향 adjoint, VR5-A~C 전환·경계 | exact 구성(VR3), 인증서·경계(VR4), 선택적 sparse MOL 경로 | VR2-A 음성, VR3-D/E payoff 음성(정의한 비교에서), 외부 비교에서 P1이 느림(external/P1 시간비 0.0163, 0.0476; P1이 훨씬 더 정확해 같은 오차 비교가 아님) | 음성 결과로 범위를 좁힘 | `docs/vigilode_vr*_20261129/REPORT_KO.md`, `docs/vigilode_mid_adversarial_20261129/MID_SUMMARY.json`(재계산 E12c) |
| 11-29 VR6, RC2 | 범위 한정 릴리스 | RC2 | 책임자가 한정 범위 수용, 재현 가능한 패키지 | C1·C2·C7 공간 차수 FAIL을 보존 | 복귀 시도 | `RELEASE_NOTES.md`(배포본) |
| 11-30 V03 FRG | 하나의 오차 계약 | frg 8,476줄 추가 | 인증 모듈 | NO_SOLVER_RELEASE, N11 시간 합비 2.79/2.70배 느림(재현; 설정별 중앙값은 3.29/3.20) | **인증 자원 과다** | `research/vigilode_v03/N14/REPORT_KO.md:3`, E12c |
| 12-01 UC | 같은 오차 경제성 | sparse direct facade, 구면 pattern, 전처리, adapters | 병목 자체 정정, 개수 gate 폐기("A gate states cost"), sparse direct | UC-W1·W2 종료, P2 FAIL(0.862 > 0.7) | 목적 일부 회복 | `NEXT_PLAN.json`, `nodes/UC-*` |
| 12-01 R2 N01~N06 | 계산경제 | 노드별 감사·실험(1,277줄) | 원자료·hash·재현 기록 | N06 unmatched, 여러 gate 오설정 | 일부 회복, 자격 설계 실패 | 이 보고서 6·7절 |

### 3.4 목적과 판정 지표가 어긋난 자리

- **09-30/10-01: 시간 통계 보류.** 두 coverage 시험이 실패한 뒤 단일 사례 시간 판정에 `STATISTICAL_AUTHORITY_HOLD`를 붙였다(`docs/REAUDIT_R3_CLOSURE_20261001.md:59-64`). 근거가 있는 조치이고, 시간을 버리라는 뜻은 아니었다.
- **10-17: 로컬 규칙.** `AGENTS.md`(git에 없는 파일, sha256 `de166fcc…`)가 할당 0을 전 노드 공통 하드 게이트로, "단일 프로세스 wall time은 diagnostic_only"로 적었다. 작은 문제(HIRES 37%, van der Pol 52%)에서는 실측 동기가 있었지만 n = 400 Brusselator는 4.7%였다(`research/stiff_rodas5p_profile_20261002/POSTHOC.json`, `88b07a285`). 노드 수준의 할당 0 조건은 이미 10-05 SPD02(`research/spd02_lu_column_extents_20261005/PREREGISTRATION.md:88`)에 있었고 10-17 규칙은 그것을 보편화했다. 저장소에 추적되는 다른 `AGENTS.md`(11-30 `6e4d94d1`, "requested by the user")에는 할당 규칙이 없다. **10-17 파일이 R2 gate를 낳았다는 연결은 확인되지 않았다(conjectural).** 문서로 남은 R2의 출처는 `PRODUCTION_PLAN_20261020.md:102`(소유자 이름 표기, Claude 공동 저자), V03-N11 N11-A3, R2 `RESEARCH_PLAN_KO.md:5`다. 책임자의 요청 기록은 찾지 못했다.
- **matched wall time은 계속 gate였다.** 10-20 계획 G-B, 11-12 G0_SPEED, V15 "Wall time at most 1.05x", U11, UC-P2(wall ≤ 0.7), V03 N13-A5가 있고 N02·N03는 paired wall 하한으로 탈락했다. 내 초안의 "판정 지표가 카운터·할당뿐"이라는 문장은 과장이었다. 정확히는 **시간 gate가 자주 NOT_RUN/HOLD였고, R2 후반의 주된 사유가 할당이었다.**
- **11-30 이후.** 인증·FRG가 설계 중심이 됐고 N14는 solver release를 내지 않았다.

### 3.5 연구 관리 코드는 얼마나 늘었나

main(08-26) → RC2 → 현재, src 40,927 → 258,752 → 271,377줄, tests 10,929 → 235,761 → 249,104줄, Python 7,940 → 242,391 → 254,444줄, Markdown 7,070 → 161,927 → 178,900줄. `research/` 추적 파일은 25,406개다([LOC.json](evidence/loc/LOC.json)). RC2→R2의 src 증가 12,870줄 중 frg 8,476줄(66%), sparse·공간·facade 2,153줄(17%)이고 R2 자체는 1,277줄이다. 이 감사가 실제 이득을 측정한 sparse 경로는 후자 17% 안에 있다. 줄 수·테스트 수로 과학적 진척을 판단하지 않는다. 문제는 **늘어난 코드의 30%에 소비자가 없다는 것**이다.

### 3.6 유한 범위 정책이 방향 전환을 막았나

부분적으로 막았다. (a) N06에서 측정 장치 결함을 고치는 길을 막았고("no substitute after results"), (b) 기본 경로를 바꾸지 않는 정책이 7~14배 이득이 있는 선택지 검토를 opt-in에 묶었으며, (c) N04가 "다른 방법군을 배제하지 않는다"고 적어도 R2 DAG에는 새 구조 변형을 시작할 노드가 없다. 반대로 (d) 12-01 UC는 새 계획 안에서 병목을 자체 정정하고 sparse direct를 만들어 하루 만에 가장 큰 이득을 냈다. **정책의 한 부분은 사용자 요청에 근거한다**: 추적되는 `AGENTS.md`는 "No automatic node additions, audit subgraphs, or new version cycles. Productive repairs stay inside the same node"를 적고 그 라우팅이 2026-11-30 사용자 요청이었다고 기록한다. 따라서 "agent가 임의로 닫았다"고 할 수 없다. 실제로 문제가 된 것은 **측정 장치의 결함 수정을 후보 재탐색과 구분하지 않은 점**이다.

## 4. 감사 B — 수학·알고리즘의 실제 소비

### 4.1 측정 방법

최적화를 끈 probe binary 세 개(기본 진입점 3개, opt-in 포함 54개, feature 포함 75개)에 공개 solve 진입점 주소를 묶고 링크 뒤 남은 함수로 모듈 도달을 셌다(implementation-verified, [REACHABILITY.json](evidence/s/REACHABILITY.json), [REACHABILITY_SPLIT.json](evidence/s/REACHABILITY_SPLIT.json)). **한계:** 목록에 없는 공개 API(예: `causal_budget`)나 타입·연산자만의 사용은 보이지 않고, 일부만 쓰는 모듈은 전체 줄을 센다. 그래서 도달 비율도 미도달 비율도 정확한 상한·하한이 아니다.

| crate | 기본 | opt-in | feature | 미도달 | src 줄 |
|---|---|---|---|---|---|
| rodas5p-core | 14.0% | 14.9% | 6.4% | 64.7% | 27,059 |
| rodas5p-krylov | 87.0% | 3.5% | 0 | 9.5% | 9,344 |
| rodas5p-integrators | 27.7% | 4.5% | 14.8% | 53.1% | 128,600 |
| vigilode | 49.2% | 15.5% | 29.3% | 6.1% | 42,800 |
| vigilode-coupled | 0 | 0 | 25.5% | 74.5% | 10,461 |
| 전체 | 31.4% | 7.7% | 16.5% | **44.5%** | 218,264 |

미도달 97,080줄의 내역: 기본 빌드에서 컴파일되지 않는 연구 feature(research-gates, audit2) 21,064줄(9.7%), crate 루트 선언 1,628(0.8%), solve가 아닌 공개 facade 모듈 1,903(0.9%), `retro_research` feature 전용 5,811(2.7%), test 전용 218, **컴파일되지만 어떤 solve 진입점도 쓰지 않는 것 66,456(30.4%)**. 연구 모듈을 feature 뒤로 분리한 것은 프로젝트 자신(11-24 `67b71bd2`)이다. 소비자 조사(이름 기준 근사, [CONSUMERS.json](evidence/s/CONSUMERS.json))에서 core·krylov·integrators 미도달 85,721줄은 연구 실행기 25.6%, 도달 모듈의 이름 참조 24.1%, 다른 미도달 모듈 21.0%, example 17.3%, test 10.6%, 없음 1.3%다.

### 4.2 분야별 판정

표의 "독립 확인"은 이 감사에서 한 일이다. "읽기만"은 소스·호출 경로만 확인했고 수학적 정확성은 판정하지 않았다는 뜻이다.

| 분야 | 정의·정당성(저장소 또는 감사) | 구현 | 실제 호출 (파일:줄) | 독립 확인 | 분류·기여 |
|---|---|---|---|---|---|
| Rosenbrock(RODAS5P) | 계수 snapshot(저장소), E4 | `rodas5p_fast.rs`, `rodas5p_matrix_free_fast.rs` | 기본: `solve.rs:339` | 작업-정밀도 24점(numerically checked) | 기본. 성능의 원천 |
| W-방법, frozen W | W-tree 차수 증명(저장소) | `w5_frozen.rs`(929줄) | example `uc_w5_frozen.rs`, test; facade 미도달 | UC-W1 비율 재현 | 음성 결과 |
| Cayley 전달(lagged) | `I−ωP⁻¹W = −κC`, MathHarness 증명(scalar) | `resolvent_transport.rs`, `rodas5p_lagged.rs` | registry opt-in `selection/adapters.rs:25,43` | 항등식 증명 | 개수 gate 통과, wall 7.8~14.3배 느림(프로젝트 기록) |
| stage coupling, SABR, homotopy | 블록 시스템(저장소) | `block.rs`, `sabr.rs`, `homotopy.rs` | 링크되나 facade는 `Sequential`만(`solve.rs:1335,1349`); homotopy 미도달 | 읽기만 | 연구 자산 |
| Peer, collocation | PPSW1(저장소), Radau IIA | `ppsw1.rs`, `radau.rs`, `bdf.rs` | registry opt-in `selection/peer.rs:572`, `adapters.rs:23-25`; `ptsw2b` 미도달 | 읽기만 | 기준 구현(비교군) |
| Krylov, recycling, forcing | GMRES 계열 | `gmres_into.rs`, `gmres_staged.rs`, `gcrodr.rs`, `secant_preconditioner.rs` | 기본은 `rodas5p_matrix_free_fast.rs:3540`; gcrodr·lgmres는 링크되나 facade가 선택하지 않음, secant 미도달 | N06·E4·MF_DEFAULT에서 선형 실패 확인 | 강성 기본 경로의 약점 |
| 전처리(UC-P2) | 상수계수 분리 연산자 우측 전처리(저장소) | `spatial/preconditioner.rs` | opt-in `unified/mod.rs:163` | E4L, 나쁜 선언 probe 12건, 차원 오류 typed | 실질(peak 메모리 약 1/3, 시간 1.2~1.9배) |
| Shifted, low-rank | bordered·Woodbury(저장소) | `low_rank_bordered.rs`(opt-in `low_rank_endpoint.rs:309`), `complex_shift_jet`·`shared_shift_jet`(retro_research feature) | 일부만 opt-in | 읽기만 | `LowRankLinearSource`만 사용자 경로 |
| Affine·nonlinear enclosure | 인증 이론(저장소) | `frg_*` 10모듈, `retro_*`(feature), `outward_certificate` | 공통 accept 함수만 `integrate.rs:1021`(식은 RC2와 동일); 9/10 frg 미도달 | N03 bidiagonal 상계 = 정확한 가중 역행렬 노름(2,400건, 반례 0, derived + numerically checked) | 구조 범위의 인증 개선(N03). 사용자 경로 없음 |
| Adjoint, 목표 오차 | 반이산 adjoint 인증(저장소) | `spatial/adjoint.rs:370` 외 | opt-in API. residual transport는 상계 필드와 함수뿐 | 읽기만 | 연구 API |
| 공간·MOL | 유한 부피 | `mol/`, `spatial.rs:305`(pattern) | opt-in | pattern 15격자(누락·여분 0), 공간 차수 bit 재현 | 범위 있음 |
| Sparse direct | 색칠 JVP + faer LU | `stage_clients/sparse_lu.rs`, `sparse_direct.rs` | opt-in `solve.rs:541`, `unified/mod.rs:230` | E3·E4L·E5·E9·RC2 비교 | **실질적** |
| banded·separable·matrix-free·modal | 선형대수(저장소) | `rodas5p_fast`(banded), `spatial/separable`, modal | banded는 선언 시 기본(`solve.rs:1843`, 조건 `coloring.rs:67-73`), 나머지 opt-in | E4L | banded는 정확하지만 비쌈 |
| 고등수학 모듈 | 저장소 | `leja_action`(3,462줄), `taylor_phi_total`, `nonnormal_observers`, `laguerre_adjoint`, `warp_cubic`, `retro_*` | 대부분 example·test·feature | 소비자 집계만 | 확인된 사용자 기여 없음 |

### 4.3 이론의 정확성과 적용 가치는 별개다

- **정확한 것.** N04 정리(저·고 구간 Sturm을 모두 다시 셈, `E8_N04.json`), N03의 bidiagonal 상계(2,400건 정확 일치), Cayley 항등식(MathHarness 증명).
- **아직 쓰이지 않는 것.** N03은 facade에서 호출되지 않고 소비자가 test뿐이다. N04는 실행 구현이 없다.
- **N04의 범위.** "공통 shift, 6-sweep, 마지막 두 sweep 혼합, θ = 4/5의 stiff 한계"에 한정된다. 감사가 추가한 사실: g = 8/25에서 θ ∈ [43/50, 2]이면 **|R_θ(−∞)| ≤ 1**이다(MathHarness 정확 증명). 이것은 z → −∞의 필요조건일 뿐이다. 허수축에서는 정확 계산으로 θ = 1.47까지 조건이 성립하고 θ = 1.48부터 깨진다(Y³ 계수의 근 1.47896; θ = 2에서 max |R_θ(iy)| ≈ 1.00016, [E8_N04.json](evidence/e8/E8_N04.json)). 따라서 "growth 제한 refresh에는 이 장애가 적용되지 않는다"고 쓰지 않는다. stage 비용만의 이상 속도비는 8/(6r)이고 1.15를 넘으려면 r ≤ 1.159인데 UC-W1 실측은 1.45~1.97(느슨한 bracket 1.30)이라, **refresh를 바꿔도 이 계열이 1.15를 넘을 근거는 없다.**
- **과도한 일반화 여부.** N04 문서는 다른 방법군을 배제하지 않는다고 적었고 이 감사의 문장도 그렇다. V16·VR3-A~E의 no-go·부적격 결과의 가정은 이 감사에서 대조하지 않았다(14절). R2-N04는 그 결과를 "같은 탐색을 반복하지 않는 근거"로만 쓴다.

## 5. 연구방식에 대한 핵심 비판

1. **성능의 직접 비교가 R2 후반에 자리 잡지 못했다.** 공식 비교군은 RC2의 자격 범위 밖(JVP만)이었고 p2-separable·외부 기준은 빠졌다. 이 감사가 RC2 지원 경로로 같은 네 행을 재니 즉시 같은 오차 비교가 성립했다(7절 6항).
2. **N06의 설계가 미완을 예정했다.** nominal tolerance 한 점, 알려진 비용보다 짧은 cap, 도달 불가한 reference 한계. **다만 종결 스크립트가 판정을 미리 고정했다는 초안의 문장은 틀렸다.** 스크립트는 측정 뒤에 작성됐고 이미 나온 결과를 assert한다. 사전등록된 것은 할당 조건(`R2-N06.md:9`)이다.
3. **할당이 목적처럼 쓰였다.** 사전등록 통과 조건, 동률 판정, 유일하게 확인된 blocker로 사용됐지만 비용 근거는 작은 문제에서만 컸다.
4. **"기록"이 "진척"으로 바뀌었다.** 120개 단계 이벤트 중 112개는 변화 없음이고, N06의 2,678 assertions 중 2,445개(91%)는 파일 hash 확인이다. 20칸 원장은 종결 스크립트의 정적 문구다.
5. **class 단위 학습.** MathHarness의 팔은 광범위한 class이고 시행은 구현 하나다. N05 보고서 자신은 "does not establish all structured MOL routes are inferior"라고 적었지만 장부는 class 실패로 남는다.
6. **규율의 장점.** 사전등록·동결 원자료·무효 판정 공개·binary hash는 이 감사에서 그대로 통했다(E0b bitwise, E11 무결). N06도 자원 검열과 reference 미확정을 구분해 적었다.

## 6. 감사 C — 노드 재판정

과거 판정은 그대로 둔다. 감사 판정은 별도다.

| 노드 | 과거 판정 | 감사 판정 | 이유 |
|---|---|---|---|
| N01 비용 해부 | qualified_limited | **UPHELD (측정 유효성 범위)** | 프로파일 72+2칸. 시간 비중(actual enclosure 0.380, predictor 0.355)과 Amdahl 상한 1.0656(인증 경로의 target·guard 제거)을 기록. 1개 칸은 overhead 2.829로 제외. phase 시간은 저장값만 읽었다 |
| N02 workspace 재사용 | VALID_NEGATIVE_TRAINING, 연구 기반으로 유지 | **UPHELD** | 시간: legacy/reuse 1.002 [0.996, 1.008], native/reuse 0.376 [0.20, 0.76] (문제 단위). 할당 9,320→0은 시간으로 이어지지 않았다. 인증 경로 대비 이상 상한 1.0656, native 대비로는 약 0.40이라 1.15는 애초에 닿지 않는다. **기반으로서의 Pareto 우위(할당만 좋고 나머지 같음)는 남는다** |
| N03 affine 경제 | 두 변형 VALID_NEGATIVE | **UPHELD (전체 native 비교), 구조 범위 유지** | native/B 12행 1.082, 문제 단위 [0.72, 1.65]로 native 우위 근거 없음. 등록 affine 8행(문제 4개, N03 `PROTOCOL.json`의 P1..P8)은 1.21 [1.02, 1.71]. 이전 인증 경로 대비 affine 4.17 [3.38, 9.69], 비affine 1.01(효과 없음). fallback은 전체 0.39, affine 0.176(29/165, 모두 P3). **등록된 P1..P8은 사전에 정의된 범위**이므로 affine만의 후속 실험은 정당하고, 결과를 보고 고르는 것은 부당하다 |
| N04 저깊이 | 실행 없음, 범위 한정 장애 | **UPHELD_NARROWER_SCOPE** | 4.3절. N04 8개 표 중 3개와 추가 g = 8/25에서 θ = 4/5의 R(−∞) < −1 |
| N05 6색/구조 | sparse-old 선택, six 탈락 | **PROCEDURE_ERROR(six 대 old 결정만)** + 효과 미확정(약 2%) | peak 조항만 실패했고 요청 byte는 네 행 모두 줄었다. 코드가 "setup 제외" 문구를 구현하지 않았다(N05는 setup/hot을 나눠 기록하지 않았으므로 예외를 적용할 자료도 없었다). hot 할당은 N05 격자에서 148/691회로 두 팔이 같다. 시간 1.02 [0.86, 1.08] (N05 저장값 [0.860, 1.077], 문제 단위 [0.995, 1.051], 격자 2개). 별도로 sparse-old 대 P2-separable은 1.848 [1.793, 1.946]로 R2에서 유일하게 match된 속도 결과다 |
| N06 sparse 자격 | NO_ELIGIBLE, 0/70 | **분류 unmatched는 UPHELD, "필수 할당" 탈락 사유는 RESTORED** | 아래 |

### 6.1 N06 네 행 (historical verdict는 그대로)

| 행 | 후보 | RC2(JVP)·P1 | reference | N06 분류 | 감사 해석 |
|---|---|---|---|---|---|
| 64x128 @1e-4 | 완료(10 스텝) | 시간 초과(120초 cap) | JVP 한계로 거부(64x128은 JVP만 실패) | UNMATCHED_OR_INCOMPLETE | 비교군 미완: 성능도 실패도 아님 |
| 64x128 @1e-6 | 완료(15) | 완료 82/84초(211/204 거절) | 거부 | unmatched | RC2가 1,163배 정확, candidate가 빠름(감사 기록). N06 매칭 아님 |
| 96x192 @1e-4 | 완료(10) | RLIMIT_CPU SIGKILL(−9) | RHS·JVP 모두 거부 | unmatched | 자원 검열 |
| 96x192 @1e-6 | 완료(15) | −9 | 거부 | unmatched | 자원 검열 |

공통: 독립 reference는 이 감사가 별도로 확립(d 1.7e-12 / 1.0e-12). 할당은 factor당 2,866/6,475회(사실), 메모리·시간 결함은 아님(1절 5항). 역사적 `NO_RELEASE`는 **할당과 무관하게** 재현되지 않는다: match 0/4이므로 성능 승격은 없다. 바뀌는 것은 "할당 때문에 탈락"이라는 사유다.

## 7. N06 심층

1. **Reference 거부는 solver 실패가 아니다.** 행렬 형태의 도달 가능한 바닥은 64x128에서 상수 방향 JVP 2.3e-10·RHS 3.7e-10, 96x192에서 1.16e-9·1.85e-9이고 한계는 5e-12·5e-10이었다. 실패한 검사는 64x128에서 JVP만, 96x192에서 RHS와 JVP다. 성분별 backward error(`|A||v|` 대비)는 약 0.6~1.3 eps로 안정적이다. 같은 식을 face-flux로 쓰면 native와 1e-14~1e-16으로 일치한다. **N06의 진단은 타당하다.** 이 감사의 두 독립 적분은 최종 해가 1.7e-12 / 1.0e-12로 일치해 semidiscrete reference가 확립됐다(시간적분만 독립이고 면 계수·y0·면적은 공유한다).
2. **달성 오차.** candidate: 64x128 7.95e-7 / 3.21e-8 (목표 1e-4 / 1e-6), 96x192 7.03e-7 / 2.82e-8. RC2·P1(64x128 @1e-6): 2.76e-11. UC-S1이 잠금 전에 기록한 오차비(1e-4에서 약 2e4, 1e-6에서 약 1e3)는 기준해가 sparse 1e-10 자기참조라 크기 규모만 쓴다.
3. **세 규칙.** A(N06): 네 행 모두 unmatched. B(Pareto, 사후): 64x128@1e-6은 "RC2가 더 정확, candidate가 더 빠름". C(목표 달성, 사후): 두 팔 모두 목표 이내. 이 보고서는 N06을 matched로 재분류하지 않는다.
4. **비교군 timeout.** −9 4건은 `RLIMIT_CPU` 120초(soft=hard, 재현: [E0.json](evidence/e0/E0.json))와 일치하고, cap은 네 행 중 세 행에서 알려진 비용보다 짧았다(64x128@1e-6은 알려진 85초로 완료).
5. **같은 달성 오차 (E4L, 부하 2.8~6.9).** banded/sparse CPU 중앙값은 오차 수준(1e-6~1e-9)마다 64x128에서 7.1~8.3배, 96x192에서 12.9~14.1배(라운드 5.1~8.7, 11.5~14.5; 첫 sparse 실행만 쓰면 6.5~8.2, 12.4~14.4). 같은 값의 1차 측정(부하 36~57)은 6.0~6.9, 8.5~9.6으로 달랐고 명령 수 비는 두 번 모두 8.3~8.5, 14.4~14.8로 안정적이다. p2-separable/sparse는 E4L에서 모든 라운드가 1보다 크지만 2배 미만이라 시간 결론을 쓰지 않는다(1.2~1.9배; 1차에서는 한 점이 0.98이었고 클라우드 호스트에서는 96x192에서 p2-separable이 7.5~17.7% 짧았으며 64x128에서는 sparse가 1.10~1.36배 빨랐다). matrix-free/sparse는 단일 실행에서 140배(라운드별 sparse 기준 127~151배).
6. **RC2 지원 경로 (감사 실험, N06 재분류 아님).** RC2 배포 소스(sha256 `3ec7c76a…`)에 pattern을 선언해 같은 네 행을 돌리면 모두 완료되고 경로는 `rodas5p-fast-banded-v1-slices`다. 달성 오차는 sparse direct와 상대 차이 1.5e-8 이하(비 1.000000), 두 팔 모두 목표 이내. 낮은 부하(6.1~7.8)에서 RC2/sparse CPU는 64x128 6.9배·7.2배, 96x192 13.2배·13.1배(라운드 5.5~7.3, 10.9~13.4), 명령 수는 7.7~14.0배([기록](evidence/k1_rc2/RC2_DECLARED_PATTERN_lowload.json)). **N06의 match 조건(두 팔 오차 ≤ 목표, 비 [0.8, 1.25], 확립된 reference 불확실성 ≤ 1%)을 만족했을 것이나, N06의 30회 교대·할당 조건을 따르지 않은 감사 실험이므로 N06의 공식 자격은 아니다.** RC2 banded는 HEAD banded보다 명령 수가 4.7~6.4% 적다(원인 미확정: harness가 다르다).
7. **RC2 팔은 RC2의 자격 범위 밖이었다.** RC2 노트는 opaque JVP·generic MOL을 범위 밖으로 적었고 선언 sparse JVP를 지원 경로로 적는다(폭을 숫자로 정하지 않음; 구면 half-band 128은 코드상 banded로 판정). N06의 P1(원조 비교군)은 RC2 팔과 bitwise 같다.

## 8. 감사 D — 벤치마크 방법

| 항목 | 확인 결과 |
|---|---|
| 같은 요청 tolerance 대 같은 달성 오차 | N06은 같은 nominal tolerance만 썼고 비교군의 달성 오차가 1,163배 더 정확했다. N02·N03·N05는 같은 방법·같은 스텝이라 오차비가 1 근처(구조상 match). sparse와 banded는 같은 스텝을 밟으므로 그 비교는 선형대수 비교다 |
| reference 정확성·독립성 | N06 reference는 거부됐다. 이 감사가 두 방법으로 독립 적분했으나 공간 이산화(면 계수·y0·면적)는 공유한다. N02·N03은 정확 유리수 해(폭 명시), N05는 SciPy Radau/BDF 경험 proxy 1.5e-11 |
| 오차 바닥·작은 분모 | 감사 reference의 불일치 1.7e-12는 RC2 오차 2.76e-11의 6%라 1,163배에 ±6% 불확실성이 있다. N06 reference 검사의 상대 오차는 상쇄(상수 방향에서 확산항이 0)가 원인이다 |
| forward·backward·residual·WRMS | 구분했다. N06·E3의 값은 가중 최대 forward error, solver 내부 제어는 WRMS(`norms.rs`), E1은 성분별 backward error, 인증 경로는 residual·구간 상계다 |
| wall time 대 내부 작업 | N05는 JVP 25% 감소·시간 2%(미확정), N02는 할당 100% 감소·시간 0.2%, UC-C3는 개수 통과·wall 7.8~14.3배, UC-W1은 step 1.45~1.97배와 wall 1.45~5.9배(2D 기준 경로는 sparse, 3D는 P2). **카운터는 시간의 대리 지표로 쓸 수 없었다.** E4L에서 명령 수 비와 CPU 비의 차이는 1~27% |
| setup·거절·fallback·출력 비용 포함 | N02·N03은 workspace 생성·drop까지 포함(Pilot 준비는 제외). N05는 pattern·색·전처리기 설정 포함, Solution drop 제외, 할당 probe는 전체 호출. E4L은 전처리기 설정을 시간에서 제외(명령 수에는 포함). 노드 간 비교에는 쓰지 않는다 |
| 하드웨어·컴파일·warmup·반복·캐시 | CPU 0 고정, `measurement` profile, warmup 3(N05는 0), 교대 30블록(N05는 5회). **N02~N06에 부하·governor 기록이 없다.** 시간 측정 동안 counting allocator가 켜져 있었다(비활성 상태의 원자 변수 읽기 비용). 감사의 2차 측정은 부하를 기록했지만 반복이 팔마다 다르다 |
| 통계·작은 표본 | 행 단위 bootstrap은 12행을 썼지만 문제는 6개다. 문제 단위로 다시 묶으면 N03 native/B [0.72, 1.65], N02 [0.20, 0.76], N05는 격자 2개뿐이라 구간을 신뢰할 수 없다(E6b). 한 문제씩 빼도 N03 중앙값은 1.01~1.16 |
| 분모 70행 유지 | 사전등록 규율로는 타당하나 66행은 후보가 정의되지 않은 행이다. "0/70"은 성능 지표가 아니다 |
| 대표성 | N02·N03은 n ≤ 8 대각·Jordan 인공 문제, N05·N06은 구면 확산+로지스틱 한 계열(4~5크기)이다. 이류 우세, 3D, 비자율, 강한 비선형, DAE는 없다. 프로젝트 자신의 UC-C5는 3D 격자에서 matrix-free P2가 sparse direct보다 1.5~5.5배 빠르다고 적는다(진단용) |
| 비교군의 공정성 | RC2는 JVP만, p2-separable·외부 solver 제외, N06 candidate는 1회씩. P1은 원조 비교군이므로 그 포함은 정당하고, 부족한 것은 "RC2의 선언 pattern 경로"다 |

## 9. 감사 E — MathHarness

상세는 [MATHHARNESS_AUDIT.md](MATHHARNESS_AUDIT.md). 요지(**R2 기록에 한정**; VR·M2에서는 다르게 쓰였다): UCT 32회 중 실행 후보를 바꾼 호출 0, Beta 시행 4건 모두 실패, 할당 조항이 결정한 실패 0건. q(탐색 우선순위)는 시간과 할당 byte를 절반 섞어 기울어 있었지만 어떤 결정에도 쓰였다는 기록은 없고 N02의 순서는 DAG에 고정돼 있었다. N02·N03 뒤 q는 실제 병목으로 스스로 옮겨갔다(actual 0.369, predictor 0.204, target 0.068). 오프라인 재계산에서 효과 크기·Pareto 벡터로 보면 N02·N05는 "한 비용만 좋아짐", N03 B는 "이전 경로 우위(affine), native와 trade-off", N05 sparse 대 P2-separable은 시간 대 메모리 trade-off로 나뉜다. 감사의 정확 증명은 4건(N04 관련 3건, Cayley 1건)을 원장에 남겼다.

## 10. 감사 F — R2 중간 버전의 가치

| # | 항목 | 판정 | 근거 |
|---|---|---|---|
| 1 | 연구 snapshot의 가치 | **높음** | 원자료·hash·재현 스크립트 무결(E11), N06 binary 재실행 bitwise 일치(E0b), 감사의 43개 측정점 결정성 |
| 2 | 실제 구현·API 사용 가능성 | **조건부** | `vigilode` 전체 test 717 통과·0 실패·7 ignored(고정 toolchain, 기본 feature). **빨간 test도 있다**: rodas5p-integrators의 C1·C2·C7 공간 차수 test 3개는 실패한다(의도적으로 재현). workspace 전체 test는 돌리지 않았다. API 소스 호환 파괴와 문서 오류는 고칠 것 |
| 3 | 수학·수치 신뢰성 | **이 범위에서 높음** | sparse direct는 독립 reference 대비 목표 만족, N04·N03·Cayley 정확 확인, pattern 완전성 15격자 |
| 4 | RC2 대비 기능 확장 | **있음** | sparse direct, 구면·상자 pattern, p2-separable 전처리, registry adapter |
| 5 | RC2 대비 성능 근거 | **제한적이나 있음** | N06 공식 match 0. 감사 실험: RC2 소스 빌드의 지원 경로 대비 같은 달성 오차에서 CPU 1/6.9~1/13.2(네 행, 문제 하나, 호스트 하나). RC2 범위 전체의 성능 회귀는 재지 않았다 |
| 6 | 제한적 중간 릴리스 | **조건부 가능** | [RELEASE_READINESS_DECISION.md](RELEASE_READINESS_DECISION.md). R2-N07 계약 문구와의 충돌은 책임자 결정 |
| 7 | 안정 정식 릴리스 | **근거 부족** | 전체 workspace·release profile·여러 문제군·외부 검증 없음 |
| 8 | 장기 목표(G0) | **미달·미확정** | 공식 같은 오차 자격 0/70, 깊이·차수 재검 없음, sparse direct는 explicit Jacobian 0 조건을 벗어난다 |

## 11. 문제 목록과 남은 불확실성

**결함 (재현 또는 소스로 확인)**

| # | 내용 | 확인 | 영향 |
|---|---|---|---|
| D3 | 선언 밖 결합을 조용히 통과, 틀린 부호 JVP도 통과 | 통제 probe 28행 | 선언 밖 결합 오차 0.73~4.73, 틀린 부호 0.74~5.89 tolerance 단위, 스텝 1.1~52배(수치 일부는 tolerance 안). 전제("original sparsity must be correct")는 RC2 `USER_CONTRACT`·R2 `solve_sparse_coloured`·client 문서에 있고 `solve_sparse`와 `Jacobian::SparseJvp` 문서에는 감지되는 종류만 있다 |
| D4 | `sparse_lu.rs:38` 할당 문장 오류 | factor당 2,866/6,475회 실측 | 문서 신뢰 |
| D5 | 공개 API 소스 호환 파괴 | `cargo check`로 재현(E0063, E0004) | 기존 사용자 코드 compile 실패. 원인 commit은 UC-C4 `aabe9878`(`MethodParams`)·UC-P3 `c93e9b86`(`MethodOutputGrid`). `lib.rs` Stability 절의 `#[non_exhaustive]` 약속은 enum에만 해당하고 `MethodOutputGrid`가 어긴다. 다음 배포를 0.3.x로 하는 계획(`RESEARCH_PLAN_KO.md:2` "proposed scoped 0.3.x distribution, exact version decided at final node")이 있으므로 **배포 전 처리 항목**이다 |
| D6 | `solve_sparse_coloured`의 잘못된 색 계획이 `InvalidInput`이 아니라 `Driver` | probe | 사소 |
| D7 | 전처리기 모듈 머리말(`preconditioner.rs:14`)은 나쁜 선언이 "costs iterations"라고만 적고 진입점 문서(`unified/mod.rs:153-156`)는 고유값이 shift 이상이면 거절한다고 적어 서로 다르다. 선형률 +200에서 21~27회 거절, 정확도는 유지 | probe | 사소 |

**성능·기본값 문제 (사전등록 정의의 결함은 아님)**

| # | 내용 | 확인 |
|---|---|---|
| D1 | `lower+upper < n−1`인 pattern의 기본이 banded LU(비용 모델 없음, RC2와 같은 코드) | E4L·RC2 비교. 구면은 7~14배. 주기 2D 상자처럼 그렇지 않은 pattern의 기본은 전처리 없는 matrix-free(probe에서 확인) |
| D2 | 전처리 없는 matrix-free 경로의 선형해 실패 | 기본(`Shipped`) 64x128@1e-6: CPU 94초(부하 있음), 205 수락/198 거절(거절은 모두 선형 실패), 오차 2.1e-11. 1e-4에서는 172초, 325/319, 오차 3.5e-11. `ColumnTested`(N06의 RC2·P1 팔)는 78~81초, 211/204. 12x24 구면에서는 실패 없음([MF_DEFAULT.jsonl](evidence/e4/MF_DEFAULT.jsonl)) |

**unresolved**: 3D·다른 문제군의 sparse direct, N03 affine 효과의 n > 8 유지, 기본 경로를 바꿨을 때의 회귀, N05 효과(격자 2개), RC2 banded와 HEAD banded의 4.7~6.4% 명령 수 차이, 10-17 규칙의 지시 주체와 R2 연결, VR3-D 원자료, feature 전용 코드의 전체 test, workspace 전체 test.

## 12. 후속 연구 우선순위 (근거 순)

각 항목의 완료·중단 기준을 함께 적는다. 비용은 이 감사의 실행 시간에서 본 대략값이다.

| # | 항목 | 근거 | 완료 / 중단 | 대략 비용 |
|---|---|---|---|---|
| 1 | R2-N07을 어떻게 할지 결정(그대로 NO_RELEASE, 문구 수정, DAG 밖 범위 한정) | N07 계약과 감사 권고의 충돌(13절) | 책임자 결정 1회 | 반나절 |
| 2 | API 버전·문서 정리(D3·D4·D5)와 배포 후보 정리 | 4가지 조건 | 변경 목록·compile 검사 통과 | 1일 미만 |
| 3 | RC2 지원 경로를 비교군으로 하는 같은 오차 자격 심사 | 7.6절: 네 행에서 이미 성립 | 부하 8 이하, 30회 교대, p2-separable·CVODE(ILU/supernodal 포함) 추가. 1.15 미만이면 종료 | 1~2일 |
| 4 | 기본 선택 규칙(크기·차원·충전도) | D1 7~14배, UC-C5의 3D 반례 | 기본 변경의 회귀 test 통과, 이득이 2배 미만이면 유지 | 2~3일 |
| 5 | 3D·다른 문제군에서 sparse direct 측정 | 대표성 부족 | 10배 이내 손해 문제군을 찾으면 범위 축소 | 1~2일 |
| 6 | 강성 matrix-free 기본 경로의 조기 경고·전처리 권고 | D2 | 선형 실패율이 임계 넘으면 typed 권고; 이득이 없으면 문서만 | 1일 |
| 7 | N03 affine의 n > 8 확장 확인 또는 종료 | 문제 4개·n ≤ 8 | 중앙값 1.15 미만이면 종료 | 1일 |
| 8 | gate 교체와 문서 수정 | GATE 표 | 문서 수정 목록 적용 | 1일 |
| 9 | 미도달 코드: 소비자 지정·동결·추가 분리 | 30.4%(66,456줄) | 11-24 방식(feature 뒤) 확장, 새 `src`는 소비자 없으면 추가하지 않음 | 2~3일 |
| 10 | MathHarness 보상 교체 | MATHHARNESS_AUDIT 5·7절 | 효과 크기·벡터 기록 | 1일 |
| 제외 | N04 refresh 실험 | 4.3절: 이 계열이 1.15를 넘을 근거 없음 | 하지 않음 | – |

## 13. 책임자가 결정해야 하는 것

- **R2-N07.** 계약은 "N06에 자격 후보가 없으면 solver를 게시하지 않는다. 자격 있으면 별도 사용자 승인으로 범위 한정 게시"다. 상태는 `ready`(미실행, 산출물 없음)이고 N06 종결 문서(`SUPPORT_SCOPE.json` next_action)는 이미 `NO_RELEASE`를 예정했다. 이 감사의 CONDITIONAL은 그 조항의 전제("자격 후보가 N06에서 나온다")를 만족하지 못한다. 선택지: ① 그대로 실행해 NO_RELEASE로 닫는다(연구 snapshot·RC2 보존). ② 문구를 바꿔 "성능 우위 주장 없는 기능 범위 배포"를 허용한다. ③ DAG 밖에서 범위 한정 배포를 별도 승인한다.
- **좁은 릴리스의 요건.** `RESEARCH_PLAN_KO.md:5`는 "concrete positive matched performance, preserved existing support, scoped accuracy/work/**complete allocation**"을 요구한다. 할당 요구를 어떻게 읽을지(목표로 바꿀지) 정해야 한다.
- **현행 지침.** 로컬 `AGENTS.md` 9·41·56행, `RESEARCH_PLAN_KO.md:5`, `R2-N06/N07.md`, `MATHHARNESS_POLICY.md` 2항이 고칠 문서 후보다(GATE 5절).
- **D1의 기본값 정책.** opt-in으로 남길지, 선택 규칙을 둘지.

## 14. 수행한 독립 검산·실험과 미수행

| 실험 | 결과 |
|---|---|
| E0·E0b | RLIMIT_CPU 동작 재현(−9/−24), N06 candidate 4행 + RC2 1행 재실행: endpoint·counter·원장 bitwise/식 일치 |
| E1 | reference 검사 한계의 원인: 상수 방향 JVP의 반올림 바닥, RHS는 96x192만 |
| E2·E3 | 독립 reference 2종(차이 1.7e-12, 1.0e-12), 달성 오차와 규칙 A/B/C |
| E4·E4L·MF_DEFAULT | 작업-정밀도, 같은 오차 비율(명령 수·CPU), 43개 지점 결정성, 기본 JVP-only 경로 측정(새) |
| E5·E5b·E5L·E5c | 할당의 비용: 명령 약 1%, 낮은 부하 CPU 5.5%/1.6%(1차 15.5%/7.1%), N05 setup/hot 분리 |
| E6·E6b·E7·E7b | 노드 수치·구간(문제 단위 포함), MathHarness 부기, 대안 보상·제안 가중치 |
| E8 | N04 정리(저·고 구간 Sturm)·θ 구간·허수축 정확 조건(θ = 1.47 성립, 1.48 위반), N03 상계(2,400건), MathHarness 정확 증명 4건 |
| E9 | `vigilode` 전체 test 717/0/7, 선택 test 118, 실패·통제 probe 24+28, 추가 probe(pattern·전처리·색 계획), 기본 경로 |
| E11·E12·E12b·E12c | 동결 증거 무결, 과거 주장 5개 중 4개 재현(N11 시간 합비, UC-W1 비율(원자료 보간), mid-adversarial(0.0163/0.0476; 같은 오차 비교 아님), 공간 최소 차수(bit 일치)). VR3-D는 읽기만. 재현한 것은 모두 부정적·한계 결과다 |
| K1 | RC2 archive 무결성·offline build·quickstart·계약 test 19건, RC2 선언 pattern 경로(네 행) |
| S | 도달성(3 probe)·소비자 집계 |
| 최종 주장 검토 | 검토자 7명, 지적 대부분 수용(RESPONSES.md) |

**미수행**: 전체 workspace release test(release profile, feature 전용 test 포함), RC2의 정확도 전 범위 재검, RC2 지원 범위 회귀, 3D·다른 문제군, VR3-D 재계산, VR0~VR6의 원자료 재검, V16·VR3의 no-go 가정 대조, gate 전수 조사(VR·switcher·U11 holdout·RC2 acceptance·V03 N01~N12 gate 일부), facade의 사건·DAE·adjoint·Peer·lagged 등 다수 API의 정확도 검증, 문헌 본문 정독, 외부 solver의 공정 비교 튜닝, N06의 새 분류(하지 않음). push는 승인된 한 브랜치에만 수행한다.
