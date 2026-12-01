# 릴리스 준비 판정 (중간 릴리스와 안정 릴리스)

이 문서는 판정만 한다. 릴리스, tag, main 병합, crates.io 게시는 하지 않았다. 범주와 조건은 실행 전에 고정한 것([PREREGISTRATION.md](PREREGISTRATION.md) 6절)이고 조건 번호는 거기와 같다: 1 공개 API와 선택 test, 2 독립 reference로 달성 오차 ≤ 목표, 3 잘못된 입력에서 typed 오류(panic·hang·조용한 오류 없음), 4 같은 입력의 기존 RC2 경로보다 비용이 2배 넘게 나쁘지 않음, 5 한계 문서화, 6 재현 명령.

## 1. 판정 요약

| 대상 | 판정 | 요약 |
|---|---|---|
| **중간(실험적) 릴리스**: R2의 opt-in 범위 | **CONDITIONAL** | 3절의 기술 조건 4가지는 모두 문서·버전·검사이고 알고리즘 변경은 필요 없다. 절차 조건 하나(N07·좁은 릴리스 요건의 문구)는 책임자가 정해야 한다. 할당 횟수는 조건이 아니다 |
| **안정 정식 릴리스** | **INCONCLUSIVE** | 같은 오차 자격 심사, workspace 전체·release profile·여러 문제군·3D·다중 플랫폼·외부 독립 검증, RC2 지원 범위의 회귀 시험이 없다 |
| 원조 장기 목표(G0) | 달성되지 않음(미확정) | 같은 오차 speedup의 공식 match 0/70, 깊이·차수 gate 재검 없음. sparse direct는 Jacobian을 조립하므로 G0의 JF 레인 밖이다 |

두 판정은 다른 질문이다. 안정 릴리스에 부족한 것이 중간 릴리스를 막는 이유가 되지 않는다. 중간 릴리스의 CONDITIONAL은 **승격 자격이 아니다**: N06의 공식 match는 0/4이고 이 감사는 그것을 바꾸지 않는다.

## 2. 기능·범위별 표

`규칙 그대로`는 사전등록 규칙을 글자대로 적용한 결과다. `실질 권고`가 다르면 이유를 적는다. 기호: ✓ 충족, △ 부분 충족, ✗ 미충족, – 해당 없음.

글자대로 읽을 때의 선택 하나를 먼저 밝힌다. 선언 밖 결합을 조용히 통과시키는 것(D3)은 "정확한 pattern·JVP"라는 전제를 사용자가 어긴 경우다. 전제 위반을 "잘못된 결과의 재현"으로 세면 BLOCKED, 전제가 문서에 있으므로 세지 않으면 CONDITIONAL이다. 표는 엄격한 쪽(BLOCKED)을 적고, 같은 기준을 K1과 K9 모두에 적용했다.

