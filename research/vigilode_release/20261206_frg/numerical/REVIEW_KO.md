# B4 numerical/API primary pass — 2026-12-06 KST

## 판정과 범위

원격 `/home/cosmosapjw/vigilode`, commit `472004029d72fbf2b9d6fd2f0ff73c1b5ec2ea7a`의 기존 full-gate 실패를 읽었다. 이번 lane은 읽기 전용 C1–C3이며 원격 source 변경, Cargo 실행, push를 하지 않았다. 한 번의 고정 범위 Mathbox 실행으로 세 MOL 실패의 주요 수치를 독립 재현했다. 원래 acceptance, tolerance, ladder, raw evidence와 G0는 바꾸지 않았다.

**결론:** separable dense 실패에는 현재 API와 오래된 양성 테스트의 옵션 충돌이라는 구체적 원인이 있다. 세 MOL 실패는 현재 관측량과 이산식에서 실제로 나오는 유한-grid 오차를 반영한다. 이를 temporal solver 구현 버그로 고칠 근거가 없다. 원래 frozen finite-grid qualification은 계속 FAIL이며, 차수의 점근적 설명만으로 PASS가 되지 않는다.

| 항목 | 발견 | 근거 상태 | 현재 조치 |
|---|---|---|---|
| exact separable dense | 새 default WFilteredEnforce와 Off만 허용하는 양성 경로 충돌 | implementation inspected; native fix untested | 정확히 그 양성 subcase에 Off를 명시하고 unsupported regression 보존 |
| 3D periodic Helmholtz | independent FFT solve도 native CG와 같은 1.784948 order | derived, numerically checked | CG/solver 교체로 해결되지 않음; 기존 FAIL 유지 |
| reaction RHS | 시간적분 없이 spatial residual 자체가 동일한 미달 order | implementation inspected, numerically checked | 반응식·interleaving bug 증거 없음; 기존 FAIL 유지 |
| sphere Y10/Y20 | grid마다 band 안 첫 표본이 이동하여 normalized max의 계수가 변함 | derived, numerically checked | 고정 연속 관측량을 추가 진단하되 frozen sampled-max gate 대체 금지 |
| anisotropic Helmholtz | coarse 첫 쌍 1.86520, 다음 1.99610 | native evidence inspected; independent reconstruction unresolved | 원인 일반화하지 말고 FAIL 유지 |

## 1. Exact separable dense API

읽은 경로:

- `crates/vigilode/tests/imex_frg_router_contracts.rs`, 함수 `d_a2_frg_pencil_selects_s04_dc1_on_mild_periodic_2d_and_supports_dense_output`.
- `crates/vigilode/src/options.rs`: `InteriorError::default()`는 `WFilteredEnforce`.
- `crates/vigilode/src/routing_a3.rs`: `SeparableVerifiedPaired` + dense는 `Rodas5p::solve_separable_allow_dense`로 dispatch.
- `crates/vigilode/src/solve.rs`, `solve_separable_allow_dense`: `opts.interior_error != Off`이면 `Unsupported::SeparableDenseInteriorControl`을 callback 전에 반환.
- `crates/vigilode/tests/prepared_sparse_interior_contracts.rs`, `separable_dense_router_refuses_unsupported_control_before_callbacks`: `WFilteredEnforce`와 `Enforce` 각각 정확한 Unsupported 및 callback 0회를 요구하고 Off 실행은 허용한다.

실패 양성 test는 `dense_opts`에 `dense_output: true`만 넣고 나머지를 default에서 가져온다. 그러므로 exact separable subcase는 정확하게 현재의 거절 조건에 들어간다. 이는 dense polynomial이 계산되어 정확도에서 실패한 사례가 아니다.

최소 제안은 `router_test_proposal.patch`다. exact separable subcase에만 `InteriorError::Off`를 명시하고 test 문서에 endpoint-only control이라는 범위를 적는다. Mild S04와 strong 3D의 enforce 기본값, production 기본값, refusal guard, 외부 dense-error `<1e-3` assertion은 유지한다. 이 변경으로 **interior error control을 구현했다고 주장할 수 없다**. 해당 기능이 릴리즈 요구라면 별도의 구현과 증명이 필요하다.

부모가 실행권을 부여한 뒤의 한정 native 검증은 양성 router test와 기존 refusal regression이다. 성공 전에 implementation-verified를 주장하지 않는다. sourcehash 고정 fixture 검사는 다른 lane 소유다.

## 2. Cartesian Helmholtz: 공간 오차와 선형해법 오차의 분리

