# 2026-12-14 후속 실행 인계

기준은 배포 전 연구 커밋 eeef8f42141296a608c1843a7a0bb7646af6f7e2다. 로컬 20c0e739ab49ce86be74bc7aeb474f918f7022f6 위의 미커밋 구현은 별도 작업이며 이 계획 브랜치에 포함하지 않았다. [본래 40노드 계획](../20261213_rc_production_dag/PLAN_KO.md)과 서명·증거·소유자 경계를 보존한다. [보완 그래프](EXTENSION.json)는 19개 세부 연구 과제를 추가한 제안이며 원장의 PASS나 승인 자체를 변경하지 않는다. 원본 실행기는 보완 의존성을 알지 못하므로 아래 두 판정을 함께 사용한다. 공식 상태는 0.3.0-exp.2 HOLD다.

## 1. 로컬 시작

1. 이미 개발 중이면 별도 writer를 시작하지 말고 현재 작업자에게 전달한다. git status, diff, untracked, commit/tree/crates, 원장 head와 실제 build를 먼저 보존한다. 현재 dirty 파일을 이 브랜치로 바꾸거나 reset, stash, clean하지 않는다. 새 worktree는 no-checkout부터 시작하고 OQ-6을 지키는 명시적 개발 파일 경로만 가져온다. 보완 패키지는 이 계획 브랜치의 단일 디렉터리를 새 연구 worktree에 복사하거나 기존 계획 worktree에서 실행한다. 원본 608개 입력을 검증할 때는 동결 부모를 사용한다.
2. 외부 보존 영수증 /home/cosmosapjw/vigilode-preserved/20261213-dag-exec/PUBLISHED_CLOSEOUT.json의 SHA-256 f1285c044274991b8a670fd47f5895bef5be38595367ca3d2d258bc3c79fcdfb와 기존 원격 ref를 확인한다. [연구 자료 감사](AUDIT.json)와 [전체 조합 지침](SEARCH_KO.md)을 읽는다. 실험은 개발 문제만 쓴다. 실행 전에 df -h와 동시 작업을 확인하고 벤치는 독점 CPU에서 직렬 실행한다.
3. 아래에서는 소유자 승인 원본을 독립적으로 확인했을 때만 신뢰 핀을 사용한다. 보완 원장 경로는 첫 실행에만 새로 만든다. 이 명령은 처음 21건의 상태 재현용이다. 그 뒤에는 반드시 마지막 외부 보존 head와 그때까지의 승인 핀을 사용한다. 새로운 기록을 오래된 값에 맞춰 되돌리지 않는다.

```bash
set -euo pipefail
D=research/vigilode_release/20261214_production_continuation
O=research/vigilode_release/20261213_rc_production_dag
V="$HOME/vigilode-preserved"
L="$V/20261213-production-ledger"
S="$V/20261214-continuation-ledger"
mkdir -p "$S"
B=817f24403d49e83790625c58a5aa7bba035af19aef5afd936459447382fedb41
C=5198c6bc08c77dbe7787300f45c1ba71f16709ec7bdd31b465169fe0e1288cfc
pins=(--trust 0133b030b84636b93a9a81749b4340c413004ebda7f4fec226430ea156074c9e)
bash "$D/check.sh"
python3 -B "$O/track.py" --ledger "$L" --head "$B" "${pins[@]}"
args=(--ledger "$L" --head "$B" "${pins[@]}" --side "$S" --side-head "$C")
python3 -B "$D/advisor.py" "${args[@]}"
python3 -B "$D/advisor.py" "${args[@]}" --form B00
```

초기 기대값은 본래 H20, 보완 B00이다. B00을 마치면 B01, B02, P21이 독립 후보가 된다. 로컬 원장에 이미 H20 이후 기록이 있다면 새 계획보다 앞선 역사적 결과로 존중한다. 보완 의존성을 건너뛴 기록은 RECONCILE 상태에서 읽기 전용으로 비교하고 소유자 검토 후 별도 revision을 연다. 프로그램이 재승인을 발급하지 않는다.

## 2. 실행과 기록