| # | 기능·범위 | 1 | 2 | 3 | 4 | 5 | 6 | 규칙 그대로 | 실질 권고 | 근거 |
|---|---|---|---|---|---|---|---|---|---|---|
| K0 | 이미 게시된 RC2 범위 | ✓ | – | △ | 기준 | ✓ | ✓ | INCONCLUSIVE (조건 2를 재검하지 않음) | **게시 유지** | archive sha256, `verify_delivery.py`(파일 4,709개), offline build·quickstart·계약 test 19건 재현([RC2_REPRODUCTION.json](evidence/k1_rc2/RC2_REPRODUCTION.json)). 선언 pattern 경로는 네 행에서 완료·목표 만족([RC2_DECLARED_PATTERN.json](evidence/k1_rc2/RC2_DECLARED_PATTERN.json)). 폐기하거나 넓힐 근거를 찾지 못했다 |
| K1 | `VigilODE::solve_sparse` (2D 구면, 사용자 pattern, 정확한 JVP) | ✓ | ✓ | △ | ✓ | △ | ✓ | BLOCKED_BY_ACTUAL_DEFECT (D3, D4) | **CONDITIONAL** | 막는 것은 문서 문장(`sparse_lu.rs:38`)과 선언 밖 결합을 조용히 통과시키는 한계다. 둘 다 알고리즘을 바꾸지 않고 문서로 고친다. 네 행 모두 목표 만족(E3), 24점 작업-정밀도, 해석해·조밀 기준 대조. **RC2 지원 경로 대비** 같은 달성 오차에서 CPU 1/6.9~1/13.2(부하 6.1~7.8, 3라운드), 명령 수 1/7.7~1/14.0 |
| K2 | `DiffusionGrid::sparsity_pattern` (주기 상자 2D·3D, 구면) | ✓ | ✓ | ✓ | – | ✓ | ✓ | READY_SCOPED | **READY_SCOPED** | 15개 격자에서 누락 0·여분 0([pattern_check](evidence/e9/pattern_check.jsonl)), 잘못된 확산계수·크기는 typed 오류 |
| K3 | 6색 조립 (`solve_sparse_coloured`) | ✓ | △ | ✓ | – | ✓ | ✓ | EXPERIMENTAL_ONLY | **EXPERIMENTAL_ONLY** | 계획은 6개 격자에서 유효(열 5개 이상, 6색, greedy 7~8색). 잘못된 계획은 typed 오류(`SolveError::Driver`; 문서는 오류 종류를 정하지 않음). 시간 이득은 1.02 [0.995, 1.051]로 없다. 독립 reference로 6색 solve의 오차를 따로 재지 않았다 |
| K4 | p2-separable 전처리 matrix-free (구면) | ✓ | ✓ | ✓ | ✓ | △ | ✓ | CONDITIONAL | **CONDITIONAL** | 달성 오차가 sparse와 같은 tolerance에서 같다. 나쁜 선언(diffusivity ×100·×0.01·0, 선형률 −200)에서 정확도가 나빠지지 않는다. 선형률 +200은 21~27회 스텝을 거절하며 오차는 더 작아진다. 진입점 문서(`unified/mod.rs:153-156`)는 이 거절을 적지만 모듈 머리말(`preconditioner.rs:14`)은 "costs iterations"만 적어 서로 다르다. Dirichlet 상자 전처리는 이 감사에서 따로 시험하지 않았다 |
| K5 | registry adapter (release-endpoint, switching-window) | ✓ | △ | △ | – | ✓ | ✓ | EXPERIMENTAL_ONLY | **EXPERIMENTAL_ONLY** | 계약 test 통과. 독립 reference 정확도는 재검하지 않았다 |
| K6 | Lagged·Cayley 완화 (registry 선택) | ✓ | △ | △ | ✗ | ✓ | ✓ | EXPERIMENTAL_ONLY | **EXPERIMENTAL_ONLY** | 개수 gate는 통과했지만 wall 7.8~14.3배 느림(프로젝트 기록). 성능 후보가 아니다 |
| K7 | W5 frozen 드라이버 | ✓ | – | – | ✗ | – | ✓ | NOT_APPLICABLE | **NOT_APPLICABLE** (연구 자산) | facade에서 도달하지 않음(example·test만). UC-W1 음성 결과 |
| K8 | FRG 인증, R2-N02 workspace, R2-N03 affine | ✓ | – | – | ✗ | ✓ | ✓ | NOT_APPLICABLE | **NOT_APPLICABLE** (연구 자산) | `frg_*` 10개 모듈 중 9개가 facade에서 도달하지 않음. `frg_inner_budget`의 소비자는 test뿐. 연구 가치는 별도(보고서 6절) |
| K9 | 선언된 sparse pattern의 기본 경로(`lower+upper < n−1` → banded LU) | ✓ | ✓ | △ | ✓ | △ | ✓ | BLOCKED_BY_ACTUAL_DEFECT (D3, 전제 위반을 세는 경우) | **CONDITIONAL** | RC2와 같은 판정 코드, 같은 결과. HEAD banded와 RC2 banded의 CPU 비는 네 행 중앙값 1.02~1.05(부하 6.1~7.8)로 2배 기준 안이다. 같은 달성 오차에서 sparse opt-in의 CPU 7.1~14.1배라 기본값의 변경은 책임자 결정이다 |
| K10 | JVP만 주는 matrix-free 기본 경로(강성 격자) | ✓ | ✓ | ✓ | ✓ | △ | ✓ | CONDITIONAL | **EXPERIMENTAL_ONLY**(강성 격자) | RC2의 같은 경로와 counter까지 같다(N06의 RC2·P1 팔 211/204, E 2.76e-11). 기본(`Shipped`) 64x128@1e-6: CPU 94초, 205 수락/198 거절(거절은 모두 선형 실패), 1e-4에서 172초, 325/319. 결과는 요청보다 4~5자리 더 정확하다. RC2 노트가 opaque JVP를 자격 범위 밖으로 적었고 거절이 절반 가까워 권할 근거가 없다([MF_DEFAULT.jsonl](evidence/e4/MF_DEFAULT.jsonl)) |
| K11 | continuum 공간 정확도 주장 | – | – | – | – | ✓ | ✓ | INCONCLUSIVE | **주장 금지 유지** | C1 1.785, C2 1.489, C7 1.333을 bit까지 재현(E12b). 21행 중 7행이 1.9 미만, 그중 5행은 가장 거친 쌍에서만. 2행(GrayScott 3D 1.785, 구면 Y20 1.896)은 가장 고운 쌍도 미만 |
| K12 | 저깊이 W/Peer 구조 (R2-N04) | – | – | – | – | ✓ | ✓ | NOT_APPLICABLE | **NOT_APPLICABLE** | 실행된 구현 없음. 이론 결과만 |
| K13 | 외부 solver 대비 우위 주장 | – | – | – | – | – | ✓ | INCONCLUSIVE | **주장 금지 유지** | 이 감사의 CVODE+KLU 비교는 문제 하나·격자 둘의 맥락 값이다(5절). 프로젝트 기록의 가장 빠른 외부/가장 빠른 VigilODE 직접 비(0.613, 0.628)도 같은 오차 비교가 아니다 |
| K14 | 그 밖의 facade API (사건, 조밀 출력, DAE, adjoint·목표 오차, Peer, 지원하지 않는 장치 등) | ✓ | – | – | – | – | △ | INCONCLUSIVE | **INCONCLUSIVE** | package test는 통과(717/0/7)하지만 이 감사는 정확도·비용을 독립 reference로 확인하지 않았다 |
| K15 | R2를 RC2의 **대체본**으로 배포 | △ | – | – | – | – | ✓ | INCONCLUSIVE | **대체본이라 부르지 않음** | RC2 지원 범위의 회귀는 측정하지 않았다(banded 네 행만 CPU 1.02~1.05배, 명령 수 5.0~6.8% 많음). API 소스 호환도 깨졌다(D5). `VALIDATION_LOCK.json:753`의 "Existing RC2 support may not regress"가 요구하는 시험이 필요하다 |

