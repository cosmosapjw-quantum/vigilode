# B3 노트 · 전단 $\Delta l = \pm 2$ 연결, 최근접 상계 붕괴 반례, 가중 에너지

- 전단 연산자 $\mathcal{L}_\sigma$는 $\Delta l = \pm 2$ 결합을 만들어 $k_{\text{phys}}=0$에서도 $0\to 2\to 4\cdots$로 에너지가 누출된다.
- 반례 3건:
  1. $k=0, \sigma_\parallel=0.8, \nu=0, t=1.0, L=2$: S24 자유흐름 지평선 상계 `0` vs 실측 절단 오차 $>0$.
  2. $k=0.2, \sigma_\parallel=1.0, \nu=0, t=1.5, L=4$: 비수축성+$\Delta l=2$ 단축으로 실측 오차가 S24 계승 상계를 크게 초과.
  3. $k=0.2, \sigma_\parallel=-0.6, \nu=0, t=1.5, L=4$: 음의 전단 부호에서도 동일하게 붕괴.
- $L^2(d\mu/2)$ 가중 에너지 항등식: $\mathrm{Re}\langle u, A(t)u\rangle = -\frac{5}{2}\sigma_\parallel(t)\langle P_2(\mu)\rangle_{|u|^2} - \nu(t)\mathcal{D}(u)$. $P_2(\mu)\in[-1/2,1]$이므로 무한 차원 로그 노름 상계는 $\mu_\infty(t) = \frac{5}{4}\sigma_\parallel(t)$ ($\sigma_\parallel\ge 0$), $\frac{5}{2}|\sigma_\parallel(t)|$ ($\sigma_\parallel < 0$)이다.
- 보상 가중치 $W(t) = \exp(-2\int_0^t \mu_\infty(s)\,ds) I$는 모든 유한 절단 $L$에서 $A_L^\dagger W + W A_L + \dot{W} \preceq 0$을 만족해 가중 수축성을 회복하며, 성장 인자 $G(t,s)=\exp(\int_s^t\mu_\infty(\tau)\,d\tau)$를 준다.
- S24 계승식 재사용은 `choose_s24_if_shear_free`를 통해 $\sigma_\parallel \equiv 0$에만 엄격히 제한한다.
