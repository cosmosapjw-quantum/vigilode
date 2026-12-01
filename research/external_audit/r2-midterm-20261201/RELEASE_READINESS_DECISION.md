# 릴리스 준비 판정 (중간 릴리스와 안정 릴리스)

이 문서는 판정만 한다. 릴리스, tag, main 병합, crates.io 게시는 하지 않았다. 판정 규칙은 실행 전에 고정한 것([PREREGISTRATION.md](PREREGISTRATION.md) 6절)이고, 조건 번호는 거기와 같다: 1 공개 API와 선택 test, 2 독립 reference로 달성 오차 ≤ 목표, 3 잘못된 입력에서 typed 오류(panic·hang·조용한 오류 없음), 4 기존 RC2 경로보다 비용이 2배 넘게 나쁘지 않음, 5 한계 문서화, 6 재현 명령.

## 1. 두 판정

| 대상 | 판정 | 요약 |
|---|---|---|
| **중간(실험적) 릴리스**: R2의 opt-in 범위 | **CONDITIONAL** | 아래 3절의 조건 4가지를 고치고, 2절의 범위만 주장하면 낼 수 있다. 알고리즘 변경은 필요 없다. **할당 횟수는 조건이 아니다** |
| **안정 정식 릴리스** | **INCONCLUSIVE (지금은 근거 부족)** | 같은 오차 자격 심사, 전체 workspace·여러 문제군·3D·다중 플랫폼·외부 독립 검증이 없다. 기본 경로와 API 계약에 알려진 문제가 있다 |
| 원조 장기 목표(G0) | 달성되지 않음(미확정) | 같은 오차 speedup의 공식 match 0/70, 깊이·차수 gate 재검 없음 |

두 판정은 서로 다른 질문이다. 안정 릴리스에 부족한 것이 중간 릴리스를 막는 이유가 되지 않는다.

## 2. 기능·범위별 표

`규칙 그대로` 열은 사전등록 규칙을 글자대로 적용한 결과다. `실질 권고` 열과 다를 때는 이유를 적는다.

