# 외부 adapter 수정 후 선택 측정 검증

전체 35행 중 성공 34행, timed repeat 79개를 저장한 물리 궤적으로 재검산했다.

성공은 종료·clock·유한성·반복 검증을 뜻한다. 정확도 목표 달성은 별도 열에 표시한다. 이 부분집합으로 60-cell 순위나 cold/JIT 성능을 추정하지 않는다.

| Ecosystem | Case | Arm | rtol / steps | 상태 | 최대 requested 상대오차 | 달성 목표 |
|---|---|---|---:|---|---:|---|
| c | H07 | c_ark548_fftw | 1e-06 | success | 2.115358115e-06 | 1e-04 |
| c | H01 | c_ark548_klu | 1e-06 | success | 1.806274829e-06 | 1e-04 |
| c | H01 | c_ark436_klu | 1e-06 | success | 1.811844699e-06 | 1e-04 |
| c | H01 | c_ark436_spgmr | 1e-06 | success | 1.811844699e-06 | 1e-04 |
| c | H01 | c_cvode_bdf_klu | 1e-06 | success | 4.095274209e-06 | 1e-04 |
| c | H01 | c_cvode_bdf_spgmr | 1e-06 | success | 4.135142942e-06 | 1e-04 |
| fortran | H07 | farkode_ark548_fftw | 1e-06 | success | 2.115358115e-06 | 1e-04 |
| fortran | H01 | farkode_ark548_klu | 1e-06 | success | 1.806274819e-06 | 1e-04 |
| fortran | H01 | farkode_ark436_klu | 1e-06 | success | 1.811844703e-06 | 1e-04 |
| fortran | H01 | farkode_ark436_spgmr | 1e-06 | success | 1.811844703e-06 | 1e-04 |
| fortran | H01 | fortran_rodas | 1e-06 | success | 3.359384562e-07 | 1e-04, 1e-06 |
| fortran | H07 | fortran_pirock | 1e-06 | success | 3.104359589e-07 | 1e-04, 1e-06 |
| fortran | H02 | fortran_irkc | 1e-03 | success | 5.539626022e-05 | 1e-04 |
| fortran | H02 | fortran_irkc | 1e-06 | incomplete | 검증된 값 없음 | 없음 |
| c | IMEX-1 | c_ark548_fftw | 1e-06 | success | 8.701184757e-07 | 1e-04, 1e-06 |
| c | IMEX-1 | c_ark548_fftw | 1e-09 | success | 6.097120938e-10 | 1e-04, 1e-06, 1e-08 |
| fortran | IMEX-1 | farkode_ark548_fftw | 1e-06 | success | 8.701184757e-07 | 1e-04, 1e-06 |
| fortran | IMEX-1 | farkode_ark548_fftw | 1e-09 | success | 6.097120938e-10 | 1e-04, 1e-06, 1e-08 |
| python | H01 | scipy_dop853 | 1e-06 | success | 2.242400411e-07 | 1e-04, 1e-06 |
| python | H07 | diffrax_kencarp4_fft_jit | 1e-06 | success | 7.752845479e-08 | 1e-04, 1e-06 |
| julia | H01 | julia_tsit5 | 1e-06 | success | 5.232868221e-08 | 1e-04, 1e-06 |
| julia | H07 | julia_kencarp47_fft | 1e-06 | success | 6.119963323e-04 | 없음 |
| rust_vigilode | H01 | k1 | 1e-06 | success | 6.367727522e-06 | 1e-04 |
| rust_vigilode | H01 | reset | 1e-06 | success | 6.367727522e-06 | 1e-04 |
| rust_vigilode | H01 | ark43 | 1e-06 | success | 6.367727220e-06 | 1e-04 |
| rust_vigilode | H01 | ark548 | 1e-06 | success | 2.587018482e-05 | 1e-04 |
| rust_vigilode | H01 | rodas | 1e-06 | success | 2.291528108e-07 | 1e-04, 1e-06 |
| rust_vigilode | H01 | composite | 1e-06 | success | 1.157739172e-08 | 1e-04, 1e-06 |
| rust_vigilode | H01 | dopri5 | 1e-06 | success | 4.011588267e-09 | 1e-04, 1e-06, 1e-08 |
| rust_vigilode | H01 | sbdf3 | 80 steps | success | 4.505592035e-06 | 1e-04 |
| c | IMEX-1 | c_ark548_fftw | 1e-09 | success | 6.097120938e-10 | 1e-04, 1e-06, 1e-08 |
| fortran | H02 | fortran_irkc | 1e-03 | success | 5.539626022e-05 | 1e-04 |
| python | H01 | scipy_dop853 | 1e-06 | success | 2.242400411e-07 | 1e-04, 1e-06 |
| julia | H01 | julia_tsit5 | 1e-06 | success | 5.232868221e-08 | 1e-04, 1e-06 |
| fortran | H02 | fortran_irkc | 1e-03 | success | 5.539626022e-05 | 1e-04 |

## 보존과 재검산

`MANIFEST.json`은 원본 JSONL 전후 hash, 압축 원본, 모든 궤적 sidecar의 hash를 기록한다. `RECOMPUTATION.jsonl.gz`에는 primary와 각 timed sample의 독립 오차 계산이 들어 있다.

물리 궤적의 content hash는 (q,n) shape와 requested clock/state의 IEEE-754 float64 little-endian bytes로 계산한다. 다른 반복이 서로 다른 bytes를 만들면 실제 variant를 보존하고 행 오차는 반복 전체의 최댓값을 취한다.

정확도 계산은 시간별 상대 L2 오차의 최댓값이다. 초기값, 모든 requested clock, shape, finite 값, per-repeat 성공 상태, 측정 cap, median 계산과 hash를 검사하고, 저장된 압축 자료를 다시 읽어 같은 검사를 반복했다.

## 계측 범위

기본 solve timing은 solver setup, integration, requested physical output을 포함한다. Adapter별 추가 제외항목과 allocation scope는 각 행에 명시돼 있다. 외부 process launch, import·JIT 전체를 실제 측정한 cold lifecycle 데이터는 없다.

알려지지 않은 allocation·work counter는 null이다. Python의 traced peak memory와 누적 allocated bytes는 같은 지표로 취급하지 않는다. 이 보고서의 timing은 공유 host에서의 diagnostic 값이다.

기존 역사적 결과와 보고서는 c155d0fc commit에 고정되어 있으며 이번 v2 출력으로 덮어쓰지 않았다.
