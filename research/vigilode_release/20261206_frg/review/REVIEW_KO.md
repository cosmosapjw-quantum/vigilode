# VIGILODE-REL-FRG-20261206 독립 변경 검토

**코드 검토 최종 판정: Caution — 제한된 experimental research 결과의 보존·게시에는 적합하다. 공식 release는 HOLD/BLOCK이다.** 실제 5-block campaign과 수리 증거를 이 단 한 번의 complementary review에 통합했다. 최종 clean-commit archive의 F2 보존 checkpoint만 외부 `PUBLISHED_CLOSEOUT.json`에서 닫는다. 검토자는 저장소 수정, format, Cargo, commit, push 및 추가 검토자 호출을 수행하지 않았다.

## 범위와 현재 판단

검토 범위는 completed-stage dense cache, 지정된 engineering 수리, separable dense 양성 caller 수정, 기본 테스트 출력 보존, paired 계측 입장 조건, source archive 재현성이다. 캐시 구현의 현재 소비 경로에서는 추가 runtime 결함을 찾지 못했다. 다만 아래의 benchmark 입장 결함과 archive runtime 입력 누락을 실제로 발견하여 구현 담당자에게 전달했다.

공식 release는 기존 정본 gate 때문에 **HOLD/BLOCK**이다. 이 판정은 이번 experimental research patch의 정당한 보존·게시와 구분한다. 이번 검토는 G0 달성, 새 기본 solver 채택, 공식 tag/release 또는 wave07 진입을 승인하지 않는다.

- 기준 commit: `472004029d72fbf2b9d6fd2f0ff73c1b5ec2ea7a`.
- 기준 tree: `1015e5da26fd36482c3652116914604f81968de7`.
- worktree: `/home/cosmosapjw/worktrees/vigilode-frg-release-20261206`.
- 검토한 적용 캐시: `crates/vigilode/src/evo_wave06.rs`, SHA-256 `1f9b0e0b3bd552791f6ab7acb257df7c579421d85b48105dceac839e860ba243`.
- 파일별 최종 검토 identity: `SOURCE_REVIEW_FINAL.json`의 28개 crate 파일. 최초 `SOURCE_REVIEW_SNAPSHOT.json`도 보존하여 Cargo의 의도된 bench lock 정규화를 구분한다.

## 발견과 처리

### F1 — P2: 불완전한 계측 자료가 semantic equality로 승인됨

원 analyzer는 `records=[]`, `all_complete=true`인 A/B JSON 한 쌍을 받아 exit 0, `all_native_semantics_equal=true`, `independent_blocks=1`, `cases=0`을 반환했다. 검토자는 실제 synthetic negative control로 이를 재현했고 `empty_probe_negative_control/`에 입력·출력·receipt를 보존했다. 같은 key 집합인지 확인하는 것만으로는 사전에 고정한 grid의 충족을 증명하지 못한다.

**처리: CLOSED_FIXED. 코드·음성 검사와 실제 frozen campaign admission을 모두 확인했다.** 새 analyzer SHA-256은 `327c3cebd33ccf185a563bbbb731e7d20d89bf48ddadc1c4b7f50e664b37b88b`이다. 이제 48개 case × 3 technical iterations, 다섯 AB/BA block, 14개 실행의 정확한 순서, 각 row의 complete·유한 bits·shape·시간회계, raw path/content/inode 중복, frozen plan·binary·build receipt·source manifest identity를 검사한다.

`math_application/computations/admission-001/manifest.json`의 실제 실행은 exit 0, 1.774318초이고, 빈 records·한 row 누락·중복 arm을 각각 `EMPTY_RECORDS`, `MISSING_GRID_ROWS`, `DUPLICATE_ARM_PATH`로 exit 2 거부했다. 변조된 입력의 hash와 size·argv를 함께 갱신했으므로 unrelated hash 오류로 통과한 음성 검사가 아니다. 완전한 synthetic fixture만 통과했다. 이 fixture에는 native solver 실행이 없으므로 실제 성능·정확도 증거에 합산하지 않는다. 이후 실제 `cache/raw/CAMPAIGN.json` SHA-256 `9cda8d74d072e7632447cdf106c265d374b3f70e88614796d7fb4d9dc13dc7f3`은 새 analyzer에서 `ADMITTED_EXACT_FROZEN_CAMPAIGN`으로 승인되었다.

### F2 — P2: source archive의 runtime fixture 폐쇄가 불완전함

