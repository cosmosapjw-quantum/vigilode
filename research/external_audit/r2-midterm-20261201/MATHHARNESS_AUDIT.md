# MathHarness 감사 (VigilODE R2)

대상은 **R2-N01~N06에서 쓰인 MathHarness 기록**이다. 정책 원문은 `docs/ssot/vigilode-r2-20261201/MATHHARNESS_POLICY.md`(2c29a118), 사용 코드는 보존된 MathHarness General 3.1.0(archive sha256 `937ddfd1…`, 154 파일)이다. 이 감사는 저장된 이벤트와 원자료를 읽어 다시 계산했고 가중치 파일(`POLICY_STATE.json`, `WEIGHT_EVENTS.jsonl`)은 수정하지 않았다. 다른 시기의 사용(VR, M2 계열)은 범위 밖이며 1절의 마지막 줄에만 적는다.

결과 파일: 기존 기록 재계산 [E7.json](evidence/e7/E7.json), 대안 보상 [E7B_alternative.json](evidence/e7/E7B_alternative.json), 제안 가중치 [E7C_proposed_weights.json](evidence/e7/E7C_proposed_weights.json), 노드 측정 재계산 [E6.json](evidence/e6/E6.json)과 문제 단위 구간 [E6B_cluster.json](evidence/e6/E6B_cluster.json), 이 감사의 정확 증명 [E8E_mathharness.json](evidence/e8/E8E_mathharness.json).

상태 표기: established = 파일을 직접 읽어 확인, derived = 계산, numerically checked = 실행 확인, unresolved = 확인 못 함.

## 1. 질문별 답

| 질문 | 답 | 근거 |
|---|---|---|
| 실제 수학적 알고리즘 내부 변형을 탐색했는가 | R2에서는 **부분적으로**. N03의 잎 10개(GMRES/직접해 × cutoff × correction)와 N04의 표 8개(g, β, κ)는 내부 변형이다. 다만 잎 집합은 사람이 코드에 적은 고정 목록이고 UCT는 그 목록을 훑었을 뿐이다 | `R2-N03/choose_proposals.py`, `R2-N04/construct_tables.py` |
| 조합·경로 선택에만 편중되었는가 | N01(다음 이음새 순위), N05(기존 backend 두 개), N06(유일한 후보)는 조합·선택이다. UCT 호출 32회 중 N03 12회, N04 8회 | 3절 표 |
| UCT가 실질적인 후보 탐색에 영향을 주었는가 | R2에서는 **아니다**. 실행된 후보를 바꾼 호출 0회 | 3절 |
| singleton·coverage를 성과처럼 과대평가했는가 | 기록에는 reward 1과 호출 수로 남지만 노드 문서가 "coverage only; no performance posterior update"라고 적어 posterior 오염은 없었다. "actual UCT call"이라는 이름이 탐색처럼 읽힌다 | `PROPOSALS.json`, `FIXED_SELECTION.json` |
| opportunity weight가 최적화 가능성을 반영하는가 | 정확히는 아니다. 시간 비중과 할당 byte 비중의 평균이다. 관측 벡터의 1위(target_witness_context 0.520)는 시간 순위 5위이고 완전히 없애도 이상 상한이 1.0246배다. 다만 그 q가 어떤 결정에 쓰였다는 기록은 없다 | 4절 1, E7·E7C |
| Beta 성공·실패 정의가 원래 목적과 맞는가 | 부분적으로. 성공은 같은 달성 오차 speedup 하한 1.15를 쓰지만 이진이라 효과 크기·범위·불확실성을 버린다. 할당·work 회귀 없음 조항은 목적에 비해 과하다 | 정책 2항, 4절 |
| 특정 구현의 실패를 방법군 전체로 전이했는가 | 장부는 그렇다. 팔 6개가 class이고 시행은 구현 하나다. N05의 색 변형 하나가 `MOL_structured` 전체를 Beta(1,2)로 만들었다(N05 보고서 자신은 "does not establish all structured MOL routes are inferior"라고 적었다) | 4절 2 |
| 할당 조항이 reward를 왜곡했는가 | Beta 실패 4건을 결정한 것은 0건이다. 왜곡은 탐색 우선순위(q)의 숫자에 있고 결정에 쓰이지는 않았다 | 2절, 4절 1 |
| 학습 기록·feasibility·censoring이 구분되었는가 | 그렇다(정책 규칙 준수). N04는 feasibility, N06은 CENSORED로 남겼고 수학적 탈락을 성능 실패로 넣지 않았다 | `WEIGHT_EVENTS.jsonl` |
| 다목적 평가가 더 적절한가 | 그렇다. 5절의 Pareto 재계산에서 N02·N05는 "비용 하나만 좋아짐", N03 B는 "이전 경로보다 우월(affine), native와는 trade-off"로 나뉜다 | E7B |
| R2 밖에서는 | VR3-E(2026-11-29)는 UCT·변이·교차 제안으로 서로 다른 계수 조합(genome) 256개를 평가하고 74개 칸의 MapElites를 채웠다(`docs/vigilode_vr3e_peer_modal_mutations_20261129/SEARCH.json`). M2 계열의 58개 스크립트는 `.pick(rng`를 호출한다. 즉 **도구가 무력했던 것이 아니라 R2에서 쓰임이 coverage로 줄었다** | git grep, SEARCH.json |

