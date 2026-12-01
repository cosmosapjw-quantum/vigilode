# Gate와 목표의 재분류

기준 commit은 `6dc32162`이고 다른 commit은 sha를 적는다. 분류는 다섯 가지다: **필수조건**(수학·물리 정당성, API 계약) / **최적화 목표** / **범위별 조건**(특정 주장·구간에만) / **절차적 기준**(실험 규율) / **오설정**(원래 목적에 비춰 불필요하거나, 규칙과 구현이 다르거나, 만족이 처음부터 불가능함).

주체는 세 가지로 적는다: owner 기록(원문이 남아 있음) / agent(commit·문서로 확인되지만 지시 원문 없음) / 확인 불가.

책임자의 정정("Zero heap allocation은 지향하는 최적화 목표이지 절대 필요조건이 아니다")은 마지막 열에 적용한다. 과거 판정과 기록은 바꾸지 않는다.

## 0. 원조 G0와 그 변화

원조 문서(`8985ad62:research/generic_vectorized_jf_v1/00_SCOPE_LOCK_KO.md`, 2026-08-11, 작성 identity "OpenAI Research Agent")의 단일 질문은 "protected sequential matrix-free RODAS5P보다 **동일 external global error 기준으로 더 빠른** 범용 solver를 만들 수 있는가"다. 조건은 8개다: explicit Jacobian 0, fast-path Newton 0, 중앙 깊이 ≤ 8 필수(< 8 선호), P95 깊이 ≤ 6 목표, fallback ≤ 0.10, 전역 차수 ≥ 4.8, 같은 오차 median wall speedup ≥ 1.15, accepted step ≤ 1.2배. **할당과 공간 차수는 없다.** 이 commit은 현재 이력의 조상이 아니다(archive 브랜치).

| 시점 | 문서 | 바뀐 것 | 주체 |
|---|---|---|---|
| 2026-11-09~12 | 통합 계약, `PRODUCTION_GATE_MATRIX.json` | 8개 유지(Jacobian 0, Newton 0 포함), "부분 통과로 승격 금지" | agent |
| 2026-11-10 | `docs/agent/unified_local_agent_20261109/OWNER_DECISIONS_20261110.json` OD-1 | accepted step 1.10은 PW 트랙 전용, 원조 1.2는 "NOT changed" | owner 기록(채팅 지시 요약, agent가 기록) |
| 2026-11-11 | 같은 파일 OD-14 | 빠른 경로의 explicit Jacobian 0·Newton 0이 우선, 문제가 있으면 W-tolerance fallback을 명시 | owner 기록(같은 파일; agent가 기록) |
| 2026-11-16 | `docs/agent/production_solver_program_20261112/OWNER_DECISIONS_20261116.json` OD-L1-4 | "G0 유지 + 릴리스 게이트 신설" | owner 기록 |
| 2026-11-29 | VR0 `b237cba8` REPORT_KO.md:7 | 원조 조건을 "unchanged"로 다시 적음. Jacobian 0·Newton 0은 숫자 gate가 아니라 범위 문장으로 이동 | agent |
| 2026-11-30 | V03 DAG `6e4d94d1` `g0_targets` | `spatial_adjacent_order_min 1.9` 추가, Jacobian·Newton 항목 없음 | agent(계획에 사용자 요청 기록이 있으나 이 문구의 지시 원문은 확인 불가) |
| 2026-12-01 | R2 `DAG.json:307-317` (2c29a118) | V03 목록을 그대로 사용 | agent |

"Original G0 유지"라는 말은 **조건 목록이 같다는 뜻으로 읽으면 틀리다.** 공간 차수가 추가됐고, 속도 조건은 median에서 "lower 95% bound"로 강해졌고(`RESEARCH_PLAN_KO.md:5`; `DAG.json`에는 `speedup_min`만 있음), Jacobian·Newton 조건은 gate 목록에서 빠졌다.

이 표는 N02~N06 판정에 영향을 준 gate, 원조 G0 사슬, V03·UC의 주요 gate로 좁혔다. VR0~VR6, switcher, U11 holdout, RC2 acceptance, V03 N01~N12의 gate 일부는 조사하지 않았다(보고서 14절).

## 1. 재분류 표

