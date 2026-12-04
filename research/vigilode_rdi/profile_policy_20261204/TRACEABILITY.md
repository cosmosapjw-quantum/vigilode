# R/C 추적성: 선택된 repair003의 실제 근거

이 문서는 원래 R1–R10 / C1–C10 계약에 대한 현재 보수의 연결을 보여준다. 닫힌 연구 DAG를 재실행하거나 새로운 주기를 시작한 기록이 아니다. 기존 수치식·차수 검증·외부 adapter 결과는 해당 baseline에서 재사용하며, 이번에 실행한 내용과 구분한다.

| 계약 | 이번 산출물 또는 재사용 | 근거 상태 |
|---|---|---|
| R1 | ③의 explicit API/profile 범위, 4 frozen case, 자원·stop 조건 | CONTRACT.json |
| R2 | 기존 native API·V2 참조해·①② 결과와 SciPy/SUNDIALS primary semantics | review/CONTRACT_REVIEW.md, THEORY_CONTRACT.md |
| R3 | endpoint/interior 오차·requested/retained/landing·실제 control·권한 분리 | API_USAGE_KO.md, api_policy/README.md |
| R4 | Endpoints / RequestedSamples / RetainedContinuous / StepLandings의 구체 사상 비교 | api_policy.rs, frozen pair iterator |
| R5 | payload 원소 수·배타 시간 합·조건부 reuse 평균 비용 유도 | THEORY_CONTRACT.md |
| R6 | CAS 부호 검사, 독립 정수 계산, 한 차례 독립 구현 검토 | SYMBOLIC_COST_CHECK.json, INTEGER_COST_CHECK.json, review/CODE_REVIEW.md |
| R7 | 고정 native campaign·독립 참조 오차·실제 work/parity | campaign_001/ |
| R8 | API 계약 채택과 제한된 timing 결론; G0/default 새 승격 없음 | RESULT.json, REPORT_KO.md |
| R9 | 공개 ApiRequest/ApiRun/ApiReceipt와 실제 execute_*로 계산 연결 | api_policy.rs, consumer.rs |
| R10 | source/data/binary identity, 결과·한계·재개 명령 보존 | EXECUTION_INPUTS.json, RESUME.md, 외부 backup/publish receipt |
| C1 | base7479…, 사용자 지정 허용오차·원래 strict error gate 유지 | CONTRACT.json |
| C2 | 실제 entry/driver/backend/control부터 반환 clock까지 추적 | API receipt, MODEL_SOURCE.json, fixture4 identity |
| C3 | 출력 계약 dispatch·계측 단위·배타 callback 범위·별도 allocator 설계 | THEORY_CONTRACT.md, instrumentation.rs |
| C4 | disjoint A/B 구현·C 단일 리뷰·parent runner, 빌드 후 고정 core 측정 | api_policy/profiling/review 기록, ENVIRONMENT.json |
| C5 | 다섯 공개 실행 함수, 두 profiler entry와 실제 frozen consumer | crates/vigilode/ 변경 파일 |
| C6 | API 최초10+후속1 검사, consumer295 검사/53호출, validator9 검사 | 원본 logs 및 revision별 source snapshots |
| C7 | fixture4 구조·float bits, 초기값/물리시각/상태차원/finite/완료와 참조해 비교 | FIXTURE_CHECKS.json, RUNS.jsonl |
| C8 | 612 primary+138 diagnostic, strict gate17pair, 10,000 bootstrap, phase/allocation | campaign_001/RESULTS.json |
| C9 | control mismatch/unsupported-provider 분류/실패집계 검토와 필요한 최소 수정 | review/CODE_REVIEW.md |
| C10 | 범위별 채택 판정, 정상 commit/push·remote 확인·백업·정리·handoff | REPORT_KO.md, RESUME.md, preservation receipts |

구현 검증과 수학적 정확도, native 완료 상태, 권한 admission, 보존·게시 상태는 서로 다른 상태다. Manifest가 유효하다는 사실만으로 numerical claim을 승인하지 않았다. Native success 및 fixed physical clock/initial/state/error/work 확인 뒤에만 해당 timing pair를 해석했다.

## 해결된 구체 결함

1. PreparedSparse의 실제 Off와 요청 Options 값 불일치: 새 opt-in surface는 unsupported control을 callback/cache take 전에 거절한다. Legacy surface의 동작 변경은 이번 범위에 넣지 않았다.
2. Sequential nonband SparseJvp의 lower/native generic failure: 동일한 callback 전 거절을 typed SequentialNeedsExplicitJacobian으로 드러냈다. 새로운 assembly 권한이나 solver를 추가하지 않았다.
3. 실패한 native JSON 두 leg가 pair 집계를 KeyError로 중단시킬 가능성: valid/digest/work 존재 여부를 검사해 실패 pair를 보존하고 timing admission을 거절하도록 고쳤다.
4. Profile consumer의 초회 module import 및 이후 큰 JSON macro compile 오류: 실행 로그를 남기고 필요한 import/metadata 구성을 수정했다. 최종 build004는 입력 변화 없이 완료했다.

실패 및 수정 전 소스·로그를 삭제하거나 허용오차를 바꾸지 않았다. 새 공개 계층 이외의 production selection/default, tableau, frozen DAG/SSOT 30개 파일은 그대로다.