## 2. Beta 실패를 실제로 결정한 조건 (derived, E7)

성공 정의(정책 2항)는 "speedup lower 95% CI ≥ 1.15, 모든 match, semantic·allocation·work 회귀 없음"이다. 네 실패를 다시 계산하면 **allocation 조항이 결정한 실패는 0건**이다.

| 시행 | 비교(위/아래) | 재계산 lower 95 | 요구 | 결과 |
|---|---|---|---|---|
| N02 workspace 재사용 | native / 재사용 | 0.237 (N01의 이상 상한 1.0656은 이전 인증 경로 대비) | 1.15 | 실패 |
| N03 A | native / A | 0.832 | 1.15 | 실패 |
| N03 B | native / B | 0.941 | 1.15 | 실패 |
| N05 six-color | 기존(greedy) / six | 저장값 0.8599, 감사 재계산 0.869 | 1.15 | 실패 |

"allocation 조건 때문에 Beta가 왜곡되었다"는 가설은 이 네 건에는 성립하지 않는다. N01 상한 1.0656은 이전 인증 경로 대비 값이고 native 대비 이상 속도비는 약 0.40(= 0.376 × 1.0656)이라, N02는 native 기준 승격 문턱과는 애초에 만날 수 없었다.

## 3. UCT와 선택 (established)

최종 posterior: `owned_workspace`, `structured_current_target`, `cheap_screen_suffix`, `MOL_structured` = Beta(1,2), `low_depth_W_peer`, `spatial_stencil` = Beta(1,1). 이벤트 120개: NO_NEW_WEIGHT_EVIDENCE 112, OBSERVED 4, NEGATIVE 3, CENSORED 1.

| 노드 | UCT 호출(고유) | 실행 후보에 미친 효과 | 근거 |
|---|---|---|---|
| N01 | 9 (6) | 다음 이음새 순위 제시. 실행은 이미 끝난 프로파일 | `MATHHARNESS_WEIGHTS.json` coverage_search |
| N02 | 0 | 없음 | 파일에 UCT 산출물 없음 |
| N03 | 12 (8/10) | 없음. 후보 2개(A, B)는 스크립트가 고정 출력. 10잎 중 8잎은 사전 판정으로 배제 | `choose_proposals.py` |
| N04 | 8 (8) | 없음. 8개 표를 모두 순서대로 구성, native 실행 0 | `construct_tables.py` |
| N05 | 2 (2) | 없음. 두 메커니즘을 모두 실행 | `color_exact.py` |
| N06 | 1 (1) | 없음. `legal_choices: 1` | `FIXED_SELECTION.json` |

`.pick(`을 호출하는 저장된 R2 스크립트는 없다(`research/vigilode_r2`, `docs/ssot/vigilode-r2-20261201` 검색 0건). 정책은 "Selection uses posterior draws"라고 적지만 R2의 선택은 사전등록된 고정 조합이거나 유일한 후보였다. `POLICY_STATE.json`을 읽는 실행 경로는 N06 종결의 동일성 assert와 검증 스크립트뿐이고 Rust 실행 경로는 읽지 않는다.

## 4. 실제 문제점

