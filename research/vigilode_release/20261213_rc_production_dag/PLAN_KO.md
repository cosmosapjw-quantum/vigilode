# VIGILODE 개발에서 production까지의 실행 계획

상태는 HOLD. 현재 연구 결과는 S00의 검토 입력이다. 이 계획의 어떤 PASS도 미리 발급되지 않았다. release authority는 소유자의 범위 한정 승인과 실제 배포 증거에 있다. 이 그래프는 엄격한 범용 성능 주장까지 포함한 하나의 제안이다. 기능을 덜 포함하는 릴리스라면 J00을 몰래 건너뛰지 말고 소유자와 새 범위 및 근거를 버전으로 분리한다.

## 진행 순서

S00 → S01 → S02 후 H40, M00, P10, P11, P12, Q10, Q30을 독립 worktree와 별도 출력으로 병렬 실행한다. 소유자 결정 H00이 보류돼도 이 일곱 경로는 진행한다. 의존성이 풀리면 다음 dev 노드로 계속 이동한다. 측정은 동시 컴파일과 분리해 단독 CPU 및 고정 스레드로 직렬 실행한다. H00을 포함한 모든 의사결정은 해당 시점의 검토 자료에 결부한다.

|노드|선행|담당|실행|통과 기준|산출물 키|
|---|---|---|---|---|---|
|S00|–|dev|외부 영수증과 commit/tree/부모·원격·복원 해시 확인, 연구 check.sh 실행|오염 0, 독립 worktree, 원시 입력 고정|snapshot|
|S01|S00|dev|AGENTS, G0, owner 결정, timing authority 및 과거 실패 전체 ID 매핑|OQ-6 잠금, 미해결 목록과 지원 범위 고정|authority|
|S02|S01|dev|기존 C8·ORC 검증 보완을 새 실행기에 이식, 단계별 시계 분리 및 컴파일 출처 확인|변조 8종과 기존 10종 거부, 길이·시각·경로·카운터·복수 결함 순서 보존|evidence|
|H00|S02|owner|H0+nonfinite 허용 범위와 원 guard 공통 목표를 소유자에게 확인|명시 승인, 목표 변경은 별도 재등록하고 역사 목표 병기|cost_scope|
|H10|H00|dev|같은 n=64에서 주소 차 mod4096·패딩·순서 무작위화, 63/65/66 별도, 계측/비계측 분리|같은 커널·상태비트·카운터, 계측 중첩 및 관측 비용 명시|alias_panel|
|H20|H10|dev|H1 위 H0 및 finite 융합, 주소 배치 대조 포함 요인설계, 전행 오류 우선순위 유지|원본 W와 대각 상쇄·NaN·피벗·실패 재사용 회귀 0|assembly|
|H30|H20|dev|동결 guard·H1·절제·후보의 C8, 신규 파형과 정확도 회귀 및 배정별 원자료|전 n 대응비 <1.20, 직접·정상 0 B와 0 요청, 설정비 별도|mass_cost|
|H40|S02|dev|다중 대수행·행스케일·조건수·API·사건·비자율·대수 0행과 B opt-in 검증|255·ADV·48·108·18·경계, 오답 성공 0, 거절과 복구 구별|mass_safety|
|M00|S02|dev|398개 src 변동과 M01~26 매핑 갱신, 선언·정의역·실제 호출점·비활성 축 기록|모든 소스에 역할 또는 보류 이유, 구문상 참조와 실제 소비 분리|bindings|
|M10|M00|dev|7개 제품군, G2, RDI, 단계 및 모듈 결합을 완전 열거하고 호환성·예산·대조 예약|원시 키 수와 shard 합 동일, 미구현 소비자 명시, 전수·표본 구분|universe|
|M20|M10|dev|raw-U와 K, 색트리, 비가환·비자율·질량, embedded/dense 별도 유도 및 변형|오차차수·안정성·연산 DAG·차원 증거, 반례는 회귀로 고정|order|
|M21|M10|dev|G1×G3 또는 FRG, 물리 우전처리, projection·다항·transpose·restart 절제|활성 카운터·true residual·실패 비용, 미측정 보상 0|krylov|
|M22|M10|dev|SBP·구면·분리·희소·Schur·resolvent·phi·좌표·보존량·RETRO·adjoint 소비자 결합|각 영역 독립 기준·고장 주입·제거 대조 모두 존재|structure|
|M23|M10|dev|endpoint·dense·stream·event·hybrid·재시작·오차예산, A1/A2 및 비용 기반 유보 비교|전 성분·공통 시계·실제 driver·거절 이력 일치, 저장·재구성 비용 포함|output|
|M30|M20 M21 M22 M23|dev|6개 선택 예산의 대조 예약과 효과 기반 중복 제거, 기준/부모/제거/결합 paired 비교|대상별 Pareto와 미매칭 보존, train 전용, 전수 실험 의무 결산|frontier|
|M40|M30|dev|regular stiff·oscillatory·nonnormal, 보호 sequential/adaptive JF RODAS5P 기준과 공통 외부오차 곡선|Fast J/뉴턴 0, 차수 ≥4.8, 중위 깊이 ≤8, fallback ≤0.10, 속도 ≥1.15, 단계비 ≤1.2 개발 리허설|generic|
|P10|S02|dev|c1 경계별 제조해, 공간/시간 오차 분리, c1_secondary 독립 회귀|동결 원 기준의 모든 경계 수렴 및 보조 계약 유지|cartesian|
|P11|S02|dev|c7 원 RHS와 경계 source의 일관성, 질량·비선형 항 절제, 독립 격자 세분화|원 2차 기준과 기존 정상 케이스 유지|reaction|
|P12|S02|dev|c2 극점·내부·전이 고리의 가중 오차와 보존, 축대칭·비축대칭 대조|원 내부 2차·극고리 1차, r2 결과 대체 금지|sphere|
|P20|P10 P11 P12|dev|r1 원 계약과 r2 opt-in, line solver·W-CG·스펙트럼 NSD·adjoint·병렬 검증|1~3D·구면과 58개 adjoint, c5 n400/800 실패 분류, 무단 범위 축소 0|spatial|
|Q10|S02|dev|E3 2.72e-8 충돌을 독립 소스·정밀도·시계·규범으로 분해, 내부와 외부 adapter 분리|오라클 합의 예산 및 미해결 셀 명시, 불일치 셀은 채택 금지|reference|
|Q20|Q10 M23|dev|L-0007·L-0010·L-0025 및 부하·열·스레드·시계 권한 확인, 외부 설치/실행 격리|권위 미개방 시 진단으로 보존, 빌드/argv/경로/출력 정책 정합|timing|
|Q30|S02|dev|5 crate normal·7 crate ignored 명세의 전체 키, full selector, negative gate 2종 계획, 과거 실패 정확명 대조|정규식 접두 오인 0, 보호 자료 미접근, 재개 가능 shard 목록|coverage_plan|
|J00|H30 H40 M40 P20 Q20 Q30|dev|경쟁 후보를 한 트리에 조립, 기능 조합·API 충돌·cold/warm·병렬 재검증|누락된 개발 증거 0, 서로 다른 구현 시간비 합산 금지|integrated|
|J10|J00|review|수식/런타임/증거/사용자 API를 다른 검토자가 반증, 모든 MAJOR·BLOCKER 소유자 환류|수정·기각·잔여위험 분리, 열린 중대 문제 0|adversarial_audit|
|J20|J10|owner|채택 후보·기본 라우팅·버전·소스/레지스트리·플랫폼·timing 권한·변경 허용 범위를 명시|명시된 한 범위, Epoch 변경 별도 승인과 migration 계획|scope|
|J30|J20|dev|선택 변경과 문서·버전·lock 반영, tag 전 source·crates·배포 입력·기준 commit 동결|새 SHA에서 개발 필수 게이트 재현, 변경 시 영향 노드 재개|frozen|
|J40|J30|review|예상 키·독립 기준·명령·실패/무효화·비용·격리·재시험 방침 고정|동결 소스와 계획 digest, 데이터 열기 전 독립 검토|prereg|
|OQ6|J40|owner|기존·신규 독립 지적, 사용 대상 corpus 및 목적·단회 사용·보존 범위 확인|별도 명시 승인 전 열기·생성·전체 test 빌드 금지|opening|
|V10|OQ6|confirm|e818ff23a와 f12b5338f 원본 32셀 전체 t/y bit·상태·실행 경로·카운터 대조|동일 계측 SHA, 기대 키 완전일치, 역사 결과와 새 RC 분리|epoch_history|
|V11|OQ6|confirm|새 RC와 승인 대조의 동일 API·경로·ORC·행렬·적대·정상·할당·성능, 120개 pin 확인|임계 약화 없음, 신규 scope 증거와 G-E3-1~6 적용 사유, 반례 0|epoch_rc|
|V12|OQ6|confirm|동결 generic 자료의 전체 같은 오차 패널과 주장별 독립 판정|원 G0 전 필수 조건 충족, P95 ≤6은 별도 목표, 확인 결과 학습 0|g0|
|V13|OQ6|confirm|동결 외부 adapter, 공통 관측량, 포함 비용·실패·같은오차 곡선·전체 원시 시간|실제 비교 경로·권한·동일 오차 확인, 과장된 성능 주장은 기각|external|
|V14|OQ6|confirm|normal/ignored full·음성 2종·5종 기능행렬·fmt·Clippy·문서·예제·벤치·semver·downstream|누락·중복·미분류 실패 0, 역사 실패 정확 ID·서명 대조|coverage|
|V15|OQ6|confirm|깨끗한 clone·gitless·오프라인 복원, 라이선스·changelog·설치·제거·rollback·패키지 점검|배포 종류별 필수 dry-run, 아티팩트 목록·digest 일치|rehearsal|
|V20|V10 V11 V12 V13 V14 V15|review|후보 SHA·모든 증거·승인 범위 재대조 및 claim matrix 승인 요청|중대 문제·누락 0, 완전한 보존과 복구·중단 계획|final_review|
|R00|V20|owner|버전·정확 SHA·대상 저장소·태그·게시 채널·파일 digest를 소유자에게 제시|명시적으로 지정된 불변 release만 허용, 연구 push와 구분|release_authority|
|R10|R00|manual|승인된 대상만 보호된 절차로 태그·릴리스·필요한 패키지 게시|중복/기존 버전 덮어쓰기 금지, 게시별 실제 URL 및 digest|published|
|R20|R10|review|원격 태그 역참조·릴리스 파일 재다운로드·클린 설치·공개 예제와 회귀 smoke|동일 SHA와 파일 확인, 실패 시 배포 중지·공식 정정 및 rollback 절차|readback|
|R30|R20|manual|권위 영수증과 SSOT 갱신, 모니터·회귀·정정 책임 및 지원 범위 기록|독립 재설치와 복구 증거, 기존 실패와 승인 이력 불변|closeout|