`crates/rodas5p-core/tests/laguerre_component_export.rs`의 exporter는 실행 시 `research/rnext04_laguerre_admission_20261003/cases.json`을 읽는다. 검토자는 실제 `BASELINE-472004029-source.tar.gz`를 열어 이 파일이 없음을 확인했다. Literal `include_str!` 폐쇄와 crates prefix만으로는 이 runtime 경로가 포함되지 않는다.

**처리: 코드 검토와 분리된 최종 artifact checkpoint.** Parent가 final archive wrapper의 EXACT 항목 추가와 복원 tree exporter 실행을 수용했다. `research/vigilode_release/20261206_frg/verify_restored_execution.py`를 읽어, 새 전용 target을 사용한 복원 tree compile, Cargo JSON의 실제 executable 선택, binary SHA, archive/manifest/runtime fixture identity, PY01/PY02 unset 및 payload before/after 검증 경로를 확인했다. 아직 실행되지 않은 final archive·복원 receipt를 완료로 표시하지 않는다. 최종 clean commit 뒤 외부 `PUBLISHED_CLOSEOUT.json`이 이 checkpoint를 닫으며, 추가 code review를 요구하지 않는다. 역사적 baseline archive를 성공한 archive로 다시 표시해서는 안 된다. 두 Python oracle은 crates prefix 아래에서 실제 archive에 포함됨을 확인했다. `laguerre_adjoint_holdout::plan_only`는 행렬과 벡터를 자체 생성하므로 추가 외부 runtime JSON을 필요로 하지 않는다.

### F3 — 기존 informational 한계: standalone exporter의 Git provenance

두 exporter의 기존 코드는 `git rev-parse HEAD` 및 `git status`의 성공 여부를 검사하지 않는다. `.git` 없는 추출 tree에서는 `source_commit=""`, `tree_clean=true`가 나올 수 있다. 이는 이번 캐시 또는 temp 경로 수리에서 새로 도입된 결함이 아니다. 복원 실행은 archive SHA와 `SOURCE_MANIFEST.json` identity에 연결해야 하며, exporter의 `tree_clean`을 독립적인 source provenance 증거로 사용하면 안 된다.

## 이론과 실제 consumer의 대응

첨부 자료의 observation/kernel-pair 원리는 **완료된 단계에 대한 현재 dense 관측**에 한정해서 적용된다. step size h가 0이 아니고 theta=(t-t_n)/h일 때, 고정된 endpoint와 native basis에서 세 contraction

\[
d_r=\sum_{j=0}^{7}H_{rj}S_j,\qquad r=0,1,2
\]

가 기존 quartic

\[
p_4(\theta)=(1-\theta)y_0+\theta\{y_1+(1-\theta)[d_0+\theta(d_1+\theta d_2)]\}
\]

를 결정한다. 다항식 계수는 `[y0, y1-y0+d0, d1-d0, d2-d1, -d2]`이고 물리적 시간 미분은 theta 미분을 step size로 나눈 값이다. 이 identity는 readout 계산의 충분성을 말한다. 아직 진행 중인 stage history의 압축, 재생성, 일반 ODE enclosure 또는 새 nonlinear dual certificate를 주지는 않는다.

C2는 `dense_d × K`, C3는 `dense_h × U`의 기존 native contraction을 유지한다. K increment와 raw U를 교환하면 안 된다. 수리 코드는 각 row의 j=0..7 합산 순서를 유지하며 native에서 포착한 `s4_half`와 `d_inf` 및 basis 평가식을 재유도된 상수로 대체하지 않는다. Mathbox의 유한 exact witness와 기존 Rust fixture는 이 구분의 근거이며, 새 native cache 회귀는 별도의 구현 증거다. 첨부 R1–R10의 역사적 실행은 새 실행으로 계산하지 않는다.

## 캐시 수명, 거부 및 출력 계약

**C2.** 마지막 residual correction과 endpoint 계산 이후, accepted attempt에서 실제 interior query가 있는 경우에만 rows를 만든다. 이 검사는 출력 경로의 `tq<=t` 및 `tq==t_next` 처리와 일치한다. 캐시 생성 후 소비 전에 K를 다시 수정하는 경로는 발견하지 못했다. m=0에서는 row contraction과 midpoint lift를 실행하지 않는다. 다만 workspace constructor의 추가 저장공간 할당은 m=0에도 존재한다.

