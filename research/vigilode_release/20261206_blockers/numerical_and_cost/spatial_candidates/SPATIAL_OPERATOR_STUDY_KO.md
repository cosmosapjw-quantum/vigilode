# Lane C Part 1: 공간 연산자 후보 연구 및 유일성·장애 분석 (2026-12-06 KST)

- **단위(Unit)**: `VIGILODE-REL-BLOCKERS-20261206`
- **작업 범위**: `/home/cosmosapjw/worktrees/vigilode-release-blockers-20261206/research/vigilode_release/20261206_blockers/numerical_and_cost/spatial_candidates/`
- **사전 고정 계약**: `STUDY_CONTRACT.json` (SHA-256 `39095a98fa68ba0e7e886fef9d968ed4199670d8c9e5b6fd9c58df43dcccd8b0`)
- **평가 스크립트 및 결과**: `evaluate_spatial_candidates.py` → `SPATIAL_CANDIDATE_EVALUATION.json`
- **실행 영수증**: CPython `3.12.3`, NumPy `2.4.2`, SciPy `1.17.0`, `OMP/OPENBLAS/MKL_NUM_THREADS=1`, 결정론적 2회 실행 payload SHA-256 일치 (`13edcc6b8015352adaca3067d88acd65f29b071d30786ccc581fab8cff29cade`), 소요 시간 `2.51s` (`< 60s` 상한)
- **불변성 준수**: Rust 소스(`crates/**`) 일체 미변경, `cargo`/`rustc` 미실행, 3개 frozen MOL 게이트(`c1`, `c7`, `c2`)의 기준(`>= 1.9`), 격자 사다리, 표본-밴드(`[pi/6, 5*pi/6]`) 관측량 미변경 — **배포 중인(shipped) 연산자 기준 3개 MOL 게이트는 모두 정직하게 `FAIL`로 유지한다.**

---

## 1. 핵심 결론 (Executive Summary)

1. **반경 1(`r=1`) 공간 연산자에서는 기존 frozen MOL 게이트를 통과하는 대체 스텐실이 구조적으로 존재하지 않는다(유일성 장애 2건 증명·수치 검증).**
   - **Cartesian `r=1` 스펙트럼 유일성**: `mol_cartesian_contracts::c1_secondary_eigenvectors_are_exact`가 요구하는 cell-centred 완전 정규직교 기저(Real-DFT / DCT-II / DST-II)와 이산 고유값 $\lambda_k = \sum_a (D_a/h_a^2)(-4\sin^2(\theta_k/2))$는 $L_h$를 **유일하게** 기존 3점 스텐실(`Cand-Cart-R1-Baseline`)로 결정한다(스펙트럼 재구성 최대 상대오차 `7.52e-15`). `Cand-Cart-R1-Baseline`의 `c1` **전체 11개 케이스**(`3D [P,P,P]` `1.784948`, `3D-anisotropic-box [P,N,D]` `1.865204` 포함)와 `c7` **전체 5개 케이스**(`GrayScott 3D` `1.332808` 포함)를 독립 정확 해법으로 재현했으며, `original_observations.json`과 최대 `1.024e-11`(`c1`), `1.256e-16`(`c7`) 이내로 일치한다.
   - **Sphere `r=1` 면 컨덕턴스 유일성**: `SphereGrid`의 정확한 링 면적 $W$ 위에서 보전적·면적가중 자기수반 `r=1` 구면 연산자가 $Y_1^0 = \cos\theta$에서 정확할 조건은 모든 자오선 면 컨덕턴스를 유일하게 $C_{k+1/2} = D\Delta\phi \sin(\theta_{k+1/2})/\sin d = C^{\text{base}}_{k+1/2}/\operatorname{sinc}(d)$ (`Cand-Sphere-R1-SincScaled`)로 고정한다(최대 상대오차 `2.66e-13`). 그럼에도 $Y_2^0$ 잔차 $3\nu\sin^2(d/2)(4\cos^2\theta - 1)$는 이동하는 첫 표본 링(`39.375°, 30.9375°, 32.34375°, 30.234375°`) 때문에 `Y20` sampled-band 차수가 여전히 **`1.529384 < 1.9`로 FAIL**한다.

2. **반경 2(`r=2`) 4차/SBP 연산자는 원래 frozen `c1`, `c7`, `c2` 수렴 게이트와 `Y11` 극점 1차 계약을 모두 통과할 수 있으나, 균일 가중치 Green 장애와 6가지 2차 계약 비호환성이 명확히 드러난다.**
   - **Cartesian `r=2` 균일 가중치 Dirichlet Green 장애 발견**: 균일 셀 체적 가중치 $W = hI$를 유지한 채 내부 5점 스텐실 $(-1,16,-30,16,-1)/(12 h^2)$에 임의의 유한 폭 $K \ge 2$ 대칭 경계 블록을 붙이면, $(x, x^2)$에 대한 이산 Green 항등식이 경계 절단면에서 불변 결함 **$+1 \neq 0$**을 갖는다. 이 때문에 균일 가중치 대조군 `Cand-Cart-R2-UniformW-Poly`는 `3D [P,P,P]`(`3.051`)와 `c7` 5/5(`min 2.496`)를 통과하지만 `3D-anisotropic-box [P,N,D]`에서 **`1.841408 < 1.9`로 여전히 FAIL**한다.
   - **정확한 정수 대각-노름 SBP 후보 `Cand-Cart-R2-Central4-SBP`**: `DirichletZero` ($N \ge 4$)에 체적 보존 대각 가중치 $w_0=w_{N-1}=\frac{25}{24}h, w_1=w_{N-2}=\frac{23}{24}h$와 대칭 강성 블록 $S_{00}=-55, S_{01}=20, S_{11}=-31$을 적용하면 Green 결함이 정확히 `0`이 되며, **`c1` 11/11 전체 PASS (`min_order = 2.512710`)**, **`c7` 5/5 전체 PASS (`min_order = 2.496381`)**를 달성한다(`m=8 -> N_z=4`에서도 겹침 없이 정확 작동).
   - **구면 9점 보전·자기수반 4차 후보 `Cand-Sphere-R2-FV4`**: 자오선 Richardson 쌍-컨덕턴스 $\frac{4}{3}\mathcal{D}_d[\sin\theta] - \frac{1}{12}\mathcal{D}_{2d}[\sin\theta]$에 선형-플럭스 일관 극캡 닫힘과 4차 주기 방위각을 결합하면 모든 $N_t \ge 2$에서 **보전적·$W$-대칭·스펙트럼 음반정치**가 증명되며, 원래 frozen sampled-band `[pi/6, 5*pi/6]`에서 **5개 조화함수 전부 PASS(`min_order = 3.494864`)**하고 **`Y11` 극점 링 차수 `[0.9805, 0.9952, 0.9988]`도 `[0.8, 1.2]`를 만족**한다.