1. **기회 가중치(q)가 할당 byte를 절반 섞는다.** N01 certified 그룹에서 target/witness/context의 시간 비중은 0.024인데 byte 비중이 0.987이어서 관측 벡터가 0.520(그룹 q는 0.1에서 시작해 0.310으로 저장)이 됐다. 시간만 보면 actual_enclosure 0.380, predictor_enclosure 0.355, numerical_kernel 0.149이고 완전히 없앨 때 이상 상한은 1.61, 1.55, 1.18배다. target의 이상 상한은 1.0246이다. **다만 이 q가 N02를 고르게 했다는 근거는 없다.** 노드 순서는 DAG에 고정돼 있었고, N03 뒤의 저장 q는 실제 병목으로 스스로 옮겨 갔다(actual 0.369, predictor 0.204, guard 0.148, target 0.068). 정확한 비판은 "q 정의가 최적화 가능성(제거했을 때의 이득)과 다르다"는 것이지 "q가 잘못된 노드를 골랐다"가 아니다.
2. **분류 단위(class)와 시행 단위(구현)가 다르다.** `MOL_structured` class는 six-color 변형 하나의 실패로 Beta(1,2)가 됐다. 같은 class의 sparse direct 경로는 이 감사의 낮은 부하 측정에서 같은 달성 오차로 banded 경로의 1/7.1~1/14.1 CPU, matrix-free `ColumnTested` 팔의 1/140 CPU다(단일 실행). posterior의 방향과 실측의 방향이 다르다.
3. **단일 이진 보상은 정보를 버린다.** N03 B는 이전 인증(N02) 경로보다 12행 중앙값 3.39배(affine 8행 4.17배 [3.38, 9.69], 비affine은 1.006 [0.988, 1.025]로 효과 없음) 빨랐고 exact residual·guard를 유지했지만 native 대비 하한 1.15를 못 넘어 "실패" 하나로 남는다. N03 A도 N02 경로보다 2.45배 빨랐다.
4. **coverage·singleton이 탐색처럼 기록된다.** 문구는 조심스럽지만 호출 수가 성과 목록에 실린다.
5. **지켜진 규율(긍정).** 수학적 탈락(N04)과 자원 검열(N06)을 성능 실패로 넣지 않았다. held-out 결과를 튜닝에 되먹이지 않았다. 이벤트를 evidence ID로 중복 제거했다.
6. **절차량.** 120칸 중 112칸이 변화 없음이다. N06의 20칸은 종결 스크립트가 정적 문구로 만든다(`closeout.py`, 측정 뒤 작성). 규율의 목적은 달성했지만 정보량은 거의 없다.
7. **도구 버전.** 정책이 고정한 3.1.0 문서는 형식 결과에 대해 주의 문구를 달고 있다. R2는 형식 증명에 MathHarness를 쓰지 않았고 이 감사의 증명은 3.2.2로 새로 했다.

## 5. 대안 보상의 오프라인 재계산 (E7B, 감사 제안)

| 구현 (비교 대상) | 측정 중앙값 [문제 단위 95%] | 약한 사전 뒤 사후 중앙값 [95%] | P(>1) | P(≥1.15) |
|---|---|---|---|---|
| N02 재사용 (이전 인증 경로) | 1.002 [0.996, 1.008] | 1.002 | 0.73 | 0.00 |
| N02 재사용 (native) | 0.376 [0.203, 0.756] | 0.51 | 0.01 | 0.00 |
| N03 B (native, 문제 6개) | 1.082 [0.721, 1.648] | 1.07 [0.73, 1.57] | 0.64 | 0.35 |
| N03 B (native, affine 문제 4개) | 1.208 [1.017, 1.706] | 1.19 [0.93, 1.53] | 0.92 | 0.61 |
| N03 B (N02 경로) | 3.391 [1.009, 7.015] | 1.85 [0.93, 3.69] | 0.96 | 0.91 |
| N05 six-color (greedy) | 1.023 [0.995, 1.051] | 1.02 | 0.95 | 0.00 |
| N05 sparse (P2-separable) | 1.848 [1.814, 1.904] | 1.85 | 1.00 | 1.00 |

사전(로그 속도비 ~ N(0, 0.5²))은 사후를 계산하기 전에 고정했으나 **입력 중앙값을 본 뒤**에 정했다. 문제 수가 2~6개라 사후는 넓고, 표는 **효과 크기를 보여 주려는 것이지 새 판정이 아니다.** affine 4문제의 P(≥1.15) = 0.61은 "성능 주장에는 부족하지만 실패로 지울 근거도 아님"을 뜻한다.

Pareto 관계(비용 벡터: 시간, 할당 횟수·byte, peak, JVP, fallback; 시간은 문제 단위 구간이 1을 포함하지 않을 때만 우열로 센다):

| 비교 | 관계 | 좋아진 것 | 나빠진 것 | 불확실 |
|---|---|---|---|---|
| N02 재사용 대 이전 인증 경로 | 지배 | warm 할당 9,320→0 | 없음 | 없음(시간 구간이 ±2% 안) |
| N03 B 대 N02 경로 | 지배 | 할당 0.87배, fallback 0.87배 | 없음 | 시간(구간이 1.009~7.0) |
| N03 B 대 native | trade-off | 할당 0.34배, byte 0.23배 | fallback 0.39 대 0 | 시간 |
| N05 six 대 greedy | 지배(경제 이득 없음) | JVP 0.75배 | 없음(peak +0.4%는 2% 이내) | 시간 |
| N05 sparse 대 P2-separable | trade-off | 시간 0.54배 | peak 2.9배, 요청 byte 9.7배, 할당 74배 | 없음 |

sparse direct와 P2-separable의 trade-off는 **할당 조항으로 정할 문제가 아니라 메모리 한도와 시간 중 무엇이 중요한지의 문제**다. 두 경로의 우열은 호스트에도 달려 있다(RELEASE 문서 6절).

