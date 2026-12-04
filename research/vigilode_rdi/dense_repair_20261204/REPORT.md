# VIGILODE dense 정확도·저장 경로 보수 002

기준 commit: `a5851be45950459db82a86d5e3c225573a2e3aed`
작업 branch: `research/vigilode-dense-repair-20261204`
수행일: 2026-12-04 (Asia/Seoul)
상태: 구현·한정 검증 완료. 기존 RDI DAG의 새 노드를 만들거나 G0/release 판정을 변경하지 않는다.

## 결정

**요청된 출력만 저장하는 IMEX 경로를 구현했고, ARK548에는 검증 범위가 명시된 quartic dense 선택 기능을 추가했다.** 새 저장 경로는 기존 cubic 값을 그대로 재현한다. Quartic은 실제 corpus 24쌍 중 21쌍에서 interior 오차를 줄였지만 H03의 3쌍에서는 악화되어 기본값으로 승격하지 않는다.

96개 native 실행은 모두 success였다. 저장 경로 24쌍에서 출력 비트·work·accepted/rejected/attempt counts가 같았고, ARK548 24쌍에서는 최종 endpoint 비트와 해당 counts가 같았다. 전체 attempted time/shift trace의 비간섭은 별도 native unit tests에서 확인했다. Corpus counts를 전체 mesh trace 검증으로 확대 해석하지 않는다.

전체 focused native tests는 **44/44** 통과했다: 새 sampler 7, sampler atomicity 1, 새 ARK548 10, 기존 dense_output_v2 15, 기존 DOPRI dense 11. 최초 cold build timeout, runner 사전검사 오류, 독립 review에서 발견한 overflow와 수정 전후 증거도 함께 보존했다.

## 구현

### 요청 시각만 보존하는 IMEX API

`ImexRosenbrockWorkspace::integrate_sampled_dense_observed(...)`는
`CoreResult<(ImexRosenbrockResult, ImexDenseSamplingStats)>`를 반환한다.
공개 re-export와 `ImexDenseSegments::storage_stats()`도 추가했다.

적분은 기존 endpoint-only clock으로 수행한다. 내부 요청은 step을 자르지 않고, rejected trial은 출력에 영향을 주지 않는다. Accepted interval에 요청된 interior가 있을 때만 기존 d1/d2/d3를 형성하고 full store와 **같은 Horner 연산 순서**로 계산한다. 정확한 physical endpoint는 직접 복사한다. 모든 due row를 준비한 뒤 한 번에 commit한다. 별도 RHS/linear 호출은 없다.

\(m\)개 accepted step, 차원 \(n\), 요청 수 \(q\)에 대해 full history의 \(O(mn)\) payload를 요청값 \(O(qn)\)와 임시 \(3n\) coefficient scratch로 바꾼다. 임의 시각의 사후 질의는 기존 full-retention API가 담당한다. 기존 API와 기본값은 유지했다.

`success=false` result는 이미 accepted된 requested prefix만 반환한다. Interpolation 자체가 `CoreResult::Err`가 되면 결과 객체와 prefix는 반환하지 않는다. 이를 모든 실패에서 prefix를 복구하는 API라고 표현하지 않는다.

### ARK548 quartic 선택 기능

연구용 native peer인 `ArkPeerWorkspace`에
`ArkDenseOutputMode::{CubicHermite, QuarticHermite}`와
`integrate_adaptive_into_with_dense_output`,
`integrate_fixed_steps_into_with_dense_output`을 추가했다.
기존 함수는 cubic을 선택한다. 이 작업은 production solver default 변경이 아니다.

\(f=F+Ly,\ \theta=(t-t_n)/h,\ q(\theta)=\theta^2(1-\theta)^2\)로 두면

\[
H_4(\theta)=H_3(\theta)+\delta q(\theta),\qquad
\delta=-\frac{27}{4}\left[
h f\!\left(t_n+\frac23h,H_3\!\left(\frac23\right)\right)
-\frac{4(y_{n+1}-y_n)-h f_n}{3}
\right].
\]