## 노드별 공통 루프

1. R1–R3에서 해시와 권한, 주장 및 입력 범위, 독립 기준해·대조와 비교 가능한 비용의 정의를 동결한다. R4–R6에서 계산식과 구현의 대응, 차수·차원·안정성 및 부동소수점 경계, 경쟁 원인과 반례를 작성한다. R7–R10에서 예측과 식별 가능한 계측, 정량적 기각 조건, 대안·제거 실험, 소유자 판단 사항을 포함한 계약을 사전 봉인한다.
2. C1–C3에서 기준 재현, 먼저 실패하는 단위 및 음성 대조, 별도 브랜치 최소 변경을 수행한다. C4–C6에서 수학 오라클, native 경로와 실패 전이, 범위 회귀를 비교한다. C7–C8에서 실행 키 누락·중복·변조를 점검하고 비계측 동일오차 비용을 측정한다. C9–C10에서 결과를 처음 보는 검토자에게 원시 증거를 넘기고 복원 검증 후 결론·수정·기각·다음 노드를 기록한다. 이 번호는 작업 순서 요약이다. 선행 정본에서 요구한 명시 조항과의 대응표를 매번 작성한다.
3. dev 한 노드의 시도는 최초 포함 3회 이내다. 경미한 구현·실행·계측 문제면 실패 원본과 최소 재현을 보존하고 REPAIR로 재실행한다. 원인 불명 또는 계약 변경은 새 revision으로 넘긴다. 비열등성 위반·정확성 실패 후보는 기각하고 같은 동결 범위에서 다음 후보로 이동한다. 단일 후보 실패는 탐색 노드 자체의 실패와 구별한다. 필수 목표가 남으면 PASS 금지다.
4. 이미 통과한 dev의 증거가 깨지면 REOPEN으로 해당 노드와 전 후손을 무효화한다. 독립 심사 제출 전에 수정하되 J10 이후 심사 실패, MAJOR/BLOCKER, 반복 상한, 권위 충돌은 HALT와 소유자 검토로 귀결한다. 원장 폐기·덮어쓰기 없이 직전 종료 digest를 새 계획에 포함한다. 확인 자료를 연 뒤 실패하면 개발로 해당 자료를 가져가지 않는다. 원인 분류만 전달하고 별도 공개 합성 반례와 새 미사용 패널, 새 사전등록·승인을 사용한다.
5. J20에서 버전과 범위를 확정한 후 J30 이후 동일 SHA로 V와 R을 진행한다. V10 역사검증 원본 두 개는 별도 증거의 대상이며 원장 commit은 RC다. R10은 채널별 중복 및 기존 버전 확인 후 승인된 파일만 순차 게시한다. 부분 배포 실패는 남은 작업 중단, 배포물·시각·다운로드 해시 보존, 공지 및 수정 버전 또는 승인된 yank 절차로 처리한다. 공개 태그 이동과 덮어쓰기를 금한다. R20이 실패해도 R30을 성공으로 기록하지 않는다.

