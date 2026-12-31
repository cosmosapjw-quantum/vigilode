# D3 노트 · 쌍별 반대칭 면 플럭스 FCT 구면 확산 (`SphereFctFv4`)

- `SphereLaplacian4Fv`의 자오선($c_1, c_2$) 및 경도($16\,\text{az}_{12}, -\text{az}_{12}$) 반경 2 스텐실을 인접 면의 망원 합(telescoping) 질량 플럭스 $f^{\mathrm{high}}_e$로 정확히 분해했다(`SphereLaplacian4Fv::apply_into`와 $\le 10^{-12}$ 일치).
- 저차 비음수 `SphereLaplacian` 면 플럭스 $f^{\mathrm{low}}_e$와의 차 $A_e = f^{\mathrm{high}}_e - f^{\mathrm{low}}_e$에 대해 donor 유출 제한량 $R_i^- = \min(1, (1-16\epsilon)M_i^{\mathrm{low}}/P_i^-)$을 곱한다.
- 음수 클리핑이나 전역 재정규화 없이도 모든 면이 쌍별 반대칭이므로 질량이 보존되며, $dt \le dt_{\mathrm{pos}}$에서 `SSP-RK2` 볼록 결합으로 비음수성이 유지된다. 단일 단계 $dt > dt_{\mathrm{pos}}$는 명시적으로 거부한다.
- 매끄러운 양의 장(`1 + 0.4 sin²θ cos2φ`)에서는 제한기 활성률이 `0.0`으로, 고차 FV4 플럭스가 무제한 복원된다.
