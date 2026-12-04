# VigilODE 수학 모듈의 소비·융합·ablation 지도

기준: commit `a890b8c9f7f68765897f9856f6bcdceb74cb943e`. 이 문서는 9개 crate의 수학적 기능을 source-inspected 범위로 묶는다. 전체 tracked Rust 파일 inventory와 정적 참조는 coordinator의 전수 자료가 파일 단위 완전성을 담당한다. 아래 표는 **이름이 존재한다는 사실을 새 solver 소비/효과 증명으로 승격하지 않는다.** 기존 소비 경로는 읽은 소스의 호출/공개 interface이며, 이번 wave에서 실행 검증했다는 뜻이 아니다.

“모든 모듈 융합”의 실행 가능한 의미는 모든 모듈을 target/domain/consumer/ablation 후보에 연결하고, 전제와 target이 호환되는 조합을 탐색하는 것이다. 모든 모듈을 한 step에 동시에 넣으면 서로 다른 order·mass·source·output 전제가 충돌한다.

## 1. 통합 인터페이스

Source contract는 방정식과 시간·상태·물리 norm·경계조건·도함수 권한·epoch를 소유한다. Stage contract는 raw-U 또는 canonical-K의 단위, 실제 operator, RHS, stage dependencies, main/embedded/dense readout을 소유한다. Candidate generator는 근사값을 만들고, acceptance observer는 원 문제의 residual/error를 계산한다. Consumer는 이 둘을 실제 native trajectory/API에 연결하고 전체 비용을 계량한다.

입출력의 등가성 종류를 먼저 선택한다.

- **원 algebra 보존 최적화**: 같은 rounding 순서를 유지할 수 있으면 bitwise endpoint/output/work parity를 비교한다. 순서가 달라지면 exact algebra equality와 roundoff/true-residual를 별도로 확인한다.
- **새 수치 알고리즘**: 같은 source·physical norm·requested clock에서 error curve와 stability/order를 비교한다. 서로 다른 steps/RHS가 자연스러우므로 bitwise 동일성을 요구하지 않는다.
- **특정 observable/goal**: full-state 대신 goal을 평가하려면 그 목표를 독립 context로 고정하고 reconstruction·dual·replay 비용을 포함한다.
- **고정 모델 certificate**: source-owned 증거는 해당 모델/branch/epoch에 한정한다. callback metadata만 바꿔 generic solver 증거로 만들지 않는다.

## 2. 수학적 그룹과 실제 소비 경계

표의 경로 접두사: C=`crates/rodas5p-core/src`, I=`crates/rodas5p-integrators/src`, V=`crates/vigilode/src`, K=`crates/rodas5p-krylov/src`, Q=`crates/vigilode-coupled/src`.

