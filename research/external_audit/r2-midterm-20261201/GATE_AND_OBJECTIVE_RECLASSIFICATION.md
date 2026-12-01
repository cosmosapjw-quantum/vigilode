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
| 2026-11-16 | `docs/agent/production_solver_program_20261112/OWNER_DECISIONS_20261116.json` OD-L1-4 | "G0 유지 + 릴리스 게이트 신설" | owner 기록 |
| 2026-11-29 | VR0 `b237cba8` REPORT_KO.md:7 | 원조 조건을 "unchanged"로 다시 적음. Jacobian 0·Newton 0은 숫자 gate가 아니라 범위 문장으로 이동 | agent |
| 2026-11-30 | V03 DAG `6e4d94d1` `g0_targets` | `spatial_adjacent_order_min 1.9` 추가, Jacobian·Newton 항목 없음 | agent(계획에 사용자 요청 기록이 있으나 이 문구의 지시 원문은 확인 불가) |
| 2026-12-01 | R2 `DAG.json:307-317` (2c29a118) | V03 목록을 그대로 사용 | agent |

"Original G0 유지"라는 말은 **조건 목록이 같다는 뜻으로 읽으면 틀리다.** 공간 차수가 추가됐고, 속도 조건은 median에서 "lower 95% bound"로 강해졌고, Jacobian·Newton 조건은 빠졌다.

## 1. 재분류 표

