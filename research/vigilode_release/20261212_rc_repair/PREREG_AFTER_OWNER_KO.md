# 소유자 승인 후 재검증 사전등록 초안

현재 상태는 OQ-6 HOLD. 소유자가 오답 성공 및 G-E3-6 공백에 관한 독립 심사 결과를 검토하고 확인 작업 재개를 명시한 뒤에만 이 계획의 입력 열기, 생성, 빌드와 실행을 시작한다.

## G-E3-6 상태 동일성

1. 이전 Epoch-v3 기본 경로 변경의 직전 소스 후보 e818ff23a0effd4c05c83560e1254417885a0a0f와 실제 승격 컷오버 f12b5338fe144094b38b0c3e61014d5ce5b2cb57를 각각 고정한다. 동결 VR1-B 기준 생성 소스의 커밋, 설정과 runner를 보존 영수증에서 별도 확인한다. 동결 기준과 직전 소스가 다르면 동결 생성 소스 팔과 e818→f12 변경 비교를 따로 등록한다. 선택된 컷오버 전 코드 fee280a7973f8f8ea3caad246bc9ad737cca5b6a와 연구 guard를 추가 비교할 경우 별도 팔로 고정한다.
2. 승인 후 32셀의 예상 키, 설정/입력 해시, 상태 차원과 반환 시각 정책을 실행 전 봉인한다. 동일 계측 패치의 SHA를 두 소스에 고정한다. 별도 빈 target 로 Rust 1.94.1, Cargo.lock, --locked --offline을 사용한다. 컴파일 JSON의 소스 경로와 fresh=false, rlib·실행 파일 해시, 실제 argv와 스레드 수를 수집한다.
3. 동일 facade 호출의 실제 반환 순서를 그대로 기록한다. 각 셀에 케이스 ID, rtol 비트, 요청 t0/t1 비트, 실제 마지막 t 비트, ordered t.to_bits()와 각 상태 성분 y.to_bits(), status, 모든 counters, driver_id와 entry_point를 넣는다. 성공, 목표 도달, expected grid 또는 지정 출력 순서, 차원, 유한성을 먼저 검사한다. 중복·누락은 즉시 탈락이다.
4. 원자료와 실행 영수증의 경로·SHA를 독립적으로 고정한다. `verify_evidence.py`의 state_identity 소비자에 봉인된 기대 명세를 입력한다. 32셀 상태, 시각, 상태 코드, 카운터 각각을 비트 비교한다. 동일 최대오차 스칼라는 정보가 소실되므로 입력으로 받지 않는다. 역사적 G-E3-6 상태 비트 동일성은 현재 미입증이다.

## 성능 비교

- 정확한 비교군은 e818ff23a의 `Rodas5p::solve`와 채택 대상으로 별도 승인·고정된 후보의 동일 API다. f12의 기본 실행은 교차 확인용이다. 두 버전의 같은 요청을 구성하고 각 팔의 실제 driver_id, entry_point 및 심볼을 표에 기록한다. 동일 driver 비교 및 Enforce에 의한 경로 강제는 speedup 증거에서 제외한다.
- Jacobian permission, problem setup 포함 여부, workspace fresh/reuse, endpoint/requested dense/retained dense, interior error control을 각각 명시한다. 기존 facade는 한 호출마다 workspace를 생성하므로 재사용 비교가 필요하면 동일한 생명주기 계약을 가진 하위 API 또는 새 consumer를 따로 고정한다.
- 독립 기준해의 소스와 solver, 전처리, 정밀도, common output times, 차원, absolute/relative 오차 규범과 상호 reference agreement 예산을 실행 전에 등록한다. E3의 기존 2.72e−8 분쟁은 사전 원인 규명과 기준 합의가 필요하다. 모든 반복에서 목표 도달·유한성·공통 오차 구간·기준 일치를 통과한 셀만 보고한다. 단일 허용 오차의 실행 시간이나 샘플 최대오차를 그대로 최종 same-error speedup으로 승격하지 않는다.
- 성능 실행 전 호스트 quiet 기준과 대기 시간, 고정 affinity/주파수 정책, warmup, 반복·교차 순서, 샘플 제외 기준과 신뢰구간을 봉인한다. 시각, /proc/loadavg, 활성 부하, 바이너리 SHA와 source tree를 함께 기록한다. 캠페인별 원시 출력 디렉터리는 새로 만들고 동일 campaign/receipt/argv/hash만 허용한다.
- 2.977배는 12월 9일 승격 전 내부 진단이다. 해당 9-arm strict idle 0/9와 E3 분쟁을 함께 유지한다. 이 단위의 개발용 비교는 성능 승인이나 G0 판정의 입력이 아니다.