| # | 기능·범위 | 1 | 2 | 3 | 4 | 5 | 6 | 규칙 그대로 | 실질 권고 | 근거 |
|---|---|---|---|---|---|---|---|---|---|---|
| K0 | 이미 게시된 RC2 범위 | ✓ | (재검 안 함) | △ | 기준 | ✓ | ✓ | NOT_APPLICABLE | **게시 유지** | archive sha256·`verify_delivery.py`(파일 4,709개) 통과, offline build·quickstart·계약 test 19건 통과([k1_rc2](evidence/k1_rc2/RC2_REPRODUCTION.json)). 폐기하거나 확대할 근거를 찾지 못했다 |
| K1 | `VigilODE::solve_sparse` (2D 격자·구면, 사용자 pattern, 정확한 JVP) | ✓ | ✓ | △ | ✓ | △ | ✓ | BLOCKED_BY_ACTUAL_DEFECT | **CONDITIONAL** | 규칙 그대로면 문서 문장 1개(`sparse_lu.rs:38`)가 "문서와 다른 동작", 조건 3은 선언 밖 결합을 조용히 통과시키는 한계 때문에 막힌다. 둘 다 알고리즘을 바꾸지 않고 문서로 고칠 수 있어 실질 권고는 CONDITIONAL이다. 정확도: 네 행 모두 목표 만족(E3), 24점 작업-정밀도(E4/E4L), 해석해·조밀 기준 대조. 비용: 같은 달성 오차에서 RC2 기본 경로(banded)의 1/7~1/14 CPU |
| K2 | `DiffusionGrid::sparsity_pattern` (주기 상자 2D·3D, 구면) | ✓ | ✓ | ✓ | – | ✓ | ✓ | READY_SCOPED | **READY_SCOPED** | 15개 격자에서 누락 0·여분 0([pattern_check](evidence/e9/pattern_check.jsonl)), 잘못된 확산계수·크기는 typed 오류 |
| K3 | 6색 조립 (`solve_sparse_coloured`) | ✓ | △ | ✓ | – | △ | ✓ | EXPERIMENTAL_ONLY | **EXPERIMENTAL_ONLY** | 계획은 6개 격자에서 유효(열 5개 이상 필요, 6색, greedy 7~8색). 잘못된 계획은 typed 오류이지만 `InvalidInput`이 아니라 `Driver`로 나온다. 시간 이득은 1.02 [0.995, 1.051]로 없다 |
| K4 | p2-separable 전처리 matrix-free | ✓ | ✓ | ✓ | ✓ | △ | ✓ | CONDITIONAL | **CONDITIONAL** | 달성 오차가 sparse와 같은 tolerance에서 같고, 선언이 나빠도 정확도가 나빠지지 않는다(diffusivity ×100·×0.01·0, 선형률 −200). 다만 선형률 +200처럼 부호가 틀리면 반복뿐 아니라 스텝 거절(27회)이 생긴다. 문서는 "costs iterations"만 적는다. 메모리는 sparse의 약 1/3(peak), 시간은 이 호스트에서 1.2~1.9배 |
| K5 | registry adapter (release-endpoint, switching-window) | ✓ | △ | △ | – | ✓ | ✓ | EXPERIMENTAL_ONLY | **EXPERIMENTAL_ONLY** | 계약 test 통과. 독립 reference 정확도는 이 감사에서 재검하지 않았다 |
| K6 | Lagged·Cayley 완화 (registry 선택) | ✓ | △ | △ | ✗ | ✓ | ✓ | EXPERIMENTAL_ONLY | **EXPERIMENTAL_ONLY** | UC-C3는 개수 gate를 통과했지만 wall 7.8~14.3배 느림(프로젝트 기록). 성능 후보 아님 |
| K7 | W5 frozen 드라이버 | ✓ | – | – | ✗ | – | ✓ | NOT_APPLICABLE | **NOT_APPLICABLE** (연구 자산) | facade에서 도달하지 않음(example만). UC-W1 음성 결과 |
| K8 | FRG 인증, R2-N02 workspace, R2-N03 affine | ✓ | – | – | ✗ | ✓ | ✓ | NOT_APPLICABLE | **NOT_APPLICABLE** (연구 자산) | `frg_*` 10개 모듈 중 9개(7,734줄)가 facade에서 도달하지 않음. `frg_inner_budget`의 소비자는 test뿐. 연구 가치는 별도(아래 4절) |
| K9 | 선언된 sparse pattern의 기본 경로(banded LU) | ✓ | ✓ | △ | 기준 | △ | ✓ | CONDITIONAL | **CONDITIONAL** (기능은 사용 가능, 기본값은 책임자 결정 필요) | 정확하지만 같은 오차에서 sparse opt-in의 7~14배. RC2와 같은 코드. 폭이 넓은 pattern은 메모리가 커진다(밴드 저장 `n(2l+u+1)`) |
| K10 | JVP만 주는 matrix-free 기본 경로(강성 격자) | ✓ | ✓ | ✓ | ✗ | △ | ✓ | EXPERIMENTAL_ONLY | **EXPERIMENTAL_ONLY** | 64x128@1e-6에서 78초, 선형해 실패로 415스텝 중 204회 거절(E4L). 결과는 과도하게 정확(2.8e-11). RC2 노트가 opaque JVP를 자격 범위 밖으로 적은 것과 일치한다 |
| K11 | continuum 공간 정확도 주장 | – | – | – | – | ✓ | ✓ | INCONCLUSIVE | **주장 금지 유지** | C1 1.785, C2 1.489, C7 1.333을 bit까지 재현(E12b). 21행 중 7행이 1.9 미만, 그중 5행은 가장 거친 쌍에서만. 2행(GrayScott 3D 1.785, 구면 Y20 1.896)은 가장 고운 쌍도 미만 |
| K12 | 저깊이 W/Peer 구조 (R2-N04) | – | – | – | – | ✓ | ✓ | NOT_APPLICABLE | **NOT_APPLICABLE** | 실행된 구현 없음. 이론 결과만 |
| K13 | 외부 solver 대비 우위 주장 | – | – | – | – | – | ✓ | INCONCLUSIVE | **주장 금지 유지** | 이 감사의 CVODE+KLU 비교는 문제 하나·격자 둘의 맥락 값이다(아래 4절) |

기호: ✓ 충족, △ 부분 충족, ✗ 미충족, – 해당 없음.

## 3. 중간 릴리스의 조건 (모두 문서·버전·검사, 알고리즘 변경 없음)

