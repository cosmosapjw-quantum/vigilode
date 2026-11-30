# 검증 프로토콜과 고정 초기 계산 행렬

이 파일의 수치 실행은 **계획**이다. 이번 작성에서 실제 수행한 계산은 첨부의 167 exact assertions와 별도 Wolfram 항등식 확인이며, 결과는 evidence/에 있다. 아래 native/allocator/benchmark 명령은 해당 node 구현 뒤 실행한다.

## 1. 재사용할 현재 근거

- [기준선 원격/source 관측](evidence/BASELINE_AUDIT.json): 관련 수치13개 파일의 동일 bytes, HEAD/tree/ref와 RC2 release 상태.
- [기존 qualification](evidence/baseline_QUALIFICATION_RESULTS.json): 특정61개 binaries에서315 passed,3 failed,4 ignored. 새 계획의 PASS가 아니다.
- [기존 test inventory](evidence/baseline_TEST_INVENTORY.txt): 재검증할 실제 binaries의 출처.
- [기존 delivery](evidence/baseline_DELIVERY_RESULTS.json): 당시 package19/19와 immutable archive. 과거 publication-pending 필드는 현재 GitHub release 관측으로 보완한다.
- [첨부 exact 재현](evidence/exact/REPRODUCTION_RESULT.json):31+22+114 assertion, 실행exit0, 원script해시와 원출력.

## 2. 초기 과학 fixture

| 노드 | Positive discriminator | Negative discriminator |
|---|---|---|
| N01 | 같은 affine 물리해/readout의 실제 K/U 표현 복원 | 추가 h, btilde 재차분, projected residual 부호 반전 |
| N02 | mass/target-used 차이를 직접 계산한 true residual | stale epoch·metric·tableau, diagonal δL/−δM 생략 |
| N03 | affine noncommuting/L≠J 및 첨부 nonlinear3-stage | point-only derivative, tube 실패, dense θ-domain 불일치 |
| N04 | positive endpoint scale 변화와 threshold equality | zero scale nonzero/NaN, clipping priority, history 누락 |
| N05 | exact/perturbed dual, signed cancellation | Hessian/dual/pairing radius 생략 |
| N06 | P≠U, singular M/regular D, physical readout mismatch | singular pencil, off-image RHS, projection-only residual |
| N07 | 고정 noncommuting family의 symbolic all-shift quotient | denominator pole, nonnormal gain, 변경된 family |
| N08 | nonlinear three-map telescope와 analytic-flow τ | missing τ의 ODE claim, duplicate defect, stale tangent |
| N09 | scalar nonlinear slab, jump, moving metric | sampled-only Jacobian, Hdot 누락, first-exit 미완결 |
| N10 | q=y²의 −1/12·−5/48, physical-event derivative b/a | grazing, coordinate domain 이탈, algorithmic rejection의 event 오분류 |
| N11 | same-candidate budget, actual guard 및 complete receipt | infeasible budget, zero RHS, stale reuse, hidden resize, fatal/retryable |
| N12 | 원 grid의 static operator/Helmholtz·conservation 근거 | original threshold/grid/norm 변경, 시간오차의 잘못된 귀속 |
| N13 | 동일 source/problem/output/achieved-error 비교 | reference unresolved, unmatched 누락, tuning/holdout 혼합 |
| N14 | 실제 offline fresh build와 source/asset identity | missing review, tampered manifest 또는 payload |

Bounds는 단순히 truth samples를 포함하는지만으로 Verified가 되지 않는다. Provider의 전체 domain·outward arithmetic을 별도로 확인한다. Exact fixture는 부호·항등식·반례의 판별 도구다.

## 3. N11/N13의 고정 12개 초기 문제

모든 initial pilot은 무차원 test ODE, forward interval [0,1], autonomous, identity mass다. 물리 단위를 갖는 실제 응용문제는 reference scales를 별도 기록한다. 아래 source는 전체 식을 소유하고 analytic derivative/domain 공급자를 제공한다. 이 유한 matrix는 generic opaque callback이나 일반 PDE 지원의 증거가 되지 않는다.

