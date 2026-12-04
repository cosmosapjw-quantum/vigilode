# 외부 adapter 수정 후 선택 측정 검증

전체 16행 중 성공 14행, timed repeat 42개를 저장한 물리 궤적으로 재검산했다.

성공은 종료·clock·유한성·반복 검증을 뜻한다. 정확도 목표 달성은 별도 열에 표시한다. 이 부분집합으로 60-cell 순위나 cold/JIT 성능을 추정하지 않는다.

| Ecosystem | Case | Arm | rtol / steps | 상태 | 최대 requested 상대오차 | 달성 목표 |
|---|---|---|---:|---|---:|---|
| c | H07 | c_ark436_spgmr | 1e-06 | success | 3.863554111e-06 | 1e-04 |
| c | H07 | c_ark436_klu | 1e-06 | success | 3.863990266e-06 | 1e-04 |
| c | H08 | c_ark436_spgmr | 1e-06 | success | 2.031019518e-06 | 1e-04 |
| c | H08 | c_ark436_klu | 1e-06 | success | 2.031012395e-06 | 1e-04 |
| c | H08 | c_cvode_bdf_spgmr | 1e-06 | success | 3.069198894e-06 | 1e-04 |
| c | IMEX-6 | c_ark436_spgmr | 1e-06 | success | 1.642845213e-07 | 1e-04, 1e-06 |
| fortran | H07 | farkode_ark436_spgmr | 1e-06 | success | 3.863554111e-06 | 1e-04 |
| fortran | H08 | farkode_ark436_spgmr | 1e-06 | success | 2.031016882e-06 | 1e-04 |
| fortran | H07 | fortran_pirock | 1e-06 | success | 3.104359589e-07 | 1e-04, 1e-06 |
| fortran | H08 | fortran_irkc | 1e-06 | unsupported | 검증된 값 없음 | 없음 |
| fortran | IMEX-6 | fortran_rodas | 1e-06 | success | 3.308168890e-07 | 1e-04, 1e-06 |
| python | H07 | scipy_radau_sparse | 1e-06 | success | 9.433566368e-08 | 1e-04, 1e-06 |
| python | H08 | scipy_bdf_sparse | 1e-06 | success | 1.032529897e-06 | 1e-04 |
| python | H07 | diffrax_kencarp4_jit | 1e-06 | timeout | 검증된 값 없음 | 없음 |
| julia | H07 | julia_kencarp4_gmres | 1e-06 | success | 5.896878692e-06 | 1e-04 |
| julia | H08 | julia_rodas5p_sparse | 1e-06 | success | 1.484170397e-09 | 1e-04, 1e-06, 1e-08 |

## 보존과 재검산

`MANIFEST.json`은 원본 JSONL 전후 hash, 압축 원본, 모든 궤적 sidecar의 hash를 기록한다. `RECOMPUTATION.jsonl.gz`에는 primary와 각 timed sample의 독립 오차 계산이 들어 있다.

물리 궤적의 content hash는 (q,n) shape와 requested clock/state의 IEEE-754 float64 little-endian bytes로 계산한다. 다른 반복이 서로 다른 bytes를 만들면 실제 variant를 보존하고 행 오차는 반복 전체의 최댓값을 취한다.

정확도 계산은 시간별 상대 L2 오차의 최댓값이다. 초기값, 모든 requested clock, shape, finite 값, per-repeat 성공 상태, 측정 cap, median 계산과 hash를 검사하고, 저장된 압축 자료를 다시 읽어 같은 검사를 반복했다.

## 계측 범위

기본 solve timing은 solver setup, integration, requested physical output을 포함한다. Adapter별 추가 제외항목과 allocation scope는 각 행에 명시돼 있다. 외부 process launch, import·JIT 전체를 실제 측정한 cold lifecycle 데이터는 없다.

알려지지 않은 allocation·work counter는 null이다. Python의 traced peak memory와 누적 allocated bytes는 같은 지표로 취급하지 않는다. 이 보고서의 timing은 공유 host에서의 diagnostic 값이다.

기존 역사적 결과와 보고서는 c155d0fc commit에 고정되어 있으며 이번 v2 출력으로 덮어쓰지 않았다.
