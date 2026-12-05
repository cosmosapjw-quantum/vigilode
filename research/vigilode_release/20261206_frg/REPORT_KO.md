# VigilODE 다음 버전 준비: FRG 적용·구현·검증 결과

2026-12-06, Asia/Seoul · `VIGILODE-REL-FRG-20261206`

## 판정

**이번 유한 연구·수리 단위는 구현과 검증을 완료했다. 정식 다음 버전 릴리즈는 HOLD다.** 현재 패키지 버전은 `0.3.0-exp.2`를 유지한다. W6-C2/C3에 completed-stage dense-row 캐시를 구현했고, 원래 구현과 새 구현의 실제 48조건 비교에서 출력·작업·width의 의미 필드가 모두 같았다. 그러나 실행시간은 혼재했고, 기존 세 MOL finite-grid 계약, 두 source-pin 계약, all-target Clippy, 전체 coverage 문제가 남아 있다.

이 문서는 구현·계산 결과의 정본이다. 이 문서가 포함된 clean commit의 정확한 SHA/tree, source archive와 실제 복원 실행, 정상 연구 push 및 원격 readback의 사후 영수증은 `RELEASE_SSOT.json`에 지정한 `/home/cosmosapjw/vigilode-preserved/20261206-frg-release/PUBLISHED_CLOSEOUT.json`이 정본이다. Git 내부 문서에 자기 자신의 최종 commit SHA를 재귀적으로 넣지 않는다. 아래 완료한 native 결과와 postcommit 보존 절차를 구분한다.

## 1. 입력과 기준 상태

검토 기준은 로컬 완료 commit `472004029d72fbf2b9d6fd2f0ff73c1b5ec2ea7a`, tree `1015e5da26fd36482c3652116914604f81968de7`이다. 원본 `/home/cosmosapjw/vigilode`를 유지하고, `/home/cosmosapjw/worktrees/vigilode-frg-release-20261206`의 `research/vigilode-frg-release-20261206`에서 작업했다. 이전 full gate는 `FAIL_NOT_QUALIFIED`였으며 그 원본 결과를 변경하지 않았다.

| 입력 | 정확한 identity | 처리 |
|---|---|---|
| 첨부 FRG/HoTT 본문 | 399쪽, 2,259,365 bytes, SHA-256 `0bb4607c9823c1ebe5a7afe26ed2e73a98b191300484f6465e5696eb331380bf` | 실제 첨부본을 읽고 핵심 p.15–16을 시각 확인, 원격 `inputs/FRG_HoTT_Final_Attached_20261205.pdf`에 동일 바이트 보존 |
| 첨부 연구 ZIP | SHA-256 `e3da8e93c1bc8daa5c69ece560dc0041c1dc054e65e11c3d8c8701873b4cdf41` | manifest의 260개 payload 크기·SHA 전부 일치 확인 |
| R10 누적 checkpoint | SHA-256 `15efbd2fa70cefc70e697631946a4178890c1e0aed7e25f76a375e23064a251c` | 첨부 안의 누적 backup과 동일한 원격 archive를 확인하고 연구 입력으로 보존 |

R10 checkpoint의 실제 archive SHA-256은 **`15efbd2fa70cefc70e697631946a4178890c1e0aed7e25f76a375e23064a251c`**이고, manifest SHA-256은 **`8c445fa9a73ccfa777dd148b5d220a79541d0177c25a09c9866d8d9df8025f23`**이다. `inputs/FRG_VigilODE_R10_8c445fa9a73c.zip`과 검증한 선택 파일 48개를 보존했다. 첨부의 완료 R1–R10은 기존 연구 성과로 재사용했으며 이번에 새로 10회 실행했다고 세지 않는다. 오래된 원격 FRG PDF를 실제 첨부본과 혼동하지 않았다.

기존 작업의 중요 경계도 유지했다. W1–W6는 종료된 유한 계획이고 wave07을 열지 않았다. 원래 G0, 기본 solver 선택 정책, 기존 수치 threshold, 62개의 summary-only W6 성능 행에 대한 격리, holdout 학습 금지와 source-pin 보호를 유지했다. 새 raw-pair 실험은 그 62개 요약 행을 복원한 것이 아니다.

