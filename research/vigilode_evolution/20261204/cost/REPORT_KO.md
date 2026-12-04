# 비용 경로 R1–R10 / C1–C10 실행 결과

**정확한 CSC 연산자 선언을 검증한 뒤 기존 Fourier backend로 내리는 opt-in 경로를 구현·채택했다.** H08의 같은 요청 출력·오차 조건에서 generic sparse LU 대비 paired 시간비는 fresh 10.9244, reuse 12.0141이었다. 이 결과는 상수계수·스칼라·주기 경계의 선언이 실제 행렬과 정확히 일치하는 이번 경로와 이 host에 한정된다. Production default, ARK43 tableau, 원래 연구 DAG와 G0 판정은 바꾸지 않았다.

## 1. 실제 변경과 적용 범위

crates/vigilode/src/imex_spatial.rs에 공개 생성자
SeparableImexLinear::from_checked_sparse_periodic_diffusion을 추가했다.
입력은 원본 SparseLinearPart, cells, rates, SpatialRows다. Case ID·참조해·과거 속도를 runtime 선택에 사용하지 않는다.

- 1D/2D/3D, 각 축 길이≥2, axis0-fastest, 모든 축 periodic, 상수 스칼라 확산만 선언한다.
- rates=κ/(Δx)²의 단위는 1/time이다. 완전한 CSC 형상·계수·필수 이웃·대각 균형을 검사한다.
- 두 칸 축에서는 같은 이웃에 대한 두 기여를 2r로 합친다.
- 1 ULP 차이도 거절한다. Explicit zero와 omitted zero의 의미는 같다.
- 대각 원소와 여섯 개 이하 edge rate의 exact real 합을 TwoSum expansion으로 검사한다. 단순 f64 합의 반올림으로 constant mode가 바뀌는 경우 거절한다.
- 잘못된 선언에 대해 다른 solver로 몰래 바꾸지 않는다. Caller가 generic sparse backend를 유지할 수 있다.

**공개 grid의 좌표·cell measure는 unit index-cell 기준이다.** rates만으로 원래 물리적 길이·cell volume을 복원할 수 없다. 공간 적분·가중 adjoint/관측량에는 caller가 보존한 물리적 geometry를 사용해야 한다. 이것은 동일한 semidiscrete L을 다른 좌표 자료구조에 표현한 것이며, physical measure를 추론하는 API가 아니다.

기존 SeparableImexLinear, SeparableStages, DeclaredKernel, BoxKernel/RustFFT를 실제 실행 경로로 재사용했다. 기존 생성자·native step·controller·output 공식은 그대로다.

## 2. 유도와 검산

THEORY_COST.md에 R1–R10 전체를 연결했다. 주기 stencil에 대해
λ_k = −4 Σ_a r_a sin²(πk_a/n_a),
Wσ = I−σL,
x = Q* diag[(1−σλ_k)^−1] Qb
를 직접 유도했다. r_a≥0, σ≥0이면 Wσ의 모든 exact-real eigenvalue는 1 이상이므로 ||Wσ^−1||₂≤1이다. 원래 CSC에 대한 residual ρ=b−Wσ x̃는 ||x̃−x||₂≤||ρ||₂를 준다. 이 대수적 결과는 floating FFT의 인증 오차 한계가 아니다.

정확한 음성 witness도 보존했다. Rates[0.1,0.2]와 rounded diagonal−0.6000000000000001의 exact f64-real row sum은 −1/18014398509481984이다. 현재 생성자는 이 descriptor를 거절한다. 향후 δI를 정확히 분리하는 확장은 가능하지만 이번에는 실행하지 않았다.

R7 Python 검산은 여섯 shape의 Fourier mode/독립 direct-DFT resolvent 78개와, seeded exact-expansion 대 Fraction 비교 2,048개를 완료했다. 최대 mode defect는 6.335631925934363e−14였다. 첫 reference mode의 큰 위상각 때문에 발생한 검사 실패를 보존하고, 같은 mode를 정수 modulo phase로 계산하도록 고쳤다. 검사 threshold나 mode 집합을 늘리지 않았다.

