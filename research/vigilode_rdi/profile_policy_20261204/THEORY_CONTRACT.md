# 계산량 및 실제 API 계약 (repair003)

기준: commit 7479a6bad6d955fb45771c63af064d355b43da1d. 이 작업은 완료된 VIGILODE-RDI DAG를 확장하지 않는, 사용자가 선택한 세 번째 구현·profile 보수다. 동결된 프로젝트 workflow 1.0.0의 R/C 계약을 유지한다. 현재 노출된 PhysMath 1.3.0의 선택 범위·유한 검토·typed identity 지침은 같은 범위를 보존하는 실행 지침으로만 사용한다.

## 1. 문제와 허용 사상 [derived]

정칙 identity-mass 초기값 문제 y'=f(t,y), y(t0)=y0를 대상으로 한다. IMEX에는 별도로 선언한 고정 선형 연산자 L 및 explicit F가 있어 f=F+Ly이다. 여기서 hL 및 hJ는 무차원이고 stage increment와 dense polynomial의 합은 상태 y의 단위를 갖는다. 이번 보수는 tableau·stage algebra·허용오차·물리적 초기 및 경계조건을 바꾸지 않는다.

선택 입력은 (명시적 family, output 요구, interior 제어, derivative/resource 권한)이다. family는 호출자가 지정한다. 허용 집합 A는 해당 API가 output·제어·provider 계약을 실제로 만족하는 경로의 집합이다. 실행 함수는 A의 지원 경로로 dispatch하며 A가 비면 모델 callback 전에 거절한다. case ID, 참조 오차, 과거 timing은 이 사상의 입력이 아니다. 이는 family 사이의 최적 성능 정리가 아니다.

출력 요구는 네 가지다.

- Endpoints: 요청 구간의 양 끝점. 실패 시 native partial state/status를 보존한다.
- RequestedSamples: 미리 지정한 물리 시각에서 기존 continuous extension을 평가하고 전체 segment history는 보존하지 않는다.
- RetainedContinuous: 나중에 임의 시각에 질의할 수 있도록 native continuous extension을 보존한다.
- StepLandings: 요청 시각에 실제 step이 도달하도록 clipping을 명시적으로 허용한다.

요청값의 interpolation과 실제 step landing은 동일한 연산이 아니다. RetainedContinuous 비교에서 IMEX native observer에는 endpoints만 전달하고, 실제 요청 clock은 적분 뒤 query한다. RequestedSamples는 endpoint mesh로 적분하면서 필요한 값만 추출한다. main/embedded/dense 정확도 주장은 별개다. Off는 interior 오차 제어를 요청하지 않았다는 뜻이며 dense 정확도 보증이 아니다.

기존 PreparedSparse retained dense 경로는 실제 interior control Off로 실행된다. 새 실행 계층은 이 경로에서 Enforce/WFilteredEnforce 요청을 거절한다. 거절은 cache 소비 및 callback 이전이어야 한다. 일반 RODAS facade의 지원되는 WFiltered 경로는 유지한다. 기존 legacy API 자체의 동작이나 production 기본값을 이 보수에서 바꾸지는 않는다.

## 2. 시간 및 work [derived]

한 번의 caller-visible solve 비용을 다음과 같이 구분한다.

Tsolve = Tcaller_setup + Tintegration_API + Tpost_output.

Tmodel_setup, Tnumerical_validation, Tmetadata/serialization, Tprocess는 별도다. API 내부 초기화·벡터/observer 할당은 Tintegration_API에 포함된다. 이는 순수 stage kernel 시간이 아니다. native work counter는 RHS 호출, JVP, factorization, backsolve, Krylov iteration, inner product, vector update 등 각 단위를 유지하며 서로 다른 연산을 임의의 단일 점수로 합치지 않는다.

별도 callback-audit 모드에서 IMEX의 배타적 외부 callback 구간은 F, top-level L apply, prepare_shifted, solve_shifted이다. solve_shifted 내부 Krylov 연산은 solve_shifted 시간 안에 포함된다. 따라서
Tother = Tintegration_API - sum(Texclusive_callbacks)
는 stage/controller/norm/vector/observer/API 초기화와 계측 오버헤드를 포함하는 잔차다. 이를 특정 미관측 kernel의 시간으로 해석하지 않는다. 측정 불가능한 내부 LU 시간은 null로 보존한다. 분해 실행의 시간은 plain 성능 비교에 사용하지 않는다.

동일 mutable backend/workspace를 한 번 prime하고 두 번째 호출을 측정한 reuse를 별도 계층으로 둔다. 새 process를 반복한 warmup은 workspace 재사용 증거가 아니다. 고정 setup S와 일정한 실행 비용 U의 이상화에서는 N회 평균 S/N+U이고 fresh 대비 절약은 (N-1)S/N이다. 실제 일반식은 S/N+mean(Uk)이며, reuse가 allocation·symbolic setup·numeric factorization·Krylov basis를 각각 얼마나 재사용했는지는 관측된 receipt/work로만 말한다.

