# VigilODE MassFast 릴리스 후보 수리 연구

**VIGILODE-RC-REPAIR-20261212 · guard-only 연구 후보 · 공식 0.3.0-exp.2 릴리스 HOLD**

고정 원본 170641384d10e1ca2948728e586cca0af7a9d032, tree be2e042f7bbf08cf5f58b7824fd6aaa8d73c3315, crates tree 12d8be1a4effd4e1d1156aceeb86cab38c7a6a82에서 시작했다. 원격 ref, 부모 f12b5338f와 외부 영수증 SHA를 독립 대조했다. 기존 컷오버 worktree의 tracked .pyc 삭제 20건을 관측했고 기존 worktree에서 파일을 수정하지 않았다. 기준 release SSOT는 v2 종료 문서이며 실제 MassFast 기본 어드미션은 Epoch-v3의 f12b5338f가 권위다.

## 수치 원인과 P0 판정

단계 증분은 K로 두고 δ = hγ를 쓴다. 원래 시스템에서 참잔차를 r = b − (M/δ − J)K로 잡으면 δr = δb − (M − δJ)K다. δ ≠ 0에서 실수식이 동치이며 K의 단위는 상태 증분 그대로다. 행별 Dₛ를 적용하는 경우 각 sᵢ가 0이 아닌 2의 정수 거듭제곱이면 변환 잔차는 Dₛδr다. 이는 표현 가능성과 무관한 대수 등식이다. MathHarness 정확 등식 영수증을 `EXACT_IDENTITY.json`에 보존했다.

- **A 조립.** M = 2¹⁰¹⁰ I와 J = 0에서 W의 대각은 2¹⁰²⁶/γ다. 유한한 b = 2¹⁰¹⁰ · 1을 무한 피벗으로 나누면 유한한 0이 된다.
- **B 소거.** M = 2¹⁰⁰⁵(B ⊕ I), B = [[1, 1], [1, −1]]에서 조립 성분 a = 2¹⁰⁰⁵/δ는 유한하다. 부분 피벗 소거로 −2a가 생긴다. 조건수 √2인 잘 조건화된 질량 문제에서도 오답이 발생한다. 정확한 해는 y(t) = t e₂다.
- **guard.** Faer 경로는 조립 W 유한성, 소거 후 LU 유한성 및 zero pivot을 검사하며 성공 시에만 factor를 유효화한다. 정상 factor 뒤 실패한 재분해는 solve 거부로 이어진다. 이후 정상 factor로 회복한다. n = 64의 기존 소형 LU는 해당 반례를 피벗 검사에서 거부한다. n = 65, 180에서는 조립과 분해 실패가 구분된다.
- **실제 진행.** Guard의 모든 극단 API 관측에서 8번 직접 factor와 0번 직접 solve, 마지막 실패 `linear-solve`, 마지막 유효 시각 0을 확인했다. 실패 경로는 t = 2⁻¹⁶ 종점 오류 계산에서 제외했다. 기본과 명시 API의 개발 극단 데이터는 `raw/live/*/*-rc_repair_details/stdout`에 있다.

| dev·measurement 각각 | 원본 | guard | 실험 스케일링 |
|---|---:|---:|---:|
| 기존 극단 오답 성공 | 12 | 0 | 0 |
| 기존 극단 정직한 실패 | 6 | 18 | 0 |
| 기존 극단 정확한 목표 도달 | 0 | 0 | 18 |
| 정상 및 순차 정확성 대조 | 54 | 54 | 54 |
| 정식 회귀 4개 | 4 실패 재현 | 4 통과 | 실험 별도 probe |

guard의 `mass_dense.rs` SHA-256은 `89ab7943c62b9ae2d42d94c113e8693f40533d7a14dafe88792c5b3b41037e95`다. 변경 위치는 `crates/rodas5p-integrators/src/stage_clients/mass_dense.rs`와 새 `crates/vigilode/tests/mass_range_regression.rs`다. 순차 Enforce는 정확성 대조로만 집계했다.

## 복구 실험과 미채택 이유

실험은 정상 factor 경로를 먼저 시도한다. 거절되면 M − δJ를 조립하고 같은 δ로 solve RHS를 곱한다. 이 코드는 별도 패치 `experimental_scaling.patch`에 있다. 모든 K-stage와 W-filter 보조 해법이 동일한 `StageLinearSystem::solve_in_place`를 경유한다. 마지막 K-stage 기반 embedded estimate는 같은 단위의 증분을 읽는다. W-filter 계산의 extra solve 1회도 카운터에 보존했다.