Native 9개 계약 검사가 통과했다. 여섯 shape와 네 shift에서 원래 CSC true residual 및 sparse-LU 해와의 차이를 검사했고, 조건은 상대량 <2e−11이었다. σ=0, repeated/changed shifts, exact initial/constant mode, false declaration 및 backend hot loop allocation도 검사했다.

## 3. 같은 실제 오차에서의 비용

Final source cohort는 accuracy preflight003의 native 4회와 campaign001의 native 80회, 합계84회다. 모두 유효했고 final fixture1개도 frozen H08과 일치했다. Campaign80회는 72 plain calls(두 lifecycle 각각 3warmup+15paired blocks×2arms), callback4회, allocation4회다. Audit8회 모두 같은 arm의 plain trajectory bits와 native work가 일치했다.

각 timed block에서 실행 순서를 번갈아 측정했다. 표의 R은 exp(median(log(Tdirect/Tchecked)))이며, CI는 10,000 bootstrap(seed20261204)이다. 두 arm 중앙시간의 단순 비와 구별한다.

| Lifecycle | Direct median | Checked median | Paired R | 95% CI |
|---|---:|---:|---:|---:|
| Fresh | 19.764239 ms | 1.787325 ms | 10.924437 | [10.595959, 11.452567] |
| Reuse | 18.014013 ms | 1.489324 ms | 12.014061 | [11.885016, 12.162055] |

Fresh는 caller backend/workspace setup을 charge한다. Reuse는 동일 backend/workspace의 prime 호출과 출력을 보존하고 두 번째 solve를 측정한다. 두 lifecycle 중앙값을 서로 나누어 cache 효과로 읽지 않는다.

두 arm은 accepted15/rejected0, RHS90, shifted solve75, top-level L apply15이었다. direct_factorizations=15라는 기존 counter는 spectral 경로에서는 changed-shift preparation을 뜻한다. 동일 counter 값이 동일 arithmetic cost라는 뜻은 아니다.

| 항목 | Generic sparse | Checked periodic |
|---|---:|---:|
| 요청시각 최대 상대L2 error E | 3.374693399565669e−8 | 3.3746933986103614e−8 |
| Reference proxy d | 3.851722180935185e−13 | 동일 |
| Strict comparison target | 1e−6 | 1e−6 |
| 전체 pair (E+d)/(E−d) 상한비 | 1.0000228276376795 | 같은 pair |

양쪽 E+d≤target, d≤target/100, lower error>0, interval ratio≤1.25를 만족했다. **Global target1e−8을 달성했다는 뜻은 아니다.** 두 경로는 수치 오차가 매우 가깝지만 bitwise 같은 trajectory는 아니다.

## 4. 할당과 실제 병목

아래 byte 수는 alloc/alloc_zeroed 요청 bytes와 realloc의 새 요청 bytes를 합한 누적 volume이다. Old realloc bytes를 빼지 않았다.

| Lifecycle | Allocation requests: direct→checked | Requested byte volume: direct→checked |
|---|---:|---:|
| Fresh | 5,841 → 87 | 14,543,144 → 369,770 B |
| Reuse | 4,902 → 27 | 7,132,117 → 137,767 B |

Native unit test의 backend apply/prepare/solve loop는 setup 이후 첫 prepare를 포함해 Rust heap 요청0이었다. 전체 integration에는 requested output과 내부 초기화의 할당27회가 남는다. Foreign allocations, peak live bytes, RSS는 미측정이다.

단일 fresh callback audit에서 prepare는 14.491949ms→0.001183ms, solve는 4.042524ms→0.363926ms였다. Reuse에서는 prepare12.576495ms→0.000772ms, solve3.809856ms→0.364470ms였다. 이 audit의 시간은 plain speed ratio에 넣지 않았다. 새 backend에서 driver/observer residual은 약1ms로 남으며, 이 항목은 stage/vector/controller/norm/output/계측의 혼합값이다.

