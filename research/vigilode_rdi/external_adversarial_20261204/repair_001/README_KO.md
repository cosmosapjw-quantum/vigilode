# VIGILODE-RDI 외부 adapter·계측·보존 repair 001

시행일: 2026-12-04 (Asia/Seoul). 기준 commit: `c155d0fc5aaeea626d5c45c3f26a28a0671c954b`.
작업 branch: `research/vigilode-external-repair-20261204`.

## 결론과 범위

사용자가 선택한 ① 외부 adapter·계측·보존을 구현하고 제한된 실제 실행으로 검증했다. C/Fortran FFT shifted solve, timer 범위, clock/completion, 반복별 오차 및 raw trajectory 보존, allocation/work counter 의미, 의존 소스와 clean build, portable selected launcher가 이번 변경 범위다.

5개 ecosystem의 주 보존 packet은 **35행: 성공 34행, 알려진 미완료 1행, 검증된 timed repeat 79개**다. 성공은 completion 및 측정 계약 충족이다. 정확도 목표 달성은 별도 판정하며 Julia FFT H07은 여전히 모든 공식 target을 놓친다. 이 부분집합으로 전체 성능 순위를 다시 계산하거나 production solver 채택을 변경하지 않았다.

기존 `results/`, 기존 `REPORT_KO.md`, `SUMMARY.json` 등 보호 대상 12개는 byte identity가 유지됐다. VigilODE `crates/`, production defaults, RDI_SSOT와 기존 DAG의 권한은 그대로다. 기존 baseline의 측정 소스는 `71f474088370cec3e75c4262ae48e2b3e6dab5c8`이며 내부 결과 commit `64135d786f96406a107c922f3079b7634cf81bed`, 외부 결과 commit `c155d0fc...`와 구분한다.

## 구현에서 해결한 문제

| 문제 | 구현한 동작 | 직접 근거 |
|---|---|---|
| C FFT가 setup에서만 gamma를 얻어 현재 shifted operator와 달라짐 | 모든 solve callback에서 `ARKStepGetCurrentGamma`; API/finite/denominator 오류는 실패 반환 | `C_FORTRAN_REPAIR.md`, residual 및 stale-gamma mutant |
| Fortran bridge가 gamma API 실패를 0으로 대체 | 실패를 상위 solver로 반환 | bridge selftest 및 API failure control |
| FFT 계획·workspace 등의 준비 비용이 timer 밖 | solver setup + integration + physical requested output를 timer 안에 포함 | 각 v2 행의 timing scope 및 source |
| Julia 첫 callback에서 cap 시계가 재시작됨 | reset 제거, 종료 시 cap 재검사, 외부 phase watchdog | Julia fault injection 및 실제 stalled child 종료 |
| SciPy 성능 timer에 tracemalloc 비용 포함 | 별도 allocation audit invocation; peak traced bytes와 cumulative bytes 구분 | Python fault injection |
| Rust 미계측 allocation 0, Julia solve count를 iteration으로 표시 | 미계측은 null; 실제 linear_solves와 linear_iters 분리 | v2 records 및 per-adapter work semantics |
| IRKC 미도달 요청시각에 마지막 state를 복제 | 실제 completion/clock를 요구, 미완료를 그대로 기록 | H02@1e-6 expected-incomplete 행 |
| Primary 오차만 확인하고 반복은 시간만 수집 | primary와 각 timed repeat의 상태·clock·finite·초기값·오차 검증 | mutation tests, independent recomputation |
| Hash가 조금 다른 유효 반복을 실패로 취급 | 실제 variant를 보존하고 primary/모든 유효 반복의 최대 오차 사용 | C/F perturbation controls, Rust sample checks |
| 오래된 worktree 및 /tmp의 build/fixture에 암묵 의존 | checkout 상대 경로, 명시 dependency paths, fresh output, selected-only JSON | integration 및 build-bound integration |
| 지정 binary와 현재 source가 따로 기록됨 | clean build receipt, 현재/source snapshot, binary/shared library bytes를 preflight에서 연결 | `build_identity.py`, 최종 C/F 통합 |

## Shifted solve의 수학적 계약

선형 stiff part가 \(L\)이고 solver가 현재 제공한 shift가 \(\gamma\)일 때 풀어야 할 식은

\[
(I-\gamma L)x=b
\]

이다. \(L\)의 차원은 역시간이고 \(\gamma\)의 차원은 시간이므로 \(\gamma L\)는 무차원이다. Periodic constant-coefficient stencil에서는 Fourier mode별로 \(\widehat x_k=\widehat b_k/(1-\gamma\lambda_k)\)를 계산한다. 현재 shift 대신 오래된 shift를 쓰면 다른 선형방정식을 푸는 것이다.

