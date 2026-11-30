# VigilODE FRG 이론 전달 패키지

**2026-11-30 · 단일 R1–R10 이론 루프**

주 문서: [VIGILODE_FRG_THEORY_HANDOFF_20261130.md](VIGILODE_FRG_THEORY_HANDOFF_20261130.md)

첫 적용 지점은 연구 branch의 sequential_matrix_free_adaptive_inner다. 단계 잔차를 main·embedded·dense 출력의 오차 구간으로 전달하고, 실제 metric·guard 및 표현 connection과 합성한다. 전역 관측량 보증은 discrete-map 또는 whole-slab reconstruction 중 하나의 완전한 경로로 구성한다.

## 파일 구성

| 파일/폴더 | 내용 |
|---|---|
| VIGILODE_FRG_THEORY_HANDOFF_20261130.md | 가정, 6개 주요 정리와 증명, 반례, 현재 소스 대응, 첫 구현 계약 |
| VIGILODE_FRG_CONTRACTS.json | 구현에 전달할 9개 의미 계약. 이미 구현된 API를 뜻하지 않음 |
| VIGILODE_FRG_EXACT_RESULTS.json | 실제 실행한 167개 assertion과 별도 Wolfram 결과의 통합 근거 |
| REPRODUCE.md, requirements.txt | 원 기록을 덮어쓰지 않는 재현 절차와 의존성 |
| VIGILODE_FRG_exact_checks.py, work/*checks.py, work/global_defects_exact.py | 실행한 exact scripts |
| work/ | 구성 증명, source mapping, 실제 실행 기록, 독립 검토 원문 |
| evidence/ | 추가 exact run, CAS 원 응답, 검토 수정 대응, pinned 프로젝트 소스 |
| inputs/ | 재사용한 D8/D10 원문과 identity |
| MANIFEST.sha256 | 최종 패키지 파일들의 SHA-256 |

기준 repo: cosmosapjw-quantum/vigilode.
적용 commit: 933922495045796c99c530b0f1f1efd8fec83ed0.
기본 branch 확인 commit: 8d0c79184e09efb5bdadc24a6315c60a71a44264.

결과의 근거는 직접 증명, 원 문헌, 유한 exact 검산, pinned source inspection으로 구분한다. 프로젝트 코드 변경, Rust runtime validation, 수치 benchmark 및 성능 개선 주장은 이번 연구 범위에 없다.