| # | Gate | 출처와 주체 | 도입 목적 | 실제 사용과 효과 | 검토 | 분류 | 수정 해석과 예상 영향 |
|---|---|---|---|---|---|---|---|
| 1 | Zero heap allocation | (a) 추적 파일: 08-08 import 때의 「allocation-free shifted operator PROMOTE」(`83d4405b9:research/00_READ_FIRST_KO.md:8`, 한 연산자), 10-05 SPD02 gate 6항 "Zero allocations per step"(`research/spd02_lu_column_extents_20261005/PREREGISTRATION.md:88`), V15 "Zero allocations per step"와 "Wall time at most 1.05x"(`docs/agent/production_solver_program_20261112/TASK_CONTRACTS.json:792-793`, 소유자 승인 프로그램). (b) 로컬 파일 `AGENTS.md`(git에 없음, sha256 `de166fcc…`, 10-17): VG-1 "전 노드 공통 필수", "승격 하드 게이트는 결정론적 WorkCounters와 `hot_loop_allocations == 0`". 저장소에 추적되는 `AGENTS.md`(`6e4d94d1`, 11-30)에는 할당 규칙이 없음. (c) `PRODUCTION_PLAN_20261020.md:19,102`(소유자 이름 표기·Claude 공동 저자), V03-N11 N11-A3, R2 `RESEARCH_PLAN_KO.md:5` "separate target", `R2-N02.md:9` "required for promotion", `R2-N06.md:9` "complete alloc zero", `SUPPORT_SCOPE.json:5` "MANDATORY_WARM_ALLOCATION". 10-17 파일이 R2 gate를 낳았다는 연결은 확인되지 않음(conjectural). 책임자의 요청 기록은 찾지 못함. RC2 배포본의 USER_CONTRACT·RELEASE_REVIEW·RELEASE_NOTES·INSTALL에는 `alloc`이 없음(REPORT_KO에 과거 측정 1건) | 작은 문제의 실측: 2026-10-02 profile(`88b07a285`, `research/stiff_rodas5p_profile_20261002/POSTHOC.json`의 allocator inclusive share)에서 순차 경로의 malloc/free가 명령 수의 37%(HIRES)와 52%(van der Pol), Brusselator는 4.7% | N02 승격 조건(자격 조건; 탈락 사유는 속도였음), N05 동률 판정, N06의 유일하게 "확인된 release blocker". R2 계획은 같은 줄에서 "a narrower successor release requires … scoped accuracy/work/complete allocation"이라고 적어 좁은 릴리스 요건으로도 읽힘 | 큰 문제의 sparse direct에서 비용이 작다: 전체 호출 CPU 5.5% [3.0, 9.4] (64x128), 1.6% [−1.3, 9.2] (96x192, 0과 구분되지 않음), 명령 수 약 1%, factor만 3.1%·4.4%, peak 17.9/50.2 MB(4 GiB cap의 0.4%/1.2%). 1차(부하 62~108)는 E5b 15.5%/7.1%, E5 26.6%/15.9%라 부하 규칙으로 제외. arena 대조군은 해제하지 않아 재사용 이득을 과소평가하고, 명령 수에는 kernel page-fault 비용이 빠진다. 작은 문제의 조건을 n과 무관하게 일반화한 것이 문제다 | **최적화 목표** (메모리 한도·실시간 계약이 있을 때만 범위별 조건) | blocker에서 제외. 할당을 이유로 N06이 matched로 바뀌지는 않음(4절). `sparse_lu.rs:38`의 "모든 할당은 new에서"는 사실이 아니므로 문서를 고쳐야 함 |
| 2 | 속도 lower 95% ≥ 1.15 | 원조 G0는 **median** ≥ 1.15(8항 중 speedup 항). V03-N13-A5, R2 `RESEARCH_PLAN_KO.md:5`·`R2-N06.md`가 lower 95%로 적음(`DAG.json`에는 `speedup_min 1.15`만 있음). agent | 우연한 우위 주장 방지 | N02·N03 탈락 사유. N02는 N01이 인증 경로 대비 이상 상한 1.0656(target·guard 제거)을 계산했고, native 대비로는 약 0.40이라 1.15는 닿을 수 없었음 | 성능 우위 주장에는 합당. 구조 연구·기능 확장·기반 기술의 폐기 사유로는 과함. N03의 구간은 문제 6개에서 나왔고, 문제 단위로 다시 묶으면 [0.72, 1.65]로 더 넓다(E6b) | **범위별 조건** (성능 우위 주장에만) | 다른 목적의 결과는 효과 크기와 구간으로 보고 |
| 3 | 오차비 [0.8, 1.25]와 nominal tolerance 하나 | V03 `VALIDATION_PROTOCOL.md` 5절, N13-A2, N06 `PROTOCOL.json`(`calibration`, `metric`; `46a1e69a` 12-01 19:53). agent | "같은 오차" 비교를 위해 | N06 4행 모두 unmatched | 잠금(VALIDATION_LOCK, 16:35)은 팔당 tolerance 7개까지 허용하지만 N06 PROTOCOL은 행당 nominal rtol 하나로 고정했다. 비교군(RC2, P1 JVP 팔)이 같은 rtol에서 훨씬 더 정확하다는 자료(UC-S1 `UC_S1_64x128.jsonl`, 오차비 약 1e-4에서 2e4, 1e-6에서 1e3 규모)는 13:03 commit(`ce1993d4`)에 이미 있었다. 독립 reference로 확인한 값은 1,163배다. 이 감사의 작업-정밀도 격자(rtol 1e-3~1e-10)에서도 RC2 JVP 팔(2.76e-11)과 sparse는 겹치지 않는다(sparse 1e-9는 8.5e-11, 1e-10은 1.3e-11). 반면 RC2의 선언 pattern 경로는 sparse와 오차가 같다(비 1.000000) | **오설정** (형식은 절차적 기준, tolerance를 한 점으로 고정하고 비교군을 JVP만으로 둔 설계가 잘못) | 작업-정밀도 곡선에서 달성 오차가 겹치는 구간끼리 비교하고 비교군에 지원 경로를 넣는다. N06은 unmatched로 남는다 |
| 4 | 비교군 run cap 120초 | `VALIDATION_LOCK.json:760`. agent | 유한한 실험 | RC2/P1 64x128@1e-4는 시간 초과(124), 96x192 4건은 SIGKILL(−9). `prepare_build.py:56`·`campaign.py:30`의 `RLIMIT_CPU` soft=hard=120초와 부합(E0 재현) | UC-S1은 잠금 전에 64x128@1e-4 matrix-free를 168초, 96x192를 1,434~2,206초(클라우드)로 기록했다. 값이 알려진 비용보다 짧은 것은 **네 행 중 세 행**(64x128@1e-6은 알려진 85초로 완료) | **절차적 기준, 값이 오설정** | timeout은 "비교군이 끝나지 않음"으로만 해석 |
| 5 | reference 검사 한계(RHS 5e-10, JVP 5e-12) | `R2-N06/reference_worker.py:35`(assert). agent | 잘못된 reference 방지 | 6회 모두 적분 전 거부 → 모든 행이 "reference 없음" | JVP 한계는 상수 방향에서 두 격자 모두 행렬식의 도달 가능한 바닥(2.3e-10, 1.16e-9)보다 작다. 실제 상대 오차는 7.5e-11(64x128), 3.5e-10(96x192). RHS는 64x128에서 2.1e-10으로 **통과**하고 96x192에서 8.8e-10으로 실패한다(바닥 3.7e-10, 1.85e-9). 다른 JVP 방향은 1e-16~5e-13으로 문제 없다(E1). 기존 N06 진단(`REFERENCE_REFUSAL_DIAGNOSTICS.json`)의 판단은 타당하다 | **오설정** | 한계를 `eps·\|A\|\|v\|` 기준으로 정하거나 flux 형식을 쓴다. 이 감사의 독립 reference 2종은 1.7e-12 / 1.0e-12로 일치(E2) |
| 6 | accepted-step 비 ≤ 1.2 | 원조 G0, R2. agent | step 경제성 | matched 행이 없어 적용되지 않음 | step 수는 비용이 아니다(N06: RC2는 211개, candidate는 15개) | **범위별 조건** | 보고 항목으로만 |
| 7 | fallback ≤ 0.1 | 원조 G0, R2. agent | 인증 경로의 실질 적용률 | N03 B 100/256 = 0.39로 실패 | 구조적으로 적용 밖인 P10(70회, MissingModel)을 분모에 넣었다. affine 행만은 29/165 = 0.176으로 여전히 문턱 초과 | **범위별 조건** (인증 경로) | 구조별로 나눠 보고. 0.176은 실제 한계 |
| 8 | 깊이 median ≤ 8, P95 ≤ 6 | 원조 G0. agent | stage 병렬화 연구 레인 | N06 `g0.depth` "p95 target 6 not established" | 순차 sparse direct의 성능 원인이 아니다 | **최적화 목표** | 순차 solver의 릴리스 조건에서 제외 |
| 9 | 시간 차수 ≥ 4.8 | 원조 G0. agent | 차수 유지 | N06은 새 order ladder 없음 | 차수 주장에는 필요 | **범위별 조건** | 차수를 주장할 때만 |
| 10 | 공간 인접 차수 ≥ 1.9 (C1/C2/C7) | 수치는 `d4fe9c87` `research/production_loop_20261116/battery_v4/PREDECLARED.json`(11-25)의 "every p_k >= 1.9 in every case". 이 파일은 "every protocol choice the frozen row leaves open"이라고 적음. V03 DAG·R2 N05/N06이 사용. agent | continuum 공간 정확도 | RC2 이후 전역 HOLD의 근거로 인용. 최소값 C1 1.785, C2 1.489, C7 1.333은 이 감사에서 test를 다시 돌려 bit까지 같은 값으로 재현했다(E12b) | 21행 중 7행이 1.9 미만이고, 그중 5행은 가장 거친 인접 쌍에서만 미만이다(점근 이전). 나머지 2행은 가장 고운 쌍도 미만이다: GrayScott 3D 1.785(사다리 8·16·32로 짧음), 구면 Y20 1.896. 극 m=1 링의 1차 거동은 문서에 예상된 실제 오차 한계다 | **범위별 조건** (continuum 공간 정확도 주장) | semidiscrete 적분기의 유용성 판정에서 제외. continuum 2차 주장은 계속 금지 |
| 11 | explicit Jacobian 0 / Newton 0 | 원조 G0. 2026-11-11 **소유자 기록 OD-14**(`docs/agent/unified_local_agent_20261109/OWNER_DECISIONS_20261110.json:89-92`): "G0 targets (zero explicit J / Newton in fast lane) take priority; on problems fall back to the method's W-tolerance limit and state the fallback explicitly" | Jacobian-free 연구 레인의 정의 | R2 gate 목록에는 없음(R2 `DAG.json:307-317`). N06은 이 조건으로 후보를 판정하지 않았다 | sparse direct는 JVP로 Jacobian을 조립한다(N06 candidate의 `jacobian_builds` 10·15). OD-14가 우선순위를 둔 레인 밖이다 | **범위별 조건** (JF 레인) | sparse direct의 탈락 사유가 아니라 다른 레인의 결과로 적는다. 원조 질문에 대한 답으로 세지 않는다 |
| 12 | 70행 분모와 후보 1개 | `VALIDATION_LOCK.json:745-753`. agent | 사후 선별 방지 | 66행 NO_FROZEN_CANDIDATE, 4행만 후보 → "0/70" | 사전 고정은 타당. 후보가 정의되지 않은 행까지 "qualified 0/70"으로 읽으면 성능 판정이 아니다 | **절차적 기준** | 후보 범위 4행과 나머지 66행을 나눠 보고 |
| 13 | `release_scope_rule` | `VALIDATION_LOCK.json:753`: 후보·범위를 데이터 전에 고정, 70행 전부 보고, "Existing RC2 support may not regress; if no equivalent baseline exists, capability parity only and no speedup claim for that row." agent | 범위 선별과 회귀를 함께 통제 | N06은 첫 절(사후 선별 금지)만 적용. 회귀 금지 절은 시험되지 않음. capability 절은 "동등 baseline 없음"이 조건인데 RC2/P1가 같은 문제를 반환했으므로 성립하지 않는다 | 초안이 "쓰지 않은 예외"라고 비판한 것은 잘못이다. 다만 sparse를 성능이 아니라 기능 확장으로 평가하는 것은 잠금과 무관한 책임자의 선택이다 | **범위별 조건** | RC2 지원 범위의 회귀는 이 감사도 재지 않았다(미수행). 기능 확장 평가는 책임자 결정 |
| 14 | N06 종결 스크립트의 처분 | `R2-N06/closeout.py:11-17,25-27`. 첫 commit `ee28c074`(20:13:18), 파일 시각 20:12:50으로 측정(`RESULTS.json`) 뒤에 작성. 앞부분은 이미 관측된 결과(reference 거부 6, timed 0, 할당 > 0)를 `assert`하고, `status`·`reason`에 할당을 적으며 `qualification=False`를 쓴다. agent | 관측 결과의 기록 | 처분 사유가 할당으로 적힘. 실행기 `campaign.py`(`5caefed7` 19:57)에는 그런 규칙이 없고 사전등록된 것은 노드 계약 `R2-N06.md:9`의 "complete alloc zero"다 | 초안의 "판정이 측정보다 먼저 코드에 있었다"는 **틀렸다**. 스크립트는 사후이고 이미 나온 결과를 기록한다. 문제는 사전등록 조건이 할당 0을 요구한 것과 그 조건이 사유로 남은 것이다 | **오설정(사전등록 조건의 할당 항)** | 책임자의 정정에 따라 노드 계약의 "complete alloc zero"를 요건에서 빼고, 종결 사유는 unmatched·미완으로 적는다. 이 후보의 match 0/4는 그대로다 |
| 15 | "wall time은 diagnostic_only" | 로컬 `AGENTS.md` 41행은 `STATISTICAL_AUTHORITY_HOLD`(R2-STAT-01, R4-STAT-DEV-01)를 인용하며 **단일 프로세스** wall time에 적용한다. 보류 자체는 coverage 시험 두 개가 실패한 뒤 2026-09-30/10-01에 추적 파일로 남아 있다(`docs/REAUDIT_R3_CLOSURE_20261001.md:59-64`). agent | 단일 프로세스 시간의 우연 방지 | 일부 시간 판정이 HOLD/NOT_RUN으로 남음. 그러나 matched wall time gate는 계속 있었다(10-20 계획 G-B, 11-12 G0_SPEED, V15 wall ≤ 1.05x, U11, UC-P2, V03 N13-A5). N02·N03는 paired wall 하한으로 탈락 | 보류 자체는 근거가 있다. 초안이 10-17 이후 시간 지표가 사라졌다고 쓴 것은 과장이었다. 정확히는 **시간 gate가 자주 NOT_RUN/HOLD였고 R2 후반의 사유가 할당이었다.** R2 정책은 "Work counters do not substitute for wall time"(`MATHHARNESS_POLICY.md` 3항)이라고 다시 적는다 | **절차적 기준** (타당한 통계 규율, 적용 범위가 과대) | 반복·부하·구간을 강화하고 wall time·명령 수를 주 지표로 유지 |
| 16 | 기본 경로 불변 | UC `NEXT_PLAN.json` global_rules 첫 항: "No default route changes … opt-in … until an owner decision qualifies it." agent(이 계획의 SSOT 채택 여부는 OD-1로 열려 있음) | 기본값 안정성 | `lower+upper < n−1`인 선언 pattern의 기본은 banded LU(HEAD·RC2 같은 코드), 그렇지 않으면 전처리 없는 matrix-free. 구면에서 sparse direct보다 CPU 7.1~14.1배(부하 2.8~6.9) | 안정성 목적은 타당. 이득이 7~14배인 변경을 "기본 변경 금지"로 묶어 둔 것은 사용자에게 손해다. 다만 3D 격자에서는 matrix-free P2가 sparse direct보다 1.5~5.5배 빠르다는 프로젝트 기록(UC 보고서)이 있어 sparse가 항상 답은 아니다 | **절차적 기준** | 책임자 결정 사항으로 올림. 크기·차원·충전도로 고르는 규칙을 제안 |
| 17 | N05 선택 코드의 "no regress" | `reference_audit.py:122-125`: setup·drop 포함 요청 byte와 peak의 증가 0. 사전등록 `PROTOCOL.json:10`은 "no work/alloc regression **except setup explicitly accounted**". agent | 자원 회귀 방지 | six-color의 유일한 탈락 사유는 **peak 조항**(+0.43%/+0.39%). 요청 byte는 네 행 모두 감소(−27,962, −27,962, −114,234, −114,234). 중앙값 1.0233은 통과 | 이 격자의 factor당 할당은 148/691회로 두 팔이 같다(2866/6475는 64x128·96x192의 값). peak 증가는 호출자가 들고 있는 색 벡터로 설명된다(512·8−80 = 4,016, 2,048·8−592 = 15,792; 이 일치는 감사의 추론). N05는 setup/hot을 나눠 기록하지 않아 "setup explicitly accounted" 예외를 적용할 자료가 없었다는 해석도 가능하다 | **오설정 (규칙과 구현의 불일치), six 대 old의 부분 결정에 한정** | 판정을 다시 쓰지 않는다. 속도 [0.860, 1.077] (N05 저장값; 감사 재계산 [0.87, 1.08], 문제 단위 [0.995, 1.051], 격자 2개)로 채택 실익은 보이지 않는다. sparse-old는 P2-separable 대비 1.848 [1.793, 1.946]로 R2에서 유일하게 matched인 속도 결과다 |
| 18 | 폐쇄 규칙: "killed route는 재개하지 않음", "one productive repair", "no automatic new node" | R2 DAG 295-306, 321; N04·N05·N06 amendment; `ALGORITHM_CANDIDATE.json`("no N03 continuation"); 추적 `AGENTS.md`(`6e4d94d1`) "No automatic node additions, audit subgraphs, or new version cycles … Productive repairs stay inside the same node"이며 이 라우팅은 "requested by the user on 2026-11-30"이라고 적음. **agent 작성, 사용자가 요청한 라우팅** | 사후 선별·무한 반복 방지 | N06에서 reference 검사 결함을 확인하고도 "no substitute after results"로 대체 reference를 만들지 않음. N04 amendment는 stale-step 정책 변경을 금지 | 사후 선별 방지는 유효하고 사용자 요청 근거가 있다. 그러나 **측정 장치의 결함 수정**과 **후보 재탐색**을 구분하지 않는다. N04 문서 자체는 다른 방법군을 배제하지 않는다고 적었지만 DAG에는 새 구조 변형을 시작할 노드가 없다 | **절차적 기준** (측정 장치 수리 예외 필요) | 후보·목표를 바꾸지 않는 장치 수리는 1회 허용(책임자 합의 필요). N04의 정책 변경은 새 제안으로 |
| 19 | 개수 gate (factorization/accepted ≤ 0.4, step ≤ 1.05배) | `PRODUCTION_PLAN_20261020.md:281`(kill). 12-01 UC-C2(FAIL), UC-C3(PASS). agent | Jacobian·인수분해 절약 | UC-C3는 개수 gate를 통과했지만 wall은 7.8~14.3배 느렸다(UC `PREREGISTRATION.md` 정정 문단) | 개수는 비용을 대표하지 않는다. 같은 날 UC 계획이 "A gate states cost … a count alone never closes or promotes a node"(`NEXT_PLAN.json` global_rules 셋째 항)로 바로잡았다. 자체 교정의 좋은 예 | **오설정** (교정됨) | 비용 gate만 판정에 사용 |
| 20 | UC-P2 A3 (wall ≤ 0.7) | UC `PREREGISTRATION.md` "Gate (primary arm)". agent, 책임자가 opt-in 유지 결정 | 전처리 이득의 최소 크기 | 3D @1e-6 한 칸에서 0.862라 FAIL, K1·K2 미발동, 줄은 닫지 않음 | 14% 이득을 실패로 이름 붙였으나 결과는 opt-in 유지라 손해가 없었다 | **범위별 조건** | 이득 크기를 그대로 보고 |
| 21 | UC-W1 K1/K2, UC-W2 step 비 | UC `PREREGISTRATION.md`, `UC-W1/RESULT.json`, `UC-W2/RESULT.json`. agent·owner(W2는 emulation만이라는 결정) | 불리한 방법의 조기 종료 | W1은 wall 1.45~5.9배 불리로 종료(합당; 2D 기준 경로는 sparse, 3D는 P2; 2D m=160은 bracket을 달리 잡으면 1.15배까지 내려가며 문서에 공개돼 있다). W2는 step 비(4.17, 3.22) 하나로 종료 | W2는 개수만으로 종료해 같은 계획의 "a count alone never closes" 규칙과 어긋난다. 다만 step이 3~4배면 비용도 불리해 방향은 합당 | **절차적 기준** (W2는 규칙 불일치) | "W2가 비용으로 실패했다"고 쓰지 않는다(비용 미측정) |
| 22 | production HOLD / NO_SOLVER_RELEASE | V03-N14, R2. agent | 과대 주장 방지 | 장기 목표(G0+공간) 미달을 근거로 한 전역 HOLD | RC2에서는 책임자가 한정 범위를 명시적으로 수용했다(`RELEASE_NOTES.md` 첫 문단) | **범위별 조건** | 전역 주장에만 적용. 좁은 범위의 실험적 배포를 막지 않는다 |
| 23 | MathHarness 성공 정의의 "no allocation/work regressions" | `MATHHARNESS_POLICY.md` 2항. agent | 자원 회귀 방지 | 실제 Beta 실패 4건을 결정하지 않았다 | `MATHHARNESS_AUDIT.md` 3절 | **오설정**(할당 항) / **절차적 기준**(나머지) | 효과 크기·벡터 보상으로 |
| 24 | 공개 enum·출력 struct의 `#[non_exhaustive]` 약속 | `crates/vigilode/src/lib.rs` "Stability" 절. agent | 소스 호환 | RC2 대비 `MethodOutputGrid` 변형 3 → 4개(UC-P3 `c93e9b86`), 이 enum에는 속성이 없어 전수 match가 깨진다. `MethodParams`는 필드 2 → 8(UC-C4 `aabe9878`, R2 DAG 이전); 이 구조체는 입력(`Default`)이라 약속의 대상이 아니지만 구조체 리터럴은 깨진다. crate 버전은 둘 다 0.2.0. 배포 시 0.3.x로 올리는 계획 문구가 있다(`RESEARCH_PLAN_KO.md:2` "proposed scoped 0.3.x distribution, exact version decided at final node") | `non_exhaustive` 약속은 enum에 대해서만 깨졌다(`MethodOutputGrid`). facade 소스의 공개 enum 144개 중 92개에 속성이 없다(feature 전용 `dae_evolution`의 24개, 의도적 예외 `Atol` 포함) | **필수조건** (API 계약, 배포 전 처리) | 배포 때 버전을 올리고 변경 목록을 적거나 속성을 채운다 |
| 25 | 좁은 릴리스 요건 | `RESEARCH_PLAN_KO.md:5`: "a narrower successor release requires concrete positive matched performance, preserved existing support, scoped accuracy/work/complete allocation and documented exclusions, no generalized G0 claim." agent | 과대한 릴리스 방지 | 이 문장이 R2-N07(아래)과 결합하면 성능 match와 완전 할당을 요구해 범위 한정 릴리스도 막는다 | 정확도·제외 사항 문서화는 필수조건에 가깝다. "complete allocation"은 책임자 정정과 어긋나고, "concrete positive matched performance"는 성능 주장을 하지 않는 기능 릴리스에는 과하다 | **범위별 조건**(성능 주장에만)과 **오설정**(완전 할당 항) | 성능 주장이 없는 범위 한정 배포는 별도로 판단. 할당은 삭제 |
| 26 | N07 게시 조항 | `R2-N07.md`: "If N06 has no eligible economic candidate, do not publish a solver; preserve research snapshot and RC2. If eligible … Separate user authorization for final tag/release". 상태 `ready`(산출물 없음), N06 종결의 next_action은 이미 `NO_RELEASE`. agent | 무자격 후보의 게시 방지 | N06에 자격 후보가 없어 그대로면 NO_RELEASE | 실행 근거는 사라지지 않지만, "자격 없음"의 이유(비교군 설계·할당)가 이 감사에서 바뀌었으므로 조항을 그대로 실행하면 정정된 정책과 어긋난다 | **절차적 기준**(책임자 결정 필요) | 선택지: 그대로 실행해 NO_RELEASE로 닫기 / 문구 수정 / DAG 밖에서 범위 한정 승인 |
| 27 | RC2 지원 회귀 금지 | `VALIDATION_LOCK.json:753` "Existing RC2 support may not regress". agent | RC2 사용자 보호 | 시험되지 않음(전체 R2 vs RC2 지원 범위의 시간·메모리 비교 없음). 감사의 RC2 선언 pattern 실험은 sparse와의 비교이지 회귀 시험이 아님(RC2 banded는 HEAD banded보다 명령 수가 4.7~6.4% 적음, 원인 미확정) | 정당한 조건 | **필수조건** | R2를 배포한다면 RC2 지원 범위의 회귀 시험이 필요 |

