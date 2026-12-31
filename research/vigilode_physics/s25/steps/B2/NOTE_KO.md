# B2 노트 · 비기울어진 축대칭 Bianchi I 광자 수송 결합식 유도

- 계량·테트라드: $(-,+,+,+)$, $ds^2 = -dt^2 + a_\perp^2(dx^2+dy^2) + a_\parallel^2 dz^2$, 직교 테트라드 $(e_0,e_1,e_2,e_3)$.
- 변수 정의: $H = (2H_\perp + H_\parallel)/3$, $\sigma_\parallel = H_\parallel - H$, $\mathbf{k}_{\text{cov}} = (0,0,k_3)$, $k_{\text{phys}}(t) = k_3/a_\parallel(t) \ge 0$.
- 지오데식·편광 수송: $\dot{E}/E = -[H + \sigma_\parallel P_2(\mu)]$, $\dot{\mu} = -\frac{3}{2}\sigma_\parallel\mu(1-\mu^2)$, $\dot{\phi} = 0$, 자오선 기저 $(e_\theta, e_\phi)$ 스크린 홀로노미 $\dot{\psi} = 0$ (4D 평행이동 ODE로 독립 검증).
- 주파수 적분·경계항: $\widetilde{f}_s(t,\mu) = a^4 \int_0^\infty E^3 f_s\,dE$, 경계 조건 $[E^4 f_s]_{E=0}^{\infty} = 0$에서 등방 적색편이 $+4H$가 제거되고 전단 연산자 $\mathcal{L}_\sigma[g] = 4P_2(\mu)g - \frac{3}{2}\mu(1-\mu^2)\partial_\mu g$만 남는다.
- 위상 규약 주의: S24와 동일한 $u_{l,s} = i^l\langle\phi_{l,s}, \widetilde{f}_s\rangle$에서는 $i^{l\pm 2}/i^l = -1$이므로 전단의 $\Delta l = \pm 2$ 비대각 부호가 뒤집힌다.
- 세 극한: 정적($H=0,\sigma_\parallel=0$), 등방 팽창($H>0,\sigma_\parallel=0$, $k_{\text{phys}}=k_3/a(t)$, $\mathcal{I}=a^{-4}\widetilde{I}$), 비영 전단($\sigma_\parallel\ne 0$).
- 검증: `24×24` 전 성분(`s=0,2, L≤12`)이 64점 Gauss–Legendre 방향 적분과 일치하며, `EMT` 보존 및 Misner `-8/15` 급작응답이 기계정밀도로 성립한다.
