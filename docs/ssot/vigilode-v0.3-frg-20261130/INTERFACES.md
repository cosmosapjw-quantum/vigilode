# 제안 인터페이스와 실제 소스 경계

이 파일은 **미구현 API 명세**다. 현재 존재하는 API와 새 제안은 아래에서 구분한다. 기존 타입의 필드·변형을 재사용할 수 있는지는 N01/N02의 실제 source mapping으로 확정하고, 의미가 같을 때 별도 중복 타입을 만들지 않는다. 이름·단위·evidence 의미를 변경하면 DAG의 해당 consumer 계약도 같은 revision에서 갱신한다.

## 1. 관찰한 현재 진입점

| 현재 source | 실제 역할 | 차기 변경 seam |
|---|---|---|
| `crates/rodas5p-integrators/src/sequential.rs::sequential_matrix_free_step_with_inner_forcing_and_residual_accounting` | 실제 protected K-stage, inner forcing, residual accounting | 현재 attempt의 stage values·true residual·work를 borrowed view로 전달 |
| `crates/rodas5p-integrators/src/integrate.rs::sequential_matrix_free_adaptive_inner` | controller, rejection rollback, output clipping, receipt 소비 | step 결과에서 FRG diagnostic를 버리지 않고 선택적 consumer로 연결 |
| `crates/rodas5p-core/src/residual_gain.rs` | `LinearTargetId`, `FrozenMetric`, `GainEvidence`, `VerifiedCorrection` | 기존 identity·metric transport·증거 상태를 재사용 |
| `crates/rodas5p-core/src/norms.rs` | iteration WRMS와 endpoint zero-scale 의미 | 현재 predicate와 scale에 맞춘 guard wrapper |
| `crates/vigilode/src/release_endpoint.rs` / `release_mol.rs` | RC2 endpoint portfolio와 source-owned MOL dispatch | N11의 별도 opt-in frontend; 기존 선택은 유지 |

현재 inner step은 `CoreResult<InnerForcedStepResult>`를 반환하며 `step`, `stage_forcing`, `resolution`을 갖는다. Adaptive inner 호출의 `.map(|report| report.step)`에서 추가 자료가 축약된다. 새 연결은 이 위치에서 실제 attempt identity와 borrowed evidence를 보존해야 한다. 현재 protected function은 direct factorization 및 explicit shifted-matrix preconditioner를 거절한다. FRG 통합도 그 계약을 유지한다. 근거: baseline commit의 해당 두 source 및 [source mapping](inputs/FRG_HANDOFF/work/source_mapping.md).

## 2. 공통 데이터 의미 — N02 소유

| 제안 이름 | 고정 의미/필드 |
|---|---|
| `AttemptContext` | source/model/operator epoch, state/equation space ID, t/h, M/L/pencil ID, actual tableau/readout ID, reference units, frozen metric ID, callback domain, arithmetic semantics |
| `StageResidualView` | stage index와 `rhs_target-D*khat`의 vector/norm enclosure, 각 target-used discrepancy owner, 실제 evaluation work |
| `WitnessView<T>` | T의 값 또는 enclosure, 기존 GainEvidence와 호환되는 evidence state, domain, target identity, arithmetic, 근거 위치 |
| `MissingWitness` | `TargetMismatch`, `StaleEpoch`, `MetricMismatch`, `DomainUncovered`, `GainUnavailable`, `DerivativeUnavailable`, `ArithmeticUnverified`, `ResourceExhausted` 중 구체 원인과 stage/port |
| `CenterRadius` | scalar observable identity, signed center, nonnegative enclosing radius, reference/domain/evidence; 모든 평가 rounding 포함 |
| `DefectPort` | run/attempt 또는 slab/target/readout/defect identity, 유일 injection owner, magnitude 또는 signed pair와 evidence |

`WitnessView<T>`는 인증 표시용 wrapper만 구현해서 완료할 수 없다. 기존 witness가 제공하는 부등식과 domain을 실제로 재검증/전달하는 constructor만 `Verified`를 생성한다. Point f64 diagnostic은 `Estimated`다. Exact rational 식을 f64로 평가한 결과에도 rounding enclosure가 필요하다.

자료구조는 setup에서 capacity를 확보하고 hot loop에서는 immutable view와 mutable scratch를 빌린다. Trace string formatting, JSON serialization, heap-backed proof document 생성은 hot loop 밖에서 수행하되 그 비용은 end-to-end 측정에 포함한다.

## 3. 계산 인터페이스 — 수학 I/O가 규범

아래 함수명은 노드의 proposed interface 명칭을 통일한다. 괄호의 인자는 의미 있는 입력 이름이며 이 명세 자체가 Rust 컴파일을 통과했다는 뜻은 아니다. Concrete Rust ownership/lifetime은 각 노드의 C3에서 이 의미 계약과 현재 타입을 유지하는 형태로 정한다.

