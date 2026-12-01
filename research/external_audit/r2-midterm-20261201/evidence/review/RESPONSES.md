# 주장 검토(Wave B)에 대한 처리

검토자 7명(주장 3묶음 × 관점 2개 = 6명, 누락 점검 1명). 결과 원문은 [WAVE_B.json](WAVE_B.json), 소스 검토(Wave A)는 [WAVE_A.json](WAVE_A.json). 여기 적은 것은 이 감사가 원본에서 다시 확인한 뒤의 처리다. "수용"은 문서를 고쳤다는 뜻이다.

## 1. 틀린 문장(내 초안의 오류)

| 지적 | 확인 | 처리 |
|---|---|---|
| `closeout.py`가 "판정을 미리 고정했다" | 틀림. 스크립트 시각 20:12:50은 `RESULTS.json`·`INDEPENDENT_AUDIT.json`(20:08:28) 뒤, 첫 commit `ee28c074` 20:13:18. 시작부는 이미 관측된 결과(reference 거부 6, timed 0, 할당 > 0)를 assert한다. 실행기 `campaign.py`(5caefed7 19:57)에는 그런 규칙이 없다 | 수용. "사후 종결 스크립트가 관측된 결과를 assert하고 할당을 사유로 적는다"로 바꿈. 사전등록된 규칙은 `R2-N06.md:9` "complete alloc zero" |
| wall time을 `diagnostic_only`로 만든 것은 10-17 | 부분 오류. 통계 권한 보류(`STATISTICAL_AUTHORITY_HOLD`)는 시간 구간 coverage 시험이 실패한 09-30/10-01에 이미 추적 파일(`docs/REAUDIT_R3_CLOSURE_20261001.md:59-64`)에 있다. 10-17 규칙은 그 이름을 인용한다 | 수용 |
| zero allocation의 첫 gate가 10-17 | 오류. 10-05 SPD02 gate 6항("Zero allocations per step"), 10-04 allocator 조사(G2 FAIL, 사유는 별개)가 앞선다. 10-17 파일은 보편화한 것. 추적되는 다른 `AGENTS.md`(11-30)에는 할당 규칙이 없고 R2가 이 파일로 안내한다. 10-17 → R2 연결은 문서로 확인되지 않는다 | 수용, conjectural로 표시 |
| `R2-N02` 탈락 사유에 할당 | 오류. N02는 warm 할당 20칸 PASS_SCOPED이고 속도로 탈락했다 | 수용 |
| 원조 질문을 줄여 인용(“계산경제가 목적”) | 해석이었다. 원문은 저깊이·JF를 함께 요구한다. OD-14(11-11)는 "G0 targets (zero explicit J/Newton in fast lane) take priority"라는 owner 기록이고 GATE 11행에 빠져 있었다 | 수용 |
| [0.8, 1.25]이 잠금에서 이미 충돌 | 부정확. 잠금은 팔당 tolerance 7개를 허용한다. 충돌은 N06 `PROTOCOL.json`(46a1e69a 19:53)의 단일 nominal tolerance에서 나온다. 자료는 `ce1993d4` 13:03에 이미 commit됐다 | 수용 |
| capability 경로를 "쓰지 않은 예외"라고 비판 | 조건("if no equivalent baseline exists")이 성립하지 않는다 | 수용, 원인 목록에서 제거 |
| 오차비 1,390·20,219배는 과도하게 정확 | 기준해가 rtol 1e-10 자기참조라 비교군 오차보다 부정확. 독립 reference로 확인한 값은 1,163배뿐 | 수용, "10³~10⁴ 규모" |
| N04 "4개 표"에 8/25가 들어감 | 8/25는 N04 표가 아님(3개는 표) | 수용 |
| N03 "저장된 행렬로 구조 class를 미리 정의" | 틀림. P9·P10도 저장된 행렬은 upper-bidiagonal이다. 근거는 N03 `PROTOCOL.json`이 등록한 P1..P8 | 수용 |
| N01 상한 1.0656 대 1.15 비교 | 기준이 다르다. 1.0656은 이전 인증 경로 대비이고 native 대비로는 약 0.40(0.376 × 1.0656) | 수용 |
| q 왜곡이 N02를 골랐다 | 근거 없음. 순서는 DAG에 고정. N02·N03 뒤 q는 스스로 실제 병목으로 옮겨갔다(0.369, 0.204, 0.068) | 수용, 미확정으로 |
| D1 "선언된 pattern의 기본은 banded" | 범위 오류. `lower+upper < n−1`일 때만. 주기 상자처럼 아니면 전처리 없는 matrix-free | 수용 |
| D2 "기본 경로" | 실행한 팔은 opt-in `ColumnTested`. 기본(`Shipped`)을 새로 재니 같은 현상(94초, 205 수락/198 거절)이었다 | 수용, 새로 측정(MF_DEFAULT.jsonl) |
| D3 0.7~5.9 혼합 | 선언 밖 결합 0.73~4.73, 틀린 부호 JVP 0.74~5.89. 1 미만은 tolerance 안 | 수용 |
| D5 R2가 깨뜨림 | 원인 commit은 UC-C4 `aabe9878`, UC-P3 `c93e9b86`(R2 DAG 이전). `MethodParams`는 입력 구조체이고 약속은 enum에 대해서만 깨졌다. 배포 전 버전을 올리는 계획(0.3.x)이 있었다 | 수용 |
| D1·D2는 "실제 결함" | 사전등록 정의(오답·panic·hang·문서와 다른 동작)가 아님 | 수용, "성능·기본값" 항목으로 분리 |
| "44.5%가 어느 진입점에서도 미도달"·"상한" | 목록은 solve 계열뿐이고 상한도 아님. 미컴파일 feature, facade 공개 모듈, 선언 파일이 섞였다 | 수용, 분할해서 다시 계산(REACHABILITY_SPLIT.json) |
| mid-adversarial "0.0163"의 방향과 같은 오차 여부 | external/P1 비이고(P1이 61배 느림), P1이 훨씬 정확해 같은 오차 비교가 아님 | 수용 |
| 1차 할당·비율을 문서에 안 적음(12항 위반) | 사실 | 수용 |