\(H_3\)는 기존 endpoint value/slope cubic Hermite다. \(\delta\)는 state 단위이고 \(q,q'\)는 양 endpoint에서 0이므로 값과 slope를 보존한다. Identity mass와 합법적인 fixed \(L\) split을 전제로 한다. Shifted system의 \(h\gamma L\)은 무차원이다.

충분히 매끄러운 해와 bounded Jacobian에서는 local interpolation defect가 \(O(h^5)\)다. Fifth-order endpoint의 global error와 안정된 step history를 전제로 fixed-problem uniform output의 \(O(H^5)\)를 유지할 수 있다. Polynomial degree 4, local defect \(O(h^5)\), 실제 uniform convergence order 5를 구분한다. 기존 ARK43의 cubic/local \(O(h^4)\)를 global third order라고 부르지 않는다.

추가 비용은 interior 요청이 있는 accepted interval마다 nonlinear RHS 1회와 \(L\)-application 1회다. 같은 interval의 요청들은 correction을 재사용한다. 추가 solve/prepare는 없고 기존 scratch를 사용한다. Workspace 준비 뒤 성공 경로의 heap allocation 0을 계측했다. 최종 출력 overflow를 막는 preflight에는 추가 \(O(nq)\) vector pass가 있다.

유한한 cubic과 correction을 더한 결과가 overflow할 수 있었던 신규 구멍은 독립 review로 발견해 수정했다. 전체 due row를 scratch에서 먼저 검사하고 모두 finite일 때만 수락·출력을 확정한다. 실제 fixed/adaptive API에서 late-row overflow가 앞 row까지 잘못 공개하지 않는 것을 검증했다.

## 정확도 검증

전체 corpus는 frozen 8 cases × nominal rtol 3개 × observation mode 4개다.
rtol은 \(10^{-4},10^{-6},10^{-8}\), atol은 0.01 rtol, physical output은 원래의 12개 시각이다. 독립 V2 reference와 reference disagreement proxy를 재사용했다. 모델의 모든 binary64 입력·진단값은 frozen fixture와 일치했다.

\[
E_{\rm interior}=\max_{t_j\in(0,T)}
\frac{\|y(t_j)-y_{\rm ref}(t_j)\|_2}
{\max(\|y_{\rm ref}(t_j)\|_2,10^{-30})}.
\]

Endpoint와 all-output 오차도 raw result에 별도로 있다. Reference proxy \(d\)는 엄밀한 error bound가 아니며 rtol 자체도 dense global error 보장이 아니다. 기존 G0 목표는 변경하지 않았다.

아래는 nominal rtol \(10^{-8}\)의 strict-interior 결과다.

| Case | Cubic \(E\) | Quartic \(E\) | Quartic / cubic |
|---|---:|---:|---:|
| H01 | 6.68841734e-7 | 1.65235238e-8 | 0.0247047 |
| H02 | 6.23707939e-7 | 5.65473163e-8 | 0.0906631 |
| H03 | 3.04034243e-8 | 3.23256452e-8 | 1.0632238 |
| H04 | 3.42735800e-8 | 5.70070953e-9 | 0.1663296 |
| H07 | 1.36653901e-6 | 1.74779446e-7 | 0.1278993 |
| H08 | 1.45238721e-7 | 1.30899268e-8 | 0.0901270 |
| IMEX-1 | 3.60384280e-7 | 3.90837343e-8 | 0.1084502 |
| ADV-3 | 1.87461294e-6 | 1.80431270e-7 | 0.0962499 |

최대 개선은 H01의 **40.4781536배**다. H03은 세 rtol에서 각각 **0.1325253%, 3.7866761%, 6.3223831%** 악화됐다. 차이는 reference proxy보다 최소 약 2,890배 커서 reference floor로 제외하지 않는다. 모든 case의 끝점 해를 바꾸지 않은 관측식 변경이다.

Native \(y'=5t^4\) fixed-step 검증에서는 16, 32, 64 steps에 대해 cubic 최대오차가
\(4.61936\times10^{-6},2.93367\times10^{-7},1.84809\times10^{-8}\),
quartic 최대오차가
\(9.93411\times10^{-9},3.10441\times10^{-10},9.70135\times10^{-12}\)였다.
관측 slope는 cubic 3.976916/3.988595, quartic 5.000000/4.999989다.

### 강직성 한계

Prothero–Robinson 형태
\(y'=\lambda(y-t^4)+4t^3\)에서 exact endpoint 값을 주어도

\[
H_3-y=-h^4q(\theta),\qquad
H_4-y=\frac{\lambda h}{3}h^4q(\theta).
\]

고정 \(\lambda\)의 \(h\to0\)와 고정 \(z=\lambda h\)인 문제족의 극한은 다르다.
후자에서는 \(h^4\)이며 cubic 대비 \(|z|/3\)배 증폭될 수 있다.
실제 ARK548, \(\lambda=-100,h=1/16\) 실행에서도 interior 오차가
0.0163366093 → 0.0905188768로 약 5.54배 나빠졌다.
Endpoint 오차 0.0155284418은 동일하다. 이 witness의 전체 오차를 dense에만 귀속하지 않는다.

따라서 이 구현은 stiff-uniform fifth order나 독립 dense tolerance control을 제공하지 않는다. H03 회귀를 숨기는 자동 cubic fallback도 넣지 않았다. 기본값 승격에는 별도의 stiff output 정책과 검증이 필요하다.

## 저장·할당 결과

\(n=8,q=12\) 고정 시험:

| 측정 | Accepted 64 | Accepted 512 |
|---|---:|---:|
| Full initialized payload | 16,968 B | 135,240 B |
| Full payload capacity | 17,184 B | 137,472 B |
| Sampled output payload | 864 B | 864 B |
| Sampled coefficient scratch | 192 B | 192 B |
| Sampled row metadata | 288 B | 288 B |
| Full allocation/reallocation calls | 39 | 54 |
| Sampled allocation/reallocation calls | 42 | 42 |

단계 수에 따른 history 증가를 제거했다. 짧은 solve에서 allocation 호출 횟수가 항상 줄어드는 것은 아니다. Capacity/payload는 RSS나 전체 API의 total memory가 아니다.

실제 IMEX-1, \(n=8192,q=12,\mathrm{rtol}=10^{-8}\), accepted 22에서는 full-history capacity가 **8,519,952 B**였다. Sampled는 output **786,528 B**, 임시 coefficient **196,608 B**, row metadata **288 B**였다. Full 경로에는 별도 requested-output arrays도 필요하므로 이 표를 전체 API memory의 공정한 비율로 바로 나누지 않는다. 공유 solver workspace, endpoint collector, allocator overhead, JSON serialization 복사도 위 비교에서 제외된다.

DOPRI dense는 이미 requested-only 경로를 제공하며 기존 11개 계약을 재검증했다. RODAS dense 식은 실제 quartic이었고 잘못된 third-degree 주석만 고쳤다. 기존 native dense 계약 15개는 통과했다. Fast RODAS의 full U-stage 보존은 `Solution::at()`, event/certificate, adjoint 소비 계약과 연결되어 있으므로 이번에 제거하지 않았다. 해당 facade의 requested-only sink는 아직 미구현이다.

## 근거 상태와 추적성

| 주장 | 근거 상태 | 증거 |
|---|---|---|
| H4 식·endpoint/slopes·PR 반례 | derived, exact checked | theory_review/EXACT_CHECKS.json |
| 기존 SUNDIALS quartic과 식 일치 | literature-supported, exact checked | theory_review/THEORY_REVIEW_KO.md |
| Native fifth-power 수렴·실패 원자성 | implementation-verified | evidence/ark548/ |
| Storage bit/attempt/work parity | implementation-verified | storage/before/, storage/after/ |
| 96개 finite corpus의 실제 오차 | numerically checked | corpus/RESULTS.json 및 raw/ |
| 전체 1250 입력 실행 전후 동일 | implementation-verified | corpus/manifest.json, VERIFICATION.json |
| Stiff-uniform 개선 | 성립하지 않는 반례 보존 | theory review, native PR test |
| Production adoption/G0 통과 | 이번 단위에서 판정하지 않음 | 기본값·SSOT·기존 결과 보존 |

독립 reviewer는 192개 raw stdout/stderr hash를 직접 확인하고, 원시 상태와 frozen reference에서 모든 per-time error를 재계산했다. 결과가 summary와 일치했다. CODE_REVIEW와 CORPUS_REVIEW는 성공 근거 및 제한을 따로 기록한다.

### 이번 보수 단위의 R1–R10 / C1–C10 기록

기존 H1 algebra·baseline 증거를 재사용한 보수 기록이며, frozen H1 완료 기록을 대체하지 않는다.

| 단계 | 처리·증거 |
|---|---|
| R1 | a5851be 기준·선택한 ② 범위·기존 authority 확인: CONTRACT |
| R2 | Rosenbrock/DOPRI/ARK endpoint·dense·storage 구분: theory review |
| R3 | Kennedy–Carpenter, Steinebach, SUNDIALS 원전 확인 |
| R4 | H3+bubble correction 직접 유도·state 단위 확인 |
| R5 | degree/local defect/global output order를 구분 |
| R6 | exact polynomial 및 fixed-lambda/fixed-z PR 판별 |
| R7 | 유리수·70-digit coefficient 검산, native 검증과 구분 |
| R8 | 실제8×3×4 corpus·자원 상한·실패 보존을 사전 고정 |
| R9 | 기존 tableau/main controller 불변·observer-only 계약 확정 |
| R10 | bounded-J claim 채택, stiff-uniform/default promotion 배제 |
| C1 | 수정 전 archive·baseline native 실행·source identity |
| C2 | 기존 API 보존·명시적 opt-in API 및 소비자 |
| C3 | requested-only cubic sampler와 quartic 구현 |
| C4 | payload/capacity/allocation/work 실측 |
| C5 | callback/overflow/incomplete-prefix 원자성 검증 |
| C6 | focused native 44/44 및 수정 전후 legacy byte equality |
| C7 | 실제 frozen 모델 입력·physical output clock 동일 확인 |
| C8 | bounded 96-run corpus, Mathbox v2, 1250 inputs/192 raw hashes |
| C9 | 독립 code·corpus review, 반례·실패 로그 보존 |
| C10 | branch 게시·archive·remote readback; 최종 receipt는 preserved 경로 |

## 실행·보존 정보

Consumer binary SHA-256:

`dd69a2b723ac67ddd7ca069638bb7aa8f3a20bc5dcfb843b94b034d73f7a5528`

Compiler: rustc 1.99.0, cargo 1.99.0. Profile: measurement, offline build, max 2 jobs per build/4 total.
Native cell: 120 seconds, 8 GiB address space, single numerical thread.
Corpus: 96 cells, 2.8805 seconds observed; 이 단일 실행 시간은 solver 성능 순위 근거가 아니다.
Raw corpus stdout/stderr: 33,625,922 bytes.
Mathbox runner status completed, process exit 0, result declaration 검증, source/input 변화 0, raw hash mismatch 0.

수정 전 archive:

`/home/cosmosapjw/vigilode-preserved/20261204-dense-repair/PRE_DENSE_REPAIR_a5851be45950.tar.gz`

SHA-256: `2ec0edf5cd3b3cab20631db5ca403d1dbbdc70f53c213eb7c3f4d9a0191635e0`

수정 후 packet·publication receipt는 같은 preserved 디렉터리에 보존한다.
기존 수정 파일은 integrator API/implementation, lib re-export, RODAS 주석, research peer 4개뿐이다. 기존 tableau 계수, 생산 기본값, 정본 DAG, 역사적 raw 결과, ① adapter 결과는 변경하지 않았다.

### 보존한 예외·오류

- 초기 storage baseline test는 initial step이 설정 bounds 밖에 있는 fixture 오류로 거절됐다. Test configuration을 고친 뒤 원래 source의 baseline을 확보했고, 그 성공 baseline과 수정 후 결과의 byte equality를 검증했다. 실패 log도 보존했다.
- 첫 ARK548 cold build는 120초에서 종료되어 test가 실행되지 않았다. 증분 재개와 최종 수정 후 실행은 각각 별도 log/identity로 보존했다.
- Fixture 첫 비교는 historical `execution` metadata까지 비교하여 불일치했다. 그 단일 provenance key만 분리한 후 **모든 모델 필드의 binary64 동일성**을 확인했다. Raw를 재실행하거나 숫자를 바꾸지 않았다.
- 첫 corpus launcher는 Mathbox의 fresh output/result-directory binding 사전검사에서 거절됐다. Native corpus는 시작되지 않았고, 출력 경로 연결을 수정한 뒤 단 한 번의 96-cell corpus를 실행했다. `launch_attempt_001/`에 원본·사유를 보존했다.
- 초기 probe-Inf reviewer 의심은 기존 input guard가 이미 막는 사례라 철회했다. 실제 final-row overflow finding 및 수정 증거는 따로 남겼다.

## 재사용

개별 소비자:

~~~sh
cargo build --offline --profile measurement -j 2 -p vigilode --example rdi_dense_validation
target/measurement/examples/rdi_dense_validation solve H01 ark43-sampled 1e-8
target/measurement/examples/rdi_dense_validation solve H01 ark548-quartic 1e-8
~~~

기존 결과를 덮어쓰지 않는 full corpus 재현은 새 sibling 디렉터리를 만든 뒤 runner 두 파일·CONTRACT와 vendored Mathbox 도구를 복사해 실행한다. 새 디렉터리도 `research/vigilode_rdi/` 바로 아래에 둔다.

~~~python
from pathlib import Path
import shutil, subprocess
src = Path("research/vigilode_rdi/dense_repair_20261204")
dst = src.with_name("dense_repair_replay_unique_id")
dst.mkdir()  # 존재하면 중단
for name in ("run_corpus.py", "launch_corpus.py", "CONTRACT.json"):
    shutil.copy2(src / name, dst / name)
shutil.copytree(src / "mathbox_tools", dst / "mathbox_tools")
subprocess.run(["python3", str(dst / "launch_corpus.py")], check=True)
~~~

### 가능한 다음 작업

이번 단위를 닫은 뒤 독립적으로 검토할 두 작업은 (a) 강직한 문제의 dense 정책—accepted-state history 기반 보간·초기 history 부족·가변 step conditioning·별도 dense error control, (b) Fast RODAS facade의 requested-only sink—stage/certificate/adjoint 계약을 유지하면서 full history를 선택적으로 만드는 경로다. 새 DAG node나 자동 실행은 이 보고서가 승인하지 않는다. ① 외부 benchmark를 다시 돌리거나 endpoint tolerance를 조정해 이번 회귀를 숨기지 않는다.

## 원전

- SUNDIALS v7.2.1 ARKODE, Hermite/Lagrange interpolation: https://sundials.readthedocs.io/en/v7.2.1/arkode/Mathematics_link.html#hermite-interpolation-module
- Kennedy & Carpenter, Additive Runge–Kutta Schemes: https://ntrs.nasa.gov/api/citations/20010075154/downloads/20010075154.pdf
- Steinebach (2023), Construction of Rosenbrock–Wanner method Rodas5P: https://doi.org/10.1007/s10543-023-00967-x
