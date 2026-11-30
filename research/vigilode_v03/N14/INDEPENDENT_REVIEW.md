# V03-N14 독립 검토

## 판정

**Looks good — 선언된 연구 패키지의 보존·재현과 고정 14개 노드의 유한 종료 범위.**

검토한 구현과 실제 실행 근거에서 이 범위의 종료를 막는 미해결 결함은 발견하지 못했다. **솔버 승격 판정은 `NO_SOLVER_RELEASE / SCIENTIFIC_HOLD`로 유지해야 한다.** 패키지 검증 성공은 N11의 complete-allocation 실패, N12의 원 spatial FAIL, N13의 최적화 후보 부재를 변경하지 않는다.

검토자는 `/root/n14_review`로 실제 호출된 독립 native child다. Scope 문서 작성자와 패키지 구현 담당자와 별개이며, **이 검토 과정에서는 파일을 수정하거나 archive·Cargo·수치 실험을 추가 실행하지 않았다.** 기존 실행 로그, 실제 archive·binary bytes, Git object identity와 현재 종료 문서를 읽고 대조했다.

## 검토 대상

기준 source commit:

`461e71d18e6d2e0a51d9bba13219b5857b4ff6a4`

기준 source tree:

`df53c74bf380fc9cccc8d4855a4b830af6bc65d8`

주요 검토 범위는 다음과 같다.

- `package_candidate.py`, `verify_candidate.py`, `qualify_package.py`, `run_offline.py`의 입력 검증, 파일 선택, archive 생성·추출, vendor 검증, process timeout, Cargo freshness 및 테스트 집계 경로.
- `SUPPORT_MATRIX.json`, `CAPABILITY_EVIDENCE_MAP.json`, `USER_CONTRACT.md`, `RELEASE_REVIEW.md`, `CLAIM_LEDGER.json`.
- N11 `POLICY_DECISION.json`, N12 `G0_STATUS.json`, N13 `PERFORMANCE_DECISION.json`·`EVIDENCE_DISPOSITION.json`과 관련 실제 source 분기.
- `RELEASE_MANIFEST.json`, `INTEGRITY_RESULTS.json`, `OFFLINE_AND_REPRODUCTION_RESULTS.json`, `offline01`의 실제 로그·compiler artifacts·binary identities.
- `RELEASE_DECISION.json`, `DAG_CLOSEOUT.json`, `NODE_CLOSEOUT.json`, 현재 `SSOT.json`·`SSOT.md`·`EXECUTION_STATE.json`.
- 고정 source와 최종 overlay를 구별하는 `REBUILD_FROM_GIT.md`.

## 실제 근거 확인

### 1. Package identity와 무결성

두 archive의 실제 bytes를 읽어 SHA256과 크기를 재계산했다. 둘 모두 다음 identity와 일치한다.

| 항목 | 관측값 |
|---|---|
| Archive 크기 | 23,130,965 bytes |
| Archive SHA256 | `6f14056071aa901c36d68f65ffb5212f9647bc6b1fd893c2a0cd9ed600529320` |
| Envelope manifest SHA256 | `6882f47cc00db9221143b2363fb4bcbae473f03d6dede5ae8ee660c7c193f7bf` |
| 명시된 source files | 2,683 |
| Envelope 전체 files | 7,394 |
| Vendor packages | 125 |
| Vendor payload files | 4,574 |
| 실제 추출된 비압축 bytes | 129,292,894 |

Manifest의 **2,683개 source blob·mode 항목 전부**를 고정 Git tree와 대조했고 일치했다. Root overlay 10개와 동봉 verifier도 현재 N14 파일 및 manifest SHA256과 일치한다. Builder가 전체 repository가 아닌 **명시된 source subset**을 보존한다는 설명도 정확하다.

기록된 package 명령 7개의 stdout/stderr SHA256을 실제 로그와 대조했다. 정상 검증과 복구 후 검증은 exit 0이며, 다음 negative fixtures는 각각 exit 1과 의도된 diagnostic을 남겼다.