## 2. 필수조건으로 남는 것

1. 달성 오차를 독립 reference로 보였거나(reference 불확실성이 목표의 1% 이하), 그렇지 않으면 "측정되지 않음"으로 표시한다.
2. 실패를 성공으로 보고하지 않는다(typed 상태, 부분 결과 구분). 이 감사의 실패 입력 probe는 이 조건을 만족했다. 예외가 하나 있다: **선언한 pattern이 실제 결합과 다르면 두 경로 모두 성공으로 끝날 수 있다.** 측정값은 선언 밖 결합에서 0.73~4.73 tolerance 단위, 스텝 1.1~52배이고 틀린 부호 JVP에서 0.74~5.89다(올바른 선언은 오차 0.001~0.025). 같은 전제(정확한 희소 구조·JVP)는 RC2에도 있다.
3. 같은 요청의 비용을 정직하게 센다(setup, 거절 시도, fallback 포함).
4. 재현 가능한 기록(binary identity, 입력, raw 출력). R2 기록은 이 점에서 강하다(E11 무결, E0b bitwise 재현).
5. 공개 API 계약과 RC2 지원 범위의 비회귀(표 24, 27행).

## 3. 정책이 결과를 왜곡한 자리 (요약)

1. **할당이 목적처럼 쓰인 사슬.** 작은 문제의 실측 동기(10-02) → 노드 조건(10-05, V15) → 로컬 전 노드 규칙(10-17) → R2 좁은 릴리스 요건·노드 계약(12-01). 이 사슬의 각 단계는 문서로 있으나 10-17과 R2 사이의 인과는 확인되지 않았다.
2. **N06의 "0/70"은 규칙의 구성 결과다.** 후보가 정의되지 않은 66행, nominal tolerance 한 점, 네 행 중 세 행에서 알려진 비용보다 짧은 cap, 도달 불가한 JVP 한계, 지원 경로를 쓰지 않은 비교군. 이 감사가 RC2 지원 경로로 같은 네 행을 재니 완료·같은 오차·sparse의 CPU 1/6.9~1/13.2가 나왔다.
3. **q(탐색 우선순위)의 기울기.** 시간과 할당 byte를 절반 섞어 한 단계(target/witness)를 1위로 올렸으나 이것이 N02를 고르게 했다는 근거는 없다(DAG가 N02를 먼저 두었다). 실행 경로는 q를 읽지 않는다.