3. **그러나 `r=2` 후보는 기존 Rust 테스트/인프라의 2차 계약들과 구조적으로 충돌하므로, 단순 드롭인(drop-in) 교체는 불가능하다.**
   - ① `c1_secondary_eigenvectors_are_exact`의 하드코딩된 3점 고유값 결함(`~2.25e-2 >> 1e-10`)
   - ② `c4_c5_c6_*`의 `stencil_radius == 1` 단언
   - ③ **`certify_weighted_self_adjoint`의 Gershgorin 행-우세성 장벽**: 음의 비대각 원소(`-1/12`) 때문에 스펙트럼은 엄격히 음반정치($\lambda_{\max} \le 0$)임에도 Gershgorin 여유가 `+0.0625`(내부)~`+0.08824`(`DirichletZero` SBP 행1)로 양수가 되어 `NotDissipative` 거절
   - ④ **비균일 Dirichlet SBP 가중치 vs `helmholtz_cg` 유클리드 내적 & `c4_c5_c6_reaction` 균일 가중치 단언**: `Cand-Cart-R2-Central4-SBP`는 $W$-가중 CG에서는 기준 대비 `1.08x~1.19x`(이론 $\sqrt{4/3} \approx 1.155$) 반복으로 수렴하지만, 기존 테스트의 비가중 유클리드 CG에서는 1D `D`에서 **4.7x~5.2x 반복 폭증**(`166 vs 32`, `601 vs 138`)이 발생하며 `mol_reaction_contracts`의 `*w == grid.cell_volume()` 검사와 충돌
   - ⑤ **`LineTridiagonalPreconditioner`의 부정부호(Indefiniteness) 붕괴**: `s I - L_{r=2}`에서 $+1/(12 h^2)$ 항을 탈락시킨 삼중대각 근사 $M_{\text{tri}}$는 $s < D/(6 h^2)$일 때 최소 고유값이 $s - D/(6 h^2) < 0$으로 부정부호화되어 안전하지 않다(`n=64, s=1`에서 $\lambda_{\min}(M_{\text{tri}}) = -681.67$). 정확한 1D 라인 해법은 5중대각(Pentadiagonal/Cyclic-Pentadiagonal)을 요구하며 인수분해 FLOP `2.75x~3.22x`, 해법 FLOP `1.80x~1.86x`, CSC 비영원소 `1.79x~1.86x`, SpMV FLOP `1.80x~1.92x` 증가가 수반된다.
   - ⑥ `Cand-Sphere-R2-FV4`의 극캡 전이 링(링 1·2) 오차로 인한 전역 가중 $L^2$ 차수 저하(`Y10, Y20, Y22`: `~2.0 -> ~1.0`), 그리고 `Cand-Cart-R2-Central4-SBP`의 `DirichletZero N in {2,3}` 폴백 필요성.

---

## 2. 증명 및 수치 검증 1: Cartesian `r=1` 스펙트럼 유일성 장애 및 Baseline 완전 재현

### 2.1 스펙트럼 유일성 증명

`crates/rodas5p-integrators/src/mol/cartesian.rs`의 1D 셀 중심 격자 $x_i = (i + \tfrac{1}{2})h$ ($i = 0, \dots, N-1$), 균일 가중치 $W = h I_N$, 경계조건 $B \in \{P, N, D\}$에 대해 `mol_cartesian_contracts.rs::c1_secondary_eigenvectors_are_exact`가 지정하는 이산 모드와 고유값은 다음과 같다.

- **Periodic ($P$)**: $\theta_k = \frac{2\pi k}{N}$, 실수 cell-centred DFT 기저 $\{1/\sqrt{N}, \sqrt{2/N}\cos(\theta_k(i+\tfrac{1}{2})), \sqrt{2/N}\sin(\theta_k(i+\tfrac{1}{2})), (-1)^i/\sqrt{N}\}$
- **NeumannZero ($N$)**: $\theta_k = \frac{\pi k}{N}$ ($k=0,\dots,N-1$), **DCT-II** 정규직교 기저 $q_k(i) = c_k \cos(\theta_k(i+\tfrac{1}{2}))$
- **DirichletZero ($D$)**: $\theta_k = \frac{\pi k}{N}$ ($k=1,\dots,N$), **DST-II** 정규직교 기저 $q_k(i) = c_k \sin(\theta_k(i+\tfrac{1}{2}))$
- **공통 이산 고유값**: $\lambda_k^{(a)} = \frac{D_a}{h_a^2}\bigl(-4\sin^2(\theta_k/2)\bigr)$

스펙트럼 정리에 의해 완전 정규직교 기저 $Q_a \in \mathbb{R}^{N_a \times N_a}$와 고유값 대각행렬 $\Lambda_a$가 주어지면 대칭 연산자 $L_a$는

$$L_a = Q_a \Lambda_a Q_a^T$$

로 **유일하게 결정**된다. `evaluate_spatial_candidates.py`에서 $B \in \{P, N, D\}$, $N \in \{4, 8, 48\}$에 대해 $Q_a^T Q_a$와 $Q_a \Lambda_a Q_a^T - L_a^{(r=1)}$을 직접 검증한 결과:
- 최대 정규직교 오차: `1.050e-14`
- 최대 스펙트럼 재구성 상대오차: **`7.524e-15`**

더 나아가 `c1_secondary` 없이도, 1D 균일 격자에서 대칭·일관적 3점 스텐실 $a u_{i-1} + b u_i + a u_{i+1}$은 상수 정확성($b = -2a$)과 $x^2$ 정확성($2 a h^2 = 2 D$)에 의해 $a = D/h^2$로 유일하게 고정된다. 2D/3D에서 $\ell_\infty$ 반경 $r=1$인 비분리형 9점/27점 compact 스텐실(예: Mehrstellen)을 고려하더라도, 우변 질량행렬 $(I + \frac{h^2}{12}\Delta)$ 없이 명시적 $L_h u$로 적용하면 `c7` 반응-확산 절단오차는 여전히 2차이며 교차항 $\sin^2(\theta_x/2)\sin^2(\theta_y/2)$ 때문에 `c1_secondary`의 가법적 분리 고유값과 양립할 수 없다.