| # | Gate | 출처와 주체 | 도입 목적 | 실제 사용과 효과 | 검토 | 분류 | 수정 해석과 예상 영향 |
|---|---|---|---|---|---|---|---|
| 1 | Zero heap allocation | git 밖 `AGENTS.md`(2026-10-17, sha256은 `SOURCE_IDENTITY.json`): VG-1 "전 노드 공통 필수", "승격 하드 게이트는 결정론적 WorkCounters와 `hot_loop_allocations == 0`"(41, 56행). 이 파일은 Orchestrator를 "Gemini 4 Argon"으로 적음(74행). 이후 `PRODUCTION_PLAN_20261020.md:19,102`, V03-N11 N11-A3, R2 `RESEARCH_PLAN_KO.md:5` "separate target", `R2-N02.md:9` "required for promotion", `R2-N06.md:9` "complete alloc zero", `SUPPORT_SCOPE.json:5` "MANDATORY_WARM_ALLOCATION". RC2 계약·검토 문서에는 `alloc`이라는 낱말이 없음. agent(책임자의 요청 기록은 찾지 못함) | 작은 문제의 실측: 2026-10-02 profile(`7d25d19e5`)에서 순차 경로의 malloc/free가 명령 수의 37%(HIRES)와 52%(van der Pol), Brusselator는 4.7% | N02 승격 조건, N05 동률 판정, N06의 유일하게 "확인된 release blocker" | 처음 근거는 n ≤ 8에서만 컸다. 큰 문제의 sparse direct에서는 작다: 전체 호출 CPU 1.6~5.5%(낮은 부하, E5L), 명령 수 약 1%(E5), peak 17.9/50.2 MB(4 GiB cap의 0.4%/1.2%). 작은 문제의 조건을 전 노드로 일반화한 것이 문제다 | **최적화 목표** (메모리 한도·실시간 계약이 있을 때만 범위별 조건) | blocker에서 제외. N06의 unmatched는 그대로(4절). `sparse_lu.rs:38`의 "모든 할당은 new에서"는 사실이 아니므로 문서를 고쳐야 함 |
| 2 | 속도 lower 95% ≥ 1.15 | 원조 G0는 **median** ≥ 1.15. V03-N13-A5, R2 DAG가 lower 95%로 바꿈. agent | 우연한 우위 주장 방지 | N02·N03 탈락 사유. N02는 N01이 이미 계산한 이상 상한 1.0656 때문에 통과가 불가능했음 | 성능 우위 주장에는 합당. 구조 연구·기능 확장·기반 기술의 폐기 사유로는 과함. N03의 구간은 문제 6개에서 나왔고, 문제 단위로 다시 묶으면 [0.72, 1.65]로 더 넓다(E6b) | **범위별 조건** (성능 우위 주장에만) | 다른 목적의 결과는 효과 크기와 구간으로 보고 |
| 3 | 오차비 [0.8, 1.25]와 nominal tolerance 하나 | V03 `VALIDATION_PROTOCOL.md` 5절, N13-A2, N06 `PROTOCOL.json`(`calibration`, `metric`). agent | "같은 오차" 비교를 위해 | N06 4행 모두 unmatched | N06 비교군(RC2, P1)이 같은 tolerance에서 candidate보다 1,390배(1e-6)와 20,219배(1e-4) 정확하다는 사실은 잠금 28분 전 commit(`8379cf25` 16:07, 잠금 `2c29a118` 16:35)의 `UC_S1_64x128.jsonl`에 이미 있었다. 따라서 만족이 처음부터 불가능했다. 오차가 일치하는 것으로 이미 기록된 p2-separable(비율 1.0000)은 비교군에 넣지 않았다 | **오설정** (형식은 절차적 기준, 비교 설계가 잘못) | 작업-정밀도 곡선에서 달성 오차가 겹치는 구간끼리 비교. N06은 unmatched로 남는다 |
| 4 | 비교군 run cap 120초 | `VALIDATION_LOCK.json:760`. agent | 유한한 실험 | RC2/P1 64x128@1e-4는 시간 초과, 96x192 4건은 SIGKILL(-9). `prepare_build.py:56`·`campaign.py:30`의 `RLIMIT_CPU` soft=hard=120초와 부합(E0 재현) | UC-S1은 잠금 전에 64x128@1e-4 matrix-free를 168초, 96x192를 1,434~2,206초(클라우드)로 기록했다. 값이 알려진 비용보다 짧다 | **절차적 기준, 값이 오설정** | timeout은 "비교군이 끝나지 않음"으로만 해석 |
| 5 | reference 검사 한계(RHS 5e-10, JVP 5e-12) | `R2-N06/reference_worker.py:35`(assert). agent | 잘못된 reference 방지 | 6회 모두 적분 전 거부 → 모든 행이 "reference 없음" | JVP 한계는 상수 방향에서 두 격자 모두 행렬식의 도달 가능한 바닥(2.3e-10, 1.16e-9)보다 작다. 실제 상대 오차는 7.5e-11(64x128), 3.5e-10(96x192). RHS는 64x128에서 2.1e-10으로 통과하고 96x192에서 8.8e-10으로 실패한다(바닥 3.7e-10, 1.85e-9). 다른 JVP 방향은 1e-16~5e-13으로 문제 없다(E1). 기존 N06 진단(`REFERENCE_REFUSAL_DIAGNOSTICS.json`)의 판단은 타당하다 | **오설정** | 한계를 `eps·\|A\|\|v\|` 기준으로 정하거나 flux 형식을 쓴다. 이 감사의 독립 reference 2종은 1.7e-12 / 1.0e-12로 일치(E2) |
| 6 | accepted-step 비 ≤ 1.2 | 원조 G0, R2. agent | step 경제성 | matched 행이 없어 적용되지 않음 | step 수는 비용이 아니다(N06: RC2는 211개, candidate는 15개) | **범위별 조건** | 보고 항목으로만 |
| 7 | fallback ≤ 0.1 | 원조 G0, R2. agent | 인증 경로의 실질 적용률 | N03 B 100/256 = 0.39로 실패 | 구조적으로 적용 밖인 P10(70회, MissingModel)을 분모에 넣었다. affine 행만은 29/165 = 0.176으로 여전히 문턱 초과 | **범위별 조건** (인증 경로) | 구조별로 나눠 보고. 0.176은 실제 한계 |
| 8 | 깊이 median ≤ 8, P95 ≤ 6 | 원조 G0. agent | stage 병렬화 연구 레인 | N06 `g0.depth` "p95 target 6 not established" | 순차 sparse direct의 성능 원인이 아니다 | **최적화 목표** | 순차 solver의 릴리스 조건에서 제외 |
| 9 | 시간 차수 ≥ 4.8 | 원조 G0. agent | 차수 유지 | N06은 새 order ladder 없음 | 차수 주장에는 필요 | **범위별 조건** | 차수를 주장할 때만 |
| 10 | 공간 인접 차수 ≥ 1.9 (C1/C2/C7) | 수치는 `d4fe9c87` `research/production_loop_20261116/battery_v4/PREDECLARED.json`(11-25)의 "every p_k >= 1.9 in every case". 이 파일은 "every protocol choice the frozen row leaves open"이라고 적음. V03 DAG·R2 N05/N06이 사용. agent | continuum 공간 정확도 | RC2 이후 전역 HOLD의 근거로 인용. 최소값 C1 1.785, C2 1.489, C7 1.333은 이 감사에서 test를 다시 돌려 bit까지 같은 값으로 재현했다(E12b) | 21행 중 7행이 1.9 미만이고, 그중 5행은 가장 거친 인접 쌍에서만 미만이다(점근 이전). 나머지 2행은 가장 고운 쌍도 미만이다: GrayScott 3D 1.785(사다리 8·16·32로 짧음), 구면 Y20 1.896. 극 m=1 링의 1차 거동은 문서에 예상된 실제 오차 한계다 | **범위별 조건** (continuum 공간 정확도 주장) | semidiscrete 적분기의 유용성 판정에서 제외. continuum 2차 주장은 계속 금지 |
| 11 | explicit Jacobian 0 / Newton 0 | 원조 G0. agent | Jacobian-free 연구 레인의 정의 | R2 gate 목록에는 없음 | sparse direct(JVP로 조립)는 이 레인의 취지와 다르다 | **범위별 조건** (JF 레인) | sparse direct의 탈락 사유가 아니라 다른 레인 |
| 12 | 70행 분모와 후보 1개 | `VALIDATION_LOCK.json:745-753`. agent | 사후 선별 방지 | 66행 NO_FROZEN_CANDIDATE, 4행만 후보 → "0/70" | 사전 고정은 타당. 후보가 정의되지 않은 행까지 "qualified 0/70"으로 읽으면 성능 판정이 아니다 | **절차적 기준** | 후보 범위 4행과 나머지 66행을 나눠 보고 |
| 13 | `release_scope_rule`의 capability parity 경로 | `VALIDATION_LOCK.json:753` "if no equivalent baseline exists, capability parity only and no speedup claim". agent | 비교군이 없을 때의 예외 | N06은 이 경로를 쓰지 않음 | 잠금에 있던 합리적 예외 | **범위별 조건 (미사용)** | sparse 경로는 속도 주장 없이 기능 확장으로 평가 가능 |
| 14 | N06 종결의 `qualification=False` 고정 | `R2-N06/closeout.py:14,25-27`: matched·timed가 모두 완료돼도 `status='NOT_QUALIFIED_ALLOCATION'`, `reason='warm numeric factor has positive allocation; full scope never promoted'`, `qualification=False`. 앞줄은 할당 > 0을 `assert`. agent | 종결 자동화 | 할당이 있는 한 어떤 행도 자격을 얻을 수 없는 코드. 실제 실행에서는 matched가 0이라 이 분기에 닿지 않았다 | 책임자의 정정과 정면으로 어긋난다. 판정이 측정보다 먼저 코드에 있었다 | **오설정** | 종결 코드에서 할당을 판정 사유로 쓰지 않는다. N06 결과(unmatched)는 이 코드와 무관하게 유지 |
| 15 | "wall time은 diagnostic_only" | 로컬 `AGENTS.md` 41행. 같은 문구의 git 안 보고서들(예: `production_solver_qualification_20261107_v3/FINAL_REPORT_KO.md:30`). agent | 단일 프로세스 시간의 우연 방지 | 승격 근거를 wall time에서 카운터·할당으로 옮김 | 원래 질문의 직접 측정값을 부차로 만들었다. R2 정책은 "Work counters do not substitute for wall time"(`MATHHARNESS_POLICY.md` 3항)이라고 다시 적음 | **오설정** | 설계(반복·부하·구간)를 강화하되 wall time·명령 수를 주 지표로 복귀 |
| 16 | 기본 경로 불변 | UC `NEXT_PLAN.json` global_rules 첫 항: "No default route changes … opt-in … until an owner decision qualifies it." agent(이 계획의 SSOT 채택 여부는 OD-1로 열려 있음) | 기본값 안정성 | sparse direct가 opt-in으로 남아, 선언된 sparse pattern의 기본은 banded LU다. 같은 오차에서 CPU 7.1~8.3배(64x128), 12.9~14.1배(96x192)(E4L, 낮은 부하) | 안정성 목적은 타당. 다만 이득이 7~14배인 변경을 "기본 변경 금지"로 묶어 둔 것은 사용자에게 손해 | **절차적 기준** | 책임자 결정 사항으로 올림. 크기·구조로 고르는 규칙을 제안(후속 1번) |
| 17 | N05 선택 코드의 "no regress" | `reference_audit.py:122-125`: setup·drop 포함 요청 byte와 peak의 증가 0. 사전등록 `PROTOCOL.json:10`은 "no work/alloc regression **except setup explicitly accounted**". agent | 자원 회귀 방지 | six-color의 유일한 탈락 사유(중앙값 1.0233은 통과) | 실측: factor당 hot 할당은 두 팔이 같다(2866/6475회, E5c). 차이는 setup의 호출자 소유 색 벡터(peak +0.43%/+0.39%) | **오설정 (규칙과 구현의 불일치)** | 판정을 다시 쓰지 않는다. 속도 구간 [0.87, 1.08](문제 단위 [0.995, 1.051])이라 채택 실익도 없다 |
| 18 | 폐쇄 규칙: "killed route는 재개하지 않음", "one productive repair", "no automatic new node" | R2 DAG 295-306, 321; N04·N05·N06 amendment; `ALGORITHM_CANDIDATE.json`("no N03 continuation"). agent | 사후 선별·무한 반복 방지 | N06에서 reference 검사 결함을 확인하고도 "no substitute after results"로 대체 reference를 만들지 않음. N04 amendment는 stale-step 정책 변경을 금지 | 사후 선별 방지는 유효. 그러나 **측정 장치의 결함 수정**과 **후보 재탐색**을 구분하지 않는다. N04 문서 자체는 다른 방법군을 배제하지 않는다고 적었지만, DAG에는 새 구조 변형을 시작할 노드가 없다 | **절차적 기준** (측정 장치 수리 예외 필요) | 후보·목표를 바꾸지 않는 장치 수리는 1회 허용. N04의 정책 변경은 새 제안으로 |
| 19 | 개수 gate (factorization/accepted ≤ 0.4, step ≤ 1.05배) | `PRODUCTION_PLAN_20261020.md:281`(kill). 12-01 UC-C2(FAIL), UC-C3(PASS). agent | Jacobian·인수분해 절약 | UC-C3는 개수 gate를 통과했지만 wall은 7.8~14.3배 느렸다(UC `PREREGISTRATION.md` 정정 문단) | 개수는 비용을 대표하지 않는다. 같은 날 UC 계획이 "A gate states cost … a count alone never closes or promotes a node"(`NEXT_PLAN.json` global_rules 셋째 항)로 바로잡았다. 자체 교정의 좋은 예 | **오설정** (교정됨) | 비용 gate만 판정에 사용 |
| 20 | UC-P2 A3 (wall ≤ 0.7) | UC `PREREGISTRATION.md` "Gate (primary arm)". agent, 책임자가 opt-in 유지 결정 | 전처리 이득의 최소 크기 | 3D @1e-6 한 칸에서 0.862라 FAIL, K1·K2 미발동, 줄은 닫지 않음 | 14% 이득을 실패로 이름 붙였으나 결과는 opt-in 유지라 손해가 없었다 | **범위별 조건** | 이득 크기를 그대로 보고 |
| 21 | UC-W1 K1/K2, UC-W2 step 비 | UC `PREREGISTRATION.md`, `UC-W1/RESULT.json`, `UC-W2/RESULT.json`. agent·owner(W2는 emulation만이라는 결정) | 불리한 방법의 조기 종료 | W1은 wall 1.45~5.9배 불리로 종료(합당; 2D m=160은 bracket을 달리 잡으면 1.15배까지 내려가며 문서에 공개돼 있다). W2는 step 비(4.17, 3.22) 하나로 종료 | W2는 개수만으로 종료해 같은 계획의 "a count alone never closes" 규칙과 어긋난다. 다만 step이 3~4배면 비용도 불리해 방향은 합당 | **절차적 기준** (W2는 규칙 불일치) | "W2가 비용으로 실패했다"고 쓰지 않는다(비용 미측정) |
| 22 | production HOLD / NO_SOLVER_RELEASE | V03-N14, R2. agent | 과대 주장 방지 | 장기 목표(G0+공간) 미달을 근거로 한 전역 HOLD | RC2에서는 책임자가 한정 범위를 명시적으로 수용했다(`RELEASE_NOTES.md` 첫 문단) | **범위별 조건** | 전역 주장에만 적용. 좁은 범위의 실험적 배포를 막지 않는다 |
| 23 | MathHarness 성공 정의의 "no allocation/work regressions" | `MATHHARNESS_POLICY.md` 2항. agent | 자원 회귀 방지 | 실제 Beta 실패 4건을 결정하지 않았다 | `MATHHARNESS_AUDIT.md` 3절 | **오설정**(할당 항) / **절차적 기준**(나머지) | 효과 크기·벡터 보상으로 |
| 24 | 공개 enum·출력 struct의 `#[non_exhaustive]` 약속 | `crates/vigilode/src/lib.rs` "Stability" 절. agent | 소스 호환 | R2에서 `MethodOutputGrid`에 변형이 추가됨(RC2 3개 → 4개). 이 enum에는 `#[non_exhaustive]`가 없다. `MethodParams`(non_exhaustive 아님)는 필드 2개 → 8개. crate 버전은 둘 다 0.2.0 | 약속과 다르다. facade 소스의 공개 enum 144개 중 92개에 이 속성이 없다(feature 전용 모듈과 의도적 예외 `Atol` 포함) | **필수조건** (API 계약) | 다음 배포에서 버전을 올리고 변경 목록을 적거나 속성을 채운다 |