4-site periodic stencil \(L=2\operatorname{circ}(-2,1,0,1)\)과 \(b=(1,-1,1,-1)^T\)는 \(Lb=-8b\)를 만족한다. 따라서 정확한 해는 \(x=b/(1+8\gamma)\)다. stale zero shift를 쓰면 \(x=b\)이고 상대 true residual은 \(8|\gamma|\)다. \(\gamma=1/10,1/4\)에서 정확 residual은 0, stale residual은 각각 \(4/5,2\)임을 유리수 연산과 Wolfram 교차 계산으로 확인했다. Python exact record는 `EXACT_OPERATOR_CHECK.json`이다. 이는 작은 모드의 직접 유도이며, 구현 검증은 별도의 실제 callback 검사가 담당한다.

실제 C FFT callback은 diagonal 및 periodic 시스템에서 gamma 0.003, 0.2, 0.017, 1.25를 setup 없이 바꿔 호출했다. 독립적인 공간 residual의 최대값은 약 **5.24e-16**이었다. stale gamma를 의도적으로 주입한 C 및 Fortran bridge mutant는 각각 exit 2로 거절됐다.

SUNDIALS 6.4.1의 MATRIX_EMBEDDED 계약 확인:
https://sundials.readthedocs.io/en/v6.4.1/sunlinsol/SUNLinSol_API_link.html

## 실제 정확도 재측정

C와 Fortran의 IMEX-1 FFT는 두 tolerance에서 같은 physical error를 보였다. 각 행은 3 timed repeats를 검증했다.

| rtol | requested-time 최대 상대 L2 오차 | endpoint 상대 L2 오차 |
|---:|---:|---:|
| 1e-6 | 8.701184756578677e-7 | 8.816390986117486e-8 |
| 1e-9 | 6.097120937645445e-10 | 7.644395491703053e-11 |

수정된 C adapter의 이 케이스에서는 기존 약 7.9e-7 오차 정체가 1e-9 run에 재현되지 않았다. 원인은 current gamma 수정과 독립 true residual·negative control의 연결로 확인했으며, 전체 case 또는 모든 tolerance에 대한 일반 정리로 확대하지 않는다.

Python/Julia의 대표 네 행은 이번 계측 변경 뒤에도 동결된 이전 결과와 canonical trajectory hash 및 primary error가 일치했다.

| Case / arm, rtol=1e-6 | error envelope | 달성 target |
|---|---:|---|
| H01 / SciPy DOP853 | 2.242400410842426e-7 | 1e-4, 1e-6 |
| H07 / Diffrax KenCarp4 FFT | 7.752845478772165e-8 | 1e-4, 1e-6 |
| H01 / Julia Tsit5 | 5.232868220742494e-8 | 1e-4, 1e-6 |
| H07 / Julia KenCarp47 FFT | 6.119963323087995e-4 | 없음 |

Julia H07의 실제 W는 `Diagonal{ComplexF64,Vector{ComplexF64}}`, 선택된 linear solver는 `DiagonalFactorization`이었다. 따라서 이 케이스의 큰 오차를 dense fallback으로 설명하는 이전 가설은 배제한다. 정확한 수치 원인은 미해결이며 별도 과학 검증 대상이다.

## 보존과 독립 재검산

`validated_packet_001/MANIFEST.json`은 원본 JSONL bytes의 전후 SHA-256, 원본의 gzip 사본, canonical/variant trajectory sidecar를 연결한다. Float64 little-endian clock/state bytes와 shape를 hash하므로 C의 JSON 정수 표기와 Python/Julia의 실수 표기가 같은 binary64 값을 나타낼 때 올바르게 deduplicate한다.

`MEASUREMENTS.jsonl.gz`에 각 측정과 sidecar descriptor, `RECOMPUTATION.jsonl.gz`에 독립 오차 및 repeat 연결이 있다. 각 successful row에 대해 다음을 실제로 확인했다.

- frozen requested clock, 12×N shape, finite 값, physical 초기조건;
- primary와 모든 timed repeat의 명시적인 성공/completion/clock flag;
- sample time과 8초 cap, validated samples의 median;
- canonical 또는 보존된 variant에서 다시 계산한 상대 L2 오차;
- primary 및 timed repeats 전체를 포함하는 conservative error envelope;
- \(d\le\tau/100\), \(E_{\mathrm{max}}+d\le\tau\)의 target gate;
- 압축 후 다시 읽은 sidecar의 파일 hash, physical hash, shape/encoding, 재계산 결과의 동일성.

