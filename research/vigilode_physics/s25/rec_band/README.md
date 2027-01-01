# S25 — REC v2와 순열 대역 RODAS5P

VigilODE S25 연구 예제의 `rec-band` 모드는 실제 REC v2 이력에 B2 자유 전파·편광·산란 연산자를 적용한다. B5와 같은 matrix-free RODAS5P(ColumnTestedDoubling) 및 순열 대역 RODAS5P(Slices)를 함께 실행한다. 선택형 경로이며 라이브러리, B5, G3, production 기본 설정과 release 판정은 유지한다. 기준 커밋은 `2b7198993eec5e9a9da80c9484f22d6a4a88e870`이다.

## 식과 입력

G3에 내장된 126개 매듭과 원본 `rec_full_epoch_ionization_table_v2.json`의 SHA-256 `c8f397c2ccfdd7901db71f60ecb1a835c85e8a803463107827dc38fb6e2c230e`를 사용했다. REC의 기준 FLRW 배경에서 $N=\ln[10001/(1+z)]$, $dN=H\,dt$, $N\in[0,6.1659179292530935]$이며 $z$는 10000에서 20으로 감소한다. 원본의 monotone_pchip 선언에 따라 $x_e$, 고유 수소 수밀도 $n_H$ [m⁻³], $H$ [s⁻¹]를 각각 N에 대해 보간한다. G3의 선형 광학깊이 진단과는 보간 규약이 다르다. 범위 밖으로 외삽하지 않는다.

$$
\frac{dy}{dN}=\left(\frac{c k}{a_\parallel H} B+\Sigma S+\frac{x_e n_H\sigma_T c}{H} C\right)y,
\quad \Sigma=\epsilon\cos(2N),\quad a_\parallel=\frac{\exp(N+\epsilon\sin(2N)/2)}{10001}.
$$

$k$는 공변 파수로 표에 적힌 Mpc⁻¹ 값을 m⁻¹로 환산한다. 1 Mpc = 3.085677581491367×10²² m, $c=299792458$ m/s, $\sigma_T=6.6524587321\times10^{-29}$ m²다. 시간 편미분은 각 항의 계수를 N에 대해 직접 미분해 계산한다. 주 시험은 $\epsilon=0$이고, reversal은 동역학 피드백을 생략한 $\epsilon=0.01$의 진단용 전단이다. 초기값은 $I_0=1$, $I_2=-0.5/\sqrt5$, 나머지는 0이다. 기존의 축대칭·비경사·유한 L 절단을 유지한다.

$I_L,\ldots,I_0,Q_2,\ldots,Q_L$ 순열에서 B, S, C의 반대역폭은 각각 1, 2, 3이다. 서로 겹치지 않는 열을 7개 그룹으로 묶어 각 기저행렬을 조립한다. 원래 B2에서 유도한 작용과 조립 행렬의 원소별 일치는 L=2,3,4,6,14,32,64에서 시험한다. 대역 행렬과 벡터는 현재 2 ≤ L ≤ 64에 한정한다.

## 독립 검증과 비용

`check.py`는 원본 JSON을 직접 읽고 SciPy PchipInterpolator로 계수와 미분을 재구성한다. Rust 행렬을 읽지 않고 m=0,2 정규화 연관 Legendre 기저에 −iμ와 (2−6μ²)+(3/2)μ(1−μ²)∂μ를 64점 Gauss–Legendre 적분으로 투영하며 위상은 i^ℓ이다. 두 기준 적분기 Radau와 DOP853은 동일한 독립 투영을 공유하며 매듭마다 재시작한다(rtol=2×10⁻¹², atol=2×10⁻¹⁵). 순수 산란은 $\tau=\int \tilde\nu\,dN$과 두 감쇠 모드 $e^{-\tau}, e^{-0.3\tau}$의 해석해를 쓴다. 전 구간 $\tau=1342.79001699978$이고 12점·24점 광학깊이 적분 차이는 2.28×10⁻¹³ 이하다. Rust와 SciPy의 매개변수·미분 차이 $\max |\Delta x|/(1+|x|)$는 1.84×10⁻¹⁵ 미만이었다. Radau–DOP853 최대 차이는 1.86×10⁻¹² 미만, 순수 산란 Radau–해석해 차이는 7.60×10⁻¹⁴ 미만이었다.