- 한 writer만 양쪽 원장을 관리한다. 연구 작업은 각자 다른 worktree와 출력 경로에서 수행한다. 먼저 실패하는 테스트, 독립 유도·기준, 최소 수정, 반증과 제거 대조, 실제 비용, 영향 회귀를 한 단위로 한다. 기존 노드의 세부 R1–R10과 C1–C10 대응을 남긴다.
- 기존 노드는 본래 track.py에서만 기록한다. 추가 노드는 원본에 넣지 않는다. advisor.py --form NODE의 결과를 원장 밖에 작성한다. actor, reviewer는 서로 다른 실제 담당자다. commit은 검토된 실제 SHA다. 노드 산출물·review·validation·raw_manifest는 실제 바이트를 각각 SHA-256으로 해시해 보완 원장에 <hash>.blob으로 보존한다. 정본 영수증과 diff, build 별 SHA, 실제 명령·환경, 실패와 재현 결과, 이전과 다음 노드를 포함한다.
- decision은 PASS, REPAIR, REOPEN, HALT 중 하나다. severity는 NONE, MINOR, MAJOR, BLOCKER 중 하나다. PASS에는 NONE만 허용한다. 유효성은 reviewer가 검증한다. 임의의 자기 서명, 확인 자료를 이용한 재학습 및 자동 승인은 금지한다.
- 양식 파일을 원장 외부 NEXT로 준비하고 아래처럼 검사한다. 단일 writer가 원본과 보완 head를 재대조하고 변경이 없을 때만 preview의 side_count−1을 5자리로 왼쪽 0 채움한 이름의 .json으로 원본 입력을 배타적 생성한다. 쓰기 완료와 fsync를 확인하고 preview에 표시된 side_head로 다시 검증한 다음 별도 보존한다. 기록은 추가 전용이다. advisor는 읽기 전용 검사기다.

```bash
python3 -B "$D/advisor.py" "${args[@]}" --preview "$NEXT"
```

- 원본의 현재 head, 보완 head를 갱신하고 args를 다시 구성한다. stopped가 있으면 그 사유를 처리한다. 실행 가능한 개발 경로가 남으면 한 노드 보고로 종료하지 않는다. dev 시도는 최초 포함 최대 3회다. 기각된 개별 mutation은 노드 시도 횟수에 섞지 않는다. REOPEN은 근거가 깨진 dev 및 의존 후손을 무효화한다. 양 원장에 걸친 오염은 두 head를 보존하고 새 revision으로 재검증한다. MAJOR/BLOCKER, 독립 심사 실패와 OQ6 이후 변경은 소유자에게 돌린다. 기존 승인에 영향이 있는 발견은 확인 자료 접근 전에 별도 판정한다.
- advisor가 검사하는 범위는 의존성, 일부 형식, digest와 증거 파일의 존재다. 검토자의 신원과 증거의 실제 과학적 내용은 인증하지 않는다. 후속 연구용 private source, 검토자 정보, 토큰, 보호 데이터는 연구 push에서 제외한다.

## 3. 노드별 산출물과 통과 기준

원래 S00–S02, H40, M00–M40, P10–P20, Q10–Q30, H00, H10은 21개 원장 기록으로 유지한다. P10–P12의 diagnosis 완료, M30의 미연결, Q10의 중대 회귀가 release_qualified=true로 바뀌지 않는다. 추가 과제의 키는 순서가 아닌 고유 식별자다. 예를 들어 H21–H24는 H20 결과를 기록하기 전의 보완 과제다.