## 2. 첨부 이론의 실제 적용

### 관측 동등성과 미래 계산의 구분

첨부 본문 §I.B Eq.(5)의 관측 `q:X→Y`와 kernel pair `X×_Y X`를 completed stage의 dense 소비자에 적용했다. 핵심은 무엇을 관측하고 어느 시점에 기록을 확정하는지를 고정하는 것이다. 최종 endpoint가 같다는 사실만으로 내부 보간값이나 이후 replay가 같지는 않다.

현재 코드의 완료된 8-stage 기록을 `S`라 하자. C2에서는 `k_stages`와 `dense_d`, C3에서는 `u`와 `dense_h`를 사용한다. 두 좌표와 coefficient 표를 교환하지 않는다. 각 성분에 대해

\[
d_r=\sum_{j=0}^{7}H_{rj}S_j,\qquad r=0,1,2
\]

를 만들면 현재 quartic 소비자는

\[
p_4(\theta)=(1-\theta)y_0+\theta\{y_1+(1-\theta)[d_0+\theta(d_1+\theta d_2)]\},
\quad \theta=(t-t_0)/h
\]

이다. power basis는

\[
(y_0,\ y_1-y_0+d_0,\ d_1-d_0,\ d_2-d_1,\ -d_2)
\]

이며 `A=d0+θ(d1+θd2)`로 쓰면 물리적 시간 도함수는

\[
\frac{dp_4}{dt}=\frac{y_1-y_0+(1-2\theta)A+\theta(1-\theta)(d_1+2\theta d_2)}{h}.
\]

`H`는 이 구현 관례에서 무차원이고, `S,d,p4`는 상태 단위, 도함수는 상태/시간 단위다. `h>0`, 동일한 모델·계수·기저·callback·solve 정책과 완료된 stage generation을 전제로 한다. 현재 dense 소비자는 `(y0,y1,HS)`를 통해 factorize된다. 이것이 세 행을 한 번만 만들어 저장할 수 있는 근거다.

그러나 이는 live stage를 압축할 정당화가 아니다. 첨부의 forward-only prefix rank와 replay-live rank는 다르다. C3의 suffix replay가 stage를 바꾸기 전에 캐시를 만들면 관측 동등성이 깨진다. 이번 구현은 stage 원본을 모두 유지하고 **마지막 correction/replay 뒤에** 소비용 행만 만든다.

### 표현 identity를 지키는 실제 제약

수학적인 식의 동등성만으로 binary64 동등성을 주장하지 않았다. 각 행의 `j=0..7` 곱셈·덧셈 순서를 유지했고, 기존 row producer 본문과 W5 basis 파일은 동일 바이트임을 확인했다. captured `s4_half`를 별도 반올림된 coefficient에서 다시 계산하거나 기저를 재정규화하지 않았다.

독립 exact 계산은 native coefficient의 binary64 값을 유리수로 정확히 임베딩했다. 3개 stage vector × 5개 dyadic θ, 즉 15점에서 direct/cached/power 값과 시간 도함수가 같았다. 별도 Wolfram 계산도 polynomial identity, endpoint 및 derivative를 교차 확인했다. 이는 표시한 유도에 대한 계산 검산이며, Rust 전체 실행이나 임의 비선형 ODE의 정확도 정리가 아니다.

두 구별 사례도 보존했다. 마지막 stage를 `1/1024` 바꾼 stale-cache 반례는 endpoints를 유지하지만 midpoint를 약 `−5.63078e−4` 바꾼다. 또 두 native C2 fixture에서 captured denominator와 별도 coefficient의 정확 재평가 차이는 `7/3458764513820540928 ≈ 2.02384e−18`이다. 작은 차이도 represented polynomial의 identity를 바꾸므로 임의로 없애지 않았다.

첨부의 continuous certificate는 선언된 다항식 모델·identity mass·유입 반경·domain enclosure 조건 아래의 represented path 결과다. 이번 캐시가 임의 callback에 대한 generic nonlinear continuous certificate를 구현했다는 주장은 하지 않는다. 별도 HoTT proof assistant 검증도 수행하지 않았다.