`src/mol/cartesian.rs::CartesianGrid::laplacian_at`는 cell-centred 3점 중심차분을 축마다 합한다. Periodic wrap, Neumann ghost=u, Dirichlet ghost=-u이며 rates는 D/h²이다. `tests/mol_cartesian_contracts.rs`의 제조해는 축별 `exp(sin(2πx/L))` 등의 곱이고 `(I-L_h)u_h=f_h`, `f_h=u-Δu`를 CG로 푼다.

3D periodic frozen errors는 `[0.08491466995120063, 0.02464107987947439, 0.0063042856034745435]`, grids `[8,16,32]`, orders `[1.7849483342823311,1.966660682702479]`다. CG true residual은 3.58e-15, 4.87e-14, 9.28e-14로 공간 오차와 크게 분리된다.

독립 FFT diagonalization에서 각 축 discrete eigenvalue는 `-4 n² sin²(π k/n)`다. Fourier 성분별로 `1-Σ λ_k`로 나누는 직접해를 사용했으며 native CG를 사용하지 않았다. 얻은 오차와 native 오차의 최대 차이는 **1.13052e-14**였다. 동일한 finite-grid order 실패가 선형해법을 바꿔도 남는다.

중심차분의 Taylor 식 `D_h²u=u''+h²u''''/12+O(h⁴)`는 충분히 매끄러운 고정 함수에 대한 점근식이다. 유한 h에서 `E_h=C h²+D h⁴+…`의 successive ratio가 반드시 1.9 이상이라는 결론은 따라오지 않는다. 주어진 coarse grid의 실패는 실제이며, 점근식 설명이 원래 finite-grid 계약을 지우지는 않는다. 특히 anisotropic mixed-BC case는 원래 데이터에서 coarse 1.86520과 다음 1.99610을 확인했지만 이번 독립 재계산 대상에는 넣지 않았다.

## 3. Reaction RHS: 제조해와 실제 모델 식 일치

`src/mol/reaction.rs::Kinetics::reaction`, `TwoSpecies::apply_into`, `AllenCahn::apply_into`, `SineGordon::apply_into`와 test의 연속 RHS를 비교했다. Gray–Scott, Brusselator, Allen–Cahn, sine–Gordon 식과 species interleaving은 일치한다. 여기서는 시간적분을 실행하지 않으므로 adaptive controller나 dense output 정확도가 원인이 될 수 없다.

제조해 `a=Π exp(sin(2πx_j/L_j))`, `b=Π exp(sin(2πx_j/L_j+1))`에 동일한 periodic 중심차분을 독립 적용했다. 모든 원래 ladder와 모델에서 native normalized errors가 최대 **2.03505e-14** 차이로 재현됐다.

| 모델 | dimensions | frozen consecutive orders |
|---|---:|---|
| Gray–Scott | 2 | 1.782387, 1.947152, 1.986253 |
| Brusselator | 2 | 1.996619, 1.960395, 1.991296 |
| Allen–Cahn | 2 | 1.930516, 1.982880, 1.995732 |
| sine–Gordon | 2 | 1.875368, 1.969009, 1.992259 |
| Gray–Scott | 3 | 1.332808, 1.784938 |

오차 분자의 diffusion residual과 grid별 exact-RHS maximum을 사용하는 분모가 모두 유한 grid에 의존한다. 원래 결과는 현재 수학적 정의에서 재현된다. Gray–Scott3D가 향후 더 fine한 grid에서 어떤 순서로 점근영역에 들어가는지는 이번 검사로 입증하지 않았다. Fine-grid 진단을 하더라도 frozen 실패를 삭제하거나 ladder를 교체해서는 안 된다.

## 4. Sphere: 이동하는 관측 표본의 정확한 영향

`src/mol/sphere.rs`는 latitude-ring finite-volume flux를 사용한다. `d=π/n`, `θ_i=(i+1/2)d`, `ν=D/R²`, `sinc d=sin d/d`라고 두면 axisymmetric mode의 이산 연산자는

`L_h f(θ)=ν/[2 d sin(d/2) sinθ] × {sin(θ-d/2)[f(θ-d)-f(θ)]+sin(θ+d/2)[f(θ+d)-f(θ)]}`

이다. 이는 native의 face-length/cell-area 계수를 대입한 것이다. `Y10=cosθ`를 직접 대입하면

`L_h Y10=-2ν sinc(d) cosθ`.

따라서 frozen sampled-band normalized error는

`E_n=(1-sinc d) max_{θ_i∈[π/6,5π/6]}|cosθ_i| / cos(d/2)`.