### 2.2 `Cand-Cart-R1-Baseline` 전체 11개 `c1` 및 5개 `c7` 케이스 독립 재현

이전 `20261206_frg/numerical/check_discrete_models.py`는 `3D [P,P,P]`만 독립 FFT로 재현하고 `3D-anisotropic-box [P,N,D]`는 미재현으로 남겨 두었다. 본 연구에서는 1D 고유분해 기반 Kronecker 직접 해법(`cart_solve_helmholtz_exact`)으로 **11개 `c1` 케이스 전부**와 **5개 `c7` 케이스 전부**를 독립 계산해 `original_observations.json`과 대조했다.

- **`c1` 전체 11개 케이스 최대 절대불일치**: **`1.0242e-11`** (`<= 2e-11` 기준 충족; native CG 종료허용오차 `1e-13`과 정확 직접해의 차이 수준)
- **`c7` 전체 5개 케이스 최대 절대불일치**: **`1.2555e-16`** (기계정밀도 일치)
- **핵심 미재현 케이스 확인**: `3D-anisotropic-box [P,N,D]` (`cells=[m, m, m/2]`, `m in [8,16,32]`, `L=[1,2,0.5]`, `D=[1,0.5,0.1]`)에서 정확 해법 오차는 `[0.07138517, 0.01959412, 0.00491180]`, 연속 차수는 **`[1.865204, 1.996098]`**로 native CG 결과(`1.86520356`, `1.99609825`)와 동일하게 첫 구간에서 `< 1.9` FAIL함을 확정했다. 즉, `3D-anisotropic-box`의 실패 역시 선형해법 오차가 아니라 `r=1` 스텐실의 유한-격자 공간 오차(주로 Periodic $x$-축 $N_x=8$의 4차 이상 고차항)이다.

### 2.3 `c1_secondary` 6케이스 검증 (Baseline vs Radius-2)

5점 4차 주기 스텐실의 고유값은 $\lambda_k^{(r=2)} = \frac{D}{h^2}\bigl(-4\sin^2(\theta_k/2) - \frac{4}{3}\sin^4(\theta_k/2)\bigr)$이므로, `c1_secondary`가 하드코딩한 3점 고유값 $\lambda_k^{(r=1)}$과의 상대차는 $\frac{1}{3}\sin^2(\theta_k/2)$에 달한다.

| 케이스 `(cells, BC, modes)` | `R1-Baseline` 상대결함 | `R2-UniformW-Poly` 상대결함 | `R2-Central4-SBP` 상대결함 |
|---|---:|---:|---:|
| `[48] [P] [3]` | `2.169e-14` (PASS) | `1.269e-02` (FAIL) | `1.269e-02` (FAIL) |
| `[48] [N] [3]` | `4.536e-14` (PASS) | `3.202e-03` (FAIL) | `3.202e-03` (FAIL) |
| `[48] [D] [3]` | `4.294e-14` (PASS) | `3.202e-03` (FAIL) | `2.000e-02` (FAIL) |
| `[24,20] [P,N] [2,1]` | `6.186e-15` (PASS) | `2.223e-02` (FAIL) | `2.223e-02` (FAIL) |
| `[24,20] [D,P] [1,2]` | `3.119e-14` (PASS) | `1.777e-02` (FAIL) | `1.777e-02` (FAIL) |
| `[12,10,8] [P,N,D] [1,2,1]` | `2.003e-15` (PASS) | `2.249e-02` (FAIL) | `2.249e-02` (FAIL) |
| **최대 결함 (`<= 1e-10`)** | **`4.536e-14` (PASS)** | **`2.249e-02` (FAIL)** | **`2.249e-02` (FAIL)** |

---

## 3. 증명 및 수치 검증 2: Cartesian `r=2` 균일 가중치 Green 장애 & `Cand-Cart-R2-Central4-SBP`

### 3.1 균일 가중치($W = hI$) 대칭 5점 스텐실의 Dirichlet Green 항등식 장애 정리

내부 행 $i \ge K$에서 표준 5점 4차 스텐실 $A_{i,\cdot} = \frac{1}{12 h^2}[-1, 16, -30, 16, -1]$을 따르고, 왼쪽 Dirichlet 경계($u(0)=0$)에 폭 $K \ge 2$의 대칭 경계 블록을 붙인 **균일 가중치 대칭 행렬** $A = A^T$를 고려하자(무차원 $h=1$, $x_i = i + \tfrac{1}{2}$). 만약 경계 행 $0 \le i < K$에서 $u(x) = x$ ($u'' = 0$)와 $v(x) = x^2$ ($v'' = 2$)가 모두 정확하다면, 대칭성 $u^T B v - v^T B u = 0$에 의해 경계 블록 내부 기여가 상쇄되어 다음 이산 Green 항등식이 성립해야 한다.

$$12 \sum_{i=0}^{K-1} \bigl(u_i (A v)_i - (A u)_i v_i\bigr) = 24 \sum_{i=0}^{K-1} x_i + \Bigl[(u_{K-2} v_K - v_{K-2} u_K) - 16(u_{K-1} v_K - v_{K-1} u_K) + (u_{K-1} v_{K+1} - v_{K-1} u_{K+1})\Bigr] = 0.$$

그러나 직접 전개하면 첫째 항은 $24 \cdot \frac{K^2}{2} = 12 K^2$이고, $u_i v_j - v_i u_j = x_i x_j (x_j - x_i)$를 대입한 절단면 항은 임의의 $K \ge 2$에 대해 정확히 $-12 K^2 + 1$이다. 따라서 합은

$$12 K^2 + (-12 K^2 + 1) = \mathbf{+1} \neq 0$$