**C3.** 모든 U stage와 필요한 causal suffix replay가 끝난 뒤 rows를 갱신하며, 필수 midpoint probe 전에 둔다. Endpoint-only 요청에서도 midpoint는 algorithm의 현재 소비자이므로 cache가 필요하다. 이후 quintic lift는 E1/E2를 바꾸고 U를 바꾸지 않으므로 rows의 유효성을 깨지 않는다. 거부·retry 및 다음 호출은 읽기 전에 다시 rows를 구성한다. cfg(test)의 강제 replay는 실제 replay body를 실행하지만, 쉬운 fixture에서 자연적으로 fallback이 발동했다는 증거는 아니다.

**출력.** 기존 Phase A의 finite/width 검사 뒤 Phase B의 commit 순서를 유지한다. Midpoint 실패 시 외부 출력 보존과 다음 호출에서의 rebuild를 native 회귀가 확인한다. Sample 비교 전 길이 동일 assertion도 있어 zip truncation으로 누락된 sample을 통과시키지 않는다.

원 row producer body와 evo_wave05 native basis 파일이 byte-equal임을 적용 기록 및 원문 비교로 확인했다. `q_stiff`, outward quartic/quintic width, quartic value/derivative 소비자 호출 수와 구조도 보존되었다. 이 확인은 모든 가능한 ODE와 CPU에 대한 bitwise 정리가 아니라 현재 소스의 arithmetic order 및 실행된 fixture의 동일성 근거다.

## Engineering와 출력 보존 수리

`frg_connection`과 low-rank 연산의 iterator 전환은 dimension 검사를 전제로 원래 i/k/j 순서를 유지한다. `residual_gain`의 private buffer tuple 변경은 h·gamma 및 outward 곱셈의 평가 순서를 바꾸지 않는다. Explicit solver의 private helper tuple 변경은 public callable signature를 바꾸지 않는다. Routing callback alias는 기존 lifetime을 유지하며 public alias가 추가되므로 이를 “public API diff가 전혀 없음”이라고 표현하지 않는다.

기존 대형 public enum과 public multi-buffer 함수에는 해당 항목에 한정된 expect를 사용하여 allocation 및 호출 계약을 유지했다. 광범위 warning suppression으로 full gate를 통과시킨 것은 아니다. `reset_verified_prefix`의 polynomial-events feature 경계는 실제 consumer 모듈의 feature 경계와 일치하고 feature build receipt도 통과했다.

Router의 separable dense 양성 사례에만 지원되는 `InteriorError::Off`를 지정했다. Default policy, unsupported 경로의 음성 거부 검사 및 원래 dense error 한계는 그대로다.

TempOutput은 unique owned directory를 atomic create로 확보하고 정상 종료에 자신의 디렉터리만 지운다. Panic 중 Drop은 evidence를 남기고 경로를 표시한다. 현재 caller label은 상수이며 기존 파일을 따라가거나 공동 경로를 삭제하지 않는다. 명시된 PY01_COMPONENTS/PY02_PLANS 절대·상대 output override의 뜻은 보존한다. 실제 oracle, 실패 상태, stdout/stderr와 payload의 의미를 바꾸지 않는다.

## 계측의 해석 한계

추가 cache 저장은 workspace마다 `3n`개의 f64, 즉 `24n` bytes이며 대개 allocation 하나가 추가된다. n=32/128에서는 각각 768/3072 bytes다. 실제 separate allocator arm의 fresh 24개 cell에서 정확히 한 번의 `alloc_zeroed`와 이 추가 byte 수를 관측했다. 다른 alloc/realloc count 증가는 없었다. 구현은 dense consumer의 반복 contraction을 줄이며 ODE/JVP/linear solve 호출 자체의 감소를 약속하지 않는다.

Frozen campaign은 C2/C3 × n=32/128 × m=0/1/16 × lift on/off × fresh/reused, 각 cell 세 technical repetition, 다섯 순서 균형 block이다. 세 repetition을 독립 표본 세 개로 세지 않으며 block 단위로 요약한다. Fresh 비용에는 workspace/backend/output buffer setup과 integration/output을 포함하고, reused 비용은 integration/output이다. Shared model construction은 별도 기록, JSON/reference 계산 및 deallocation은 보고 timing에서 제외된다. 따라서 이를 전체 애플리케이션 비용 또는 G0의 공정한 solver ranking으로 확장할 수 없다. Allocation은 별도 instrumented binary에서 관측하며 foreign malloc·RSS 또는 모든 메모리 비용이라는 주장을 하지 않는다.