### P01–P04: affine dissipative

각각 n=1,2,4,8. j=1,…,n에 대해 λ_j=10^((j−1) mod4), q_j=1/(j+1), y_j(0)=1/j로 고정한다.

\[
\dot y_j=-\lambda_j(y_j-q_j),\qquad
y_j(t)=q_j+(1/j-q_j)e^{-\lambda_jt}.
\]

Source analytic gain과 exact/validated exponential 평가를 사용한다. Numerical exact-reference 평가의 오차는 별도로 둘러싼다.

### P05–P08: nonnormal affine

S는 superdiagonal이1이고 나머지가0인 n×n nilpotent shift다. (n,K)는 (2,4),(2,16),(4,4),(8,2)다. A=−I+KS, y(0)=e_n, y′=Ay.

\[
y(t)=e^{-t}\sum_{m=0}^{n-1}\frac{(Kt)^m}{m!}S^m e_n,
\quad
(I-h\gamma A)^{-1}=
\frac1{1+h\gamma}\sum_{m=0}^{n-1}
\left(\frac{h\gamma K}{1+h\gamma}S\right)^m.
\]

따라서 symbolic finite polynomial과 analytic inverse bound를 supplied source에서 만들 수 있다. Nonnormal gain을 determinant만으로 판정하지 않는다. n=1을 nonnormal case로 부르지 않는다.

### P09–P12: tube-valid nonlinear

각각 n=1,2,4,8. λ_j는 P01–P04와 같고 y_j(0)=1/(4j), μ=1이다.

\[
\dot y_j=-\lambda_j y_j+y_j^2,\qquad
y_j(t)=\frac{y_j(0)e^{-\lambda_jt}}
 {1-[y_j(0)/\lambda_j](1-e^{-\lambda_jt})}.
\]

초기값에서 전진해가 들어 있는 rectangle 0≤y_j≤1/(4j)를 증명하고, 실제 stage tube Q_i가 domain에 포함되는지 따로 확인한다. Analytic denominator는 [0,1]에서3/4 이상이다. Jacobian과 Hessian은 각각 −λ_j+2y_j,2다. Stage tube가 rectangle 밖으로 나가면 필요 domain을 분석적으로 넓혀 유효 bounds를 공급하거나 Unavailable을 반환한다. 참해의 invariant rectangle과 수치 stage tube는 구별한다.

## 4. 정책과 출력·오차 기준

N11의108 configurations는12 problems×3 tolerances(1e−4,1e−6,1e−8)×3 policies다. Policy0은 현재 heuristic, Policy1은 forward/guard budget, Policy2는 signed refinement를 선택적으로 더한다. 동일 initial h, max attempt, derivative permission, endpoint output schedule을 사용한다. 각 run의 literal parameters는 PILOT_MATRIX.json에 고정하고 실행 뒤 바꾸지 않는다. 기본 초기 h=1e−3, final T=1, max attempts=100000이다. 기존 solver의 validation이 더 엄격한 경우 그 실제 제한을 그대로 기록한다.

시간 오차의 primary readout은 endpoint full-state max norm을 초기 reference scale max(1,|y_j(0)|)로 무차원화한 값이다. Goal 결과는 별도로 J(y)=y_1(T)를 기록한다. Main contamination bound, embedded estimator, exact-flow error는 각각 다른 열이다. atol_j=rtol×1e−3×max(1,|y_j(0)|)를 pilot 설정으로 고정한다. 이것은 원래 G0 또는 공간 test threshold 변경이 아니다.

Reference는 위 analytic expression의 interval 또는 정밀 평가로 만들고 uncertainty를 보고한다. N13에서 요구하는 reference uncertainty는 target error의1% 이하다. 수치조건 때문에 이를 얻지 못하면 그 case를 reference_unresolved로 남긴다.

## 5. N13의 고정 qualification

Primary matrix는12 cases×3 achieved-error targets=36개다. Native arms는 RC2 baseline과 N11에서 frozen된 단일 candidate 두 개다. Tolerance grid는 1e−3,…,1e−9의7개로 고정하여 최대168 calibration runs를 수행한다. Calibration 결과를 보고 새 policy parameter를 tuning하지 않는다. Frozen candidate가 없으면 baseline-retained decision을 기록하고 개선 주장을 하지 않는다.

