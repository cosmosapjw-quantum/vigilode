# UC-P1 노트 — 희소 직접 경로를 facade와 레지스트리에 연결

판정: **PASS** (수용 기준 5개 모두). 기본 경로, 카탈로그, golden, 보호 드라이버는 바꾸지 않았다.
코드 커밋 `81b4c2df`. toolchain 1.94.1(고정판), profile `measurement`.

## 한 일
- `StagePolicy::SparseDirect(SparseLuPath)`, `VigilODE::solve_sparse`,
  `Unsupported::SparsePolicyRequiresSparsePattern`, `DriverWork::SparseClient { jacobian_reuses, client,
  lu_path, colours, stored_entries }`, `SparseLuPathRecord`. route 시점 거절과 facade 거절은 같은 조건이고
  test가 두 이유의 일치와 콜백 0회를 확인한다.
- 계약 test `uc_sparse_route_contracts` 7개: 세 LU 경로와 scalar/vector atol, 2D/3D 격자와 시간 의존 일반
  pattern에서 직접 client 실행과 비트 동일(상태, 카운터, 스텝 수); UC-C6의 m=48, 80 카운터 재현; 거절; 기본
  경로와 general/auto 선택 불변; 콜백 오류와 pattern 위반의 처리.
- `uc_grid_routes`에 `UC_REGISTRY_ARMS`(선택) 추가. 24쌍에서 직접 arm과 카운터·끝점 오차가 같고, UC-C6 기록
  48행과 불일치 0.
- OD-7 측정: 격자 밖 pattern 포함 7개 계열. 커널 86개 행렬(2회), 전체 실행 62사례 × 3 arm × 3회.

## 해석이 필요했던 곳
- "일반 pattern"을 "`is_banded()`가 거짓인 pattern"이 아니라 "선언된 모든 pattern"으로 읽었다. 2D/3D 상자
  격자 pattern은 `is_banded()`가 참이라(반대역폭 m, m²) 좁게 읽으면 수용 기준의 격자 자체가 거절된다.
  `Problem::banded`를 함께 선언한 요청은 거절한다.
- 카탈로그에 이 경로의 variant가 없어(OD-4) 계획 경로와 실행 경로를 모두 `rodas5p/matrix-free`로 적는다.
  문제를 JVP 문제로 내리기 때문이며, 실제로 무엇이 돌았는지는 `DriverWork::SparseClient`와 driver id가
  말한다. 이름표로는 오해의 소지가 있다: OD-4에서 정할 일이다.
- `lu_path`는 호출자가 말한 경로다. `LibraryDefault`일 때 라이브러리가 실제로 고른 경로는 기록에 없다
  (faer에 접근자가 없다).
- `DriverWork`는 `records.rs`가 아니라 `solution.rs`에 있어 그 파일을 고쳤다. `capabilities.rs`에 거절 조건
  함수 하나를 더했다. 둘 다 NEXT_PLAN의 files 목록에 없다.

## OD-7 측정 결과 (`results/UC_P1_SUMMARY.json`)
진단용 시간이다. 다른 작업을 멈추지 않았다(소유자의 다른 캠페인이 돌고 있었다. 1분 load 17.9–22.9, 24
thread). 규칙 9의 조건을 만족하지 않으므로 arm을 교대로 돌리고 사용자 모드 명령 수를 같이 쟀다. 명령 수의
반복 간 차이는 0.04% 이하다. 모든 사례에서 세 arm의 카운터가 같고 모든 실행이 성공했다.

simplicial / supernodal 비(1보다 크면 supernodal이 빠름). 추정치 = faer가 선택에 쓰는 저장 원소당 flop
(라이브러리의 문턱은 40).

