# UC-S1 노트: 구면 위경도 연산자의 희소 pattern과 가변 계수

판정: **PASS** (수용 기준 2개 모두 계약 test가 직접 확인). gate 노드가 아니므로 사전등록은 없다.
코드 커밋 `8d5b2826`. 로컬 세션이 코드·test·측정 3개 크기를 마치고, 클라우드 세션이 이 기록과 96x192
측정을 했다(인계 문서 `HANDOFF_CLOUD_20261201.md`). 기본 경로, 카탈로그, golden, 보호 드라이버는 바꾸지 않았다.

표기: [사실] 실행·파일로 확인한 것. [해석] 확인하지 않은 설명.

## 한 일 [사실]
- `crates/vigilode/src/spatial.rs`: `DiffusionGrid::sparsity_pattern()`. 상자 격자와 구면 격자 모두. 대각과 면
  이웃만이며 확산 계수와 무관하다. 구면은 경도 방향이 주기적이고, 극 고리는 격자가 정의한 대로다.
- 계약 test 4개 `crates/vigilode/tests/uc_sphere_sparse_contracts.rs` (문제 정의 `tests/uc_sphere_problems/mod.rs`):
  1. `the_pattern_is_the_structure_of_the_operator`: pattern의 각 행이 연산자의 열 탐침으로 찾은 비영 구조와 같다.
  2. `the_sparse_and_the_separable_route_agree_with_constant_coefficients`: 상수 계수에서 희소 경로와 분리 경로가
     1e-3 tolerance 단위 이내, 스텝 수 동일. LU 경로 3개 × 분리 모드 2개 × 크기 4개 × rtol 3개(1e-4, 1e-6,
     1e-8). 순수 확산(반응 0)에서 면적 질량 drift ≤ 1e-13(희소·분리 모두).
  3. `variable_coefficients_run_on_the_sparse_route`: 가변 계수, 반응, 바람이 있는 세 사례에서 matrix-free 3종
     (출하 경로, P2, P2 + 분리 전처리)이 희소 경로와 1e-2 tolerance 단위 이내. 순수 확산 사례는 drift ≤ 1e-13.
     상수 계수 분리 연산자로 푼 해는 가변 계수 해와 1e3 tolerance 단위 넘게 다르다(분리 경로로는 이 문제를
     풀 수 없음을 확인).
  4. `a_pattern_without_the_periodic_longitude_is_refused`: 주기 이웃을 뺀 pattern은 `SolveError::Driver`로 멈춘다.
- 측정 예제 `crates/vigilode/examples/uc_sphere_routes.rs`, 실행 스크립트 `scripts/run.sh`.

## 수용 기준
| 기준 | 결과 |
|---|---|
| 상수 계수에서 분리 경로와 1e-3 tolerance 단위 이내 | 충족 (test 2, 72개 조합) |
| 질량 drift가 반올림 수준 | 충족 (≤ 1e-13, test 2와 3) |

## 측정 (진단용 시간)
문제: rho = 1.5, 계수 a는 식의 범위 0.05–1.95(격자 위 실제 최소/최대비는 재지 않았다), span [0, 0.2], h0 1e-6,
atol = 1e-3 rtol. 기준해는 희소 경로 rtol 1e-10. 오차는 끝점 tolerance 단위.

### 로컬 호스트 (24 thread, 한 코어 고정; `results/UC_S1_{16x32,32x64,64x128}.jsonl`, `results/RUN_LOG.txt`)
toolchain 1.94.1, binary sha256 `effbef46…f4516aac9`(커밋 `8d5b2826`). 크기 시작 시 1분 load 1.87–1.96, 끝 1.96–2.95.
rtol 1e-6. 시간은 반복의 중앙값(ms), 괄호는 JVP 호출 수, 그 뒤는 수락/거절 스텝:

| 크기 (n) | sparse | p2-separable | p2 | matrix-free |
|---|---:|---:|---:|---:|
| 16x32 (512) | 6.4 (112) 14/0 | 11.9 (1210) 14/0 | 50.7 (4066) 14/0 | 128 (6180) 14/0 |
| 32x64 (2048) | 33.8 (112) 14/0 | 63.3 (1484) 14/0 | 4282 (65493) 52/41 | 5647 (67175) 47/36 |
| 64x128 (8192) | 178 (120) 15/0 | 325 (1780) 15/0 | 67264 (245535) 210/203 | 85246 (255128) 205/198 |

rtol 1e-4에서도 순서는 같다(64x128: 122, 228, 85203, 168421 ms).

## 관측과 해석
- [사실] 희소 경로와 p2-separable은 모든 크기·rtol에서 거절 0이고 스텝 수와 끝점 오차가 같다.
- [사실] matrix-free와 p2는 32x64부터 linear-solve 실패(`linear_failures` = 거절 수)로 스텝을 거절한다.
  거절이 있는 arm은 수락 스텝이 3.4–33배 많고 끝점 오차가 tolerance 단위로 500–20000배 작다. 따라서 이
  arm들의 시간은 **오차를 맞춘 비교가 아니다**. 거절 없는 두 arm끼리(같은 스텝, 같은 오차)는 맞춘 비교다.
- [사실] 희소 경로의 JVP는 스텝당 8(채색 수)이고 크기에 따라 늘지 않는다. p2-separable의 JVP는 크기와 함께
  늘어난다(스텝당 86 → 106 → 119, rtol 1e-6).