## 3. 구현과 실제 native 정확성 검증

`crates/vigilode/src/evo_wave06.rs`에 private 3-row cache를 추가했다. C2는 final residual sweep과 endpoint acceptance 뒤 `has_int`인 경우에만 행을 만든다. C3는 마지막 causal suffix replay 뒤, 원래 존재하던 mandatory midpoint probe 전에 만든다. rejected attempt 다음 retry와 workspace 재사용에서도 완료 generation마다 갱신한다. 두 단계 output validation/commit 경계는 유지했다.

추가 저장공간은 workspace마다 `3n`개의 binary64, 즉 **24n bytes**와 한 번의 zeroed allocation이다. C2 `m=0`에서는 row formation과 lazy lift solve가 여전히 0이지만 생성자의 캐시 버퍼 비용은 존재한다. C3 `m=0`은 원래 mandatory midpoint 때문에 한 번의 row formation이 필요하다.

| 검증 | 실제 결과 | 범위 |
|---|---|---|
| `CACHE_NATIVE_REGRESSIONS_01` | 4 passed | direct-reference bit parity, m=0/1/16·lift on/off·workspace reuse, 실제 retry, 실제 suffix-replay body를 강제하는 test-only 경로, midpoint callback failure 뒤 transaction 보존 |
| `evo_wave06_contracts` | 7 passed | 기존 W6 API/수치 계약 |
| `evo_wave06_alloc_contracts` | 3 passed | 기존 allocation 계약 |
| `release_prep_native_contracts` | 16 passed | 릴리즈 준비 관련 native 소비자 |
| `prepared_sparse_interior_contracts` | 13 passed | 준비된 sparse interior 경로 |
| router positive exact selector | 1 passed, 4 filtered | 지원되는 separable interpolation 옵션을 명시한 양성 검사 |
| low-rank endpoint / explicit | 2 / 8 passed | 변경된 private helper의 소비자 |
| 관련 spatial exact selectors | 4 passed | primal replay·shared adjoint·shifted residual·reusable native 소비자 |

강제 C3 replay는 실제 replay body와 그 뒤 소비자를 시험하는 test-only 장치다. 그것을 이 벤치마크 모델에서 replay가 자연 발생했다는 증거로 바꾸지 않는다. m=0/1/16의 실제 old/new 실행 비교는 다음 절에 별도로 있다.

## 4. 비용 실험: 수치 동등성은 통과, 성능은 혼재

실행 전에 `BENCHMARK_PLAN.json`을 고정했다. 모델은 diagonal Riccati `y'_i=−λ_i y_i−0.1 y_i²`, `λ_i=4+0.25(i mod 13)`이다. C2/C3 × n=32/128 × interior m=0/1/16 × lift on/off × fresh/reuse의 **48조건**을 모두 사용했다. `h=1/32`, `atol=rtol=1`, single step, 최대 4 attempts는 표현·비용 ablation의 선언이며 목표 정확도 qualification이 아니다.

워밍업 두 arm, AB/BA/AB/BA/AB의 5개 timing 블록, 각 arm 3개 technical repetitions, 별도 allocation 두 arm으로 총 14회 실행했다. timing은 10×144 records, control은 4×48 records다. 실제 campaign은 7.87581초에 완료했고 wrapper는 7.92408초였다. 분석기는 모든 run, key, 행 수, bit shape, binary/source/raw hash, 실행 순서를 엄격히 검증한 뒤 `ADMITTED_EXACT_FROZEN_CAMPAIGN`을 반환했다. 중간에 비어 있는 자료도 성공으로 읽던 분석기 결함을 독립 검토에서 찾아 수정했고, empty/missing-grid/duplicate-arm negative controls를 실제로 실행했다.

통계는 사전에 정한

\[
d_{b,c}=\operatorname{median}_{r=0,1,2}\log(T_{A,b,c,r}/T_{B,b,c,r}),\qquad
S_c=\exp(\operatorname{median}_{b=1}^{5}d_{b,c})
\]