중간 릴리스의 범위는 K1·K2·K4다. 나머지는 같은 crate에 들어 있어도 릴리스 노트에서 **자격 범위 밖**으로 적는다.

## 3. 중간 릴리스의 조건

**기술 조건(모두 문서·버전·검사, 알고리즘 변경 없음)**

1. **API 계약.** R2는 RC2와 같은 버전 0.2.0인데 공개 항목이 소스 호환을 깬다. RC2 사용자 코드(`MethodParams { peer, lawson_flow }` 리터럴, `MethodOutputGrid` 전수 match)는 RC2 소스에서 compile되고 R2에서는 E0063·E0004로 실패한다([API_BREAK.json](evidence/k_api/API_BREAK.json)). 원인 commit은 R2 DAG 이전의 UC-C4 `aabe9878`과 UC-P3 `c93e9b86`이고 `lib.rs` "Stability" 절의 약속은 enum에 대해서만 깨졌다(`MethodOutputGrid`; facade 공개 enum 144개 중 92개에 속성이 없고 24개는 feature 전용 `dae_evolution`, `Atol`은 의도적 예외). 다음 배포를 0.3.x로 하는 계획(`RESEARCH_PLAN_KO.md:2`)이 있으므로 버전을 올리고 변경 목록을 적고 속성 또는 문구를 맞춘다.
2. **틀린 문서 문장.** `crates/rodas5p-integrators/src/stage_clients/sparse_lu.rs:38` "Allocation: everything is allocated in `new`"는 사실이 아니다(numeric factor당 2,866/6,475회). 성능 문제가 아니라 사실 오류라서 고친다.
3. **pattern·JVP 전제의 facade 문서.** 감지되지 않는 선언 밖 결합은 성공으로 끝날 수 있다. 실측은 선언 밖 결합 0.73~4.73 tolerance 단위, 틀린 부호 JVP 0.74~5.89, 스텝 1.1~52배(올바른 선언 0.001~0.025; 1 미만은 tolerance 안이다). 이 전제는 RC2 `USER_CONTRACT`("original sparsity must be correct")와 R2 `solve_sparse_coloured`·client 문서에 있고, `solve_sparse`와 `Jacobian::SparseJvp` 문서에는 감지되는 종류만 있다. 전제와, 처음 한 번 무작위 방향으로 `J v`를 비교하는 확인 절차를 적는다. 전처리기 모듈 머리말도 진입점 문서와 맞춘다.
4. **범위 문구.** 2D 구면(측정한 격자)과 사용자 pattern의 semidiscrete 시간적분만 주장한다. continuum 공간 차수, 3D 성능, 외부 solver 우위, RC2 대비 "같은 오차 자격 심사 통과", 무거운 할당 제거, 기본 경로 변경을 주장하지 않는다. sparse direct가 Jacobian을 조립한다는 점(원조 JF 레인 밖)을 적는다.