| Fixture | 관측된 거부 |
|---|---|
| Mandatory review 삭제 | `missing mandatory review, contract, source, fixture or test` |
| Manifest bytes 변경 | `manifest SHA256 mismatch` |
| Vendor Cargo.toml payload 변경 | `file SHA256 mismatch: vendor/anstream-1.0.0/Cargo.toml` |

Verifier는 mandatory files를 mutable manifest와 별개의 필수 목록으로 요구한다. Vendor 검사도 단순한 `.cargo-checksum.json` 존재 확인에 그치지 않고, Cargo.lock package checksum 대응과 각 payload bytes 및 전체 coverage를 검사한다. Safe extraction은 경로 탈출, 중복 및 nonregular members를 거절하고 개수·크기 상한을 둔다.

### 2. 실제 오프라인 실행

`offline01/EXECUTION.json`은 `completed`이며 기록된 소요 시간은 **534.7097156100208초**다. **25개 실행 명령의 exit code가 모두 0**이고, 각 stdout/stderr hash가 실제 파일과 일치했다.

- 최초 native library 4개와 quickstart example은 모두 `fresh=false`이며 source와 manifest path가 실제 추출 source 아래에 있다.
- 선언된 test target 18개도 각각 `fresh=false`이고, source path 및 현재 executable SHA256이 기록과 일치했다.
- Cargo 명령 4회의 실제 shell trace에서 서로 다른 `mktemp` Cargo home 생성, `CARGO_HOME` 지정 및 cleanup을 확인했다.
- Quickstart는 exit 0 및 정확한 `SCOPED_ENDPOINT_QUICKSTART_OK` marker를 남겼다.
- **18개 libtest raw summaries를 직접 읽어 합계 108 passed, 0 failed, 0 ignored, 0 filtered out을 확인했다.**
- Raw `N11_PILOT` 출력을 별도로 파싱하면 등록된 12×3×3 조합 108개가 정확히 한 번씩 존재한다. 모두 `outcome=completed`, `t=1`, `failure=null`, `attempts=committed+rejected`를 만족한다.
- 이 108개 pilot configurations는 하나의 test 내부 population이다. 108개 libtest tests와 합쳐 216 tests로 세지 않는 문서 표현이 정확하다.
- **7,394개 input hash의 실행 전후 map이 동일**하고, 최종 envelope verification도 exit 0이다.

이는 선언된 Linux x86-64 / Rust 1.94.1 환경과 명시적 inventory의 실행 근거다. 전체 workspace·모든 feature·다른 platform 또는 새로운 성능 qualification으로 확대할 수 없다.

### 3. 지원 범위와 과학적 판정

17개 capability의 44개 필수 참조가 43개 고유 predecessor port에 연결된다. 실제 조사에서 누락된 port나 source/evidence path가 없었고, predecessor hash **43/43**이 일치했다.

다음 중요한 경계를 실제 source 및 producer decision과 대조했다.

- N03 기본 enclosure와 N11의 explicit shifted-gain 확장은 구별된다. Capacity 8을 일반적인 8차원 인증으로 표현하지 않는다.
- N07의 adaptive quotient 입력은 `GuardUnproved`로 거절된다.
- N08의 reference 선택 및 full-state trace·variable-operator·nonidentity connection 제한이 유지된다.
- N10의 derivative-only receipt와 별도의 finite affine-event producer가 구별된다.
- N11의 raw scalar 무할당 결과가 complete certified/error/fallback 경로로 확대되지 않는다.
- N13의 유효 168 controls와 무효 initial current 84가 구별되며, optimized matched 0 / unmatched 36 및 speedup·CI null이 유지된다.
- 원 C1/C2/C7 minima **1.7849483342823311 / 1.489466984922203 / 1.3328077123911466**과 원 adjacent-order threshold **1.9**가 보존된다.