- [사실] 거절 없는 두 arm의 시간 비 p2-separable / sparse(rtol 1e-6): 1.86(16x32), 1.87(32x64), 1.82(64x128).
- [해석] 출하 matrix-free와 P2의 실패는 극 근처의 작은 셀이 만드는 큰 강성에 GMRES의 반복 한도가 미치지
  못한 탓으로 보인다. 반복 수 분포는 기록하지 않아 확인하지 않았다.
- [해석] 가변 계수 구면에서는 희소 경로가 기본 후보다. 이 노드는 경로를 등록하거나 기본값을 바꾸지 않는다.
  이 해석은 로컬 호스트의 8192 미지수까지에 한정된다. 클라우드 호스트의 96x192에서는 p2-separable이 더 빨랐다(아래 절).

## 클라우드 측정 (`results/cloud/`)
호스트: 클라우드 샌드박스, 2 코어(Intel Xeon 2.10 GHz), 7 GB. stable rustc 1.97.0(고정판 1.94.1을 내려받지 못했다),
profile `measurement`, 커밋 `50392a7b`에서 지은 binary(sha256 `0b12ee0a…a1fe7c22`), 코어 1 고정, 크기당 1회.
위 로컬 표와 섞지 않는다. `RUN_LOG.txt`가 시각과 부하를 적는다.

[사실] 이탈: 96x192 실행 중 14:03–14:35에 UC-P3의 build와 test가 코어 0에서 돌았다(nice 19, `-j1`). 시작 시각과 각
arm의 시간으로 보면 rtol 1e-4의 matrix-free와 p2가 이 구간과 겹친다. 두 arm의 이 두 시간은 영향을 받았다. sparse와
p2-separable(두 rtol 모두), rtol 1e-6의 네 arm, 그리고 64x128 실행 전체는 다른 작업 없이 돌았다.

rtol 1e-6, 시간(ms), 괄호는 JVP 호출 수, 그 뒤는 수락/거절 스텝:

| 크기 (n) | sparse | p2-separable | p2 | matrix-free |
|---|---:|---:|---:|---:|
| 64x128 (8192) | 339 (120) 15/0 | 461 (1780) 15/0 | 89933 (245535) 210/203 | 112744 (255128) 205/198 |
| 96x192 (18432) | 1358 (105) 15/0 | 1256 (1845) 15/0 | 2200312 (2859302) 2285/2280 | 1434019 (1422741) 1060/1054 |

rtol 1e-4, 96x192: sparse 969, p2-separable 798, p2 1818926, matrix-free 2206224 ms(뒤의 둘은 이탈 구간과 겹침).

- [사실] 클라우드의 64x128은 로컬과 모든 카운터(수락, 거절, JVP, RHS, 인수분해)가 같다. 시간만 다르다: sparse는 로컬의
  2.3배, p2-separable은 1.4배, 거절 arm은 1.3배.
- [사실] 거절 없는 두 arm의 시간 비 p2-separable / sparse: 64x128에서 1.10(1e-4), 1.36(1e-6); 96x192에서 0.82(1e-4),
  0.93(1e-6). 이 호스트에서는 96x192에서 p2-separable이 sparse보다 빠르다. 로컬 64x128의 비는 1.87, 1.82였다.
- [사실] 96x192에서도 희소 경로와 p2-separable은 거절 0, 스텝과 끝점 오차가 같다(1e-4: 7.0e-3, 1e-6: 2.8e-2 tolerance
  단위). 희소 경로의 채색 수는 7이다(64x128까지는 8).
- [사실] matrix-free와 p2의 거절은 크기와 함께 늘었다: rtol 1e-4에서 22(32x64), 319(64x128), 1596(96x192, matrix-free).
- [해석] 비가 호스트에 따라 이렇게 달라지는 것은 희소 LU가 메모리 대역폭과 캐시에 더 민감하기 때문으로 보인다.
  96x192에서 LU 경로(OD-7의 `FlopThreshold`)가 어느 쪽을 골랐는지는 기록하지 않았다. 크기당 1회라 잡음 범위도 모른다.
  "구면 가변 계수에서 희소 경로가 기본 후보"라는 위 해석은 로컬 호스트, 8192 미지수까지로 한정한다.

## 검증
- 로컬(커밋 `8d5b2826`과 같은 파일, profile `measurement`, 1.94.1): `vigilode` 전체 `--no-fail-fast` 708 통과,
  0 실패, 7 ignored. 변이 6개 모두 검출(이웃 제거 4종, 주기 처리, 중복 제거). clippy 진단 없음(`-D warnings`
  미사용). rustfmt 통과.
- 클라우드(이 기록과 같은 세션, stable 1.97.0): UC-P3 작업 뒤 `vigilode` 전체 `--no-fail-fast` 122 binary, 713 통과,
  0 실패, 7 ignored(UC-S1의 네 test 포함, 늘어난 5개는 UC-P3의 새 test). UC-S1 코드는 바꾸지 않았다.
- 하지 않음: 독립 검토, release profile(fat LTO), workspace 전체 test, hosted CI, 격자 위 계수 비 측정,
  GMRES 반복 수 분포, 96x192의 반복 측정과 그 크기의 LU 경로 기록.

## 다음
UC-P3(소유자가 이 세션에서 이어서 진행하는 것을 허락).
