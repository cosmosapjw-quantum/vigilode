# Production 품질까지의 후속 계획

이 문서는 2026-12-26 개발 결과에서 갈라지는 후속 작업이다. 12월 13일 DAG의 J00 이후 권한 경계를 계승한다. 앞쪽 H·M·Q 번호는 이 디렉터리 안에서만 쓰는 새 계획 번호다. 구버전 완료 상태를 승계하지 않는다. 새 수치 조건은 개발용 제안이며 동결된 판정식은 유지한다. 계획상의 첫 노드는 S00이다.

## 실행 및 실패 처리

- DAG.json이 노드 순서의 정본이다. dag.py는 정적 검사만 하며 권한 부여나 게이트 실행을 하지 않는다. 선행 노드가 모두 같은 source lineage에서 증거를 갖춰야 한다. 대기 중인 독립 개발 노드를 먼저 진행한다. P12/J20/OQ6/R00는 각각 별도 결정이다.
- S00→S01 뒤 P10·Q13·S02를 병렬화한다. S02 뒤 H10·A10·M12·M13·Q10을 격리한다. 의존하지 않는 문제만 병렬화하며 하나의 비용 실험 중에는 다른 측정이나 빌드를 겹치지 않는다. shared file 편집은 분리된 브랜치에서 순차 통합한다.
- 각 개발 노드는 시도별 새 경로 nodes/ID/attempt-N/을 쓴다. contract, 입력/빌드 manifest, 수리 전 실패, 실제 patch, command/return code, raw, 표의 산출물, negative controls, 독립 review 및 decision을 남긴다. 실행 전 성공 조건과 비용 예산, 현지 git research status를 확인한다.
- R1 문제와 반증 조건, R2 동결 근거, R3 가정·단위·범위, R4 경쟁 가설, R5 유도, R6 독립 계산, R7 실험 대조, R8 반례와 한계, R9 식→함수→테스트 대응, R10 판정·보존을 각 시도에서 실제 자료와 연결한다.
- C1 수리 전 재현, C2 원인 추적, C3 대조 가능한 설계, C4 격리·자원, C5 최소 수정, C6 실제 실행, C7 독립 관측량 비교, C8 정밀도/비용 사다리, C9 변조·경계·교차 검토, C10 판정 및 복원을 수행한다. 해당 없는 항목은 사유를 적는다.
- dev 실패는 수치해석·구현·관측·환경·권한으로 분류한다. 원인을 고치는 새 시도는 노드당 최대 3회다. 매번 새 가설과 기존 반례의 회귀를 요구한다. 소진 또는 의존 결함은 BLOCKED, 나머지 독립 노드는 계속한다. 코드 변경은 영향을 받는 후손과 동결을 무효화한다. DAG 역방향 간선 대신 새 시도 이력을 연결한다. confirm 실패는 즉시 봉인 후 HOLD다. 개발에 사례를 반출하거나 같은 holdout을 재사용하지 않는다.
- 소유자·독립 심사·게시 작업은 자동 실행 대상에서 제외한다. 현재 P21의 MAJOR는 닫히지 않았다. 개발 branch push가 release 채택, 기존 default의 교체, Epoch 승인이나 접근 허가를 뜻하지 않는다.

## 노드별 작업 명세