## 4. 조항 하나를 뺀 반사실 (E6, 탐색적)

| 노드 | 동결 규칙에서 할당 조항만 삭제 | 결과 |
|---|---|---|
| N02 | native lower95 0.237 | 여전히 실패(UPHELD) |
| N03 B | lower95 0.941, fallback 0.39 | 여전히 실패(UPHELD) |
| N04 | 수학적 장애 | 무관 |
| N05 | matched 4/4, 중앙값 1.0233 | six-color 채택으로 바뀐다. 속도 이득은 없다 |
| N06 | matched 0/4 | 여전히 unmatched. 할당 조항이 없어도 "승격 후보 없음"이 유지된다 |

정리하면 **할당 조항을 빼도 되살아나는 성능 승격은 없다.** 되살아나는 것은 (i) N05의 six-color 선택(이득 없음), (ii) sparse direct의 "기능 확장으로서의 평가"(책임자 결정), (iii) N02·N03의 기반 기술로서의 유효성이다. 성능 쪽의 새 근거는 할당이 아니라 **비교군을 RC2 지원 경로로 바꾼 감사 실험**에서 나왔다(보고서 7.6절).

## 5. 고칠 문서 후보 (책임자 결정)

| 문서 | 줄 | 제안 |
|---|---|---|
| 로컬 `AGENTS.md`(git 밖) | 9, 41, 56-57 | 할당을 전 노드 필수에서 최적화 목표로, 시간 보류는 "단일 프로세스" 한정으로 |
| `docs/ssot/vigilode-r2-20261201/RESEARCH_PLAN_KO.md` | 5 | 좁은 릴리스 요건에서 complete allocation 삭제, "성능 주장"일 때만 matched performance |
| `R2-N02.md:9`, `R2-N06.md:9` | 9 | "required for promotion", "complete alloc zero" → 목표와 측정 항목 |
| `R2-N06/SUPPORT_SCOPE.json` | 5 | 기록이므로 고치지 말고 후속 기록에서 철회 사유를 적는다 |
| `R2-N07.md` | Scientific scope | 13절의 선택지 중 하나 |
| `MATHHARNESS_POLICY.md` | 2항 | 성공 정의에서 allocation 항 제거, 효과 크기 기록 |
| UC `NEXT_PLAN.json` global_rules | 1항 | 기본 경로 변경을 책임자 결정 대상으로 명시 |