|추가 ID|선행|실행|통과 기준|산출물|
|---|---|---|---|---|
|B00|H10|원장 21건의 공통 접두사, 원격·로컬 부모, 작업 중인 diff 및 미추적 파일을 별도 보존한다.|원본 불변, 영수증·핀·활성 작업 소유자와 현재 SHA 확인|snapshot|
|B01|B00|final_status, 전체 ID, 소비 증거, PENDING/누락/오타/중복/합성 성공을 검사한다.|역사 103/518/6694 재현, native 판정에 빈 증거나 0 활성 불허|schema|
|B02|B00|H00 범위와 미커밋 변경을 대조한다. client 단독과 RHS/dense 확장을 격리한다.|서면 확장 승인 또는 원래 허용 범위의 후보만 사용|scope|
|H21|B02|중간점 생성 시 finite를 검사하고 finite 상수 RHS와 비유한 midpoint, 실패 우선순위·카운터를 시험한다.|호출 전 거부 또는 동등한 차단 증명, 기존 의미 차이는 명시, 거짓 성공 0|midpoint|
|H22|B02|결합 DAE에서 원 좌표 residual 및 오차 증폭을 평가한다. 3×3 반례, 피벗 교환, 64/65, 극단 척도를 시험한다.|국소 pivot 단독 승인 0, 근거 부족 시 안전 거부, 모의·실제 반환 분리|coupling|
|H23|H21 H22 B01|E3 양 진폭과 rtol=1e-6,1e-8,1e-10,1e-11,1e-12에서 3 API, LegacyGuard, 독립 2계열과 원 H40 회귀를 실행한다.|모든 30개 API 셀 원인 판정, 허위 성공·기존 정상 회귀 0, 필수 유효 셀 복구|dae|
|H24|H23|승인된 최소 조립본으로 client/RHS/dense 제거 대조를 준비한다.|승인 범위·build 입력 SHA와 실제 소스 일치, 동결본과 출력/실패/할당 계약 유지|build|
|H31|H30|guard, H1, client, final의 원시 12블록을 재집계하고 다른 CPU/재빌드의 민감도를 별도 기록한다.|3차원 strict <1.20, 모든 witness·할당·실패 규칙 충족, 출처 불명 시간 0|cost|
|P21|B00 P20|r=1 c1/c7/c2를 서로 분리하여 기존 격자와 독립 제조해에 재현·수정한다.|세 원계약과 정상 보조 계약 통과. 진단 완료·r2 대체·문서 수정만으로 통과 불가|spatial|
|Q31|B01 Q30|Q10 기준해 불일치, Q20 timing 권한, Q30 실행 키와 Clippy 원인을 분리하고 재시험한다.|공통 오차 기준과 무누락 키, 공개 가능한 주장 범위·경고 증분 명시|external|
|M41|B01 M40|원 M30 상태, M40 오차격자·stiff slope·실패·경로 불일치와 강한 대조군을 재구성한다.|과거 수치 재현, 점별 및 집계 통계 분리, 경로 flip 실증, 동결 규칙 digest|metrics|
|M42|M41|26개 모듈과 기존 398개 소스의 실제 소비자·활성화·불가 조건을 새 SHA에 맞춰 갱신한다.|두 유한 공간과 G2/RDI 확장 명세 및 타입 조인 규칙 동결|bindings|
|M43|M42|미연결 어댑터를 구현한다. 연결 전후 같은 입력과 counter 대조, 각 모듈 제거로 활성 검증한다.|우선 문제군 전체 ID마다 소비자 또는 기각 증거. 미구현은 명시적 부채|adapters|
|M44|M42|계수·stage graph·Krylov·resolvent·공간·사건·정책 변형을 생성하고 유효성 필터를 반증한다.|유색 차수·W·시간항·안정성과 근거별 기각 ID 보존, 원형과 단독 대조 예약|mutations|
|M45|M43 M44|유효 조합 전개, 전수 smoke, 실패 비용, 동일오차 다목적 순위 및 평가기 4셀 교차 재생을 수행한다.|선언 범위 전수 결산, 누락·중복 0, 미실행에는 최적성 주장 금지, 새 독립 개발 패널 재현|frontier|
|M46|M45 Q31|범용과 특화 후보를 분리하고 G0 개발 리허설을 새 빌드로 반복한다.|승인 전 고정한 집계와 동일오차·stiff·cold/warm·비용 계약 통과, 확인 데이터 사용 0|candidate|
|J01|J00|최종 조립 트리 하나에서 비용·정확성·공간·API·안전과 모든 보완 사항을 독립 재검증한다.|실제 조립 SHA 일치, 숨은 실패 0, 독립 검토용 원자료와 미결 목록 제공|integration|
|J31|J30|동결 RC의 빌드 입력과 모든 변경 영향 범위를 재평가하고 실제 배포물과 대응한다.|심사본 대비 차이 전부 승인·재검증, RC digest와 release inventory 동결|freeze|
|V21|V20|확인 자료 소비 기록·검증 범위·배포 대상·복구 절차가 최종 후보에 대응하는지 확인한다.|독립 검토 및 소유자 제출 자료 완성, 이 행 자체로 출시는 불가|release_review|