## 직접 읽은 실행 증거

현재까지 parent가 수행한 receipts와 stdout을 검토했다. 검토자가 Cargo를 별도로 수행하지 않았다.

| Gate | 관측된 결과 | 적용 범위 |
|---|---|---|
| Baseline probe build | exit 0; 120.32 s | 적용 전 동등 driver, 보존 binary |
| Cache regressions | 4 passed, 0 failed, 64 filtered; exit 0 | C2 lazy/reuse, C3 replay, rejection, midpoint rollback |
| Formatting | exit 0 | 지정 package |
| 핵심 library Clippy | exit 0, -D warnings | vigilode 및 rodas5p-core의 lib 범위 |
| Rustdoc | exit 0, -D warnings | vigilode 및 vigilode-coupled |
| polynomial-events consumer | exit 0 | feature 연결 경로 |
| Bench lock resolve | exit 0; Cargo.lock 변경 기록 | 의도된 resolver mutation |
| Bench locked metadata | exit 0; source changes [] | 정규화 뒤 locked 소비 |
| Bench pinned suite | 58 passed, exit 0 | 실제 locked test 범위 |
| C2/C3 contract 및 allocation | 7 + 3 passed | 기존 public contract |
| Explicit / low-rank / prepared / release | 8 + 2 + 13 + 16 passed | 수정된 helper 소비 경로 |
| FRG connection / residual gain / shifted transport | 5 + 6 + 1 passed, residual 1 ignored | 원래 interval/transport 계약 |
| Router 양성 exact 사례 | 1 passed, 4 filtered | 양성 수정만 실제 실행 |
| Sphere preview regression | 1 passed, 14.733 s | 4개 sphere 설정의 기존 정확도 |
| 기본 component / plan exporter | 1 + 1 passed | 명시 output override를 unset한 실행 |
| Spatial adjoint suite | 300.002 s timeout, exit -15 | incomplete; pass 아님 |
| Spatial exact consumers | 4개 각각 1 passed | 위 broad timeout을 대체하지 않는 좁은 consumer 증거 |
| Packet local / unequal-reference oracle | 3 + 1 passed | 실제 Python oracle 호출 및 default 임시 출력 |
| Candidate probe build | exit 0; 17.1855 s | frozen 동일 driver |
| Actual paired campaign + analyzer | exit 0; 7.9241 s | 14 runs, 5 blocks, admission 및 parity 확인 |

Focused batch와 actual campaign의 완료·timeout 상태를 아래처럼 구분한다. 최종 archive 복원 결과는 외부 closeout receipt에 연결한다. `NATIVE_RECEIPT_OBSERVATION.json`은 각 receipt identity와 stdout/stderr hash 대조, 원래 test summary를 기록한다. Receipt의 exit 0만으로 실행되지 않은 test 또는 수학적 의미를 PASS로 전환하지 않는다.


## 실제 campaign의 최종 해석

`CAMPAIGN_REVIEW_OBSERVATION.json`에 원 campaign·analysis·receipt SHA와 원본 14개 파일 SHA 대조를 기록했다. 모든 raw hash 및 실행 log hash가 일치했다. 10개 timing arm 각각 정확히 144 rows, 총 1,440 timing records/720 old-new matched row pairs이며, 48개 case에서 다섯 block을 얻었다. 모든 matched final-time·state·sample bits, counters·stats, named Riccati reference error가 동일하다. 별도의 allocation arm 각 48 rows도 검토자가 직접 비교하여 semantic mismatch 0을 확인했다.

Allocator arm은 양쪽의 모든 integration/output phase에서 관측된 Rust allocation이 0이고, candidate setup에만 정확히 +24n bytes와 +1 zeroed allocation이 있다. 이 증거는 지정된 Rust GlobalAlloc 경계의 관측이며 foreign malloc 또는 peak RSS를 뜻하지 않는다.

아래 S는 `T_baseline/T_candidate`의 technical-log-median을 block별로 만든 뒤, 다섯 block log-median을 지수화한 값이다. Block range는 confidence interval이 아니다.