독립 참잔차는 입력의 공통 질량 스케일 (a)로 먼저 나눠 b/a − (M/a)(K/δ)를 계산했다. 실험에서 직접 푼 A/B 여섯 셀은 이 잔차가 0이었다. 원본의 B 오답은 정규화 잔차 2였다. A/B 두 API의 36개 개발 관측에서 종점과 상태가 맞았고 최대 오차는 약 2.34e−19였다. 0 피벗을 거부했고 극소 비영 RHS가 변환에서 subnormal/0으로 내려가면 실패시켜 해당 factor를 폐기했다. 정상 재분해로 다시 풀었다.

별도의 65차원 index-1 DAE에서 (M,F,J)를 공통 (2^p)로 곱했다. (p=1008,1023)의 6곳에서 원본은 오차 1.9073e−6으로 성공했고 guard는 명시 실패했다. 실험 후보는 (p=1008)의 세 모드를 복구했다. (p=1023)은 8회 시도 내내 단계 4의 RHS에서 실패했다. 실제 클라이언트는 회당 2 factor 및 4 solve를 기록했다. 독립 고정밀 재계산에서 단계 4의 첫 질량항 (c₄₁/h)K₁은 (M)의 스케일을 다시 곱하기 전 약 −15.59였다. 그 스케일로 나눈 binary64 한계는 약 2다. `STAGE_RANGE_RESULT.json`과 `check_stage_range.py`에 산출 근거가 있다. RHS가 client 앞에서 표현 범위를 벗어나므로 client 안의 RHS 스케일링만으로는 복구할 수 없다. 비상 fallback의 singular/near-singular 구분과 일반 비자율·큰 성장률·동적 범위의 일관성도 따로 검증해야 한다. **실험 패치는 미채택**이다.

## 정상 정확도·할당량

x′ = −x, 0 = x² − z에 초기값 (1,1)과 (2,4)를 같은 4차원 블록으로 넣었다. t=2, 5개 Jacobian 공급 방식, 3개 출력/내부 정책, 3개 rtol의 45셀을 재현했다. Dense는 양 끝 포함 129시각에서 exp(−t), 2 exp(−t)와 각 제곱을 대조했다. endpoint는 종점만 채점했다. 각 팔에서 두 API의 반환 t/y 비트, 표본 상태 비트, driver_id, entry_point와 counters가 일치했고 원본·guard·실험의 요약 CSV는 바이트 일치했다.

| rtol | endpoint 최대 종점 오차 | dense Off 최대 격자 오차 | WFiltered 최대 격자 오차 | WFiltered 최대 제약 잔차 |
|---:|---:|---:|---:|---:|
| 1e−4 | 2.600e−7 | 1.880e−3 | 9.181e−5 | 9.199e−5 |
| 1e−6 | 5.290e−9 | 2.658e−4 | 1.830e−6 | 1.832e−6 |
| 1e−8 | 3.756e−11 | 8.349e−6 | 2.085e−8 | 2.085e−8 |

별도 콜백 사이 관측에서 dense 최저 0회/0 B였다. 명시 band는 n=64/65/180 각각 2회/34,304 B, 2회/35,360 B, 2회/263,520 B였다. 즉 (8(n^2+3n)) B다. `band_as_dense`는 매 요청에서 band 배열과 반환 DenseMatrix를 만든다. Dense in-place 경로의 `with_jacobian_into`는 MassDenseLuClient의 기존 dense 버퍼를 재사용할 수 있다. 후속은 solve별 band scratch를 마련하고 fill 승인 뒤 행렬을 0으로 초기화해 유효 band만 scatter하는 방식이다. band-FD와 banded SparseJvp의 색상/열당 호출 수, 오류 이후 retry에서 기존 데이터와 factor를 재사용하지 않는지, 독립 workspace의 병렬 일관성을 각각 확인해야 한다. 콜백 실행 중 중첩 lock과 재진입 가능성도 검토해야 한다. 이 비용 최적화는 구현에 포함하지 않았다.

## 권한과 확인 증거