| 그룹 | 현재 모듈과 계산 대상 | 확인한 소비 경로·융합 위치 | 필요한 ablation 및 판정 |
|---|---|---|---|
| M01 Stage algebra·계수·방향 구간 | C/coefficients, directed, frg_imex_algebra; H1 typed DOPRI/RODAS/ARK evaluator | H1 one-step evaluator; ARK tableau→I/imex_rosenbrock. raw-U↔K 변환과 color/source 종류가 접속면 | 원 tableau/graph와 mutation 대조; stage/main/embedded/dense 각각; noncommuting·zero partition·nonautonomous. Order4 screen은 원 G0의 4.8차 기준을 대체하지 못함 |
| M02 기존 IVP drivers·dense·controller | I/sequential, adaptive, dopri5, dopri5_dense, rodas5p_fast/fast_dense/fast_small/matrix_free_fast, imex_rosenbrock, bdf, radau, w5_frozen, integrate; V/explicit, solve | V/api_policy의 실제 execute 경로와 driver별 original controller | 동일 family·동일 output/control 정책에서 비교. Dense on/off·sample/retain·landing 분리. 기존 방법 자체는 보호 baseline이며 섞었다고 새 order가 생기지 않음 |
| M03 낮은 stage depth·Peer·혼합 변형 | I/low_depth_row, ppsw1, ptsw2b, rdi_mixed, stage_batch, block | LowDepthRowKind native JVP-only ROW; PPSW1 opt-in order5 Peer; PTSW2B order2 control; H2 Richardson additive graph | 실제 graph depth/span·all stage costs·variable-step history·reject recovery. PTSW2B를 G0 후보로 승격하지 않음. H2 stiff 실패를 초기화하지 말고 회귀 witness로 재사용 |
| M04 Krylov·재활용·예측 | K/gmres*, lgmres*, gcrodr, block_gmres, shared_basis, secant_preconditioner, stage_interval_certificate, workspace, accounting; I/sabr, rodas5p_lagged | SharedBasis.solve_shifted 및 current-W/GMRES stage clients. 현재 operator에 대한 residual을 최종 권위로 유지 | reset/within-attempt/cross-attempt, basis 크기, orthogonalization, refresh를 한 축씩 변경. Iteration 감소뿐 아니라 JVP·orthogonalization·allocation·prepare·wall 포함 |
| M05 Sparse·banded·bordered·graph Schur | C/sparse_direct, bordered, low_rank_bordered; I/stage_clients, source_owned_graph_schur, rdi_bordered_imex; V/low_rank_endpoint, graph_schur, routing_a2 | GraphSchurStageClient는 원 RODAS W에 적용; LowRankStageClient와 BorderedImexLinear는 원 residual 후 fallback | direct same-W vs structured vs structured+fallback. Setup·symbolic reuse·rank/graph discovery 비용 포함. Pattern identity·numeric shift·model epoch 변화를 따로 검사 |
| M06 Resolvent transport·shared shift·invariant reduction | C/resolvent_transport, shared_shift_jet, shared_shift_policy, complex_shift_jet, invariant_module | CayleyTransport는 I/rodas5p_lagged에서 소비. InvariantModulePlan은 core example 소비; 일반 integrator 소비는 별도 구현 의무 | 같은 shift/cold factor/full current factor와 비교. Drift·non-dissipative·complex gamma·rank deficient witnesses. Cayley 식은 dissipativity 가정; current residual이 없는 stale factor 승인 금지 |
| M07 Polynomial quotient·conditioned resolvent | I/polynomial_resolvent, conditioned_polynomial; C/warp_cubic; Q/trace_quotient | declared full-space polynomial 관계 및 cubic pencil/모든 복소근 trace를 계산하는 opt-in kernel | 원 full-space solve/직접 trace와 대조, 관계 defect·multiplicity·branch·scaling 포함. 임의 JVP를 몇 번 probe해서 polynomial identity를 추정한 것으로 승인하지 않음 |
| M08 Exponential·phi action·polynomial bases | C/polynomial_action, leja_action, leja_setup_work, laguerre_adjoint, taylor_phi, taylor_phi_total, nonnormal_certificate/observers, transform_bound, matrix_functions, polynomial_router; I/exponential, adaptive_exponential | Polynomial router가 Leja/Laguerre/Chebyshev를 같은 fused phi target에서 호출. 여러 core CLI/example 소비가 있으나 일반 IVP에 자동 이식되지 않음 | 동일 sum(phi_k(hA)w_k)에 cold/warm table·basis·degree·full bound를 비교. Symmetric/nonpositive와 general nonnormal domain 분리. Taylor truncation estimate와 total rounding certificate 분리 |
| M09 Current-target residual·source ownership | C/residual_gain, n01_source_owner, n01_affine_owner, n01_mass_action_owner; I/n01_frozen_source_bundle, n01_mass_action_client, frg_attempt | Source/callback 동시 생성 N01 frozen bundle, current operator-bound private witness | stale time/state/epoch, swapped RHS/J, application rounding, residual sign/scale fault. 같은 원 모델 대조. Stage forward bound를 global IVP certificate로 사용하지 않음 |
| M10 Stage perturbation·dual·inner allocation | I/frg_stage_enclosure, frg_guard, frg_stage_dual, frg_inner_budget, frg_discrete_goal; C/frg_connection; V/causal_budget | Frg inner-budget Pilot은 실제 stage consumer. Causal budget은 explicit callback-bound contract/example. Discrete goal은 bounded sealed scalar/fixed-grid family | uniform vs sensitivity-weighted tolerance. Dual/transpose/setup/true residual 비용 포함. Main/embedded·finite stage error/LTE/global goal 구분. Generic nonlinear/adaptive trace certificate는 미구현 범위 |
| M11 Continuous residual·전체 오차 예산 | I/frg_reconstruction_goal, affine_transport, physical_error_budget, causal_majorant, generic_verified, global_budget, gray_scott_verified, outward_certificate, certification | integrate_verified_residual의 staged trial→whole tube→commit; global_budget의 post-run replay | 기존 local estimator vs 모델-bound verified path의 정확도·총 work, signed growth vs conservative growth. Spatial truncation·query rounding·jumps를 빠뜨리지 않음 |
| M12 Source-declared 좌표·modal·Lawson | I/quotient_flow, chart_transport, frg_adapters; V/cofactor_chart, oscillatory_chart, lawson, modal_rodas5p, adaptive_modal | LawsonDopri5: damped-rotation residual; solve_modal: declared independent rates; carrier/cofactor 공개 kernel | 원 physical coordinates와 같은 output/norm에 비교, transform cost·reconstruction error 포함. Chart regularity·singular limit·large damping·oscillatory phase 검사. 모드 endpoint 전송에 dense/stage 기능을 가정하지 않음 |
| M13 Collective·packet·저랭크 물리 source | I/collective_model, collective_direct, collective_rodas5p, packet_window, packet_trajectory, packet_work, damped_packet, nonlinear_homotopy, actual_k_homotopy; C/damped_moments | CollectiveRodas5pWorkspace는 원 8 stage+block/rank2 factor. Packet/homotopy는 source-bound 별도 후보 및 certificate | 동일 독립 모드 초기값·평균·전체 모드, setup/FFT/moments/reconstruction/certificate 비용; 평균만 맞는 low-rank 오류 검출. Packet estimate와 outward total 범위 구분 |
| M14 Coupled nonlinear stage·continuation·homotopy | Q/solver, adaptive, algebra, raw_step, causal, residual_first, rhs_homotopy, certified_fastfirst, nonlinear_be, coupled_inverse_be, n01_derivative_free, structural_mean_field, cyclic_closure; I/homotopy*, fixed_point_continuation, directional_quadratic, quadratic_branch | coupled_step는 frozen JVP를 유지한 original raw-U 후보; MeanField는 exact declared affine reduction; derivative-free BE/implicit-RK auxiliary stage는 별도 target | 원 full stage residual·physical target·all attempted work. BE order1과 RODAS8 target 구분. Anderson/continuation on/off 및 원 Picard 대조, contraction 및 source domain 검증 |
| M15 RETRO dictionary·Green·temporal CRT·jets | C/retro_dictionary, retro_dictionary_sources, warp_cubic; I/retro_green, retro_causal, retro_temporal, retro_nonlinear, retro_foundation, retro_portfolio | V/retro_research opt-in reexports; original discrete/continuous residual로 후보 승인, portfolio는 승인 권한을 바꾸지 않음 | dictionary vs direct coefficient, ordered scan vs temporal CRT, forecast on/off, cumulative original IC/residual. Discrete recurrence 인증을 continuous-IVP 인증으로 바꾸지 않음 |
| M16 Fourier–Volterra path·실제 nonlinear invariant | I/fourier_path_candidate, fourier_path_certificate; Q/trace_certificate | FFT predictor와 independent noncyclic original RHS certificate | direct convolution vs FFT, formal polynomial axis/physical time 구분, padding/conjugation faults, invariant leaf·full physical coordinates·setup 포함 |
| M17 Dense event·hybrid reset | I/affine_event_certificate, retro_event_poly, retro_physical_event, retro_hybrid_reset; V/affine_events, polynomial_events, events, hermite_splice | accepted native dense packet→represented polynomial roots 또는 physical event enclosure; native reset/restart 별도 | endpoint-preserving dense corruption, multiple/grazing roots, wrong-clock, jump/reset. Exact represented polynomial root와 actual physical root를 분리; splice order는 correction 크기 가정 확인 |
| M18 DAE·mass·constrained evolution | I/retro_dae_init, retro_dae_evolution; V/dae_evolution; C/frg_connection 및 source-owned mass interfaces | semi-explicit index1 branch initialization, native mass/Schur reduced trajectory, separate point projection·whole slab bootstrap | identity-mass limit, algebraic constraint, branch crossing, inconsistent IC, whole-slab vs point projection. Opaque singular M의 index 추론이나 generic DAE 해법으로 자동 확대하지 않음 |
| M19 Method of lines·물리 격자 | I/mol/{line,cartesian,sphere,advection,reaction}, gray_scott, conservative_remap; V/spatial, release_mol | MolOperator의 declared 1D/2D/3D Cartesian BC, sphere FV, reaction/advection/diffusion; DiffusionGrid problem 및 JVP | 각 공간 차원/BC/species layout을 strata로 유지. Temporal refinement와 spatial refinement 분리. 면적 가중 mass·constant mode·anisotropy·advection sign·positive conservative remap |
| M20 Separable spatial linear algebra | V/spatial/{separable,longitude,preconditioner,portfolio}, imex_spatial | SeparableStages→DeclaredKernel→SeparableImexLinear/SeparableBlockImexLinear. Periodic box FFT, sphere longitude FFT+meridional Thomas | full complex vs paired-real/Hermitian; same original W/residual/mass identity. RHS-only 일반 문제에 symmetry를 추론하지 않음. Prime/setup/factor workspace·all shifts·mode endpoints 비용 포함 |
| M21 Spatial goal/adjoint/replay | V/spatial/{adjoint,shifted_adjoint,shifted_adjoint/residual,primal_replay} | source-bound terminal covector, actual native shifted stage client, SpatialPrimalReplayPlan | primal-only vs goal-weighted vs goal+replay, transpose preconditioner/dual cache cold/warm. Goal error와 full field error 분리, sphere measure transpose 확인. 실제 총 work 이득 없으면 채택 보류 |
| M22 Composite/route/automata·budget policy | I/g3_composite_fastlane, imex_exponential_fastlane, routing, native_gates, unified_screen/gates, g1/g2/g3/g4 gates, path_controller; V/hybrid_automaton, switching, selection, registry, routing_a1/a2/a3, margin, work_model, execution_policy, api_policy | G3/FRG actual DOPRI/CurrentW/SharedPhi candidate routing, live SwitchingSolver와 별도 FSM oracle | fixed strongest arm, composite, probes off/on, dwell/abstention. Selector 비용·failed pilot·fallback·epoch/rollback 포함. Wrapper switching은 genuinely mixed stage candidate와 별도 family |
| M23 Transaction·parallel prefix·native client boundary | I/transaction, transactional_q1_q2, stage_target, raw_stage_target, client_stage, stage_clients, parallel, adaptive_output; V/session, split_forcing, explicit_ensemble | original stage client target, accepted state와 trial scratch 분리, source-pure forcing precompute, independent ensemble | rejection 후 state/cache/output cursor, change h/source/output, callback side effect, serial vs parallel arithmetic; RHS/linear solve causal order 보존 |
| M24 Native hybrid companion | `crates/vigilode-hybrid/src/{kernel,native}.rs` | solve_trajectory의 실제 native driver 연결; 별도 companion crate | 동일 source/output와 native baseline; route 변경 또는 stage target 변경인지 우선 분류. 이름만으로 RDI fusion에 포함시키지 않음 |
| M25 정확도·공정 비용·외부 adapter | `rodas5p-fair-ab`와 `vigilode-bench`의 adapters, references, output admissibility, metrics, paired receipts/timing, scientific corpus, FFI, source identity, allocation; `rodas5p-cli` 연구 consumers | 실제 native/외부 arms·paired work-precision·schema. 기존 profile example/campaign과 접속 | parser/native 실패·external internal counter 차이·same-error 미충족·incomplete output negative controls. FFI/언어/JIT/setup 비용과 외부 alloc 미측정 null 유지 |
| M26 기반 수치·인프라·역사적 연구 gate | C/matrix, norms, binary_scaling, operator, solver_types, error, hash, work; crate lib/prelude/config/record; I/audit2*, scientific_validity*, v38d*, policy_redesign*, comparator fidelity | 모든 수학 consumer의 공통 도구 및 opt-in historical experiment entry | overflow/underflow·finite values·norm scaling·source identity·work counter 검증. Historical benchmark code는 새 mathematical module 소비 증거가 아님 |