이다. `A`는 기존, `B`는 캐시 구현이며 `S>1`이면 새 구현이 빠르다. fresh의 primary clock은 solver setup+integration/output, reuse는 integration/output이다. immutable model construction은 따로 기록했고 JSON 직렬화·analytic reference 계산·teardown은 primary clock 밖이다. 아래 범위는 블록별 값의 최소–최대이며 confidence interval이 아니다. 공유 호스트에서 한 순서의 단일 campaign이므로 block 독립성이나 광범위한 통계적 유의성을 주장하지 않는다.

| 조건 | S | 블록별 범위 | 관측 |
|---|---:|---:|---|
| C2, n128, m16, unlifted, reuse | 1.067268 | 0.986244–1.297610 | 가장 큰 median 속도비 |
| C2, n128, m16, unlifted, fresh | 1.053624 | 1.031040–1.093557 | 이 campaign의 모든 블록에서 개선 |
| C3, n32, m16, unlifted, reuse | 1.052219 | 1.038077–1.099008 | 이 campaign의 모든 블록에서 개선 |
| C2, n32, m16, unlifted, fresh | 0.849058 | 0.633824–1.031849 | 새 구현의 median 시간비 약 +17.78% |
| C3, n32, m1, lifted, reuse | 0.794554 | 0.607304–0.989106 | 가장 불리한 median, 새 시간비 약 +25.86% |

48조건 중 S>1은 34개, S<1은 14개다. 전체 S 범위는 0.794554–1.067268이다. 불리한 조건을 삭제하거나 재실행으로 교체하지 않았다. 행 생성의 정적 연산량 감소는 확인되지만 wall time의 보편적 단조 개선은 성립하지 않았다. 작은 문제의 cache load·code layout·host noise 중 무엇이 원인인지는 현재 자료로 분리되지 않는다.

**수치 동등성:** timing의 모든 matched record에서 final time/state bits, 요청 시각·sample bits, 통계, work counters, outward width와 named analytic error 등 선언된 의미 필드가 같다. allocation 48쌍도 독립 검토로 동일한 의미 필드를 확인했다. 전체 실제 14run의 named Riccati absolute error 최대는 `1.1925901273479589e−4`다. 이것은 느슨한 ablation 설정의 관측치이며 원래 G0 또는 외부 solver보다 같은 오차에서 빠르다는 주장이 아니다.

**할당 비용:** fresh 24조건은 모두 zeroed allocation 정확히 +1, 요청 bytes 정확히 +24n(n32:768, n128:3072), 그 밖의 setup allocation/reallocation counter 변화는 0이었다. reuse setup은 null이며 양 arm의 48조건 모두 integration/output allocation counter는 0이다. 계측 범위는 Rust GlobalAlloc 호출·요청 bytes이고 foreign malloc, peak/live memory, RSS는 아니다.

기존/새 빌드 source manifest의 차이는 `evo_wave06.rs`와 독립 benchmark workspace의 `Cargo.lock` 두 파일이다. 후자는 root probe의 dependency closure 밖이며 probe driver·root lock·실행 환경은 같았다. binary/source/build receipt/raw trace의 연결은 `cache/BINARY_IDENTITY.json`과 `cache/raw/CAMPAIGN.json`에 있다.

**선택:** 이 캐시는 W6 연구 후보로 보존한다. 기본 solver 승격이나 모든 문제에 대한 비용 개선으로 채택하지 않는다. 다음 성능 연구에서는 새 사전선언 campaign으로 위 두 regression cell을 포함한 소비자별 원인을 분리해야 한다. 이번 결과를 보고 조건을 고쳐 현재 campaign을 성공으로 만들지 않는다.

## 5. 릴리즈 엔지니어링 수리

실제 effective toolchain은 Rust/Cargo **1.94.1**이었다. Cargo owner를 한 명으로 제한하고 build jobs=2, Rayon/OpenMP/BLAS=1을 사용했다.