1. **API 계약.** R2는 RC2와 같은 버전 0.2.0인데 공개 항목이 소스 호환을 깬다. RC2 사용자 코드(`MethodParams { peer, lawson_flow }` 리터럴, `MethodOutputGrid` 전수 match)는 RC2 소스에서 compile되고 R2에서는 E0063·E0004로 실패한다([API_BREAK.json](evidence/k_api/API_BREAK.json)). `lib.rs` "Stability" 절은 facade의 공개 enum이 `#[non_exhaustive]`라고 적지만 144개 중 92개에 없다(의도적 예외와 feature 전용 모듈 포함). 버전을 올리고(예: 0.3.0-pre), 변경 목록을 적고, 속성 또는 문구를 맞춘다.
2. **틀린 문서 문장.** `crates/rodas5p-integrators/src/stage_clients/sparse_lu.rs:38` "Allocation: everything is allocated in `new`"는 사실이 아니다(numeric factor당 2,866/6,475회). 성능 문제가 아니라 사실 오류라서 고친다.
3. **pattern 계약의 facade 문서.** 감지되지 않는 선언 밖 결합은 성공으로 끝날 수 있다. 실측 오차는 0.7~4.7 tolerance 단위(잘못된 부호의 JVP는 0.7~5.9), 스텝은 1.1~52배였다(올바른 선언 0.001~0.025). 이 한계와, 처음 한 번 무작위 방향으로 `J v`를 비교하는 확인 절차를 문서에 적는다. RC2의 `USER_CONTRACT.md`는 banded sparse JVP에 대해 이미 "original sparsity must be correct"라고 적으므로 RC2 쪽은 전제가 명시돼 있다. R2의 facade 문서에는 감지되는 종류만 적혀 있다.
4. **범위 문구.** 2D 격자·구면과 사용자 pattern의 semidiscrete 시간적분만 주장한다. continuum 공간 차수, 3D 성능, 외부 solver 우위, RC2 대비 "같은 오차 자격 심사 통과"를 주장하지 않는다.

이 밖에 배포 절차(release profile test, 전체 archive 재현, 책임자 명시 승인)는 RC2 때와 같다. 게시 여부는 책임자가 결정한다.

## 4. 실제 결함에 의한 blocker와 최적화 목표 미달의 구분

| 구분 | 항목 | 영향 |
|---|---|---|
| **실제 결함** (고쳐야 함) | API 소스 호환 파괴와 버전 불일치 | 기존 사용자 코드가 compile되지 않는다 |
| 실제 결함 | 문서 문장 1개, pattern 한계의 facade 문서 누락 | 잘못된 신뢰 |
| 실제 결함 (사용 시 영향) | sparse pattern 선언의 기본 경로가 7~14배 느린 banded LU | 사용자가 좋은 경로를 모르면 손해 |
| 실제 결함 (범위 밖 사용) | JVP만 주는 matrix-free 기본 경로의 선형 실패 | 강성 격자에서 78초·거절 204회 |
| **최적화 목표 미달** (blocker 아님) | 할당 횟수, peak 2~3배, stage 깊이 P95 ≤ 6, step 비, 6색 조립의 JVP 감소 | 비용을 설명하는 값. 할당의 실제 비용은 전체 CPU의 1.6~5.5% |
| **범위 제한** | continuum 공간 차수(K11), 3D, 외부 우위(K13) | 주장하지 않으면 된다 |
| **미확정** | 같은 오차 성능의 공식 자격, 다른 문제군, 다중 플랫폼 | 안정 릴리스의 조건 |

이전 판정 "R2-N06 REJECT_RELEASE_MANDATORY_WARM_ALLOCATION"은 탈락 사유로서 **철회 대상**이다(책임자의 정정). 다만 후보가 "unmatched"라는 N06의 분류와, 성능 승격 후보가 없다는 사실은 그대로 유지된다.

## 5. 맥락 값 (판정에 쓰지 않음)

- CVODE BDF+KLU와의 비교(같은 이산 문제, 같은 reference, 낮은 부하, 단일 코어, KLU·CVODE는 튜닝하지 않음): 같은 달성 오차에서 CVODE가 sparse opt-in의 2.2~2.6배(64x128), 3.1~3.6배(96x192) CPU를 썼다. KLU는 PDE 행렬에 최적인 factorizer가 아니고, 문제는 하나뿐이라 우위 주장의 근거가 아니다.
- 프로젝트 자체 기록(UC 보고서, 진단용 시간): 3D 격자에서는 matrix-free P2가 sparse direct보다 1.5~5.5배 빠르다. 96x192 클라우드 실행에서는 p2-separable이 sparse보다 8~18% 빨랐다(단일 실행). 따라서 sparse의 이점은 이 감사가 잰 2D 구면과 로컬 호스트의 결과다.
