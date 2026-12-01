# UC-P3 노트: 남은 front door의 레지스트리 adapter

판정: **PARTIAL (소유자가 정한 범위에서 PASS)**. 레지스트리 입력 형식 `(problem, span, y0, options)`에 맞는 front door 두 개에
adapter를 만들고, 나머지 여덟 개는 모듈 문서의 표에 입력 형식과 adapter에 필요한 것을 적었다. 범위는 소유자가
2026-12-01 클라우드 세션에서 "맞는 것만 구현 + 표"로 정했고, 카탈로그 항목 추가와 버전 변경도 같은 자리에서
승인했다. 사전등록이 필요 없는 코드 노드다. 클라우드 세션, stable toolchain 1.97.0(고정판 1.94.1은 내려받지 못했다),
profile `measurement`.

표기: [사실] 실행·파일로 확인한 것. [해석] 확인하지 않은 설명.

## 한 일 [사실]
- method id `release-endpoint` = `ReleaseEndpoint::solve(problem, span, y0, options, params.endpoint)`.
  `MethodParams::endpoint: Option<EndpointPolicy>`. variant 네 개는 정책이 고르는 분기 그대로다:
  `explicit-dopri5`, `rodas5p`, `rodas5p-matrix-free-column-tested`, `switching-window-adapter`.
  계획 route가 분기를 적고, view의 `route()`는 실제로 돈 분기를 native 결과에서 읽는다.
- method id `switching-window-adapter` = `SwitchingSolver::solve(problem, span, y0, options, params.switching)`.
  `MethodParams::switching: Option<SwitchingConfig>`. variant `rhs-first-windows`.
- 두 항목 모두 `ImplementedUnqualified`, `ExplicitApiOnly`, `auto_rankable = false`다. General 선택과 Auto 순위는
  이 항목을 고르지 않는다(test). `METHOD_CATALOG_VERSION`: `uc-2026-12-01` → `uc-p3-2026-12-01`.
- route 시점 거절이 직접 호출과 같은 함수를 쓰도록 두 front door에서 순수 부분을 떼어 냈다. 동작은 그대로다:
  - `release_endpoint::endpoint_branch`: `ReleaseEndpoint::solve`의 분기 결정(정책 검사, `Rodas5p::capabilities`, dense
    cap). `solve`는 span·입력 검증 뒤 이 함수의 결과로 분기한다. 메시지와 순서는 전과 같다.
  - `switching::validate_declared`: `validate`에서 span과 초기 상태를 읽지 않는 검사. `validate`는 두 검사 뒤 이
    함수를 부른다. 순서와 메시지가 같다(동적 메시지 두 개는 같은 문자열로 변환).
  - `switching_work`(전환 adapter의 전체 work)를 `unified/legs.rs`에서 `switching.rs`로 옮겼다. router와 레지스트리가
    같은 함수를 쓴다.
- 새 거절 이유 `MethodRefusalReason::Policy(&'static str)`: 정책이나 설정이 거절할 때 직접 호출의 메시지를 담는다.
  step controller가 tolerance를 거절하는 경우만 고정 문구다(직접 호출은 필드를 지명한다).
- 새 결과 `MethodResult::Endpoint(EndpointOutcome)`, `MethodResult::Switching(SwitchingSolution)`, 오류
  `MethodSolveError::Switching`, 멈춤 `MethodFailure::Switching { message, method, decision, driver_stop }`, 출력 격자
  `MethodOutputGrid::CommittedWindows`. view는 endpoint 결과를 실제로 돈 driver의 결과로 풀어 읽는다(내부 `Ran`).
  전환 adapter의 멈춤은 fallback을 허용하지 않는다(adapter가 이미 두 method 사이를 고르고, callback이 끝낸 run인지
  기록하지 않는다).
- `EndpointOutcome`에 `Debug` derive를 더했다(`MethodResult`가 `Debug`라서).
- 모듈 문서(`selection/frontend.rs`)에 front door 표 두 개: adapter가 있는 둘(선언, route 시점 거절)과 없는 여덟
  (입력, adapter에 필요한 것).