| 영역 | 변경과 결과 |
|---|---|
| format | 두 기존 파일의 기계적 format 수정, `cargo fmt --check -p vigilode` exit0 |
| library Clippy | core 9개·VigilODE 32개의 최초 library diagnostics에 대응하는 private helper/ordered iterator/type alias 등 최소 수리; core+VigilODE `--lib -D warnings` exit0 |
| 공개 API·할당 정책 | 공개 large enum과 caller-owned multi-buffer API는 구체적 이유가 있는 exact-item `expect`로 유지; blanket allow나 공개 variant boxing 없음 |
| rustdoc | 실제 work-model proposal과 물리적 certificate를 구별하는 설명, public 링크 수정; 두 패키지 rustdoc `-D warnings` exit0 |
| polynomial-events | 실제 feature consumer가 있는 helper만 cfg 처리; 해당 consumer compile exit0 |
| 별도 benchmark workspace | MSRV 1.99.0→root와 같은 1.94.1, 현재 path package 버전으로 lock 정합화; 외부 package version/source/checksum 변경 없음; pinned locked 테스트 **58 passed** |
| 결과 보존 | 네 exporter/audit test의 기본 출력이 고유 임시 경로를 사용하도록 수정; explicit PY01/PY02 export 의미는 유지; 네 역사 JSON의 before/after SHA 동일 |
| router | separable dense 양성 case에 지원되는 `InteriorError::Off` 명시; 기존 negative refusal과 `<1e−3` threshold 유지 |

이전 양성 router test는 지원하지 않는 interior error enforcement 기본 옵션을 함께 요청했다. 수정은 지원되는 interpolation 계약을 정확히 호출하는 것이다. separable dense enforcement를 구현한 것은 아니다.

별도 benchmark crate의 성공은 adapter/toolchain 재현성 수리다. 새로운 CVODE/RADAU/DOPRI 등의 동일 오차 외부 solver 비교를 수행했다는 뜻은 아니다. 이전 외부 benchmark 결과와 실패 근거는 그대로 남는다.

## 6. 남은 문제와 정확한 분류

### 6.1 세 MOL 계약: 실제 실패를 재현했고 그대로 유지

Cartesian 3D periodic의 coarse 8→16 order는 1.784948로 frozen ≥1.9에 미달한다. 다음 16→32는 1.96666이다. 독립 FFT diagonal solve가 native 오차를 최대 약 `1.13e−14` 차이로 재현하므로 이를 CG 오차라고 고쳐 해석할 근거가 없다.

Reaction RHS의 Gray–Scott2D order 1.782387, sine–Gordon2D 1.875368, Gray–Scott3D 1.332808/1.784938도 독립 stencil 계산으로 재현됐다(최대 native 차이 약 `2.04e−14`). 이 검사는 시간적분 전의 spatial RHS 비교이므로 adaptive controller나 dense 보간이 원인일 수 없다. 점근식 `E_h=C h²+D h⁴+…`는 모든 유한 coarse-grid 비율이 ≥1.9라는 보장을 주지 않는다.

Sphere Y20의 sampled-band slope는 1.489467/2.072691/1.896228이다. `d=π/n`, `ν=D/R²`, `z=cosθ`에 대해 실제 이산 연산자는

\[
L_hY_{10}=-2\nu\operatorname{sinc}(d)\cos\theta,
\]

\[
L_hY_{20}=\nu\operatorname{sinc}(d)\{1.5(1+\cos d)-3(1+2\cos d)z^2\}.
\]

고정된 연속 band에서 residual은 2차지만 frozen maximum은 grid별 sample에서 계산된다. n16/32/64/128의 band 안 첫 cell은 39.375°/30.9375°/32.34375°/30.234375°로 움직인다. 이 효과를 포함한 닫힌식이 native 결과를 약 `4e−14` 이내에서 재현했다. 연속 band 최대값으로 바꾸면 약 1.99의 slope가 나오지만 **그것은 다른 관측량**이다. 첨부의 consumer identity 원칙에 따라 원래 sampled-band gate에 끼워 넣지 않았다.

이 세 항목은 현재의 finite-grid qualification 실패다. coarse point 삭제, ladder 변경, threshold 하향, fixed-band 관측으로의 몰래 교체는 하지 않았다. 현 stencil이 원래 계약을 만족하도록 바뀔 수 있는지, 또는 명시적인 새 qualification 계약이 필요한지는 다음 유한 연구의 결정 대상이다.