원래 generic backend는 이미 symbolic와 numeric/solve scratch를 보존한다. 반복 allocation의 구체적 기작은 pinned faer0.24.4 supernodal numeric LU가 매 refactor마다 local contribution-work vectors를 만드는 데 있었다. 이번 변경은 dependency를 수정하지 않고, 정확한 구조가 있는 연산자에서 그 numeric factorization 자체를 기존 spectral inverse로 대체한다.

## 5. 검증·실패 보존·source identity

- test_green001: native9/9 PASS; 이후 비용 source 변경은 unit index-grid metadata에 관한 public documentation 두 줄뿐이다.
- build003: final1248 Rust/Cargo input hashes before/after unchanged, 실제 두 consumer binary 빌드 성공.
- preflight003 + campaign001: preserved Mathbox v2 manifest completed, --root 검증 유효. 최종 native/source/binary hashes unchanged.
- 7개 corruption controls를 lifecycle별 수행했다: 출력단축, NaN state, wrong clock, native failure, cost변조, null clock, malformed native object를 모두 거절했다.
- 첫 cost build 시 sibling accuracy lane의 trait import가 아직 없어서 library build가 실패했다. test_attempt001로 보존하며 cost feature red로 간주하지 않는다.
- Valid cost red는 새 constructor 부재의 compiler E0599이다.
- Consumer build001의 peers import/ApiPermissions Default 오류와 corrected build002를 모두 보존했다.
- Mathbox preflight002 launcher는 contract execution_artifacts와 반복 --input의 self-input 누락으로 native 실행 전에 거절되었다. Launcher source와 receipt를 보존했고 preflight003에서 교정했다.
- 초기 build002 preflight001의4native+fixture1도 별도 보존했다. 따라서 이번 cost lane 전체 실제 profile invocations는88회, fixture는2회이며, 초기 preflight는 final timing에 섞지 않았다.

Final binaries:
- rdi_evo_cost: be215cfba4bfb53a022b50325f318afac59a72a46786400b23fd580228fcfbe2
- rdi_evo_cost_alloc: fd513aa785cd35ce6157c45fc282b07265a49e4556549c6bbdd3625c0a13f011

Toolchain은 rustc1.94.1 / cargo1.94.1이다. 이전 profile003의1.99.0 시간과 pooling하지 않았다. Core2, numericalthreads1, measurement profile, call120s·8GiBAS. Campaign rawstdout/stderr는27,859,747bytes를 gzip 보존했다. Shared host의 loadavg는 시작[14.8320,14.2690,12.9146], 종료[14.9385,14.3101,12.9424]였고 SMT sibling은 예약하지 않았다. Paired CI는 이 실행 조건의 반복 변동을 기술하며 host 일반화 보증이 아니다.

## 6. 판정과 후속 연결

현재 native constructor를 **implementation-verified** opt-in cost 경로로 채택한다. 실제 H08 비용 이득은 위 유한 범위에서 **numerically checked**다. Fourier 구조·SPD inverse bound와 exact coefficient admission 연결은 **derived**다.

공간적으로 가변인 coefficient, spherical geometry, 비주기 경계, 반응항·coupling 또는 unbalanced diagonal descriptor에 이 결과를 일반화하지 않는다. 기존 spatial modules의 다른 명시적 capability는 후속 mutation 후보가 될 수 있으며, 해당 operator identity와 original residual·same-error cost를 각각 증명/측정해야 한다. 원래 error/timing evidence와 이번 known-case 결과를 새 heldout으로 재표기하지 않는다.

C9 parent review는 constructor의 coefficient/required-edge/duplicate-neighbor/expansion 계약, unit-index limitation, 캠페인의 정확도 gate·paired order·audit 분리를 직접 확인했고 blocking native finding이 없었다. C10은 현재 보고서·재현 명령·raw evidence·typed outcome을 parent 통합에 인계한다. Commit/push/backup/remote verification은 parent closeout에서 처리한다.