| ID | 선행 | 주체 | 실험·수정 | 통과 또는 중단 기준 | 고유 증거 |
|---|---|---|---|---|---|
| S00 출처 복구 | — | dev | origin SHA·부모 3개·crates tree와 보존 영수증을 대조하고 선택 경로만 복원한다 | check.sh 및 아카이브 해시 일치, 깨진 SHA 거부 | snapshot.json |
| S01 빌드 격리 | S00 | dev | source tree, Cargo.lock, rustc -vV, flags, features, target, profile로 출력 경로를 분리한다. 바이너리 해시를 실행 직전과 직후에 수집한다 | 동일 mtime의 다른 커밋 실험에서 stale 재사용 0, 누락된 fixture는 환경 실패 | build.json |
| S02 관측량 계약 | S01 | dev | 모든 출력 필드를 measured, derived, unavailable로 구분하고 원시 시계열과 stage trace를 독립 집계한다 | peak 복제, placeholder 0, 완주하지 않은 기준해 및 누락 셀 음성 대조 기각 | schema.json |
| H10 Mass 비용 꼬리 | S02 | dev | Oregonator diag_1e-3..1e3_2 × 3 rtol과 나머지 4건에서 최초 거부의 원인, PLU 성장, η, 보정 전후, 재분해, dt를 저장한다 | 246건 × plain·전세대·현행 대응, 7건 원인별 계수 합과 실제 시도 일치 | first_failure.jsonl |
| H11 잔차 보정 절제 | H10 | dev | 기존 1회 보정, 보상 합산, 사전 행 스케일링, 별도 인증형 평형화를 하나씩 바꾼다. 특이 DAE·비정상 입력은 제외한다 | 무보정 대조 포함, 기존 거부기준 유지, 같은 LU의 원래 RHS 재검사와 실패 무효화, 추가 solve 전수 계수 | refine.jsonl |
| H12 전방오차 독립 심사 | H10 | dev | 9개 악화와 scaled>1 전부에 독립 Radau 또는 다중정밀도 해, 확산 행렬 지수와 보존량을 적용한다. t별 peak도 측정한다 | 서로 다른 방법·정밀도에서 참조 불확도가 목표의 1/10 이하. 미해결은 분쟁으로 보존 | oracle.json |
| H13 Mass 안전성 | H11, H12 | dev | 두 공개 API, n=1·2·63~66·180, M 종류, pivot, subnormal, 상쇄, H22 결합 Schur, 캐시 재사용, ±1 ULP를 교차한다 | 1,314 및 이전 안전성 세트 거짓 성공 0, DAE 구제 오적용 0, 실패 후 새 factor와 오염 없는 재실행 | safety.json |
| H14 Mass 종단 비용 | H13 | dev | 고정 CPU, 단일 스레드, 독립 프로세스 Williams 12블록으로 초기화·정상·retry·전체 경로 시간과 메모리를 분리한다 | 기존 64/65/180 witness별 <1.20, 정상 0 req/0 B, 246 완주 및 대조 대비 >1.5배 시도 0을 추가 개발 목표로 보고 | mass_wf.json |
| A10 제안과 실행의 대응 | S02 | dev | Rust가 실제 소비한 tableau, c, b_hat, dense, projection, preconditioner 해시와 활성 횟수를 되돌려준다. 82행을 격리 재실행한다 | 미소계수·미사용 축·무효 모듈의 거짓 attribution 0, 출처 다르면 캐시 miss | bindings.jsonl |
| A11 연구 하네스 교정 | A10 | dev | H1 유리수 및 directed interval, 투영 off, 스칼라 split, stage permutation, embedded와 dense 독립 변이를 replay한다 | 음성 대조를 놓치면 하네스를 먼저 수정한다. 미판정 interval은 독립 증명 전 채택 불가 | mutants.jsonl |
| A12 수학 모듈 조합 | A11 | dev | 자산→소비자→수학적 전제→native counter 연결 후 호환 그래프에서 소비 가능한 조합을 열거한다 | 전수 공간 분모와 제외 사유 보존, 예산 밖은 미실행. 쌍 및 지정 삼중 상호작용 커버리지 공개 | coverage.json |
| M10 F02·F03 DAE | A11 | dev | 투영 잔차와 G_z 조건수, 비선형 index-1, 비가환 분할, 비자율 f_t 및 불일치 초기조건을 분리한다 | DAE.csv 15행 재현, 단계·출력·보간 제약 ≤1e-10인 지원 셀만 허용, 특이 G_z는 명시 거부 | dae.json |
| M11 F04 통합 대수 | A11 | dev | DOPRI 환원과 ROS·IMEX의 유색 rooted tree, stiff limit, FSAL, step rejection 후 캐시와 dense 출력을 독립 검산한다 | 기존 환원 비트 및 차수 유지, 비가환·내부 θ·embedded 단독 오염 검출 | rdi.json |
| M12 F05 구조 판단 | S02 | dev | 5D 은닉 반례와 다중쌍·시간 재규격화·비선형 JVP에서 위험 판정과 보수적 abstain을 검증한다 | 보호 필요 반례 오선택 0, 실패·폴백·탐침 JVP 전수 계수, 입력 순열별 보고 | routing.json |
| M13 F06 공개 경로 | S02 | dev | 행형 band scratch를 per-solve workspace에 연결하고 packed 경로를 명시 분리한다. 재진입·병렬·부분채움·오류 복구를 시험한다 | 비대칭·편대역·불규칙 입력에서 독립 dense와 시각·상태 일치, 정상 변환 0 req/0 B 실측, 전체 복사량 공개 | band.json |
| M14 F01과 전처리 | A10, M12 | dev | G3·FRG·혼합·보호군을 current/frozen W, 희소·대각 PC, Krylov 재시작에 교차 적용한다 | 정밀도별 6셀 모두 달성해야 합산, 실제 잔차·RHS·JVP·PC·실패 경로 보존, 독립 참조 대조 | krylov.json |
| M15 출력과 이벤트 | M10, M11, M13 | dev | A9·C3 지정 시각을 저장하고 E5는 보간 다항식 도함수로 구간 분할한다. E4·접촉·중복·역방향 포함 | 내삽과 재시작 구분, E5 A 2/2와 B 4/4, 잘못된 근·중복 0, 불확실 근 별도 분류 | events.json |
| M20 후보 선별 | A12, M14, M15 | dev | 고정 목표에서 문제별 최소 실측 비용, 실패·제약·할당을 포함한 Pareto 전선과 leave-one-family-out 결과를 산출한다 | 유효한 13개 목적과 전수 분모, 하드 실패 없는 후보만. 보간·미측정 0 대체 금지 | front.json |
| P10 기존 공간 계약 재현 | S01 | dev | 기존 c1/c7 Cartesian, reaction과 c2 sphere의 실제 차원·경계·격자·노름으로 재실행한다 | 1D DFT 및 원 보고서와 차이를 분해한다. 실패 행은 성공으로 수정하지 않는다 | spatial_failures.json |
| P11 F07 대안 설계 | P10 | dev | r=1 보존과 opt-in r=2를 구분하고 FV4/SBP 경계, 5중대각, W-대칭, W-CG 잔차 및 축 조건을 검증한다 | 상수 보존, 가중 NSD·flux·수렴률, 구면 극·경계 반례 및 시간 오차 분리. 단조성은 별도 검증 | spatial_options.json |
| P12 공간 범위 결정 | P11 | owner | P21 MAJOR에 대해 원 계약 수리, 명시적 지원 범위 개정, HOLD 중 서명된 선택을 받는다 | 합의된 노드·버전·계약 ID 필요. HOLD 또는 미승인은 차단 유지 | spatial_scope.json |
| P20 공간 통합 | P12 | dev | 승인 범위에 한해 실제 Rust 연산자·수반·MOL·F07 종단 시험을 다시 실행한다 | 원 계약 실패 이력 불변, 새 범위 전수 및 이동 경계·격자 refinement 회귀 통과 | spatial_close.json |
| Q10 외부 비교 분류 | S02 | dev | 8개 arm의 구조 제공량을 명세하고 372행 재분류 차이와 B1-L2 4셀의 계획을 사전 등록한다 | 라벨 변환 전수 대응, 216개 각 셀에 유일한 상태와 이유, stale baseline 즉시 기각 | league.json |
| Q11 외부 기준해 | Q10 | dev | 52개 분쟁·11개 전원 실패부터 독립 고정밀 방법과 정밀도 사다리로 endpoint·peak·events를 점검한다 | 분쟁/미도달은 승패 분모에서 분리하며 원시 기록에서 누락하지 않는다 | reference.json |
| Q12 외부 재실행 | Q11, M15, H14 | dev | 동일 소스·빌드·스레드로 native 솔버와 외부 adapter를 분리 측정한다. A1·D6 단계 한도 및 timeout 분석 포함 | 공통 목표별 양측 비용과 단측 실패·제외 셀 공개, 셔플 순서·블록별 변동·재표본 구간과 raw 일치 | external.json |
| Q13 회귀 범위 | S01 | dev | Cargo metadata로 workspace 타깃·features·ignored·doc·examples를 열거하고 dev/measurement/release 분리, adjoint 58건과 c5 n400/800을 샤딩한다 | 선언=실행+명시적 차단, 중복·누락 0. MSRV/현재 stable, fmt·all-target clippy·ABI·복원 및 자원 예산 검증 | coverage_ci.json |
| J00 후보 조립 | H14, M20, P20, Q12, Q13 | dev | 해당 게이트를 통과한 단일 후보와 보호 fallback을 새 통합 트리에 재구축한다 | 원래 G0와 축소된 지원 범위를 구별하고 API별 golden 재실행. 모든 blocker 연결 | integration.json |
| J10 독립 반증 | J00 | review | 구현자가 아닌 검토자가 최악 셀과 숨은 비용을 원시 자료에서 다시 계산하고 별도 빌드로 복원한다 | MAJOR 0, 재현 불일치 0, benchmark 선택 편향·실패 누락 0 | review.json |
| J20 정식 범위 승인 | J10 | owner | 후보·기본 경로·Epoch·P21 처분·G0 문구·버전을 소유자에게 제시한다 | 범위와 결정을 명시한 별도 승인 없이는 동결하지 않는다 | owner_scope.json |
| J30 RC 동결 | J20 | dev | manifest, 소스·도구·새 Mass 전이 파일과 실행 스크립트까지 closure를 해시한다. 과거 pin은 원본 유지 | 복원 빌드와 원본의 공개 결과 동일. 코드 변경 시 동결 무효 | freeze.json |
| J40 확인 프로토콜 | J30 | review | 판정식·공정 비용·실패 분모·예산·재실행 원칙·공개 가능 요약을 미리 고정한다 | 독립 검토 및 봉인. 확인자료 읽기 0 | prereg.json |
| OQ6 확인 접근 승인 | J40 | owner | 소유자가 특정 tree·대상·접근자·회수·기간을 명시한 권한을 따로 부여한다 | LOCKED 기본, 부재·불일치·만료 시 열람/실행/요약 모두 금지 | access.json |
| V10 역사 재검증 | OQ6 | confirm | 승인된 G-E3-6 판정식으로 역사 버전을 별도 복원한다 | 사전 등록 ID·historical pin·결과 전수 일치 | historical.json |
| V11 현행 확인 | OQ6 | confirm | 새 RC의 Epoch·Mass·DAE·F06을 동결된 검정으로 확인한다 | 거짓 성공 0과 사전 수치·시도·할당 기준 동시 만족 | mass_confirm.json |
| V12 G0 판정 | OQ6 | confirm | 원 G0의 모든 conjunct를 개별 판정하고 범위가 좁은 claim을 분리한다 | 미평가 항목은 미달성, 임의 분모 변경 불가 | g0.json |
| V13 외부 비교 확인 | OQ6 | confirm | 동결한 리그/참조/시간 조건으로 일회성 비교한다 | 사전 등록 실패 분류·최악 비용·통계 검정 모두 충족 | benchmark_confirm.json |
| V14 전체 회귀 | OQ6 | confirm | 승인한 플랫폼·toolchain·feature 전체와 패키지 ABI를 검증한다 | 누락·무단 ignored·실패 0, shard raw와 합계 일치 | ci.json |
| V15 배포 리허설 | OQ6 | confirm | 격리된 빈 소비자에서 package list, offline build, dry run, 문서 예제, 롤백 절차를 점검한다 | 공개 업로드 0, 배포물에 승인 밖 자료 0, 소비자 smoke 성공 | rehearsal.json |
| V20 독립 종합 감사 | V10, V11, V12, V13, V14, V15 | review | 동일 freeze에서 승인한 영수증 6개, 원인별 미해결, 공표 문구와 소스 일치를 검사한다 | 전부 유효하며 미해결 차단 0, 변경·누출은 release HOLD | verdict.json |
| R00 출시 승인 | V20 | owner | 소유자가 정확한 SHA·버전·tag·registry·공표 범위와 복구 책임자를 확정한다 | push 권한과 별개다. 서명된 단일 승인 전 게시 금지 | release_auth.json |
| R10 수동 배포 | R00 | manual | 승인된 담당자가 버전 충돌과 승인 SHA를 재확인해 지정된 순서로 태그·패키지를 게시한다 | 대상별 readback 저장. 부분 실패 시 중복 게시 없이 즉시 정지 | publish.json |
| R20 배포 후 확인 | R10 | review | 깨끗한 별도 소비자 환경에서 받아 원격 태그·checksum·최소 API 및 대표 해를 대조한다 | 불일치 시 사고 대응·소유자 통지, 승인된 복구 절차만 사용 | consumer.json |
| R30 연구 종료 | R20 | manual | 독립 복구 시험, 호환성 표, 한계, 유지보수 일정, 영수증을 보존한다 | 원격 SHA·보관 해시 및 소비자 확인 일치, 활성 worktree 보호 | closeout.json |