| 계열 | 추정치 | 커널 F+8S | 전체 실행 wall | 라이브러리 선택 |
|---|---|---:|---:|---|
| 1D Brusselator band(2,2), n=100–40000 | 2.2 | 0.29–0.42 | 0.44–0.51 | simplicial |
| HIRES 복제, n=8–8192 | 1.7–1.9 | 0.42–0.58 | 0.58–0.79 | simplicial |
| OREGO 복제, n=3–6144 | 1.5–1.7 | 0.35–0.66 | 0.52–0.78 | simplicial |
| 2D 격자, n=36–256 | 4.2–9.4 | 0.60–1.08 | 0.70–0.91 | simplicial |
| 2D 격자, n=576–25600 | 15–70 | 1.4–5.1 | 1.3–3.7 | 6400까지 simplicial |
| 3D 격자, n=27–64 | 5.6–10.3 | 0.62–0.96 | 0.95–0.96 | simplicial |
| 3D 격자, n=216–8000 | 22–296 | 2.4–14.6 | 2.0–8.9 | 512까지 simplicial |
| 구면 위경도, n=32–128 | 5.2–9.9 | 0.66–1.24 | 0.99–1.08 | simplicial |
| 구면 위경도, n=288–18432 | 14–87 | 1.5–7.1 | 1.5–3.6 | 2048까지 simplicial |
| 무작위, n=16–64 | 3.3–10.2 | 0.44–1.05 | 0.61–1.01 | simplicial |
| 무작위, n=96–1024 | 15–186 | 1.3–10.2 | 1.8–6.0 | 256까지 simplicial |

- "supernodal이 더 빠르다"는 격자 밖에서 성립하지 않는다. 좁은 band와 복제한 kinetics에서는 크기와 상관없이
  simplicial이 1.3–2.3배(전체 실행), 1.5–3.5배(커널) 빠르다.
- 같은 추정치 하나로 일곱 계열이 정렬된다. 손익분기는 추정치 7–10 사이에 있다.
- 규칙별 손해(그 규칙이 고른 경로의 비용 / 더 싼 경로의 비용, 전체 실행 wall): 라이브러리(40) 최대 3.55,
  기하평균 1.26; 항상 supernodal 2.27, 1.21; 항상 simplicial 8.86, 1.69; 문턱 20은 1.51, 1.02; 문턱 10은
  **1.08, 1.004**; 문턱 8은 1.06, 1.002; 문턱 6은 1.14, 1.006. 문턱 8과 10은 구별되지 않는다.

**OD-7 제안 (소유자 결정 전까지 적용하지 않음).** 희소 경로의 기본값을 "추정치가 10을 넘으면 supernodal"로
한다. 구현은 `SparseLuPath`에 faer 문턱 `SupernodalThreshold(0.25)`를 쓰는 변형 하나를 더하면 된다
(`LibraryDefault`는 그대로 두어 기존 비트를 지킨다). 지금은 호출자가 경로를 반드시 말해야 하고,
`SparseLuPath::default()`는 `LibraryDefault`다.

한계: 문턱 10은 이 표를 보고 고른 값이라 같은 자료로 검증한 것이 아니다. 호스트 하나, faer 0.24.4,
측정 profile, 순차 실행. HIRES/OREGO 복제는 결합이 없는 블록이다(결합된 kinetics network는 재지 않았다).
인수분해 1회당 solve 8회인 RODAS5P 기준이므로 UC-W1(인수분해가 드물다)에서는 문턱이 올라갈 수 있다.

## 하지 않은 것
- 선택 단계인 "JVP 없는 선언 pattern의 coloured 유한차분 Jacobian": facade에 pattern만 선언하는 Jacobian
  변형이 없어 새 공개 변형과 client 변경이 필요하다. 하지 않았다.
- 독립 검토, owner host 측정, release profile(fat LTO) 측정, 전체 workspace test, hosted CI.
- 계획·SSOT·ledger·카탈로그 버전 변경 없음.

## 이미 본 것 / test에서 고친 것
- pilot에서 band와 kinetics가 반대 방향임을 본 뒤에 손익분기를 찾으려고 작은 크기(추정치 3–15)를 추가했다.
- 첫 실행에서 test 하나가 실패했다: 경로 사이의 상태 일치 한계를 1e-6 tolerance 단위로 적었는데 실측은
  1.6e-6(절대 1.6e-13, 스텝 46/4 동일)이었다. 한계를 1e-5로 고쳤다. gate가 아니고, 비트 동일 검사는
  그대로다.
- 커널 자료에 전체 실행의 세 크기가 빠져 있어 같은 binary로 추가 측정해 덧붙였다(`kernel-extra`).

## 한 줄 가설
- 추정치 기반 선택은 pattern만으로 정해지므로 symbolic 분석 1회로 끝난다(콜백 전 결정 가능).

## 다음 최소 행동
- 소유자: OD-7(위 제안), OD-4(카탈로그 variant 이름). 다음 노드는 UC-P2(사전등록 필요).