| Case | S | 다섯 block 범위 | 해석 |
|---|---:|---:|---|
| C2, n=128, m=16, lift off, reused | 1.067268 | 0.986244–1.297610 | 이 campaign의 가장 큰 case median 이득; 한 block은 1 미만 |
| C2, n=128, m=16, lift off, fresh | 1.053624 | 1.031040–1.093557 | 다섯 block 모두 1 초과 |
| C3, n=32, m=1, lift on, reused | 0.794554 | 0.607304–0.989106 | 다섯 block 모두 candidate가 느리게 관측됨 |
| C2, n=32, m=16, lift off, fresh | 0.849058 | 0.633824–1.031849 | case median 회귀; 한 block은 1 초과 |

48개 case 중 14개는 S<1이며 case median의 전체 범위는 0.794554–1.067268이다. 따라서 이번 실험은 수치 관측 보존과 warm integration allocation 계약을 충족하지만 **범용 speedup 또는 무조건적 비용 비회귀를 지지하지 않는다.** S=0.794554의 대응 시간비는 candidate/baseline 약 1.25857이다. 이를 cache만의 보편적 인과 효과로 단정할 수는 없지만, 현재 표본에서 관측한 회귀를 삭제·재측정 선별·평균화로 숨기면 안 된다.

Baseline/candidate source manifest 차이는 `evo_wave06.rs`와 독립 `vigilode-bench/Cargo.lock`뿐이다. Root workspace에는 bench workspace가 포함되지 않으며 probe가 의존하지 않는다. Root Cargo.toml/lock와 세 probe driver의 identity가 같음을 확인했다. 따라서 bench lock 정규화는 이 두 probe의 resolver 입력 차이가 아니다.

최종 판단은 **Caution**이다. 캐시 구현의 제한된 correctness 증거를 보존하고 후속 성능 원인 분석에 사용할 수 있다. 현 비용 결과는 일반 최적화 성공·공식 solver 승격의 근거가 되지 않는다. 보존과 게시 시 이 혼합 결과를 그대로 명시해야 한다.

## 외부 closeout에서 닫을 F2 항목

최종 `PUBLISHED_CLOSEOUT.json`에는 clean source commit, archive SHA, SOURCE_MANIFEST SHA와 runtime cases JSON inclusion·identity, 실제 복원 빌드/실행 receipt, remote readback을 연결해야 한다. Exporter는 `env!("CARGO_MANIFEST_DIR")`가 컴파일된 위치에 의존하므로 기존 worktree binary를 restore cwd에서 실행하는 것으로 대체하면 안 된다. 현재 준비된 verifier는 새 target에서 복원 source를 직접 컴파일한다.

복원 실행 stdout에서 component exporter 1개, plan exporter 1개 및 dense cache regression 4개의 실제 실행을 확인하고, manifest payload가 전후 동일해야 한다. `.git` 없는 exporter 내부의 Git 필드는 archive provenance를 대체하지 않는다. 이것은 이 단일 검토에서 이미 식별한 F2의 artifact 수락 조건이며 새로운 연구 루프나 별도 review gate가 아니다.

300초 spatial timeout의 175,918,504-byte stdout은 original receipt를 유지한 채 gzip으로 보존되었다. `native/LOSSLESS_LOG_BUNDLE.json`은 원 path·SHA와 retained original, gzip path·SHA, 복원 검산을 연결한다. 검토자는 압축 이전 원 stdout hash를 직접 확인했으며, 현 lossless mapping의 원 hash가 그것과 일치함을 확인했다. 네 역사 output 파일의 before/after SHA도 모두 보존되었다.

## 공식 release에 남는 고정된 실패

정본의 finite-grid MOL 세 사례는 여전히 원래 every-consecutive-order>=1.9 계약을 만족하지 않는다. 별도의 FFT/stencil 분석은 실패 원인을 설명하나 원래 gate의 pass가 아니다. 역사적 source pin 두 개는 기존 hash 및 allowlist가 그대로 유지되어 실패한다. 이론적인 semantic equivalence는 byte identity의 대체물이 아니다.

Full normal/ignored coverage는 과거 timeout 이후 완료되지 않았다. 새 inventory의 all-target Clippy는 **389 printed diagnostics, 323 unique file/line/lint entries**로 실패했다. 이전 382는 실행 도중의 잠정 집계였으며 최종 개수로 사용하면 안 된다. 이들 기존 gate는 이번 library 범위의 통과와 함께 명시적으로 보존되어야 한다.

이 고정 gate를 유지하는 조건에서 연구 코드·실패 기록·raw 계측의 정상 commit/push를 진행할 수 있다. 다음은 이미 정한 final archive 보존 checkpoint이며, 추가 recursive review 또는 새 mutation wave가 아니다.