## 3. 저장량 [derived / CAS checked]

n은 상태 차원, m>=1은 accepted step 수, q는 반환 시각 수다. 현재 full IMEX dense history의 초기화된 f64 payload는 m+1개의 시각, n(m+1)개의 상태, 3mn개의 계수로 구성된다.

Bhistory = 8[(4m+1)n + m+1] bytes.

requested-only output은 Boutput=8q(n+1), 임시 dense coefficient scratch는 Bscratch=24n bytes다. 동일 요청 output과 공유 workspace를 양쪽에서 제외한 full 대 sampled payload 차이는
Bhistory-Bscratch = 8[(4m-2)n+m+1] > 0 (m,n>=1).
이는 데이터 구조상의 유한 배열 원소 수로부터 직접 나온다. m=0의 퇴화 구간은 이 부등식의 대상이 아니며 API 실패/zero-span 계약에서 별도로 처리한다.

Wolfram exact algebra는 같은 식과 양의 부호를 확인했다(SYMBOLIC_COST_CHECK.json). n=8에서 m=64,512이면 full history payload는 16,968 / 135,240 bytes, q=12 요청 output은 864 bytes이고 scratch는 192 bytes다. 독립 Python 정수 계산을 함께 남긴다. 실제 capacity rounding, Vec metadata, allocator overhead, foreign FFT allocation, RSS는 이 식에 포함되지 않는다.

누적 allocation 요청 bytes는 retained payload·capacity·peak live bytes·RSS와 같지 않다. 별도 allocator binary는 Rust GlobalAlloc alloc/alloc_zeroed/realloc 요청 및 dealloc을 계측하며 foreign allocation은 null이다. plain timing binary에는 GlobalAlloc override와 callback timing wrapper를 넣지 않는다.

## 4. 오차와 timing 해석 [predeclared]

오차는 요청 clock에서 E=max ||y-yref||2/max(||yref||2,1e-30)이다. q2는 양끝점, q12는 동결된 12개 물리시각 전체다. 두 계약의 오차·timing을 같은 층으로 합치지 않는다.

참조 proxy d는 독립된 tight solver 차이에서 얻은 경험적 값이며 인증된 enclosure가 아니다. 원래 strict 비교는 양쪽 E+d<=tau, d<=tau/100, min(E-d)>0 및 max(E+d)/min(E-d)<=1.25를 모두 요구한다. tau는 기존 1e-4,1e-6,1e-8이며 nominal solver tolerance를 정확도 인증으로 대신하지 않는다. 비교 pair는 오차만으로 허용한 뒤 timing을 해석한다.

각 primary pair는 3 warmup block과 15 측정 block에서 실행 순서를 번갈아 바꾼다. frozen 4 case x 2 output x 2 lifecycle 및 H04 K1/reset 한 pair로 총 612 plain 호출이다. case별 paired log ratio, case median 및 같은 output/lifecycle 안의 case-balanced hierarchy bootstrap(10,000 draw, seed20261203)을 기록한다. 공유 host의 고정 core에서 얻은 finite diagnostic으로, 독점 장비의 보편적 성능이나 원래 G0 통과를 뜻하지 않는다.

## 5. 코드 연결 및 판정 경계

- 실행: crates/vigilode/src/api_policy.rs의 execute_*.
- 실제 consumer: crates/vigilode/examples/rdi_profile/{consumer,instrumentation,models}.rs.
- 평시간/할당 계측 entry: rdi_profile.rs / rdi_profile_alloc.rs.
- frozen physics: V2 fixtures 및 REFERENCES.json, 이전 rdi_dense_validation.rs model prefix.
- 확인: callback 전 unsupported refusal, direct native parity, 반환 clock/벡터/실패 상태, actual receipt, plain/callback/allocation numerical/work parity.
- 판정: 출력 요구에 따른 API 선택은 구현 계약으로 채택한다. solver family의 universal 최속 선택, 기본값 변경 및 G0 새 통과는 이 작업의 산출물이 아니다.

SciPy 1.17.0 OdeSolver 문서는 FD Jacobian용 RHS가 nfev에서 제외됨을 명시한다. 따라서 외부 nfev를 native 전체 RHS 작업량과 그대로 동등시하지 않는다. SUNDIALS 6.4.1의 CVodeReInit은 메모리 재사용과 integration history 재시작을 구분한다. 이러한 외부 API 의미론은 새 profile의 구분을 뒷받침하며, 외부 solver를 이 실험에서 다시 측정했다는 뜻은 아니다.

Primary sources:
- https://docs.scipy.org/doc/scipy-1.17.0/reference/generated/scipy.integrate.OdeSolver.html
- https://docs.scipy.org/doc/scipy-1.17.0/reference/generated/scipy.integrate.solve_ivp.html
- https://github.com/scipy/scipy/blob/v1.17.0/scipy/integrate/_ivp/ivp.py
- https://sundials.readthedocs.io/en/v6.4.1/cvode/Usage/index.html