| owner | 제안 operation | 반환과 분기 |
|---|---|---|
| N02 | `bind_attempt(target_id, epoch, tableau_id, norm_id, h, callback_domain)` | 불변 AttemptContext 또는 구체 ContextError |
| N03 | `enclose_stages(context, residuals, derivative_provider, scratch)` | ordered StageEnclosure 또는 최초 missing leaf |
| N03 | `readout_bound(stage_enclosure, actual_row, theta_domain)` | main/embedded/dense identity가 분리된 OutputContamination |
| N04 | `certify_selected_guards(context, endpoint_bounds, actual_predicates, retained_history)` | Preserved(action), Overlap(predicate set), Invalid(reason) |
| N05 | `signed_readout(context, stages, derivative_bounds, row, goal_covector, approximate_dual, scratch)` | CenterRadius와 실제 additional work, 또는 forward fallback |
| N06 | `connect_computed_vectors(source_context, target_context, state_map, equation_map, readouts, vectors, residuals)` | common physical readout의 connection result |
| N07 | `apply_declared_closure(context, shift, rhs, output, scratch)` | original-space residual을 통과한 action과 conditioning/evidence 상태 |
| N08 | `compose_discrete_goal(reference, grid, contexts, local_defects, tubes, tangents, dual, terminal_goal)` | global center/radius 또는 reference-specific missing witness |
| N09 | `enclose_reconstruction_goal(reconstruction, ode_provider, slab_provider, metric_path, candidate_tube, dual, goal)` | continuous center/radius 또는 TubeFailure |
| N10 | explicit coordinate/event fixture adapter | finite-step defect 또는 saltation+domain+remainder obligation |
| N11 | `allocate_inner_budget(ctx, gains, budget, scratch)` | Feasible(targets), NeedRefinement(reason), Fallback(reason) |
| N11 | `attempt_into(ctx, policy, callbacks, workspace, output_buffers)` | actual status/partial prefix/work/FRG evidence를 보존한 receipt |

N05가 제안한 residual-budget candidate는 local gain의 수학적 입력이다. 실제 solver 정책과 후보 채택의 owner는 N11이다. N08/N09는 각각 완전한 global result를 만들며 서로의 일부 좋은 항만 골라 합성하는 operation은 정의하지 않는다.

## 4. 차기 public opt-in — N11에서 구현, N13/N14에서 채택 판정

제안 facade 파일은 `crates/vigilode/src/frg_endpoint.rs`다. 공개 export를 `frg` Cargo feature 아래에 둔다. `frg` feature는 기존 default feature에 추가하지 않는다. Low-level contract 모듈은 직접 호출할 때만 동작한다.

```rust
// Proposed names/shape; implementation and compile validation belong to N11.
pub enum FrgMode { Off, Observational, Certified }
pub struct FrgEndpointOutcome {
    pub base: EndpointOutcome,
    pub frg: FrgRunReport,
}
```

`FrgRunReport`의 의미 필드는 mode, requested output/reference, actual evidence level, missing witnesses, accepted-prefix coverage, guard/goal results, work deltas, stop reason이다. Typed `FrgSolveError`는 기존 partial outcome과 실제 work receipt를 보존할 수 있어야 한다. Callback이 이미 수행된 뒤 실패했다면 그 비용을 버리지 않는다.

| mode | 숫자 경로 | 주장과 실패 의미 |
|---|---|---|
| Off | 기존 RC2 dispatch | 새 provider 호출 없음; baseline output/status/work regression |
| Observational | 기존 선택 + 허용된 추가 계측 | 인증으로 선택을 바꾸지 않음; 추가 callback이 필요하면 replay/derivative 권한 확인; diagnostic 비용 계수 |
| Certified | declared domain에서 필요한 bound 사용 | 요청한 claim의 모든 leaf를 요구; 부족하면 typed Unavailable 또는 명시적 uncertified base outcome. Successful solver와 successful certificate를 분리 |

`Certified` 요청을 단순히 기존 solver의 `success=true`로 충족하지 않는다. 사용자가 fallback base outcome을 허용한 옵션일 때만 그것을 반환하며 `requested_certificate_satisfied=false`를 보존한다. Default Off와 기존 `ReleaseEndpoint::solve`의 서명·지원 범위를 바꾸지 않는다.

## 5. 비용·workspace 경계

Setup는 dimension/stage/goal/trace/slab capacity와 scratch를 소유한다. Hot attempt는 stage RHS, residual, bound, guard, reuse/cache, rejection/fatal/fallback까지 측정 범위다. 용량 부족은 typed resource error 또는 사전 할당된 fallback으로 처리한다. 반환 벡터/사용자 trajectory 저장은 setup·finalization 또는 별도 output 비용으로 계수한다.

모든 callback entry, failed callback, rejected attempt, witness/provider evaluation, dual solve, transport 및 output 비용이 하나의 receipt 계보에 속한다. `stages × colors` 같은 nominal 대체 계산은 실제 호출 수와 같은 조건을 입증한 경우만 파생 통계로 제공한다. Invocation 카운터의 원천은 실제 진입 위치다.
