# C2 노트 · BRR 개발 입력 감사와 조건부 $\eta$ 사전조건

- 허용된 BRR 개발 자료 3건(`q18_small_fixture.json`, `brr_joint_small_fixture.json`, `bianchi/matter/hierarchy.py`)을 읽기 전용으로 점검한 결과, 거시 변수($\Omega, q, \Sigma^2, \ln H, \rho, p, q_a, \pi_{ab}$)와 단순 0-절단(`l > l_max`)만 존재하고 초기 고차 꼬리 $\eta$를 제한하는 사전조건은 없다. 따라서 실입력 인증은 **`HOLD_AWAITING_PRIOR`**로 보류한다.
- 합성 조건부 상한 3종(`EtaPrior`):
  - `AngularL2EnergyPrior`: Parseval 항등식 $\eta \le \sqrt{E^2 - \|u_{\le L}\|^2}$.
  - `PointwiseBoundedStokesPrior`: $0 \le I \le I_{\max}$ (편광 시 $|Q|\le I$ 포함 계수 $2$) 하의 $\eta$ 상한.
  - `AngularSobolevPrior`: $\|(-\Delta_{S^2})^m f\|_{L^2} \le S_m \Rightarrow \eta \le S_m / ((L+1)(L+2))^m$ ($L=2$일 때 $S_m / 12^m$).
- `FiniteGridSampleOnly`는 **명시적으로 거부**한다(`finite_sample_cannot_bound_infinite_tail`). 반례로 $100 P_8(\mu)$는 8점 Gauss-Legendre 절점에서 잔차가 $0$에 가깝지만 실제 $L^2(d\mu/2)$ 노름은 $100/\sqrt{17} \approx 24.25$이다.
