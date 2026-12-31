# C3 노트 · 초기 꼬리 전달 이득, 허용 $\eta_{\max}$, 재적분 단락 거부

- $L_{\mathrm{adj}} \ge L_{\mathrm{cut}} + 6$ 패딩된 후진 수반 4행 $\Psi(s)$로부터:
  - **추정값(`estimated_gain`)**: $\sigma_{\max}(\Psi_{L_{\mathrm{adj}}}(0) Q_{>L_{\mathrm{cut}}})$ ($4\times 4$ Gram 행렬 Jacobi 고유값).
  - **보증 상계(`certified_gain_upper`)**: $\min(G(T,0), \text{est} + e_{\mathrm{adj}}(0))$ (여백 포함).
- 두 값을 API(`TransferGainReport`)와 수치표(`tail_transfer_gain.csv`) 모두에서 엄격히 분리한다.
- 강산란($\nu=10, 100$)에서 $\gamma_{\mathrm{cert}} \ll 1$로 크게 감쇠함을 독립 `expm(L=32)` SVD와 대조 확인했고, $\gamma_{\mathrm{cert}}\eta \ge \text{budget}$일 때는 ODE 재적분 없이 `TailDominatedRefusal`(`reintegration_skipped=true`)과 필요 입력 개선 배수를 즉시 반환한다.
