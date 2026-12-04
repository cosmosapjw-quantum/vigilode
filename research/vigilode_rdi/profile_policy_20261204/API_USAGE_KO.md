# 실제 API 선택·실행 정책

새 공개 표면은 `vigilode::api_policy`다. 호출자가 numerical family를 선택한 뒤 output, interior 제어 및 derivative/resource 권한을 함께 전달한다. 반환되는 `ApiRun<T>`의 `result`는 native 결과이고 `receipt`는 실제 실행 경로다.

## 호출 규칙

| 필요한 결과 | 요청 | 실제 API 선택 |
|---|---|---|
| 시작·종료 상태 | `OutputRequest::Endpoints` | 해당 family의 endpoint 경로. IMEX는 dense 계수/history를 만들지 않는다. |
| 미리 아는 시각의 상태 | `RequestedSamples(&times)` | DOPRI quartic sampler, IMEX requested-only sampler, 지원 provider의 sequential RODAS sampler |
| 적분 후 임의 시각 질의 | `RetainedContinuous` | IMEX 또는 지원 RODAS의 retained extension |
| 외부 입력 등으로 실제 step landing 필요 | `StepLandings(&times)` | 지원되는 observation/clipping API를 명시 호출 |

두 endpoint만 필요한 경우에는 `Endpoints`를 명시한다. `RequestedSamples([t0,tf])`는 실제로 다른 API 요청이므로 정책이 몰래 변환하지 않는다. 두 경로의 비용은 이 profile의 q2 audit에 함께 남긴다.

DOPRI retained output은 지원하지 않는다. 일반/PreparedSparse facade에서 requested-only 또는 landing을 요청하면 typed refusal이다. 전체 history를 저장한 뒤 버리고 bounded-memory sampling인 것처럼 표시하지 않는다. Sequential sampling은 segment store를 없애지만 기존 attempt diagnostics까지 제거하지 않으므로 전체 메모리를 O(qn)이라고 주장하지 않는다.

## DOPRI 호출 예

아래 식은 실제 계약 테스트와 같은 공개 호출 구조를 보여준다. 사용자의 프로그램에서는 native result의 성공/실패 상태를 검사하고 필요한 관측치를 소비한다.

```rust
use vigilode::{Atol, DerivativeFallback, InteriorError, Options, Problem};
use vigilode::api_policy::{
    ApiPermissions, ApiRequest, OutputRequest, execute_dopri5,
};

let problem = Problem::new(1, |_t, y, dy| {
    dy[0] = -y[0];
    Ok(())
}).autonomous();

let options = Options {
    rtol: 1e-8,
    atol: Atol::Scalar(1e-10),
    interior_error: InteriorError::Off,
    ..Options::default()
};
let times = [0.0, 0.25, 1.0];
let request = ApiRequest {
    output: OutputRequest::RequestedSamples(&times),
    interior_error: InteriorError::Off,
    permissions: ApiPermissions {
        derivatives: DerivativeFallback::Forbidden,
        max_dense_dimension: 0,
        allow_matrix_free: false,
    },
};
let packet = execute_dopri5(
    &problem, (0.0, 1.0), &[1.0], &options, &request,
)?;
```

Family별 나머지 실제 진입점은 `execute_imex`, `execute_rodas_sequential`, `execute_rodas_facade`, `execute_prepared_sparse`다. 완전한 실행 예는 `crates/vigilode/examples/rdi_profile/consumer.rs`의 `context`, `request`, `run_once`에 있고, 계약 검사는 `crates/vigilode/tests/api_policy_contracts.rs`에 있다.

## 정확도 제어 및 권한

`OutputRequest`가 legacy `Options.dense_output`을 결정하고 입력·실행값을 모두 receipt에 기록한다. 반면 `Options.interior_error`와 `ApiRequest.interior_error`는 같아야 한다. 지원하지 않는 제어는 거절한다.

PreparedSparse retained path에는 `Off`만 전달한다. WFilteredEnforce를 요구한다면 실제로 지원되는 일반 RODAS facade 등의 경로를 명시적으로 선택한다. 그 변경은 numerical family/API와 비용을 바꾸므로 receipt 및 별도 오차 검증이 필요하다. 이번 campaign의 모든 interior 제어는 Off이며, 이 timing을 WFiltered 기본 경로 비용으로 사용하지 않는다.

RODAS의 ProvidedOnly는 제공된 Jacobian/JVP와 autonomy 또는 제공된 time derivative를 필요로 한다. FD는 AllowFiniteDifference로 명시 허용할 때만 가능하다. Bare JVP는 dense Jacobian column assembly 허가가 아니다. Sparse pattern 선언은 기존 compressed-JVP assembly의 권한이며, sequential native가 nonband pattern을 explicit Jacobian으로 낮출 수 없으면 `SequentialNeedsExplicitJacobian`으로 거절한다.

IMEX의 supplied fixed-L split은 별도의 물리적 권한이다. full-Jacobian matrix-free permission이나 FD permission으로 대체하지 않는다.

## 재사용

반복 IVP에서는 IMEX workspace와 linear backend 객체를 caller가 보관한다. PreparedSparse는 동일한 pattern에 바인딩된 cache를 보관한다. 이 API의 `CallerProvided` receipt만으로 재사용이 입증되지는 않는다. 실제 동일 객체 사용, prime/second-call 상태, prepare/solve/factorization work를 확인해야 한다.

현재 profile의 reuse는 같은 객체의 첫 적분 결과를 보존하고 두 번째 적분을 측정한다. Controller는 호출마다 새로 시작한다. Cross-call Krylov recycling은 이 profile의 reuse 범위에 없다. PreparedSparse의 numeric state는 성공 후 reset되므로 symbolic allocation 재사용과 numeric factorization 재사용을 구분해야 한다.

## 실제 실행 명령

프로젝트 root에서 single-thread 환경을 고정한다.

```sh
export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1 RAYON_NUM_THREADS=1
cargo build -p vigilode --profile measurement --offline -j2 \
  --example rdi_profile --example rdi_profile_alloc

taskset -c 2 target/measurement/examples/rdi_profile \
  run H01 ark43-sampled 1e-8 12 plain fresh
taskset -c 2 target/measurement/examples/rdi_profile \
  run H01 ark43-sampled 1e-8 12 callbacks fresh
taskset -c 2 target/measurement/examples/rdi_profile_alloc \
  run H01 ark43-sampled 1e-8 12 allocation fresh
```

Plain binary만 성능 비교에 쓴다. Callback mode는 배타적 callback 시간 분해, allocator binary는 Rust allocation 요청량에 사용한다. Foreign allocation과 peak live bytes는 미계측으로 남긴다. JSON 직렬화·검증·process 시작 비용은 solver_call_seconds 바깥에서 별도 기록한다.

전체 고정 campaign은 `launch_campaign.py`와 `profile_campaign.py`로 실행한다. 새 재현에는 새로운 output 이름과 해당 작업 단위의 실제 UTC deadline을 전달한다. 이미 사용한 output directory를 재사용하지 않는다. 최초 명령, source/binary hash, 제한, 결과는 CAMPAIGN_COMMAND.json과 campaign manifest에 보존된다.