으로 **블록 폭 $K$와 무관한 위상적 불변 결함**을 갖는다(`evaluate_spatial_candidates.py`에서 $K \in \{2, 3, 4, 6, 8\}$ 모두 정확히 `1.0` 확인). 따라서 균일 가중치 $W = hI$를 고수하는 어떠한 대칭 `r=2` 경계 닫힘도 $x$와 $x^2$를 동시에 정확히 만족할 수 없으며, `DirichletZero` 제조해 $g(x) = \sin(\pi x/L) e^{x/L}$처럼 $g''(0) = 2\pi/L^2 \neq 0$인 함수에서는 $O(h^2)$ 전역 오차 하한이 남는다.

실제로 균일 가중치 대조군 **`Cand-Cart-R2-UniformW-Poly`** ($L_2 = L_1 - \frac{h^2}{12 D} L_1^2$)는 `P`·`N`에서 4차(`3.05~3.99`)로 수렴하지만 `D`에서는 2차(`1.90~1.99`)에 머물러, 혼합 경계 `3D-anisotropic-box [P,N,D]`에서 `m=8 -> 16` 구간(`2.013586`) 동안 `P` 오차가 급감한 뒤 `m=16 -> 32` 구간에서 `D` 오차가 노출되며 **`1.841408 < 1.9`로 FAIL**한다.

### 3.2 정확한 정수 대각-노름 SBP 닫힘: `Cand-Cart-R2-Central4-SBP`

위의 Green 결함 $+1$을 제거하면서 총 체적 $\sum_{i=0}^{N-1} w_i = N h = L$과 양의 대각 가중치를 정확히 보존하는 최소 대각-노름 SBP 해는 경계 2셀 가중치를 $w_0 + w_1 = 2h$, $w_0(\tfrac{1}{2}) + w_1(\tfrac{3}{2}) = (2 - \tfrac{1}{24})h$로 푸는 것이다. 그 유일해와 대응 대칭 강성 블록 $S = \frac{12 h^2}{D} H A_D$는 정확한 정수/유리수로 닫힌다($N \ge 4$):

- **가중치 (`DirichletZero`, $N \ge 4$)**: $w_0 = w_{N-1} = \frac{25}{24} h$, $w_1 = w_{N-2} = \frac{23}{24} h$, 내부 $w_i = h$ ($\sum w_i = L$ 정확, Green 결함 `0.0`).
- **대칭 강성 블록 (`12 h^2 H A_D / D`)**: 왼쪽 $2 \times 2$ 블록 $S_{00}=-55, S_{01}=S_{10}=20, S_{11}=-31$, 오른쪽 대칭 미러링, 내부 $[-1, 16, -30, 16, -1]$.
- **`Periodic` 및 `NeumannZero`**: 균일 가중치 $w_i = h$를 유지한 채 $L_2 = L_1 - \frac{h^2}{12D} L_1^2$ 적용 (`NeumannZero` 행0 $[-14, 15, -1]/12$, 행1 $[15, -30, 16, -1]/12$; DCT-II 정확 대각화, $\mathbf{1}^T W L = 0$, $W$-대칭 음반정치).
- **`N_z = 4` 및 `N in {2, 3}` 에지케이스**: `3D-anisotropic-box`의 최소 격자 $m=8 \implies N_z = 4$에서는 왼쪽 2셀과 오른쪽 2셀이 겹치지 않고 정확히 `2+2` 비겹침 SBP 블록을 형성한다($\lambda_{\max} = -4.0767 < 0$, $x(L-x)$ 오차 `1.78e-15`). 반면 `CartesianGrid::new`가 허용하는 $N \in \{2, 3\}$에서는 2셀 경계가 겹치므로 `UniformW-Poly` 폴백(또는 `DirichletZero N >= 4` 계약 강화)이 필요하다.

### 3.3 Cartesian `c1` (11케이스) 및 `c7` (5케이스) 수렴 차수 비교

| 벤치마크 / 케이스 | `Cand-Cart-R1-Baseline` 차수 | `Cand-Cart-R2-UniformW-Poly` 차수 | `Cand-Cart-R2-Central4-SBP` 차수 |
|---|---|---|---|
| `c1` 1D `[P]` | `1.992, 1.998, 2.000` (PASS) | `3.938, 3.984, 3.997` (PASS) | `3.938, 3.984, 3.997` (PASS) |
| `c1` 1D `[N]` | `1.998, 2.000, 2.000` (PASS) | `3.984, 3.996, 3.982` (PASS) | `3.984, 3.996, 3.982` (PASS) |
| `c1` 1D `[D]` | `2.002, 2.000, 2.000` (PASS) | `1.991, 1.994, 1.997` (PASS) | `2.825, 2.912, 2.957` (PASS) |
| `c1` 2D `[P,P]` | `1.967, 1.993, 1.998` (PASS) | `3.766, 3.936, 3.984` (PASS) | `3.766, 3.936, 3.984` (PASS) |
| `c1` 2D `[N,N]` | `1.992, 1.998, 2.000` (PASS) | `3.936, 3.984, 3.996` (PASS) | `3.936, 3.984, 3.996` (PASS) |
| `c1` 2D `[D,D]` | `1.996, 2.002, 2.000` (PASS) | `1.962, 1.979, 1.988` (PASS) | `2.601, 2.804, 2.888` (PASS) |
| `c1` 2D `[P,D]` | `1.966, 1.993, 1.998` (PASS) | `1.993, 1.968, 1.979` (PASS) | `3.476, 2.845, 2.814` (PASS) |
| `c1` 3D `[P,P,P]` | **`1.785`**, `1.967` (**FAIL**) | `3.051, 3.760` (PASS) | `3.051, 3.760` (PASS) |
| `c1` 3D `[N,N,N]` | `1.965, 1.992` (PASS) | `3.758, 3.934` (PASS) | `3.758, 3.934` (PASS) |
| `c1` 3D `[D,D,D]` | `2.037, 1.990` (PASS) | `1.904, 1.938` (PASS) | `2.513, 2.541` (PASS) |
| `c1` 3D-aniso `[P,N,D]` | **`1.865`**, `1.996` (**FAIL**) | `2.014`, **`1.841`** (**FAIL**) | **`3.132, 2.561` (PASS)** |
| **`c1` 종합 (`>= 1.9`)** | **9/11 FAIL (min `1.784948`)** | **10/11 FAIL (min `1.841408`)** | **11/11 PASS (min `2.512710`)** |
| `c7` GrayScott 2D | **`1.782`**, `1.947, 1.986` (**FAIL**) | `3.561, 3.890, 3.972` (PASS) | `3.561, 3.890, 3.972` (PASS) |
| `c7` Brusselator 2D | `1.997, 1.960, 1.991` (PASS) | `3.885, 3.909, 3.980` (PASS) | `3.885, 3.909, 3.980` (PASS) |
| `c7` AllenCahn 2D | `1.931, 1.983, 1.996` (PASS) | `3.710, 3.926, 3.981` (PASS) | `3.710, 3.926, 3.981` (PASS) |
| `c7` SineGordon 2D | **`1.875`**, `1.969, 1.992` (**FAIL**) | `3.654, 3.912, 3.978` (PASS) | `3.654, 3.912, 3.978` (PASS) |
| `c7` GrayScott 3D | **`1.333, 1.785`** (**FAIL**) | `2.496, 3.564` (PASS) | `2.496, 3.564` (PASS) |
| **`c7` 종합 (`>= 1.9`)** | **2/5 FAIL (min `1.332808`)** | **5/5 PASS (min `2.496381`)** | **5/5 PASS (min `2.496381`)** |