## 2. 보완

N07 계약·상태, 좁은 릴리스 요건, RC2 회귀 금지 조항, OD-14, N06 4행 표, N01, 문서 수정 목록, 근거 줄 번호, 문헌 기록, 규칙 적용 일관성(K1·K4·K9), 미검사 gate·검사하지 않은 facade API 공개, 저장 기록, 제안 가중치 표, 우선순위별 중단 기준. 모두 반영했다(문서 참조).

## 3. 이 감사에서 거절했거나 다르게 처리한 것

- "V16·VR3A~E의 무불가 결론을 대조하라": 시간 안에서는 하지 않았다. 미검사로 공개한다(보고서 14절).
- "모든 공개 API를 링크 probe에 넣어라": 하지 않았다. solve 계열과 feature까지로 제한하고 그렇게 적는다.
- "CVODE 범위를 2배 기준으로 강화": 비교는 맥락 값으로만 두고 64x128 일부는 1.4~2.7배 범위로 표시한다.

## 4. 검토 뒤 마무리하면서 스스로 찾아 고친 것

| 항목 | 고친 내용 |
|---|---|
| 미도달 비율의 반올림 | 66,456/218,264 = 30.448%. 문서의 30.5%를 30.4%로 |
| RC2 banded 대 HEAD banded 명령 수 | "5~7%"를 4.7~6.4%로(네 행 비 0.936~0.953) |
| malloc 비중의 출처 commit | 10-02 profile은 `88b07a285`(`stiff_rodas5p_profile_20261002`). `7d25d19e5`는 lean driver commit. 값(37%·52%·4.7%)은 `POSTHOC.json`에서 다시 확인 |
| D7과 K4 | 진입점 문서(`unified/mod.rs:153-156`)가 거절을 이미 적고 있어 "문서와 다른 동작"이 아니라 "모듈 머리말과 진입점 문서의 불일치"로 낮춤. K4의 글자대로 판정은 CONDITIONAL |
| K10 조건 4 | 같은 입력의 RC2 경로와 counter까지 같으므로 조건 4는 충족. 글자대로는 CONDITIONAL, 실질 권고는 EXPERIMENTAL_ONLY(강성 격자) |
| 허수축 임계값 | 검토자의 계산(1.479)을 정확 계산으로 다시 해 근 1.47896을 `E8_N04.json`에 남김(θ = 1.47 성립, 1.48 위반) |
| E7C | 표를 만든 스크립트가 없어 `e7c_proposed_weights.py`로 재현 가능하게 함(출력 동일) |
| E3 재현 | 저장 reference만으로 돌아가도록 `export_refs.py`가 Radau 상태도 쓴다 |
| RC2→R2 src 증가 2,153줄 | `LOC.json`에 범주(facade + sparse_lu + sparse_direct)를 추가해 근거로 남김 |
| 배수 표기 | banded/sparse는 7.1~14.1이므로 "7~13배"를 "7~14배"로 통일 |