## 3. 전수 범위의 의미와 남은 소비 의무

9개 crate는 `rodas5p-core`, `rodas5p-krylov`, `rodas5p-integrators`, `vigilode`, `vigilode-coupled`, `vigilode-hybrid`, `rodas5p-fair-ab`, `vigilode-bench`, `rodas5p-cli`다. Source export와 핵심 module headers, 고위험 target 경계, 대표 호출 지점을 직접 읽었다. 파일 inventory의 정적 참조는 import/문서/테스트/실행 호출을 구분해야 한다. 미사용 모듈은 “candidate building block; native consumer unverified”로 남기며, 이미 활성화됐다고 쓰지 않는다.

특히 `leja_phi_action_enclosed_with_workspace`의 실제 내부 소비는 core `polynomial_router`이고, `joint_phi_action`은 CLI 연구 프로그램에도 나타난다. 이것을 full IVP driver에 들어갔다고 해석하면 안 된다. `InvariantModulePlan`은 standalone example이 확인됐고, `frg_discrete_goal`은 source export/계약 테스트 수준이었다. 반면 CayleyTransport는 `rodas5p_lagged`에, collective direct algebra는 `collective_rodas5p`에 연결된다. 이 차이가 새 consumer 구현 우선순위다.

## 4. 첫 후속 fusion wave의 구체적 조합