비유한 state, clock 오류, 초기값 오류, 누락/null validation flag, 실패 primary, 과소 기록된 error envelope, unmeasured allocation의 0, 음수 cold time, reference SHA 변경, 손상 sidecar를 거절하는 fault tests를 포함한다.

## 실행한 검증과 증거

| 검증 | 실제 결과 | 기록 |
|---|---|---|
| C/F clean build 004 | 124 inputs 전후/현재 동일, 242 fixtures, C20/20·F20/20 callbacks | `PRESERVATION_VALIDATION.json` |
| C/F 전체 adapter bounded smoke | 35 command checks | `c_fortran_smoke_002/CHECKS.json` |
| C/F repeat-policy 강화 mutation | 17 focused checks | `c_fortran_repeat_policy_001/CHECKS.json` |
| IMEX-1 FFT 네 selected cells | 12 timed repeats, 두 tolerance | `c_fortran_imex1_fft_001/PROBE_RECEIPT.json` |
| Python/Julia | Python8·Julia6 fault tests, watchdog 및 대표4행 | `validation/python_julia_final/B_FINAL_VALIDATION.json` |
| 공통 launcher, 5 ecosystems | 12 selected rows, 36 timed repeats | `integration_001/archive/SUMMARY.json` |
| build identity 연결 후 C/F | 2 selected rows, 4 timed repeats | `build_bound_integration_002/archive/SUMMARY.json` |
| 주 보존 packet | 35 rows, 34 success, 1 incomplete, 79 timed repeats, 63 artifacts roundtrip | `validated_packet_001/SUMMARY.json` |
| Mathbox 제한 실행 | 10 contract test methods, Rust sample10개, packet 재검산; 71 input hashes 불변 | `mathbox_validation_001/manifest.json`, `RESULT.json` |

Mathbox 실행에는 60초 wall, 30초 CPU, 2GiB address-space, 1 core, 수치 library 1 thread, log 1MiB 제한을 걸었다. 실제 실행은 약 0.59초였고 v2 manifest validator도 완료 record로 검증했다. 이 완료 상태는 위 유한 검증의 provenance이며 보편적 수학 증명을 뜻하지 않는다.

초기 IRKC success 기대 오류, Python NumPy bool JSON 직렬화 오류, test module 등록 오류와 후속 수정 기록은 보존했다. build001/002는 이후 source 변경을 감지한 이력이며 현재 source closure는 build004이다. build004는 게시 전 형식 검사에서 발견한 Fortran 두 파일의 마지막 빈 줄만 제거한 후 다시 구성했다. 전후 source는 rstrip 기준 동일하며 새 binary를 source receipt와 다시 연결했다.

## Allocation의 정확한 의미

Timing run은 allocation audit과 분리된다. C/F preload audit는 명시적 solver setup 뒤 integration/output 동안의 malloc/calloc/realloc 요청 수와 요청 bytes다. 모든 allocator API나 mmap을 계측하지 않으며 live/peak bytes와도 다르다.

최종 IRKC H02@1e-3에서는 verified preload로 **376,704 requests / 3,013,632 requested bytes**가 관측됐다. preload가 없을 때는 null이었다. Rust는 이번 실행에서 계측하지 않아 null이다. Python traced peak memory와 Julia GC cumulative allocation은 scope가 다른 별도 값이다. 이들을 0 또는 서로 같은 지표로 치환하지 않는다.

## 재현 방법

새 checkout에서 source/build closure를 구성한다.

```bash
python3 -B research/vigilode_rdi/external_adversarial_20261204/repro/build_clean.py \
  --build-dir /absolute/new-build-directory
```

이후 `harnesses/run_campaign.sh`에 `--selection`, `--out`을 명시한다. 선택 JSON의 실제 예제는 `INTEGRATION_SELECTION.json`이다. 필요 ecosystem에 따라 `--build-dir`, `--fixtures`, `--rust-binary`, `--python-bin`, `--julia-bin`, `--julia-project`를 추가한다. C/F는 exported binary fixtures, Python/Julia는 checkout의 V2 JSON fixtures를 사용한다. Python venv entrypoint는 symlink를 resolve하지 않고 실행한다.

