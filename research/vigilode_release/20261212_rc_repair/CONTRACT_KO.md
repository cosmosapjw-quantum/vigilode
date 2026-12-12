# VIGILODE-RC-REPAIR-20261212

- 원본 170641384d10e1ca2948728e586cca0af7a9d032, tree be2e042f7bbf08cf5f58b7824fd6aaa8d73c3315, crates tree 12d8be1a4effd4e1d1156aceeb86cab38c7a6a82.
- Epoch-v3 컷오버 부모 f12b5338fe144094b38b0c3e61014d5ce5b2cb57. 3e145bfed는 별도 계보.
- 원본 외부 영수증 SHA-256 9fa746bde9712f38f8c3d1cbf2b55ca028c736026bcf5dc71bc1ec6544e5972d. 최신 원격 확인과 소유자가 지정한 고정 시작점 일치.
- Rust 1.94.1, Cargo.lock. Cargo owner 1개, jobs 4, 일반 수치 스레드 각각 1. 빌드 600초, probe 150초, 전체 90분. 소스 checkout마다 독립 target. 원본 및 후보 각각 dev와 measurement. 동일 입력의 프로파일 반복은 독립 물리 표본으로 합산하지 않는다.
- 반례 A/B와 정상 및 순차 대조는 원본과 동일한 72셀. 각 극단 입력의 성공은 목표 시각 도달과 절대오차 1e−12 이내를 함께 만족해야 한다. 중단 사례는 그 시각의 유효 상태만 평가한다.
- guard 수용에는 두 프로파일에서 원본 4/4 red→guard 4/4 green, false success 12→0, 정상·순차 54/54 보존, 극단 18개 명시 실패, 45개 DAE 요약 일치가 필요하다.
- 복구 탐색은 별도 소스와 출력에서 실행한다. 채택에는 전체 단계 RHS와 필터, 작은/큰 LU, 정상·특이 질량행렬, 유한 범위와 실패 후 상태에 대한 근거가 필요하다.
- G0 원 기준 보존. observed global order ≥4.8, same-error speedup ≥1.15, accepted-step ratio ≤1.2, depth ≤8, fallback ≤0.1, explicit Jacobian builds =0, Newton iterations =0. MOL r=1 기존 세 실패 별도 유지.
- 공식 릴리스 HOLD. v1/v2/v3 승인, g3/h2, 로그와 원시 증거는 상속한다. 연구용 guard 코드만 별도 연구 브랜치에 게시한다. Epoch/기본 라우팅/공식 릴리스 권한은 기존과 같다. G-E3-6 확인과 성능 확인 코퍼스 작업은 OQ-6 소유자 재개 결정에 묶여 있다.
