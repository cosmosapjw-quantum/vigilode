# A3 노트 · 저차 네 좌표 5종 오차 분해 및 시간 지배 진단

- 본 단계는 `(E, I1_norm, I2_norm, Q2_norm)`의 총오차를 **독립 오차의 합이나 제곱합으로 가정하지 않고**, 다음 요소를 각각 분리 기록한다:
  1. `a_priori_bound_hi`: `A2`의 엄밀 상계.
  2. `measured_truncation`: 동일 초기조건·동일 `expm`에서 `L` vs `L=64` 실측 절단 차.
  3. `initial_omission_effect`: 초기 $u_{3,0}(0) = 5\times 10^{-8}$을 넣었을 때 `L=64`에서의 실측 전파량(수축 상계 $\eta$ 대비 감쇠 확인).
  4. `temporal_error_vs_expm`: 동일 차수 `L`에서 `RODAS5P(p)` vs `expm`.
  5. `roundoff_floor_l4_ref`: `L=4`에서 `scipy.linalg.expm`(`binary64`) vs 80자리 `Decimal` 테일러 급수의 반올림 바닥.
  6. `jones_gap_80_120`, `jones_gap_120_160`: 각도 기준의 해상도 간극.
- 진단·분기 코드 `diagnose_and_select_thomson`: `p`와 `p+2` 두 허용오차의 실측 차이가 `budget`을 초과하면 `BudgetRegime::TemporalDominatedTightenRtol`을 반환해 차수 `L` 상승을 중단하고 `rtol` 축소를 권고한다.
- 다음 단계: `B1`에서 평탄 단일 모드의 산란률 $\nu(t)$만 시간 의존으로 확장해 평균 산란률 치환 반례와 불연속 분할 적분을 검증한다.