**절차 조건(책임자 결정)**

5. **R2-N07과 좁은 릴리스 요건.** 아래 4절.

이 밖에 배포 절차(release profile test, 전체 archive 재현, 명시 승인)는 RC2 때와 같다. 게시 여부는 책임자가 결정한다.

## 4. 이 판정과 R2 계약의 관계

- **N07** (`R2-N07.md` Scientific scope): "If N06 has no eligible economic candidate, do not publish a solver; preserve research snapshot and RC2." N06에는 자격 후보가 없으므로 그대로 실행하면 결론은 NO_RELEASE다(N06의 `SUPPORT_SCOPE.json` next_action도 이미 `NO_RELEASE`를 적었다). N07은 `ready`이고 실행되지 않았다.
- **좁은 릴리스 요건** (`RESEARCH_PLAN_KO.md:5`): "a narrower successor release requires concrete positive matched performance, preserved existing support, scoped accuracy/work/complete allocation and documented exclusions, no generalized G0 claim." 이 감사의 근거로는 ① "matched performance"는 N06의 공식 match가 아니라 감사 실험(RC2 지원 경로 대비)이고, ② "preserved existing support"는 측정하지 않았으며(K15), ③ "complete allocation"은 책임자의 정정과 어긋난다.
- 따라서 **이 감사의 CONDITIONAL은 현재의 R2 계약 문구로는 게시할 수 없다.** 선택지: (가) N07을 그대로 실행해 NO_RELEASE로 닫고 연구 snapshot과 RC2를 보존한다. (나) 문구를 고쳐 "성능 우위 주장 없는 기능 범위 배포"를 허용하고 할당 항을 목표로 바꾼다. (다) DAG 밖에서 범위 한정 배포를 별도로 승인한다. 감사는 (나) 또는 (다)를 선택하려면 먼저 K15의 회귀 시험이 필요하다고 본다.