### F1: 원 stage를 보존하는 비용 경로

M02 + M04 + M05 + M06 + M20. DOPRI/ROW/ARK의 stage 방정식은 유지하면서 target-current shifted solve, symbolic/factor workspace, near-shift transport 및 recycle 축을 비교한다. 비교는 fixed tableau의 원 residual·accepted clock·requested output에서 이루어진다. 먼저 현재 H08 prepare/alloc 병목을 실제 개선한 뒤, 새로운 arithmetic이 들어가는 shift transport를 별도 후보로 평가한다.

### F2: 정확한 readout과 내부 오차 경로

M01 + M02 + M09 + M10 + M11 + M17. PreparedSparse의 실제 interior control을 native 소비에 연결하고 main/embedded/dense 관측을 분리한다. Sensitivity budget 또는 dual은 domain과 목표를 고정한 ablation으로 추가한다. Off만 실행하면서 WFiltered로 보고하는 경로를 fixture로 유지한다.

### F3: genuinely mixed stage 탐색

M01 + M03 + M04 + M08 + M10. DOPRI stage graph, RODAS exact-J/W 항, fixed-L IMEX 분할의 공통 StageIR에서 **새 계수/교차 coupling**을 생성한다. 직접 계수 혼합은 order를 보존하지 않으므로 colored-tree/시간미분/embedded/dense 의무를 먼저 해결한다. 현재 H2 Richardson 실패와 order4 ARK의 한계를 초기 screening에 포함한다. Scalar stability만으로 nonlinear order5를 선언하지 않는다.