---

## 4. 증명 및 수치 검증 3: Sphere `r=1` 면 컨덕턴스 유일성 장애 & `Cand-Sphere-R1-SincScaled`

### 4.1 대수적 유일성 증명

`SphereGrid`의 정확한 링 면적 $A_i = R^2 \Delta\phi \cdot 2\sin(d/2)\sin\theta_i$ ($d = \pi/N_t$, $\theta_i = (i+\tfrac{1}{2})d$) 위에서, 극점 영플럭스($C_{-1/2}=C_{N_t-1/2}=0$)를 갖는 임의의 보전적·면적가중 자기수반 `r=1` 자오선 플럭스 연산자는

$$(L_h u)_i = \frac{1}{A_i}\Bigl[C_{i+1/2}(u_{i+1}-u_i) - C_{i-1/2}(u_i - u_{i-1})\Bigr]$$

꼴로 유일하게 쓰인다. 이를 $Y_1^0(\theta) = \cos\theta$ ($\Delta_S Y_1^0 = -2\nu\cos\theta$, $\nu = D/R^2$)에 대해 모든 링에서 정확하게($A_i (L_h Y_1^0)_i = -2\nu A_i \cos\theta_i$) 요구하고 $i=0,\dots,k$까지 망원합하면,

$$C_{k+1/2}(\cos\theta_{k+1} - \cos\theta_k) = -2\nu \sum_{i=0}^{k} A_i \cos\theta_i = -2\nu R^2\Delta\phi \sin(d/2)\sum_{i=0}^{k}\sin((2i+1)d) = -2\nu R^2\Delta\phi \sin(d/2)\frac{\sin^2(\theta_{k+1/2})}{\sin d}.$$

좌변의 $\cos\theta_{k+1} - \cos\theta_k = -2\sin(\theta_{k+1/2})\sin(d/2)$로 나누면 **모든 $N_t - 1$개 면 컨덕턴스가 유일하게 결정**된다:

$$C_{k+1/2}^{\text{sinc}} = \frac{\nu R^2 \Delta\phi \sin(\theta_{k+1/2})}{\sin d} = \frac{D \Delta\phi \sin(\theta_{k+1/2})}{\sin d} = \frac{C_{k+1/2}^{\text{baseline}}}{\operatorname{sinc}(d)}.$$

`evaluate_spatial_candidates.py`에서 $N_t \in \{16, 32, 64, 128\}$에 대해 망원합 식과 닫힌식의 최대 상대오차는 **`2.659e-13`**으로 확인됐다.

이제 이 유일한 연산자 `Cand-Sphere-R1-SincScaled`를 $Y_2^0(\theta) = \frac{3z^2 - 1}{2}$ ($z = \cos\theta$, $\Delta_S Y_2^0 = -6\nu Y_2^0 = \nu(3 - 9z^2)$)에 적용하면,

$$L_h^{\text{sinc}} Y_2^0 = \nu\bigl[1.5(1+\cos d) - 3(1+2\cos d)z^2\bigr],$$
$$(L_h^{\text{sinc}} - \Delta_S) Y_2^0 = 3\nu \sin^2(d/2)\,(4z^2 - 1)$$