새 검증기와 합성 대조는 `verify_evidence.py`와 `test_verify_evidence.py`에 있다. 기존 scalar 로그의 G-E3-6 32셀 상태 비트 동일성은 미입증이다. 동일 최대오차의 상이한 상태, 상태·성분 누락, 중복/누락 셀, 부분 궤적, 시간 불일치, 비유한값, 레이블·argv·경로·해시, 코드/빌드/실행 파일 교체, 과거 캠페인 로그, 같은 실제 드라이버 비교를 거부한다. 실행 승인 이후 절차는 `PREREG_AFTER_OWNER_KO.md`에 있다.

12월 9일의 2.977배는 이전 내부 진단에 귀속된다. 9-arm strict idle 0/9와 E3 기준해 불일치 2.72e−8은 과거 기록대로 유지한다. 이번 개발 측정에서 릴리스 성능을 판정하지 않는다. 원래 G0와 MOL r=1 세 실패를 별도로 유지한다. 공식 릴리스, 새 Epoch, 기본 라우팅, wave07은 이 연구 후보의 권한 밖이다.

## 실행한 소프트웨어 검증과 운영 비용

본 후보에서 기존 개발 검사 8개 실행 파일이 총 61개를 통과했다. AF-5 관련 2개는 필터링했다. 새 회귀는 dev와 measurement에서 각각 4/4 PASS다. 전체 fmt와 3개 관련 feature check가 통과했고, 두 crate의 라이브러리 Clippy는 종료 코드 0이었다. 경고 84개는 변경하지 않은 소스 18곳에 위치했다. 검사별 행은 `VALIDATION_MATRIX.md`, 증거는 `raw/gates`에 있다.

정상 스케일 대각 질량의 prewarm 이후 7회 묶음에서 묶음당 64 factor와 64 solve를 실행했다. 원본·guard·실험 모두 세 차원에서 할당 요청 0이었다. Guard의 선형 스캔은 n > 64에서 조립 버퍼와 LU 버퍼를 각각 한 번 검사한다. measurement 중앙값 factor 시간은 n=65에서 원본 13.06 µs, guard 17.15 µs였고, n=180에서 136.80→162.11 µs였다. n=64에서 기존 분기를 재사용하며 단일 호스트 실행의 바탕 변동도 관측됐다. 이 수치는 단계 연산 비용 진단이며 solver 성능 비율과 분리한다. 측정 표는 `FACTOR_COST_RESULT.json`에 있다.

n=65 실제 Faer 비트 관측에서 원본의 A는 +Inf 대각 65개, B는 유한 첫 피벗 뒤 −Inf 두 번째 피벗, zero mass는 0과 NaN을 게시했다. Guard는 세 factor를 모두 거부했다. ±Inf/NaN 질량 생성자 거부와 정상 재분해 후 유한 factor도 별도 확인했다. 원자료는 `raw/lu-bits`에 있다.

### 독립 바이너리 개발 비교

이전 기본 경로 `e818ff23a`와 guard의 별도 measurement 바이너리에 같은 `Rodas5p::solve`를 실행했다. n=65, 명시 dense Jacobian, rtol=1e−7, atol=1e−11, interior Off의 합성 exp(−t) 문제다. 각 표 행은 반복 5개의 중앙값이다. 모든 반복이 t=1에 도달했고 지정 출력, 공통 오차 범위와 기준해 일치를 통과했다. workspace는 호출마다 새로 생성했다. problem setup 포함 여부를 분리했고 후처리 밀집 샘플링은 시간에서 제외했다.

| 출력 | Problem setup | 이전 기본 ms | guard ms | 관측 오차 범위 |
|---|---|---:|---:|---:|
| endpoint | 제외 | 0.776 | 0.299 | 약 2.455e−10 |
| endpoint | 포함 | 0.712 | 0.319 | 약 2.455e−10 |
| retained dense | 제외 | 0.806 | 0.357 | 약 1.721e−8 |
| retained dense | 포함 | 0.837 | 0.368 | 약 1.721e−8 |

이전은 `rodas5p-sequential-dense-v2`와 partial/segments 진입점이다. Guard는 `rodas5p-fast-client-v1` 또는 `rodas5p-fast-client-dense-v1`이다. 개발 호스트의 실행 전 1분 load average는 이전 바이너리 9.98, 후보 15.65였다. 표는 호스트 유휴가 통제된 비교 성과로 쓰지 않는다. `DEV_COMPARISON_RESULT.json`, `raw/comparison` 및 외부 실행 파일 아카이브에 세부 증거를 보존했다.
