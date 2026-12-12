# 개발 검증과 릴리스 판정

| 검사 | 결과 |
|---|---|
| 고정 원격/commit/tree/부모/crates/외부 영수증 | 일치 |
| 원본 스냅샷 4개 확인 | 통과 |
| mass_range_regression dev, measurement | 원본 각 4 실패, guard 각 4 통과 |
| 극단·정상·순차 72셀 | 프로파일별 원본 12 오답 성공, guard 0. 정상·순차 54/54 유지 |
| 두 API + StageLinearSystem 극단 세부 | 각 팔/프로파일 API 36, 직접 6. Guard 극단 도달 0, 실험 36/36 |
| 45조건 개발 DAE | 3개 소스 팔과 두 프로파일의 요약 CSV 바이트 일치 |
| 스케일링 DAE 추가 9셀 | 원본 정확 3/오답 성공 6, guard 정확 3/명시 실패 6, 스케일링 정확 6/실패 3 |
| epoch_v3_mass_default_witness | 3 PASS |
| mass_fast_contracts | 4 PASS |
| mass_fast_client_contracts | 6 PASS |
| mass_banded_sparse_client_contracts | 3 PASS |
| 허용된 mass_dense_alloc_contracts | 1 PASS, 2 필터링 |
| unified_frontend_contracts | 31 PASS |
| default_path_golden | 11 PASS |
| epoch_v3_source_baseline_contracts | 2 PASS |
| cargo fmt --all --check | PASS |
| 두 crate cargo clippy --lib | 종료 0, 변경하지 않은 소스 18곳에서 경고 84개 |
| 관련 feature check | integrators no-default, integrators research-gates, vigilode polynomial-events+structured PASS |
| 새 검증기 합성 대조 | unittest 7그룹 PASS. 두 정상 대조와 하나 이상의 부정 대조를 포함 |
| G-E3-6 상태 비트 | 미입증, 소유자 승인 이후 재검증 |
| 전체 normal/ignored suite, MOL r=1, 원 G0 | 현 후보에서 전체 재검증하지 않음. 과거 결과와 원 미달 유지 |
| 개발 후보 | guard만 연구 브랜치 채택. 스케일링 실험은 보존, 밴드 비용 변경 미채택 |
| 공식 릴리스 | HOLD |
| 저장한 LU 비트 표본 | 원본 n=65 A의 +Inf, B의 −Inf 두 번째 피벗, zero mass의 0/NaN 관측. Guard 3건 거부 |
| 독립 구·신 소스 개발 비교 | 고정 구버전과 guard의 20회씩 전체 도달, 다른 driver/entry, 기준 일치. 카운터 스키마 보정 후 원측정 그대로 검증 통과 |