### F4: source-structured 응용 경로

M07 + M12 + M13 + M14 + M15 + M16 + M18 + M19 + M21. 각 모델에서 algebraic quotient·carrier·low rank·temporal/packet/DAE 구조를 사용하되 원 physical observable로 재구성한다. 최소 하나의 실제 native consumer와 최소 하나의 원 방식 ablation을 먼저 만든다. ODE/1D/2D/3D/sphere를 하나의 평균 점수로 숨기지 않는다.

각 조합은 후보 family다. 최종 알고리즘은 증거가 좋은 조합에서만 생성한다. 원 scope에 맞지 않는 모듈을 강제 활성화하는 목표는 두지 않는다.

## 5. 공간·물리 해석의 고정점

Cartesian finite-volume는 cell-centered, x-fastest, 종간 interleaving convention과 axis별 BC를 보존한다. Diffusivity 단위는 length²/time이다. Sphere는 longitude periodic, 정확한 ring area, 극의 길이 0 face에서 zero flux다. Nonzonal field의 첫/마지막 pole ring은 기존 source가 **1차 공간 정확도**를 기록한다. Away-from-poles 2차와 global conservation/weighted symmetry를 혼동하지 않는다. Time integrator order 개선으로 이 공간 오차가 사라지지 않는다.

Conservative remap은 measure-coordinate의 cell integral을 재배치하는 별도 kernel이다. Photon number 등 물리 measure를 바꾸거나 ODE driver state resize를 자동 지원한다고 해석하지 않는다. Adjoint transpose와 물리 error norm도 같은 measure를 사용해야 한다.

## 6. 후보별 필수 소비 receipt

각 후보는 다음 정보를 가진다: exact source/recipe/implementation identity; equation/domain; consumed module API; native consumer path; mathematical obligations; original residual/output observer; derivative permissions; output clock/norm; on/off ablation; expected failure witness; finite resources; cold/warm boundary; total cost; current evidence status. Missing native consumer는 unimplemented, missing proof는 unresolved, unsupported domain은 typed refusal로 표현한다. 이 receipt가 있어야 “기존 고등수학을 실제 사용했다”는 주장을 할 수 있다.