## 수용 기준
| 기준 | 결과 |
|---|---|
| adapter마다 bit-for-bit 계약 test 하나 | 충족: endpoint는 네 분기 × rtol 2개, 전환 adapter는 설정 2 × 강성 2 × rtol 2. 시간, 상태(비트), 카운터, 스텝, callback 횟수가 직접 호출과 같다 |
| 모든 거절이 모든 callback보다 먼저 | 충족: 14개 거절 사례에서 route가 거절하고, 직접 호출도 거절하며(정책 거절은 같은 메시지), callback 0회 |
| (steps) 진입점마다 adapter | 9개 중 2개. 나머지는 입력이 `Problem`이 아니라 소스 객체·배치·DAE라 표로 남겼다(소유자 범위) |

## 바꾼 기존 test
- `unified_frontend_contracts`: 카탈로그 길이 `+3` → `+5`, 뒤에 붙는 id 목록에 둘 추가, export 확인 두 줄;
  `d3_solve_refuses_malformed_input_before_any_callback`의 `MethodParams`에 두 선언을 넣었다(이 test는 사용 가능한 모든
  method가 route되어야 통과한다).
- `uc_sparse_route_contracts`: 버전 문자열 `uc-2026-12-01` → `uc-p3-2026-12-01`(OD-4가 정한 값을 이 노드가 바꿨다).

## 검증 [사실]
- 새 test `uc_p3_front_door_adapters` 5개 통과. 영향 받는 파일: `unified_frontend_contracts` 31, `uc_sparse_route_contracts` 7,
  `release_endpoint_contracts` 5, `switching_contracts` 19, 모두 통과.
- `vigilode` 전체 `--no-fail-fast`(profile `measurement`, stable 1.97.0, `--test-threads=1`, 한 코어): 122 binary, 713 통과,
  0 실패, 7 ignored. 로컬의 UC-S1 기록(708 통과, 7 ignored)에 새 test 5개를 더한 수와 같다.
- 변이 6개, 각각 적용·실행·복원(파일 비교로 확인), 모두 검출: 정책 무시, 전환 adapter의 route 시점 검사 제거,
  protected 분기의 label 바꿈, 전환 출력 격자 제거, 전환 멈춤 제거, 전환 항목을 Auto 순위에 넣음.
- clippy(`-D warnings` 미사용): 바꾼 파일 8개에 새 진단 없음. `release_endpoint.rs:33`의 `large_enum_variant`는
  `EndpointOutcome`에 대한 것이다. 변형은 바꾸지 않았고 `Debug` derive만 더했다. [해석] 부모에서도 나던 경고로 보이나
  부모에서 lint를 다시 돌려 확인하지는 않았다. 새로 만든 `EndpointBranch`의 같은 경고는 설정을 `Box`로 감싸 없앴다.
- rustfmt: 바꾼 파일 모두 `--edition 2024 --check` 통과. `selection.rs`는 부모에서 이미 차이가 있던 파일이며 고친 export
  묶음만 다시 정렬했다(diff 10줄).
- 하지 않음: 고정 toolchain, 독립 검토, release profile, workspace 전체, hosted CI.

## 해석이 필요했던 곳
- "adapter가 직접 호출과 bit-for-bit"를 endpoint에서는 *같은 분기에서* 시간·상태·카운터가 같다는 뜻으로 읽었다. 전환
  분기의 `SwitchingSolution`은 `PartialEq`가 없어 비교 가능한 필드(시간, 상태 비트, 시도·수락·거절, RHS, Jacobian,
  solve, 전환 수, batch 수)를 비교한다.
- `SolutionView::work()`는 전환 adapter에서 batch별 driver 기록의 합이며 adapter 합계보다 작지 않다(router의 정의와 같다).
- `release-endpoint`의 needs는 분기별로 계산한다(explicit은 없음, RODAS5P는 그 경로의 needs). Explicit 선택만 받으므로
  권한 검사에는 쓰이지 않는다.

## 다음
- 남은 여덟 front door의 adapter는 각자의 선언 형식(소스, 배치, DAE)을 레지스트리가 받도록 하는 설계가 먼저다. 계획에
  노드로 넣을지는 소유자 결정이다.
