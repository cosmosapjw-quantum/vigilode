# OD-4 (부분 실행): `sparse-direct` 카탈로그 variant

소유자 승인: 2026-12-01, 원문 "sparse-direct variant 추가와 카탈로그 버전 올리기를 승인."
OD-4에는 lagged 완화의 카탈로그 항목도 적혀 있으나 승인 문구에 없으므로 추가하지 않았다.

한 일:
- `FacadeRoute::SparseDirect`(serde `sparse-direct`; enum은 `non_exhaustive`).
- RODAS5P 항목의 `route_variants`에 일곱째 행 `sparse-direct`: dense 저장도 matrix-free도 아니고
  mass, events, dense output이 없다.
- 계획 경로와 실행 경로가 모두 `rodas5p/sparse-direct`. 전에는 `rodas5p/matrix-free`로 적혔다.
- `METHOD_CATALOG_VERSION`: `v03-2026-11-17` → `uc-2026-12-01`. V03이 추가한 세 항목(pexprb, lagged,
  lawson)의 descriptor `version` 문자열도 같은 상수라서 함께 바뀐다. 항목 내용은 그대로다.

바꾼 기존 test: `unified_frontend_contracts::method_catalog`의 정확한 variant 목록에 행을 더하고, dense 저장
불변식에서 이 행을 빼는 대신 이 행의 값을 따로 검사한다.

바뀌지 않은 것: 기본 경로, capability 질의의 답(이 variant를 답하지 않음을 test), General/Auto 선택,
자격(`ImplementedUnqualified`), 드라이버 산술.
과거 기록(`research/production_loop_20261116/*/RECEIPT.json` 등)의 경로 이름은 고치지 않았다.