Matched pair는 둘 다 목표 E≤δ이고0.8≤E_new/E_old≤1.25를 만족한다. Reference floor에 닿은 경우는 floor-case로 별도 보고하며 matched 비율을 임의로 맞추지 않는다. 실패·timeout·unmatched·reference_unresolved는 전체36개의 분모에 남긴다. Whole-matrix 개선 주장은36개 모두 correctness와 matching을 충족할 때만 한다. 일부 결과는 명시한 subset에만 귀속한다.

각 qualified pair는3 warmups 이후30 paired repetitions, 실행 순서를 번갈아 배치한다. 최대2160 timed solver runs다. Per-case median paired speedup과 case aggregate median, fixed-seed(20261130) paired bootstrap10000회의95% interval을 보고한다. Improvement adoption 조건은 lower95% bound≥1.15이며 원래 correctness/fallback/accepted-step 계약도 별도로 만족해야 한다. Timing 자체가 diagnostic 조건이면 그 범위의 결론으로 표기한다.

선택적 외부 anchor는 현재 repo의 pinned CVODE 및 Hairer RADAU5 adapters, 최대2 arms×36 cases=72 runs다. 이 값은 native two-arm 속도 집계에 합치지 않는다. Source/toolchain/output·reference 조건을 확보하지 못한 anchor는 unavailable이다. 외부 comparison을 안 했는데 외부 solver 대비 우위를 주장하지 않는다.

Warm numerical hot call의 allocations/reallocations/deallocations를 모든 worker 합산으로 측정한다. 성공·rejection·retryable·fatal·fallback 각각100 attempt probes가 초기 한도다. Setup, owned returned output, JSON/trace serialization 비용은 별도와 end-to-end 양쪽으로 보고한다. 준비 후 hot call의 capacity 확장은 typed failure로 처리한다.

## 6. 실제 코드 검증 명령

고정 toolchain은 현재 workspace Rust1.94.1이다. 신규 source가 구현된 뒤 다음 형태의 focused 명령을 사용한다. Test 이름은 각 node의 proposed_paths와 일치하며, 아직 존재하지 않는 test를 이번 작성에서 실행한 것으로 표시하지 않는다.

```bash
cargo test --locked -p rodas5p-integrators --profile measurement --test frg_stage_enclosure
cargo test --locked -p rodas5p-integrators --profile measurement --test frg_guard_contract
cargo test --locked -p vigilode --profile measurement --features frg --test frg_hotloop_allocations
```

Offline 작업은 실제 vendor 경로를 지정한 `tools/cargo-offline.sh`와 `--frozen`을 사용한다. Node N14는 fresh target 및 empty CARGO_HOME에서 package의 새 FRG tests와 inherited scoped tests를 **명시적 inventory**로 실행한다. Hidden early-stop을 피하도록 여러 binaries를 평가할 때 각 exit를 보존하거나 `--no-fail-fast`를 사용한다.

원 공간 시험은 `mol_cartesian_contracts`, `mol_sphere_contracts`, `mol_reaction_contracts`다. C1은 static Helmholtz CG이며 C2/C7은 spatial operator/RHS truncation이다. 시간적분기 조절로 원래 실패를 설명하거나 고쳤다고 선언하지 않는다. 영향 source가 그대로면 이미 있는 FAIL 근거를 재사용한다.

## 7. 계획 자체의 이번 검증

```bash
python3 tools/validate_vigilode_v03_plan.py
```

이 validator는14개 node, acyclicity·reachability·final join, named ports,9개 FRG 계약 coverage, 각 R/C10, source/attachment identities, 원 실패값, pointer와 생성 view를 검사한다. Mutation probes는 cycle·missing port·sketch 유실·과거 실패 삭제를 실제 거절하는지 확인한다. 출력은 **structural/input validation**이며 scientific theorem 또는 solver PASS를 뜻하지 않는다.