## 2. 필수조건으로 남는 것

1. 달성 오차를 독립 reference로 보였거나(reference 불확실성이 목표의 1% 이하), 그렇지 않으면 "측정되지 않음"으로 표시한다.
2. 실패를 성공으로 보고하지 않는다(typed 상태, 부분 결과 구분). 이 감사의 실패 입력 probe는 이 조건을 만족했다. 예외가 하나 있다: 선언한 pattern이 실제 결합과 다르면 두 경로 모두 성공으로 끝나고 오차는 0.7~4.7 tolerance 단위, 스텝은 1.1~52배가 되었다(올바른 선언은 오차 0.001~0.025). 선언 오류이므로 RC2에도 같은 한계가 있다.
3. 같은 요청의 비용을 정직하게 센다(setup, 거절 시도, fallback 포함).
4. 재현 가능한 기록(binary identity, 입력, raw 출력). R2 기록은 이 점에서 강하다(E11 무결, E0b bitwise 재현).
5. 공개 API 계약(문서에 적은 동작과 같은 동작, 소스 호환 규칙).

## 3. 정책이 결과를 왜곡한 세 자리

1. 10월 17일 이후 "할당·카운터 = 하드 게이트, wall time = diagnostic_only"가 되어, 원래 질문("같은 오차에서 빠른가")의 직접 측정이 R2 후반까지 판정 지표가 아니었다.
2. N06의 "0/70"은 **규칙의 구성 결과**다: 후보가 정의되지 않은 66행, 알려진 비용보다 짧은 cap, 만족 불가능한 reference 한계, 이미 알려진 오차비와 충돌하는 양측 조건, 쓰이지 않은 capability 경로, `qualification=False` 고정 코드.
3. N02는 N01의 이상 상한 1.0656을 알고도 1.15 문턱을 걸었다. 기회 가중치가 할당 byte를 절반 섞어 N02를 먼저 고르게 했다.

## 4. 조항 하나를 뺀 반사실 (E6, 탐색적)

| 노드 | 동결 규칙에서 할당 조항만 삭제 | 결과 |
|---|---|---|
| N02 | native lower95 0.237 | 여전히 실패(UPHELD) |
| N03 B | lower95 0.941, fallback 0.39 | 여전히 실패(UPHELD) |
| N04 | 수학적 장애 | 무관 |
| N05 | matched 4/4, 중앙값 1.0233 | six-color 채택으로 바뀐다. 속도 이득은 없다 |
| N06 | matched 0/4 | 여전히 unmatched. 할당 조항이 없어도 "승격 후보 없음"이 유지된다 |

정리하면 **할당 조항을 빼도 되살아나는 성능 승격은 없다.** 되살아나는 것은 (i) N05의 six-color 선택(이득 없음), (ii) sparse direct의 "기능 확장으로서의 평가"(capability 경로), (iii) N02·N03의 기반 기술로서의 유효성이다.