`Y20=(3 cos²θ-1)/2`에 대해서는 `z=cosθ`라 놓고

`L_h Y20=ν sinc(d)[1.5(1+cos d)-3(1+2cos d)z²]`.

Exact residual는 `ν[A(d)+B(d)z²]`이고 `A=1.5 sinc(d)(1+cos d)-3`, `B=9-3 sinc(d)(1+2cos d)`다. 전개하면 `A=-(5/4)d²+O(d⁴)`, `B=(9/2)d²+O(d⁴)`이다. 따라서 고정 band 위 residual은 2차이나, frozen maximum의 표본 위치가 각 grid에서 같지는 않다.

북쪽 band 안 첫 cell centre는 n16/32/64/128에서 **39.375°, 30.9375°, 32.34375°, 30.234375°**다. 이 비단조 표본 이동은 Y20의 `[1.489467,2.072691,1.896228]` slope를 정확히 설명한다. 닫힌식과 native band errors의 최대 차이는 Y10 2.12e-14, Y20 3.83e-14였다.

추가 진단으로 같은 닫힌 residual을 연속적인 고정 band `[π/6,5π/6]`에서 최대화하고 연속 `max|Y|=1`로 정규화하면 Y10 orders `[1.997914,1.999479,1.999870]`, Y20 `[1.992024,1.998006,1.999502]`가 나온다. 이는 **새로운 관측량**이며 기존 gate에 끼워 넣지 않았다. Pole-ring first-order 허용범위와 원래 통과 여부는 그대로 보존한다.

## 5. 첨부 FRG/HoTT 자료의 적용과 한계

`theory/IMPLEMENTATION_CONTRACTS.md`는 표현 identity, 모델·시간·관측량의 index, 별개 consumer의 보존을 요구한다. 이 원리를 여기서는 실질적으로 두 곳에 적용했다.

첫째, dense interpolation readout과 interior error enforcement는 별개 consumer다. 양성 테스트에서 Off를 명시하는 것은 지원되는 interpolation 계약을 검사하는 것이며, 이를 continuous ODE error certificate로 승격하지 않는다.

둘째, 각 mesh의 sampled-band maximum `q_n`과 고정 연속 band maximum `q`를 같은 관측량으로 취급하지 않는다. 수치적으로 더 좋은 slope를 보이는 q로 q_n을 바꾸는 것은 표현 보존이 아니라 관측 계약 변경이다. 이 때문에 새로운 닫힌식 결과는 설명/진단으로 남기고 원래 FAIL을 보존했다. 첨부의 consumer-preserving quotient와 representation transport는 이 구분의 이론적 설계 근거지만, 이 파일은 새 HoTT formal proof나 범용 convergence theorem을 주장하지 않는다.

## 6. 다음 최소 단위

1. 부모가 지정한 isolated worktree에서 router positive subcase만 수정하고 두 targeted native tests를 실행한다. 둘 다 통과하면 이 API-test mismatch 한 건만 resolved로 분류한다.
2. MOL frozen FAIL은 release blocker로 유지한다. 현재 stencil을 그대로 두면서 threshold 하향, case 삭제, ladder 교체, coarse point 배제로 green을 만들지 않는다.
3. 원래 finite-grid 계약을 충족하는 다른 operator를 연구하려면 별도 사전선언 실험으로 분리한다. stencil radius, weighted self-adjointness, conservation, all-BC behavior, JVP/Jacobian consistency, 전체 비용을 함께 보존해야 하므로 이번 최소수리에 섞지 않는다.
4. 추가 fixed-observable/order diagnostics는 과학적 분류를 강화할 수 있지만 원래 qualification의 대체품으로 사용하지 않는다.

## Evidence and skill context

실행: `contract.json`을 실행 전에 고정, `check_discrete_models.py`, `original_observations.json`을 입력으로 선언, `run_001/result.json` 생성. Runner status completed, exit0, 독립 manifest validator valid. CPython3.12.16, NumPy2.3.5, randomness 없음, 시간30s/CPU15s/1core/1thread/주소공간1GiB/log128KiB 상한. Native source 변경 없음.

`skill_context_used`: physmath-research-loop1.3.0 SKILL; CODING_LOOP C1–C3; POLICY_INTEGRATION (one primary verification, frozen criterion preservation); mathbox computation-audit4.0.0 and runner v2; attached IMPLEMENTATION_CONTRACTS and DECISIONS. AGENTS.md의 기존 W1–W6 완료, 자동 wave07 금지, G0/production/frozen evidence 보존 경계를 따른다.