`run_campaign.sh`, `resume_from_fortran.sh`, `finish_python_and_aggregate.sh`는 같은 명시 selection entrypoint를 호출한다. 기존 output에 이어 쓰지 않는다. job identity/rtol/steps/repeat 수가 실제 생성된 행과 다르면 거절한다. C/F build receipt는 현재 source snapshot, binary 및 shared library bytes와 일치해야 한다.

Historical 전체 통계/보고서 재현 소스는 baseline `c155d0fc...`에 남아 있다. 현재 `aggregate_and_report.py`는 v2 입력을 새 output에 보존·검산하고 selected-subset report를 만든다. cold/JIT 순위나 60-cell 전체 순위는 산출하지 않는다.

## 의존성·provenance 범위

`repro/`에는 IRKC/PIROCK/RODAS/dc_lapack 소스, 기존 bridge/interposer 출처, PIROCK 원본/라이선스, SUNDIALS Fortran .deb/copyright, Python exact distribution lock, Julia Project/Manifest, 242 fixture pack/manifest, 기존 Rust rebuild receipt를 보존했다. 최종 build는 오래된 /tmp object를 소비하지 않았다.

최종 build 경로:
`/home/cosmosapjw/vigilode-preserved/20261204-external-adapter-repair/clean-build-004`

Python/Julia environment는 exact lock을 확보하고 기존 환경에서 실행했다. 완전히 새로운 environment에서 package/artifact 설치를 다시 수행한 것은 아니다. Compiler·system library version/hash는 기록했지만 전체 OS를 보존한 hermetic build 또는 cross-host bitwise reproduction을 주장하지 않는다.

## R1–R10 / C1–C10 적용

R1–R10의 기존 이론 계약과 frozen reference를 재사용했다. 이번 작업은 승인된 외부 adapter repair이며 DAG 노드 추가나 solver 계수 변경이 아니다. Shifted equation 및 residual의 작은 독립 유도만 새로 보탰다.

| Coding 계약 | 수행 |
|---|---|
| C1 목표·성공조건 | ① 범위와 v2 측정 계약을 `CONTRACT.json`에 고정 |
| C2 모델·계산식 추적 | current shift → Fourier/direct solve → independent true residual |
| C3 코드·설계 | adapter timing/clock/repeats, portable launcher, trajectory archive |
| C4 실행 예산 | solve8s, warmup60s, selected-only, 외부 watchdog/전체 budget |
| C5 실제 구현 | 5 ecosystem harness 및 C/F bridge, exporter, build closure 수정 |
| C6 단위·반례 검증 | stale shift, 실패 repeat, error envelope, missing metadata, corrupt sidecar |
| C7 과학 검증 | frozen references에서 실제 physical output 재계산, target와completion 분리 |
| C8 재현·보존 | source/dependency locks, clean004, hash sidecars, Mathbox v2 manifest |
| C9 독립 검토 | packer false-PASS, cross-JSON canonicalization, venv 경로, build identity 결함 수정 |
| C10 인계 | 현재 문서, selected JSON, 실행 명령, backup·publication receipt와 원격 확인 |

## 남은 문제와 다음 작업

1. **② native dense output와 오차 제어**: requested interior error와 endpoint error를 분리해 수렴 차수·step/tolerance 관계를 검증하고 원인을 수정한다.
2. **Julia FFT H07 정확도 원인**: 현재 error 6.12e-4를 보존하고 tableau/split/time-stage/physical transform 경로를 분리 검사한다. 현재 증거만으로 원인을 단정하지 않는다.
3. **전체 외부 비교 재실행**: 위 과학 수정 뒤 동일 v2 contract와 fresh outputs로 full campaign을 따로 승인·시행하고, 충분한 반복·host 조건·matching rule로 전체 비교를 다시 산출한다.
4. **Cold/process 및 allocation 추가 계측**: 현재 미측정 범위가 의사결정에 필요할 때 별도 protocol을 구성한다.

이번 ①의 완료는 adapter·측정·보존 계약의 구현 및 명시된 유한 검증이다. 남은 과학 정확도 문제는 별도 미해결 항목으로 유지한다.

## 게시 형식 검사 기록

전체 staged diff의 whitespace 검사는 원본 vendor 소스·historical source snapshot·수치 stdout의 공백과, 이미 clean build에 포함된 malloc helper의 마지막 빈 줄 하나를 보고했다. 이 항목은 `WHITESPACE_REVIEW.json` 및 gzip 원본 로그에 분류했다. 보존 대상의 bytes를 formatting 목적으로 바꾸지 않았고, 전체 staged whitespace 검사가 0으로 끝났다는 주장은 하지 않는다. 실제 compile·callback·수치·보존 gate의 결과와 구별한다.