이 성립한다(닫힌식 최대 절대오차 `1.843e-13`). 이 $O(d^2)$ 잔차는 밴드 경계 $\theta = \pi/6$($z^2 = 3/4 \implies 4z^2 - 1 = 2$)에서 최대이므로, 표본 밴드 `[\pi/6, 5\pi/6]`의 첫 링이 $N_t = 16, 32, 64, 128$에서 `39.375° -> 30.9375° -> 32.34375° -> 30.234375°`로 비단조 이동할 때 오차 계수가 크게 튀어 **`Y20` sampled-band 차수가 `1.529384 < 1.9`로 여전히 FAIL**한다. (일반적인 전역 매끄러운 섭동 $C_{k+1/2} = C_{k+1/2}^{\text{sinc}}(1 + d^2 g(\theta_{k+1/2}))$에서도 $h(\theta) = g(\theta)\sin^2\theta$라 두면 $O(d^2)$ 오차 계수가 $E_1 = -h'/\sin\theta$, $E_2 = \frac{3}{4}(4\cos^2\theta - 1) + 3\cos\theta E_1 + 3h$로 결합되므로, 극점 영플럭스 $h(0)=0$ 아래 $E_1 \equiv 0 \implies h \equiv 0 \implies E_2 \equiv \frac{3}{4}(4\cos^2\theta - 1)$가 강제된다.)

또한 `Cand-Sphere-R1-Baseline`의 5개 조화함수 `band_errors`, `pole_ring_errors`, `weighted_l2_errors` 전부를 `original_observations.json`과 비교해 최대 불일치 **`3.131e-14`**로 완전 재현했다.

---

## 5. 후보 4: `Cand-Sphere-R2-FV4` (9점 보전·면적가중 자기수반 4차 구면 연산자)

### 5.1 구성 및 음반정치성 증명

정확한 링 면적 $A_i = R^2\Delta\phi \cdot 2\sin(d/2)\sin\theta_i$를 그대로 유지하면서, 자오선 강성 행렬 $S_\theta = W L_\theta$를 최근접 쌍-컨덕턴스 $c^{(1)}_{k}$ ($k \leftrightarrow k+1$)와 차근접 쌍-컨덕턴스 $c^{(2)}_i$ ($i \leftrightarrow i+2$)로 구성한다:

$$(S_\theta u)_i = c^{(1)}_{i}(u_{i+1}-u_i) - c^{(1)}_{i-1}(u_i-u_{i-1}) + c^{(2)}_{i}(u_{i+2}-u_i) - c^{(2)}_{i-2}(u_i-u_{i-2}).$$

이 형태는 임의의 $(c^{(1)}, c^{(2)})$에 대해 **자동으로 $S_\theta = S_\theta^T$ ($W$-대칭) 및 $\mathbf{1}^T S_\theta = 0$ (정확 보전)**을 보장한다. 가변 계수 플럭스 연산자 $\mathcal{D}_\delta[a](u) = \delta^2(a u')' + \frac{\delta^4}{24}[(a u')''' + (a u''')'] + O(\delta^6)$에 Richardson 외삽을 적용해 $O(d^4)$ 오차 전체를 소거하고 정확한 링 면적 인자 $2\sin(d/2)$에 맞추면($\text{pref} = D\Delta\phi \frac{2\sin(d/2)}{d^2}$):

- **내부 차근접 컨덕턴스** ($1 \le i \le N_t - 4$): $c^{(2)}_i = -\frac{1}{12}\text{pref}\sin((i+\tfrac{3}{2})d)$, 극캡 인접 $c^{(2)}_0 = c^{(2)}_{N_t-3} = 0$
- **최근접 컨덕턴스** ($0 \le k \le N_t - 2$): 양쪽 $c^{(2)}$가 모두 활성인 내부 면은 $c^{(1)}_k = \frac{4}{3}\text{pref}\sin((k+1)d)$, 극캡/전이 면($k \in \{0, 1, N_t-3, N_t-2\}$)은 선형 플럭스 $F_{k+1/2}(\theta) = d\cdot\text{pref}\sin((k+1)d)$를 정확히 보존하도록 $c^{(1)}_k = \text{pref}\sin((k+1)d) - 2(c^{(2)}_{k-1} + c^{(2)}_k)$로 폐합.
- **4차 주기 방위각 연산자**: 링 $i$에서 $\frac{D}{R^2\sin^2\theta_i}\frac{-u_{i,j-2}+16u_{i,j-1}-30u_{i,j}+16u_{i,j+1}-u_{i,j+2}}{12(\Delta\phi)^2}$ ($N_p < 5$ 래핑 다항식 $M_1 - M_1^2/12$ 포함).

**음반정치성 증명**: $(u_{i+2}-u_i)^2 \le 2(u_{i+2}-u_{i+1})^2 + 2(u_{i+1}-u_i)^2$와 삼각 항등식 $\sin\theta_k + \sin\theta_{k+1} = 2\cos(d/2)\sin\theta_{k+1/2}$를 적용하면 모든 내부 및 전이 면에서 $(u_{k+1}-u_k)^2$의 계수가 $\ge \text{pref}\sin((k+1)d) > 0$이므로, **모든 $N_t \ge 2$에 대해 $-u^T S_\theta u \ge 0$** (영공간은 정확히 상수 벡터 $\operatorname{span}\{\mathbf{1}\}$)이 성립한다.

### 5.2 Sphere 5개 조화함수 수렴 결과 (원래 frozen sampled-band `[pi/6, 5*pi/6]`)

| 모드 | `R1-Baseline` band 차수 | `R1-SincScaled` band 차수 | `R2-FV4` band 차수 | `R2-FV4` pole 차수 | `R2-FV4` 가중 $L^2$ 차수 |
|---|---|---|---|---|---|
| `Y10` | **`1.853`**, `2.023, 1.968` (**FAIL**) | `-1.901, -2.281, -1.656`* (**FAIL**) | **`3.847, 4.021, 3.967` (PASS)** | `1.997, 1.999, 2.000` | `0.965, 0.991, 0.998` |
| `Y20` | **`1.489`**, `2.073`, **`1.896`** (**FAIL**) | **`1.529`**, `2.070, 1.903` (**FAIL**) | **`3.495, 4.066, 3.899` (PASS)** | `1.992, 1.998, 2.000` | `0.805, 0.948, 0.987` |
| `Y11` | `1.992, 1.998, 1.999` (PASS) | **`1.701`**, `2.059, 1.913` (**FAIL**) | **`3.985, 3.996, 3.999` (PASS)** | **`0.981, 0.995, 0.999` (PASS)** | `1.982, 1.996, 1.999` |
| `Y21` | `1.994, 2.003, 2.000` (PASS) | `1.988, 2.000, 2.002` (PASS) | **`3.967, 3.995, 4.000` (PASS)** | `0.958, 0.990, 0.998` | `1.928, 1.982, 1.996` |
| `Y22` | `1.989, 1.997, 1.999` (PASS) | `1.994, 1.998, 2.000` (PASS) | **`3.972, 3.993, 3.998` (PASS)** | `1.974, 1.994, 1.998` | `0.807, 0.949, 0.987` |

\* `Cand-Sphere-R1-SincScaled`의 `Y10` 오차는 `[5.77e-15, 2.16e-14, 1.05e-13, 3.30e-13]`으로 정확 소거 후 부동소수점 반올림 잡음이 격자 미세화에 따라 $O(N_t^2)$ 스케일링으로 증가해 `log2` 비율이 음수가 된다.

**정직한 트레이드오프 기록**: `Cand-Sphere-R2-FV4`는 원래 frozen `c2` 밴드 계약(5/5 PASS)과 `Y11` 극점 1차 계약(`[0.8, 1.2]` PASS)을 모두 통과하며 극캡(링 0) 자체의 `Y10/Y20` 차수도 2차를 유지하지만, 극캡에 인접한 **전이 면($k=1$, 링 1–2, 밴드 바깥)**에서 $c^{(2)}_0 = 0, c^{(2)}_1 \neq 0$ 전이로 인한 $O(1)$ 점별 오차가 면적 $O(d^2)$의 2개 링에 놓여 **전역 가중 $L^2$ 차수가 `Y10, Y20, Y22`에서 `~2.0` → `~1.0`으로 저하**된다(반면 비대칭 극점 1차 오차가 지배적이던 `Y11, Y21`의 가중 $L^2$ 차수는 `1.87/1.85` → `1.98/1.93`으로 오히려 개선된다).

---

## 6. 6축 종합 비교표

| 후보 ID | 1. 보전 결함 (`<=1e-12`) | 2. $W$-자기수반 / 스펙트럼 NSD / **Gershgorin 인증** | 3. 경계·극점 및 Frozen 게이트 | 4. JVP / CSC (`<=1e-12`) / FD (`<=1e-6`) | 5. 반경 `r` / 내부 `nnz` | 6. 연산자·선형해법 비용 |
|---|---|---|---|---|---|---|
| **`Cand-Cart-R1-Baseline`** *(shipped)* | `7.54e-18` (PASS) | 대칭 `0.0`, NSD PASS, **Gershgorin `+0.000` PASS**, 균일 $W$ | `c1` **9/11 FAIL** (`1.785`), `c7` **2/5 FAIL** (`1.333`), `c1_sec` **PASS** | lin `2.22e-16` / `9.09e-11`, rx `4.23e-16` / `1.68e-10` (PASS) | `r=1`, `3/5/7` (1D/2D/3D) | 기준 (`1.00x`); Tri factor `4`(비주기)/`9`(주기), solve `5`/`7` FLOPs |
| **`Cand-Cart-R2-UniformW-Poly`** *(control)* | `2.66e-17` (PASS) | 대칭 `0.0`, NSD PASS, **Gershgorin `+0.0667` FAIL**, 균일 $W$ | `c1` **10/11 FAIL** (`1.841` on PND), `c7` **5/5 PASS** (`2.496`), `c1_sec` **FAIL** (`2.25e-2`) | lin `3.38e-16` / `9.72e-11`, rx `2.90e-16` / `1.99e-10` (PASS) | `r=2`, `5/9/13` (`1.67~1.86x`) | SpMV `1.80~1.92x`; CG `1.08~1.16x`; Penta factor `2.75~3.22x`, solve `1.80~1.86x` |
| **`Cand-Cart-R2-Central4-SBP`** *(primary Cart `r=2`)* | `2.66e-17` (PASS) | 대칭 `2.78e-16`, NSD PASS, **Gershgorin `+0.0882` FAIL**, **비균일 $W$ (D축)** | `c1` **11/11 PASS** (`2.513`, `N_z=4` OK), `c7` **5/5 PASS** (`2.496`), `c1_sec` **FAIL** (`2.25e-2`), `D N<4` 폴백 | lin `2.92e-16` / `1.37e-10`, rx `3.09e-16` / `1.79e-10` (PASS; rx 균일$W$ 단언 충돌) | `r=2`, `5/9/13` (`1.80~1.86x` CSC) | SpMV `1.80~1.92x`; **$W$-CG `1.08~1.19x` vs 유클리드 CG `1.61~5.19x`**; Penta `2.75~3.22x` factor |
| **`Cand-Sphere-R1-Baseline`** *(shipped)* | `1.62e-18` (PASS) | 대칭 `1.57e-16`, NSD PASS, **Gershgorin `+0.000` PASS** | `c2` band **3/5 FAIL** (`Y10 1.853`, `Y20 1.489, 1.896`), `Y11` pole **PASS** (`0.976~0.999`) | `1.11e-16` / `7.67e-11` (PASS) | `r=1`, `5` | 기준 (`1.00x`); Sphere $W$-CG `75` (`nt=16`), `396` (`nt=32`) |
| **`Cand-Sphere-R1-SincScaled`** *(obstruction witness)* | `3.14e-18` (PASS) | 대칭 `1.53e-16`, NSD PASS, **Gershgorin `+0.000` PASS** | `c2` band **2/5 FAIL** (`Y10` roundoff, `Y20 1.529`, `Y11 1.701`), `Y11` pole **PASS** (`1.000~1.006`) | `2.22e-16` / `7.18e-11` (PASS) | `r=1`, `5` (`1.00x`) | `1.00x`; Sphere $W$-CG `75` (`nt=16`), `397` (`nt=32`) |
| **`Cand-Sphere-R2-FV4`** *(primary Sphere `r=2`)* | `2.55e-18` (PASS) | 대칭 `1.46e-16`, NSD PASS, **Gershgorin `+0.0625` FAIL** (`Nt>=5`) | `c2` band **5/5 PASS** (`min 3.495`), `Y11` pole **PASS** (`0.981~0.999`), 단 $L^2$ `Y10/Y20/Y22 ~1.0` | `1.74e-16` / `9.62e-11` (PASS) | `r=2`, `9` (`1.79x` CSC @ `128x256`) | SpMV `1.89x`; Sphere $W$-CG `108` (`1.44x`), `568` (`1.43x`); Penta `2.75~3.22x` factor |

---

## 7. 2차 계약 및 선형 솔버 인프라와의 구조적 비호환성 상세

`r=2` 4차/SBP 후보가 기존 `mol_*` 계약 및 `rodas5p-integrators` 인프라에 그대로 투입될 수 없는 6가지 구체적 원인은 다음과 같다.

1. **`c1_secondary_eigenvectors_are_exact`의 3점 고유값 고정**: `mol_cartesian_contracts.rs:391`은 `-4.0 * sin^2(theta/2)`를 직접 검증하므로, 어떤 `r=2` 스텐실도 상대결함 `~1.3e-2 ~ 2.25e-2`로 실패한다.
2. **`stencil_radius == 1` 단언 및 `SpatialOrder` 열거형**: `mol_cartesian_contracts.rs:545`, `mol_reaction_contracts.rs:281`, `mol_sphere_contracts.rs:297`은 모두 `s.stencil_radius() == 1`을 단언하며, `mol/mod.rs`의 `SpatialOrder`는 `{First, Second}`만 정의한다.
3. **`certify_weighted_self_adjoint`의 Gershgorin 행-우세성 장벽 (`mol/mod.rs:515-532`)**:
   - 현재 인증기는 $(S_{ii} + \sum_{j \neq i}|S_{ij}|) / (|S_{ii}| + \sum_{j \neq i}|S_{ij}|) \le 64\varepsilon$을 검사한다.
   - 5점 4차 스텐실 $(-1, 16, -30, 16, -1)/12$는 이산 최대원리 장벽에 의해 음의 차근접 원소 `-1/12`를 필연적으로 가지므로, 내부 행의 Gershgorin 여유가 $(-30+34)/64 = +4/64 = \mathbf{+0.0625}$이며, `Cand-Cart-R2-Central4-SBP`의 `DirichletZero` 행1 `[20, -31, 16, -1]`에서는 $(-31+37)/68 = +6/68 = \mathbf{+0.08824}$이다.
   - 실제 행렬은 정확히 $W$-음반정치($\lambda_{\max} \le 0$)이지만 현행 Gershgorin 인증기는 이를 `CertificateRefusal::NotDissipative`로 거절한다.
4. **비균일 SBP 가중치와 `helmholtz_cg` / `mol_reaction_contracts` 충돌**:
   - `Cand-Cart-R2-Central4-SBP`의 `DirichletZero` 축은 $W$-대칭이지만 유클리드 대칭이 아니다($A_D \neq A_D^T$).
   - `mol_cartesian_contracts.rs:216`의 `helmholtz_cg`가 사용하는 비가중 유클리드 내적으로 풀면 CG 직교성이 깨져 반복 횟수가 급증한다: `1D D m=32`에서 `32회(W-CG)` vs **`166회(유클리드 CG, 5.19x)`**, `1D D m=128`에서 `138회` vs **`601회(4.36x)`**, `3D-aniso PND m=32`에서 `295회` vs **`419회(1.42x)`**. 반면 $W$-가중 CG는 기준(`R1`) 대비 `1.08x~1.19x`로 이론 예측 $\sqrt{\kappa_{r=2}/\kappa_{r=1}} = \sqrt{(16/3)/4} = \mathbf{1.1547}$와 정확히 부합한다.
   - 또한 `mol_reaction_contracts.rs:274`는 `[N, D]`와 `[P, N, D]` 격자에서 `*w == grid.cell_volume()`을 단언하므로 비균일 Dirichlet 가중치와 충돌한다.
5. **`LineTridiagonalPreconditioner`의 부정부호화 및 5중대각 비용 (`mol/line.rs`)**:
   - `LineTridiagonalPreconditioner`가 `W = s I - L_{r=2}`에서 $+1/(12 h^2)$ 항을 버리고 삼중대각 $M_{\text{tri}} = \text{tridiag}(-16/12, s + 30/12, -16/12)$만 취하면, 상수 모드의 고유값이 $s + (30-32)/(12 h^2) = \mathbf{s - D/(6 h^2)}$가 된다.
   - 따라서 **$s < D/(6 h^2)$**인 모든 영역에서 $M_{\text{tri}}$는 대각우세성을 상실하고 **부정부호(indefinite)**가 된다. `n=64, L=1, D=1`에서 임계 시프트는 $D/(6 h^2) = 682.67$이며, `s=1`에서 $\lambda_{\min}(M_{\text{tri}}) = -681.67$, `s=100`에서 $-582.67$, `1D-N s=1`에서 $\lambda_{\min}(M_{\text{tri}}^{-1} W) = -161.49$를 확인했다. 임계값 위(`s=1000`)에서도 $\kappa(M_{\text{tri}}^{-1} W) = 3.39$가 남는다.
   - 따라서 `r=2` 라인 전처리에는 5중대각(비주기 LU: factor `11 vs 4 = 2.75x`, solve `9 vs 5 = 1.80x` FLOPs/미지수; 주기 Woodbury rank-2: factor `29 vs 9 = 3.22x`, solve `13 vs 7 = 1.86x`) 구현이 필수다.
6. **격자 최소 크기 및 구면 전역 $L^2$ 트레이드오프**: `Cand-Cart-R2-Central4-SBP`의 `DirichletZero` 축은 $N \ge 4$가 필요하며($N \in \{2,3\}$ 폴백), `Cand-Sphere-R2-FV4`는 극캡 전이 링(링 1·2) 때문에 밴드 밖 전역 가중 $L^2$ 차수가 구역 모드에서 `~1.0`으로 낮아진다.

---

## 8. 오너 의사결정 옵션 (Frozen 게이트 약화 금지)

어떠한 경우에도 기존 frozen V11 게이트(`>= 1.9`, 격자 사다리, 표본 밴드 `[pi/6, 5*pi/6]`, `G0`)를 임의로 하향하거나 shipped `r=1` 결과를 `PASS`로 재분류하지 않는다. 현 시점의 정직한 오너 선택지는 다음 세 가지로 정리된다.

1. **옵션 A — `0.3.0-exp.2` HOLD 유지 및 현행 `r=1` MOL 모듈의 실험 범위 명시적 고정 (최소 변경)**
   - `CartesianLaplacian`, `SphereLaplacian`, `LineTridiagonalPreconditioner`, `certify_weighted_self_adjoint`와 3개 frozen MOL FAIL을 모두 원형 보존한다.
   - `r=1` 유일성 장애(Cartesian 스펙트럼 유일성, Sphere 면 컨덕턴스 유일성)를 공식 릴리즈 노트에 기록하고, MOL 모듈은 실험적(non-default) 상태와 `HOLD` 판정을 유지한다.
2. **옵션 B — 별도 사전선언 노드로 Opt-in `r=2` 4차/SBP 연산자 계열 및 v2 인프라 신설**
   - 기존 `r=1` 연산자·계약·실패 증거를 건드리지 않고, 신규 opt-in 타입(`CartesianLaplacian4Sbp`, `SphereLaplacian4Fv`), `LinePentadiagonalPreconditioner`, 스펙트럼/Cholesky 기반 NSD 인증기, $W$-가중 CG 하네스, `SpatialOrder::Fourth`를 별도 계약으로 구현·검증한다.
   - 수용해야 할 대가: CSC 메모리 `~1.8x`, SpMV `~1.9x`, 라인 전처리 인수분해 `2.75x~3.22x` / 해법 `1.80x~1.86x`, `DirichletZero` 최소 셀 수 $N \ge 4$, 구면 전이 링 $L^2$ 차수 트레이드오프.
3. **옵션 C — 오너 명시적 승인 하에 `r=1`용 v2 수렴 계약 별도 제정 (현 유닛에서는 비인가)**
   - 기존 V11 frozen 테스트와 실패 기록은 삭제·덮어쓰기 없이 보존하되, `r=1` 2차 유한체적 연산자의 실제 점근 검증을 위한 별도 v2 계약(점근 구간 격자 사다리 및 고정 연속-밴드 관측량)을 오너가 별도 단위로 승인·신설한다.