### 6.2 Source-pin 두 계약: provenance 검토 완료, 정책상 HOLD

`ppsw1_6b_contracts::g3`와 `ptsw2b_contracts::h2`의 historical pins는 실제 변경된 source와 충돌한다. 옛 blob·현재 파일·후속 commit history를 추적했으며, 단순 잘못된 hash 하나가 아니다. `lib.rs`의 normalization 정의도 재현했고 이후 55 commits, 추가 public modules/reexports를 확인했다. VR2-A의 명시적 no-repin 보호를 유지했다.

Byte identity 실패를 semantic-equivalence 성공으로 바꾸지 않았다. source sentinel을 현재 값으로 덮어쓰거나 테스트를 ignore/rename하지 않았다. 별도의 명시적 기준선 epoch 채택 없이는 이 두 gate를 green이라고 할 수 없다. source manifest를 추가하는 것만으로 기존 보호 계약을 대체하지 않는다.

### 6.3 All-target Clippy: library 성공과 구분

정확한 `--all-targets --locked --no-deps -- -D warnings`는 여전히 실패한다. keep-going inventory에서 389개의 실제 diagnostics, `(file,line,lint)` 기준 323개 unique, 69개 source files를 확인했다. 이 69개 파일은 모두 기준 commit과 동일 바이트다. 59개 example targets, 10개 integration-test targets, 1개 lib-test target이 실패한다. 새 probe 세 파일에는 diagnostics가 없었다.

고유 진단 분포는 examples 267, integration tests 35, example이 포함한 bench 경로 20, lib-test layout 1이다. 과도한 precision 경고 45개를 무작정 소수점 절단하면 수치 coefficient가 달라질 수 있다. 다음 작업은 준비한 최소 batch 순서로 처리하고, 모든 warning을 덮는 allow나 수치 상수 변경을 성공 조건으로 삼지 않아야 한다.

### 6.4 Timeout: 실행 coverage 미완료

R2 preview sphere는 원래 dev-profile full gate의 긴 timeout 위치였지만, 이번 measurement profile에서 4개 grid/tolerance 조합의 banded+sparse 검사가 **14.733초에 통과**했다. 이는 해당 profile에서의 실제 성공이며 전체 normal gate 성공은 아니다.

기존 ignored c5 crossover는 6크기×6arms×9integrations=324번의 전체 적분이다. 소스의 while loop에는 attempt/progress guard가 없다. 다만 이것이 원래 19,670초 timeout의 실제 원인이었다는 증거는 없다. 별도 c7 n25 단일 arm에서는 dense/mf_independent_seq/mf_block 모두 accepted271/rejected0으로 완료했다. 작은 arm 성공을 큰 c5 campaign 완료로 바꾸지 않는다.

이번 전체 `spatial_adjoint_contracts`도 300.002초에 timeout됐다. 마지막 시작한 검사는 `source_owned_primal_replay_portfolio`였고 전체 suite 결과는 미완료다. 175,918,504 bytes의 stdout 전체를 원래 경로와 SHA에 연결해 무손실 gzip(32,828,229 bytes)으로 보존했으며 원본도 외부 보존 경로에 유지했다. `native/LOSSLESS_LOG_BUNDLE.json`이 logical original receipt와 gzip 사이를 연결한다. 별도의 네 fast exact 소비자가 통과했다고 전체 suite를 통과로 합치지 않는다.

## 7. 연구 루프가 산출한 것과 닫는 조건