오차 E는 126개 매듭, 125개 중간점과 초기층 19개 시각에서 모든 2L 성분과 기준해 사이의 최대 절대차다. Rust 경로는 같은 출력 시각에 스텝을 맞췄다. rtol=10⁻ᵖ, atol=10⁻³ rtol, p∈{6,7,8,9}, 첫 스텝 0.002, 최대 시도 40000회다. 각 방법에서 E ≤ 10⁻⁸을 만족한 가장 빠른 측정 설정을 선택했고 두 방법에서 같은 p가 선택됐다. 1회 예열 후 순서를 번갈아 바꾼 8쌍의 시간 중앙값을 비교했다. 측정은 초기화, PCHIP·대역 조립 및 해 저장을 포함하며 디스크 I/O를 제외한다. CPU 4 단일 스레드, AMD Ryzen 9 5900X, Linux, rustc 1.100.1, measurement profile의 공유 호스트 기록이다.

| 조건 | L | p | MF → 대역 (ms) | 대역 E | MF/대역 |
|---|---:|---:|---:|---:|---:|
| FLRW k=0.001 | 14 | 6 | 5.369 → 1.716 | 9.06e−9 | 3.13 |
| FLRW k=0.001 | 32 | 6 | 9.838 → 3.527 | 9.06e−9 | 2.79 |
| FLRW k=0.003 | 14 | 8 | 12.260 → 3.858 | 1.34e−9 | 3.18 |
| FLRW k=0.003 | 32 | 8 | 19.859 → 7.324 | 2.03e−9 | 2.71 |
| 전단 반전 k=0.001 | 14 | 6 | 6.426 → 1.872 | 8.87e−9 | 3.43 |
| 전단 반전 k=0.001 | 32 | 6 | 12.142 → 4.026 | 8.87e−9 | 3.02 |
| 순수 산란 | 14 | 6 | 1.590 → 1.592 | 3.06e−9 | 0.998 |
| 순수 산란 | 32 | 6 | 2.511 → 3.278 | 3.06e−9 | 0.766 |

선택한 수송 조건 48쌍에서 대역 풀이가 모두 빨랐다. 순수 산란 대조에서는 I₀가 정확히 보존됐으나 속도 개선이 없었다. 그 경우와 일반 문제의 기본 선택은 바꾸지 않는다. 비교는 이 유한 계층·출력 일정에서의 시간 적분과 비용에 한정된다. 연속 시간 오차 상한, 각도 절단 인증, 저적색편이 재이온화 및 완전한 결합 우주론에 대한 판정은 포함하지 않는다.

## 재현

저장소 루트에서 실행한다. REC_JSON은 고정 SHA의 REC v2 원본 파일이다. RUN은 새로 생성할 폴더 경로다. 쓰기 가능한 별도의 HDD 빌드 폴더를 사용한다. 원 측정에서는 직전에 컴파일한 바이너리를 직접 실행하고 nice=16을 사용했다.

```bash
export OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 RAYON_NUM_THREADS=1 MKL_NUM_THREADS=1 CARGO_INCREMENTAL=0
cargo +stable build --offline --locked --profile measurement -p rodas5p-integrators --example physics_s25
nice -n 16 taskset -c 4 "$CARGO_TARGET_DIR/measurement/examples/physics_s25" rec-band "$RUN"
python3 -B research/vigilode_physics/s25/rec_band/check.py "$REC_JSON" "$RUN"
cargo +stable test --offline --locked --profile measurement -p rodas5p-integrators --example physics_s25 -- --test-threads=1
```

`time.csv`에는 모든 시도와 작업량, `scores.csv`에는 설정별 오차, `matches.csv`에는 동일 기준의 비교, `references.csv`에는 기준해 대조, `witness.json`에는 원자료 해시와 환경이 있다. 실행 중 생성되는 `traj.csv`는 case, l, p, arm, n 뒤에 I₀… I_L 및 Q₂… Q_L을 저장한다. 채점 궤적은 rep=0에서 수집했고 다른 모든 반복도 유한성·종료·출력 일정·작업 카운터를 확인했다.
