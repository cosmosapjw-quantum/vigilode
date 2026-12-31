# A2 노트 · 외향 반올림 + 정확 `BigUint` 전환 엄밀 선택기

- `ln`/`exp` 없이 두 단계로 엄밀 상계를 판정한다:
  1. **1단계 (외향 구간)**: `B_L`을 유리수 인자 `(j+1)^2 / ((2j+1)(2j+3))`로 유지해 `sqrt`를 제거하고, Knuth `TwoSum` 및 `f64::mul_add` 기반 정확 잔차 `mul`/`div`로 `[total_lo, total_hi]`를 계산한다. `total_hi <= budget`이면 인증 통과, `total_lo > budget`이면 인증 거부 후 차수를 증가시킨다.
  2. **2단계 (정확 이진유리수 전환)**: 구간이 `budget`을 걸치거나 중간값이 정규 `f64` 범위를 벗어나면(subnormal/overflow), 모든 IEEE-754 입력을 정확한 $m\cdot 2^e$로 해독해 자체 구현 `BigUint`(base $2^{32}$, 최대 8192비트 가드)로 무오차 비교한다. 비트 한도 초과 시 추측하지 않고 `ChooseError::UnverifiableExtremeScale`을 반환한다.
- S24 회귀 경계인 `T=64` 성공과 `T=128` 자원 상한 거부(`OrderCapExceeded`)를 그대로 보존한다.
- 검증 결과: A1의 전체 919건 및 소차수 `L=2..20` 경계 추가 스위프를 합한 전 케이스에서 정확 `fractions.Fraction` 대비 불일치 0건, 구간 포함 위반 0건을 달성했다(`under_cert`: 119→0, `over_order`: 48→0).
- 한계: 본 인증은 정확한 시간 진화의 닫힘 상계(`exact-in-time`)만 보장하며, 시간 적분 오차·반올림 바닥·물리 모델 가정 오차는 `A3`에서 분리 측정한다.