### H20 회귀 입력

- DenseSink::estimate에서 y0=y1=d0=f64::MAX, d1=d2=0, θ=1/2, h=1, 상수 RHS 0. 중간값이 Inf여도 defect는 0이다. 생성 전에 입력과 직후 계산 결과를 구분하고 사용자 callback 전 거부 여부를 테스트한다. 모의 내부 입력과 public API를 통한 실제 도달 가능성은 별도 보고한다.
- coupled_schur_residual_accurate에 W=[[1,1,0],[1/2,0,1],[0,1/4,−1/2+2^-24]], x̂=(0,1,0), b=(1,2^-45,1/4)를 넣는다. 국소 두 번째 행의 |r₂/U₂₂|=2^-44이어도 같은 성분 스케일 1e-7에서 전체 보정 WRMS=4.129530487다. 실제 source의 효율 척도와 부동소수점 조립을 별도 검사한다. pivot만으로 일반 인증을 주장하지 않는다. 원 좌표 고정밀 residual, LU 보정, 필요시 역연산자 증폭 추정·재검사 또는 구조적으로 한정한 증명과 안전 거부를 사용한다.
- E3 진폭 0.1, 0.4의 실제 dense·endpoint·제약과 실패/재시도 수를 확인한다. SafeDefault와 행 정규화가 공유하는 내부 기준만 쓰면 공통 오류를 놓친다. 독립 기준과 비교한다. cold path 비용도 포함한다.
- 09:41 KST 임시 8블록 final/guard는 1.24572, 1.13574, 1.08606이다. 이 빌드의 mass_dense와 rodas5p_fast는 이후 작업 소스와 다르다. H30은 새 SHA로 대각 64/65/180 소요 시간, 63·66 및 4 KiB 주소 교란 대조를 다시 수집한다. 주판정은 각 n별 12개 대응비의 중앙값이다. 설정 할당과 정상 0요청·0B, failure priority, stale factor, 비트 동일성을 별도 기록한다.

### 통합부터 공식 출시까지

1. H20은 H24, J00은 H31·P21·M46, J10은 J01, J40은 J31, R00은 V21을 원래 의존성에 더한다. 원래 G0·r=1·비용 목표 미달이면 해당 범위에서 HOLD한다. 릴리스 범위 축소, r2 대체, Epoch 변경은 소유자의 별도 결정과 신규 계약이 필요하다.
2. J10 독립 심사에서 필수 계약 실패가 모두 닫히면 J20에서 버전·노출 API·기본 라우팅·범위·지원 플랫폼과 채널을 승인받는다. J30 단일 소스 동결과 J31 재검증 뒤 J40에서 예상 키·오차·집계·실패·재시도와 확인 자료 범위를 봉인한다.
3. OQ6 별도 승인 후 V10 역사 32셀, V11 Epoch/Mass, V12 동일오차 G0, V13 외부 solver, V14 full CI·ignored·feature·fmt·Clippy·문서·downstream, V15 패키지·오프라인 복원·설치와 rollback을 수행한다. V20 독립 심사와 V21을 마친다. 확인 실패 시 관측을 튜닝에 쓰지 않고 공개 제조해로 새 개발 revision과 사용하지 않은 패널을 준비한다.
4. R00은 정확한 SHA·버전·tag·채널·파일별 해시의 별도 출시 승인이다. R10은 승인 범위만 실제 게시한다. R20은 원격 태그 역참조, 다운로드 digest·클린 설치·사용 예제·회귀를 검증한다. 부분 실패 시 추가 게시 중단과 승인된 수정 배포 또는 yank 절차를 적용한다. 공개 태그를 이동하지 않는다. R30은 보존 영수증·복원 결과·지원 범위·회귀 대응 기록으로 종료한다.

## 참조

[원래 실행 요약](../20261213_rc_dag_exec/SUMMARY.json) · [새 감사](AUDIT.json) · [인계문](HANDOFF_PROMPT_KO.txt) · [위험별 실험 설계](SEARCH_KO.md)
