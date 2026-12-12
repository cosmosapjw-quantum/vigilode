# 검증 실패·제외 분류

- 원본 회귀의 4개 red는 의도한 결함 재현이다. 원본의 극단 A/B 및 추가 스케일 DAE 오답 성공은 수치 결함이다.
- 첫 `cargo test --no-run --example`은 예제의 `main`을 실행하지 않는 Rust 테스트 하네스를 만들었다. `raw/{base,guard}/*-rc_repair_{range,path}`의 0 tests 출력과 컴파일 영수증을 보존한다. 채점은 별도 `cargo build --example`로 컴파일한 `raw/live`를 사용한다.
- 13ab5b0ac의 3,767 PASS / 5 expected-red / 167 ignored는 역사 기록이다. 이번 단위의 통과 수로 집계하지 않는다. Epoch v2의 `solve.rs` 핀은 승인 이력에 따른 superseded 기록이다. g3/h2 및 기존 검증기와 영수증은 변경 대상에서 제외했다.
- AF-5 기록기와 기존 AF-5 사전 편집 비트 파일을 읽는 할당 테스트는 범위에서 제외했다. 밴드/희소 개발 할당 테스트 및 별도 factor hot-loop 할당 probe를 사용한다.
- OQ-6 확인용 데이터와 캠페인은 실행 대상에서 제외했다. G-E3-6에는 상태 비트 원자료가 필요하다.
- CogWeave 보조 가정 검토는 로컬 타임아웃으로 종료했다. 수용 판정은 실제 Rust 소비자와 독립 Python 검증기로 수행한다.
- 개발 비교의 첫 독립 판정은 순차 드라이버가 실제로 저장한 비영 `jacobian_matvecs`와 `linear_matvec_vectors`를 오류로 보았다. `WorkRecord`의 zero-omitted 필드 집합을 소스에서 도출해 검증기에 추가했다. 누락 필수 카운터와 정의되지 않은 새 필드는 계속 거부한다. 측정값, 오차 밴드, 바이너리, 캠페인 ID는 고정했고 같은 실행의 원시 데이터를 정정된 스키마로 재판정했다. 초기 거부와 두 바인딩 명세를 함께 보존한다.