| 단계 | 실제 산출물 | 근거 상태 |
|---|---|---|
| 기준선·첨부 고정 | baseline archive, INPUT_IDENTITY, 첨부 manifest 검증, UNIT_CONTRACT | implementation-verified identity |
| 이론 선택 | completed 관측 factorization, live/replay 반례, native basis identity | derived, source-supported |
| 수식·수치 검산 | exact 15점, stale/cache 반례, Wolfram 교차 확인, 독립 MOL 재현 | numerically checked |
| 코드 구현 | private dense cache와 최소 engineering repairs | implemented |
| 차별적 native 검증 | 네 cache tests, consumer tests, default output 보존 | implementation-verified, 선언한 범위 |
| 비용 판정 | 고정 14run, 48case, 엄격 admission, allocation delta | measured diagnostic, 성능 혼재 |
| 독립 검토 | 빈 campaign admission 결함 수정; archive runtime fixture 누락 식별·확장 | 하나의 complementary review |
| 보존·게시 | clean commit source archive, 실제 restored compile/consumers, 연구 branch push/readback | 외부 PUBLISHED_CLOSEOUT receipt로 최종 상태 확인 |
| 릴리즈 결정 | 다음 공식 릴리즈 HOLD, 원 G0 미달/미입증 유지 | established from remaining gates |

과거 R1–R10 자료와 이번 새 실행의 provenance를 분리했다. 기호식 검산을 native test로, native test를 generic continuous theorem으로, microbenchmark를 외부 solver 승리로 확대하지 않았다. 추가 메타 감사나 새 mutation wave 없이 이 단위를 닫는다.

## 8. 다음 최소 병렬 작업

다음 local agent는 `HANDOFF_PROMPT_KO.txt`의 입력·실행 한계·성공 조건을 따른다. 다음 세 lane은 독립적인 결과물을 만들 수 있지만 Cargo 빌드와 native timing의 소유자는 계속 한 명이다.

1. **Release engineering:** 323개 all-target lint inventory의 최소 batch부터 처리한다. 수치계수와 공개 API를 보존하고 정확한 production Clippy command를 통과시킨다. 쉬운 warning을 고친 뒤 all-target이 이미 통과했다고 보고하지 않는다.
2. **Coverage/provenance:** spatial portfolio와 기존 c5를 개별 bounded 프로세스로 분해해 어느 arm/단계가 오래 걸리는지 측정한다. source pins는 명시적 새 epoch 제안과 consumer 증거를 만들되 no-repin 계약을 자동 해제하지 않는다.
3. **수치 계약·비용 연구:** 원래 MOL ladder/관측을 지키면서 finite-grid 오차구조 또는 새 operator 후보의 타당성을 분석한다. 별도의 사전선언 cache regression probe로 작은 C3 lifted/m1 및 C2 unlifted/m16 비용을 분해한다. 좋은 조건만 선별하거나 기존 campaign을 덮어쓰지 않는다.

모든 lane이 끝난 뒤에만 동일 source 후보에 대한 필요한 gate를 다시 모은다. frozen numerical contracts·source authority·all-target diagnostics·coverage·원 G0가 해결되지 않은 상태에서는 version bump, production default 변경, official tag/release를 수행하지 않는다. 일반 연구 commit/push와 손실 없는 보존은 계속 가능하다.

## 증거 경로

- `INPUT_IDENTITY.json`, `inputs/RESTORE_RECEIPT.json`, `inputs/ATTACHED_BOOK_TRANSFER.json`
- `cache/CACHE_CONSUMER_DERIVATION.md`, `cache/NATIVE_CACHE_STATUS.md`, `cache/ADMISSION_REPAIR.md`
- `cache/computations/`, `inputs/WOLFRAM_CROSSCHECK.json`, `inputs/LITERATURE_REVIEW.json`
- `cache/raw/CAMPAIGN.json`, `cache/PAIRED_ANALYSIS.json`, `cache/COST_RESULT.json`, `cache/CAMPAIGN_FINDINGS_KO.md`
- `native/ENGINEERING_PHASE.json`, `native/FOCUSED_PHASE.json`, `native/logs/`, `native/HISTORICAL_OUTPUT_PRESERVATION.json`
- `engineering/CLIPPY_ALL_TARGET_INVENTORY.json`, `engineering/CLIPPY_NEXT_MINIMAL_BATCHES.md`
- `numerical/REVIEW_KO.md`, `numerical/run_001/`, `source_pins/RESULT.json`
- `review/REVIEW_RESULT.json`, `review/REVIEW_KO.md`
- `make_source_archive.py`, `verify_restored_execution.py`; 최종 외부 closeout path는 RELEASE_SSOT의 정본을 따른다.