현재 문서에서 hash, node completion, archive 재현성 또는 선택된 테스트 성공을 전체 mathematical/scientific PASS로 승격하는 표현은 발견하지 못했다.

### 4. DAG 종료

현재 `EXECUTION_STATE`는 정확히 14개 terminal node를 포함하고 모두 `completed / qualified_limited`다. N14 출력 4개를 포함한 **전체 47개 output-port hash가 현재 파일과 일치**한다.

- `next_node: null`
- `ready_nodes: []`
- `dag_status: CLOSED_SCOPED_NO_RELEASE`
- 자동 다음 version 수 0
- 비활성 연구 선택지는 실행 권한을 만들지 않는다고 명시

`EXECUTION_STATE.status=ACTIVE`는 기존 validator의 고정 요구와 호환하기 위해 유지되며, 실제 종료는 별도 `dag_status`와 terminal rows·빈 next pointers로 결정된다는 설명을 확인했다. Validator를 수정하거나 frozen DAG를 확장하지 않았다.

## 발견 사항

### P0

없음.

### P1

검토한 **연구 패키지 보존·종료 범위**에 새 blocking defect 없음.

기존 solver-promotion blockers는 `RELEASE_DECISION.json`에 정확히 남아 있다. 이들은 연구 node 종료를 막는 미수행 작업으로 재분류하지 않는다.

### P2 — 수정 완료

**Timeout 시 shell만 종료되고 cargo/rustc 자식이 살아남을 수 있었던 경로.**

초기 `run_offline.py`는 `subprocess.run(timeout=...)`으로 Bash wrapper를 실행했다. Timeout에서 즉시 실행한 shell만 종료되어 descendant processes가 target을 계속 변경할 수 있었다.

Parent는 archive나 Cargo 실행 전에 다음으로 수정했다.

- `Popen(start_new_session=True)`
- Timeout에서 process group에 `SIGKILL`
- Process exit race 처리와 leader wait
- Timeout status 및 raw logs 보존

수정된 `run_offline.py`와 `qualify_package.py`의 해당 경로를 다시 읽어 확인했다. N14에 사용된 runner SHA256은 다음과 같다.

`49fe673f8e9a74b6c9db8146e7799487ac439bd202a8eff993cfa88739122687`

이 finding은 **source inspection으로 수정 확인 후 종료**한다. 실제 timeout branch의 fault injection은 수행하지 않았고, 문서도 이를 실행 검증으로 주장하지 않는다.

### P3 / Nitpicks

새 blocker 또는 추가 시험을 요구할 사항 없음.

## 한계와 최종화 인계

이 검토는 현재 package/source identity, 실제 선택된 실행 근거 및 과학적 scope 보존을 확인했다. 원 연구 전체의 수학적 증명을 새로 유도하거나 Python oracle 전체를 재실행한 검토는 아니다. Timeout kill branch는 source-inspected이며 runtime fault-injected가 아니다.

Keystone main Change Review와 MathBox computation checklist 및 N14 계약을 읽었다. 별도 shared review/checkpoint resource는 제공된 cloud locator에서 읽기에 실패했으므로, 그 별도 형식 gate를 실행했다고 주장하지 않는다.

Parent의 남은 최종화는 다음과 같다.

1. 이 검토 결과를 기록하고 pending review fields를 갱신한다.
2. N14 payload를 기록할 때 `EXECUTION_STATE.updated_at_utc`와 `last_completed_payload_commit`에 남은 N13 값을 갱신한다.
3. 최종 metadata에 대한 구조 검증, 연구 branch commit/push, remote byte readback 및 backup·안전한 worktree cleanup을 완료한다.

이 인계는 추가 연구 노드나 solver release 실행을 승인하지 않는다. **연구 패키지와 유한 DAG 종료는 수용 가능하며, solver release는 계속 HOLD다.**
