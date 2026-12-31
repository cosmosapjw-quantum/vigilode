# D2 노트 · S24 `polar` 5종 실패 조건과 `GuardedPolarGrid`

- S24 `polar.rs`를 수정하지 않고 동일 알고리즘으로 5종 실패를 재현했다:
  1. **극환 펄스 음수**: 비음수 극환 충격의 대역제한 재구성 시 음수 발생.
  2. **경도 이음부 불일치**: $\phi_j=2\pi j/M$ 표본을 반셀 중심 격자에 입력하면 조용한 위상 이동 오차 발생.
  3. **가시 대역 밖 vs 비가시 alias**: $l=14$($>l_{\max}=12$)는 큰 잔차를 내지만, Gauss 절점의 $P_{16}(\mu)$, 중점 격자의 $\cos(16\theta)$, 경도 $\cos(33\phi)$는 잔차가 $0$에 가까워 **`AliasUnobservableOnGrid`**로 정직하게 표기한다(검출을 약속하지 않는다).
  4. **매끄러운 장 + 첨두 혼합장 음수**: 비음수 혼합장도 투영 후 음수가 된다.
  5. **셀 평균 입력 오용**: 정확한 셀 평균을 점 표본 분석기에 입력하면 $O(h^2)$ 편향이 생긴다.
- `GuardedPolarGrid`는 `CellAverages`, `SeamAlignedZero`, `Unasserted`, `NonnegativeRequired`, 저해상도/홀수 경도를 명시적으로 거부한다.