## 증거 원장

저장소 루트에서 실행한다. 원장은 저장소 외부에 만들고 토큰·실데이터는 넣지 않는다.

```bash
D=research/vigilode_release/20261213_rc_production_dag
python3 -B "$D/track.py" --list
python3 -B "$D/track.py"
L=$(mktemp -d "$HOME/vigilode-preserved/production-ledger.XXXXXXXX")
python3 -B "$D/track.py" --ledger "$L" --form S00 > "$L.next"
```

양식은 제안이다. actor, commit, summary, decision, severity, evidence를 실제 자료로 완성한다. evidence 4종은 노드 산출물, review, raw_manifest, validation 각각 별개 파일의 SHA-256이며 해당 바이트를 원장 내 <sha256>.blob으로 저장한다. 민감한 대용량 증거는 접근 통제된 보관처와 바이트 해시를 담은 manifest로 연결한다. 직전 상태의 head를 원장 밖의 독립 사본과 대조해 PREV로 설정한다. 최초는 plan digest다.

```bash
python3 -B "$D/track.py" --digest "$L.next"
python3 -B "$D/track.py" --ledger "$L" --head "$PREV" --record "$L.next"
```

매번 새 head를 별도로 보존한다. 재개 시 동일 원장과 외부 head를 지정한다. owner/manual은 신원·시점·버전·범위와 원본 승인/실행 증거를 독립적으로 확인한 경우에만 canonical event SHA-256을 --trust에 제공한다. 이전 신뢰 핀도 반복 전달한다. 계산된 digest 자체는 서명이나 승인이 아니다. 원장은 의존성·해시·횟수·review actor 문자열과 동결 규칙을 검사한다. 과학적 타당성, 정직한 actor 신원, 실제 SHA의 존재, 배포 권한은 사람이 별도로 검증한다. JSON 상태만 보고 게시하지 않는다.

## 비용과 권위의 해석

H10은 64↔65 비교만으로 4 KiB alias를 확정하지 않는다. 같은 n, 같은 연산·분기와 데이터에서 패딩, 선후 주소의 하위 12비트, 버퍼 순환, 캐시 상태를 독립화한다. H20은 H1 고정 후 W 복사/행 통계, 유한 검사 및 배치의 주효과·교호작용을 구분한다. 오염·비유한 판정은 앞 행 실패보다 우선할 수 있다. 한 행에서 즉시 종료하면 multi-fault semantics가 바뀐다. 모든 행을 스캔하고 기존 전역 순서로 오류를 반환하며 실패한 factor와 재사용 상태를 폐기한다.

H30은 기존 블록 내 세 번 중앙값의 대응비를 12개 블록에서 다시 중앙값으로 합산한다. guard를 분모로 쓰고 모든 n에 strict <1.20을 유지한다. 표본 절대 시간·비율·최악·승패·노이즈 및 임계의 불확실성을 병기한다. 변경 기준은 사후 통과로 소급하지 않는다. 계측 빌드는 귀인용, 비계측은 시간 판정용이다. J00은 최종 조립본 하나로 재측정한다. G0와 Mass, 외부 API의 서로 다른 분모를 섞지 않는다.
