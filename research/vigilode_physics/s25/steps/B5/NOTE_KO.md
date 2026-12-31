# B5 노트 · 실제 VigilODE RODAS5P 경로 연결 및 정련 대조

- `b5_bianchi_rodas5p.rs`는 `BianchiIGenerator`를 비자율 `OdeProblem` (`autonomous = false`, 해석적 `jvp` 및 `partial_t(t, u) = A_dot(t) u`)에 연결해 실제 VigilODE `RODAS5P` 경로로 적분한다.
- 4개 영역 검증: `shear_reversal` ($\sigma_\parallel(t) = 0.5\cos(2t)$), `zero_shear_flrw` ($\sigma_\parallel=0, H=0.3$), `weak_scattering` ($\nu=0.2$), `strong_scattering` ($\nu=25.0$).
- 시간 정련($L=14$ 고정, $p \in \{6,8,10,12\}$)과 차수 정련($p=12$ 고정, $L \in \{6,10,14,20\}$)을 별도로 기록하고, 독립 두 편광 방향공간 오라클(`Jones` 중첩행렬 + `Legendre` 콜로케이션 미분행렬 + `Radau`, $N_\mu = 60, 80, 100$)과 대조했다.
- 명시적 거부 계약(`BianchiRefusal`): 음의 산란률, 비양의 척도인자, 기울어진/비축대칭 플래그, 미지의 초기 고차 꼬리, 차수 상한 초과(`L>64`) 시 즉시 거부한다.
- 다음 단계: Track `C1`에서 동일 저차 초기값에 다른 고차 꼬리를 붙인 반례와 `InitialTail` 타입 분리를 검증한다.