## 5. 실제 결함에 의한 blocker와 최적화 목표 미달의 구분

| 구분 | 항목 | 영향 |
|---|---|---|
| **실제 결함** (고쳐야 함) | D5 API 소스 호환 파괴와 버전 불일치 | 기존 사용자 코드가 compile되지 않는다 |
| 실제 결함 | D3 선언 밖 결합·틀린 JVP를 조용히 통과(전제 위반 시) | 오차 0.73~5.89 tolerance 단위, 스텝 1.1~52배. 문서와 확인 절차로 완화 |
| 실제 결함 | D4 할당 문서 문장 오류 | 문서 신뢰 |
| 사소 | D6 잘못된 색 계획이 `InvalidInput`이 아니라 `Driver`, D7 전처리기 모듈 문서와 진입점 문서의 불일치 | 진단 편의 |
| **성능·기본값 문제** (사전등록 정의의 결함은 아님) | D1 banded 기본이 sparse opt-in의 7~14배, D2 전처리 없는 matrix-free 기본의 선형 실패 | 좋은 경로를 모르면 손해(K9, K10) |
| **최적화 목표 미달** (blocker 아님) | 할당 횟수, peak 2~3배, stage 깊이 P95 ≤ 6, step 비, 6색 조립의 JVP 감소 | 비용을 설명하는 값. 할당의 비용은 전체 CPU의 1.6~5.5%(낮은 부하). 1차 측정(부하 62~108, 결론에 쓰지 않음)에서는 7~27% |
| **범위 제한** | continuum 공간 차수(K11), 3D, 외부 우위(K13), RC2 대체본(K15) | 주장하지 않으면 된다 |
| **미확정** | 같은 오차 성능의 공식 자격, 다른 문제군, 다중 플랫폼, RC2 회귀 | 안정 릴리스의 조건 |

이전 판정 "R2-N06 REJECT_RELEASE_MANDATORY_WARM_ALLOCATION"은 **탈락 사유로서 철회 대상**이다(책임자의 정정). 다만 "unmatched"라는 N06의 분류와, 성능 승격 후보가 없다는 사실은 그대로다. sparse direct의 근거는 RC2 지원 경로와의 감사 비교와 정확도이지 N06의 자격 통과가 아니다.

## 6. 맥락 값 (판정에 쓰지 않음)

- **CVODE BDF+KLU** (같은 이산 문제, 같은 reference, 낮은 부하 2.8~6.9, 단일 코어, 튜닝 없음): 같은 달성 오차에서 CVODE가 sparse opt-in의 CPU 중앙값 2.2~2.6배(64x128; 라운드 1.4~2.9), 3.1~3.6배(96x192; 라운드 3.0~4.2)를 썼다. KLU는 회로 행렬용이라 격자 PDE에 최적인 factorizer가 아니라는 설명이 있고(검색 요약, [기록](evidence/literature/SEARCH_RECORD.md)), 문제는 하나뿐이라 우위 주장의 근거가 아니다.
- **sparse 대 p2-separable**: 이 감사의 낮은 부하 측정에서 중앙값 1.2~1.9배(p2가 느림; 2배 미만이라 시간 결론 없음), 1차에서는 96x192의 한 점이 0.98이었다. 클라우드 호스트의 UC-S1 기록(단일 실행)에서는 64x128에서 sparse가 1.10~1.36배 빨랐고 96x192에서는 p2-separable 시간이 7.5~17.7% 짧았다.
- **3D**: 프로젝트 기록(UC 보고서, 진단용 시간)에서 3D 격자는 matrix-free P2가 sparse direct보다 1.5~5.5배 빠르다(sparse는 banded보다 13~33배 빠르다). sparse의 이점은 이 감사가 잰 2D 구면의 결과다.
- **RC2 파생물**: RC2 notes는 좁게 선언한 sparse-JVP 색칠을 지원 범위로, opaque JVP·generic MOL을 범위 밖으로 적는다. N06의 RC2·P1 팔은 후자였다.