## 6. 제안 가중치 (오프라인 계산, 원 가중치 파일은 그대로)

원자료(N01 certified 20칸의 시간 비중)로 계산한 **시간만의** q와 단계 제거 이상 상한이다. 할당 byte는 별도 벡터로 둔다.

| 단계 | 시간 비중(제안 q) | 이상 상한 | N01 관측 벡터 | N01 저장 q | N03 뒤 저장 q |
|---|---|---|---|---|---|
| actual_enclosure | 0.380 | 1.61 | 0.176 | 0.138 | 0.369 |
| predictor_enclosure | 0.355 | 1.55 | 0.166 | 0.133 | 0.204 |
| numerical_kernel | 0.149 | 1.18 | 0.079 | 0.090 | 0.111 |
| guard | 0.042 | 1.04 | 0.029 | 0.065 | 0.148 |
| target_witness_context | 0.024 | 1.02 | **0.520** | 0.310 | 0.068 |
| budget_recheck | 0.020 | 1.02 | 0.012 | 0.056 | 0.028 |
| budget_plan | 0.016 | 1.02 | 0.010 | 0.055 | 0.036 |
| receipt_cleanup | 0.012 | 1.01 | 0.008 | 0.054 | 0.027 |

제안 팔(`구현 × 적용 범위 × 오차 목표`)과 시행: N02 workspace 재사용 × 인증 경로 × 1e-4·1e-8, N03 B × 등록 affine P1..P8 × 등록 tolerance, N03 A × 같은 범위, N05 six × 구면 16x32·32x64 각 1회, sparse direct × UC-S1 64x128·96x192 작업-정밀도(감사 E4L, 자격 아님). 평가하지 않은 것: ρ = 1/2, 계열 동일 가중, fallback 경로의 별도 q.

## 7. 이 감사에서 실제로 쓴 MathHarness (R6 성격의 독립 검증)

| claim | 내용 | 원장 상태 |
|---|---|---|
| C09996136ab | g = 8/25에서 θ = 4/5의 stiff 한계가 −1보다 작다(R = −1.442) | PROVED_EXACT_CERTIFICATE |
| C9c6fd1ff9f, Cddad7c35d6-215a0e | g = 8/25에서 θ ∈ [43/50, 2]이면 \|R_θ(−∞)\| ≤ 1 | PROVED_EXACT_CERTIFICATE (둘째는 구간을 1, 3/2에서 나눈 세 조각의 결합; 한 번에는 OPEN) |
| C6c413f0237 | Cayley 전달 항등식(`resolvent_transport.rs` 머리말)의 스칼라 형태, p ≠ l, z + p ≠ 0, z,p > 0, l < 0 | PROVED_EXACT_CERTIFICATE |

정확 증명은 **4건(N04 관련 3건, Cayley 1건)**이다. 원장 `verify(strict=true)`는 ok(claim 10개: 이 감사 8개와 기존 시험 부등식 2개). 결과는 scalar 필요조건뿐이며 차수·비선형·nonnormal 안정성·비용을 말하지 않는다. 특히 z → −∞ 한계의 조건일 뿐이고, 허수축에서는 θ > 1.47896(정확 계산)에서 조건이 깨진다(보고서 4.3절).

physmath-research-loop는 R2(문헌: 검색 요약 4회, [기록](evidence/literature/SEARCH_RECORD.md), 본문 미정독), R3(전제 정합: N04 가정 점검), R6(독립 유도·반례), C9(소스 심사: 검토자 2명)에만 썼고 단계를 채우거나 새 DAG를 만들지 않았다.

## 8. 권고 (감사 제안, 정책 변경 아님)

1. 보상을 **효과 크기(로그 속도비와 구간)와 목표별 벡터**(달성 오차, 시간, peak 메모리, 지원 범위, fallback 비율)로 남기고, 승격은 문턱 하나가 아니라 Pareto 비지배 여부로 본다. 1.15 문턱은 "성능 우위 주장"에만 쓴다.
2. 할당은 벡터의 한 성분으로만 두고 탐색 우선순위(q)에서 뺀다. q는 시간(또는 명령 수) 비중과 이상 상한을 함께 적고, 상한이 문턱보다 낮으면 노드를 시작하지 않는다.
3. 팔을 `구현 × 적용 범위 × 오차 목표`로 정의하고 실패를 class로 전가하지 않는다. 적용 범위 밖 fallback은 분모에서 나눠 적는다.
4. censoring(비교군 timeout, reference 미확정)은 검열로 기록하고 성공·실패로 세지 않는다(현재 규율 유지).
5. UCT는 실행 예산이 걸린 선택에만 쓰고, 선택지가 하나이면 "탐색 없음"이라고 적는다.
6. 변화가 없는 상태 이벤트는 남기지 않는다.