## MathHarness와 AutoSim 사용 규칙

1. tools/mathharness_vigilode의 H1 exact 스크린과 native directed interval 판정은 각기 보존한다. 구간 판정 null은 미검증이다. 신규 stage 계수는 명시성·행합·유색 트리·비가환 조건·stiff limit·embedded 및 dense 조건을 유리수로 검사한 뒤 Rust 소비 증거가 있는 것만 실험한다. native가 받지 않는 축은 UNBOUND다.
2. Cargo 모듈, 예제, 과거 거부 및 실현되지 않은 이론안까지 ID로 목록화한다. 가용/미구현/수학적 비호환/권한 차단/폐기 사유를 남긴다. 축은 DOPRI·ROS-W·IMEX 분할, 질량 및 Schur, current/frozen W·LU·JVP·G3·FRG·선행조건자, 제어기·기각·FSAL, dense·events·저장, SBP/FV·가중 CG·공간 수반이다. 폐기안은 음성 대조로만 쓴다.
3. singular M에 명시적 역행렬, 일반 비대칭 행렬에 근거 없는 CG, JVP 없는 matrix-free, 투영 없는 DAE 보간, 새 판정 없는 계수 혼합을 배제한다. 허용 조합 전체를 정규 ID로 스트리밍하고 분모·호환 제외·중복·실행·미실행 수를 합산한다. tractable한 부분공간은 전수 실행한다. 큰 공간은 단독 절제→허용 쌍→M×W×scaling, JVP×PC×routing, stage×embedded×dense, spatial×boundary×solver 삼중 조합→생존자 주변 전수의 순서다. 미탐색 범위에서는 전역 최적을 주장하지 않는다.
4. 동일 수치 입력의 음성 변이를 먼저 실행한다. 잘못된 변이가 통과하면 평가기를 먼저 고치고 schema를 올려 영향받은 후보를 재실행한다. 후보가 드러낸 새로운 실패는 다음 세대의 공개 개발 반례로 고정한다. hidden 데이터, 평가기 임계치 최적화 및 증거 없는 실행 간 캐시 공유를 금한다.
5. 성공·거짓 성공·제약·물리량·비용을 분리한다. 동일 달성 오차와 동일 관측점에서 비용을 비교한다. 후보별 기각·재시도·probe·fallback과 setup, steady, end-to-end를 포함한다. 시간, 메모리 및 실제 연산량을 섞어 단일 가중치로 은폐하지 않는다. 불완전한 전선에는 무순위 판정을 유지한다.
