# VigilODE HEAD 전체 스위트 및 Primary Release Gate 재검증 보고서 (2026-12-08)

- 검증 대상 커밋: `13ab5b0ac28d98de88ba020dd431112498c27e7f` (`crates/` 트리 `6e15309287d6387d22aacc141e4d8f6d9a6fc4b2`)
- 툴체인: `rustc 1.94.1 (e408947bf 2026-03-25)`
- 단위 규율: `CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=1 RAYON_NUM_THREADS=1 OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1`, `--locked --release --no-fail-fast`
- 거버넌스: `official_release=HOLD`, `original_G0_achieved=false`, `production_default_changed=false`, `no_wave07=true`, `timing_authority=diagnostic_only`, `external_wins_substitute_for_G0=false`

## 1. 감사 블로커(B-P1 / B-P2) 처리 결과

| 감사 항목 | 상태 | 근거 |
| --- | --- | --- |
| **B-P1** (HEAD 전체 라벨 테스트 스위트) | **CLOSED (`PASS`)** | 5개 production crate + feature-gated (`polynomial-events,structured`) 6개 엔트리 실행 완료: `3767` passed, `5` failed(공식 expected-red 5/5 정확 일치), `167` ignored, unexpected fail `0`, compile error `0` |
| **B-P2** (엔지니어링·Primary Release Gate·OD-3 커버리지) | **엔지니어링 게이트 HEAD 재검증 `PASS` (릴리스 `HOLD` 유지)** | Primary Gate `14/14` PASS, `vigilode-bench` 58/58 PASS, negative control 2/2 시그니처 일치, 불변 핀 60/60, Epoch v2 계약 3/3, `OD-3` sharded `spatial_adjoint_contracts` `58/58` PASS(`bijection_ok=true`), 작업트리 오염 `0`건 (`B7` 위생 통과) |

### B-P2 하에서 `official_release=HOLD`가 유지되는 이유 (비-주장 공개)
1. `original_G0_achieved = false`: 원래 G0 과학적 목표는 미달 상태 그대로이며, 테스트·게이트 통과가 G0를 대체하지 않는다.
2. `MOL_R1_OPEN`: 고정된 R1 MOL 2차 수렴 실패 3건(`mol_cartesian c1`, `mol_reaction c7`, `mol_sphere c2`)은 규칙상 보존되며, opt-in `r=2` SBP/FV4는 기본 경로가 아니다.
3. `g3` / `h2`: `HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206`로만 보고하며 `PASS`로 전환하지 않는다.
4. 미실행·비적용 항목: `-C instrument-coverage` + `debuginfo=2`(~110 GiB 디스크 요구) 계측 커버리지와 바쁜 호스트에서의 `c5_measured_crossover_paired_interleaved` 타이밍 캠페인(핀 보호 드라이버 60/60 바이트 동일), PR 전용 `cargo-semver-checks`는 실행하지 않았으며 통과로 주장하지 않는다.
5. 타이밍/출판 블로커(`B-U1`, `B-P3`): 유휴 호스트 재측정 대기 상태 그대로이다.

## 2. Stage 1 — Primary Production & Release Gates (`14/14`)

| 검사 | 결과 | Exit | 소요(s) |
| --- | --- | ---: | ---: |
| `PRIMARY_FMT_5_CRATES` | PASS | 0 | 7.83 |
| `PRIMARY_CLIPPY_VIGILODE_CORE_ALL_TARGETS` | PASS | 0 | 22.73 |
| `PRIMARY_CLIPPY_KRYLOV_COUPLED_LIB` | PASS | 0 | 13.37 |
| `PRIMARY_CLIPPY_INTEGRATORS_AUDIT` | PASS | 0 | 17.53 |
| `PRIMARY_CHECK_VIGILODE_ALL_FEATURES` | PASS | 0 | 0.22 |
| `PRIMARY_RUSTDOC_D_WARNINGS` | PASS | 0 | 0.13 |
| `PRIMARY_DOCTESTS` | PASS | 0 | 2.00 |
| `PRIMARY_EXAMPLES_PRODUCTION_YML` | PASS | None | 1.07 |
| `PRIMARY_VIGILODE_BENCH_58` | PASS | 0 | 12.21 |
| `PRIMARY_IGNORED_REACHABILITY` | PASS | 0 | 0.32 |
| `PRIMARY_NEGCTRL_KILL_GATE` | PASS | 101 | 0.08 |
| `PRIMARY_NEGCTRL_MERGED_HOOK` | PASS | 101 | 0.07 |
| `PRIMARY_IMMUTABLE_PINS_60` | PASS | 0 | 0.03 |
| `PRIMARY_EPOCH_V2_SOURCE_BASELINE_3` | PASS | 0 | 0.09 |

- `rodas5p-integrators --lib` clippy 감사: 브랜치 수정 파일 신규 진단 `0`건, 기존 부채 `84`건(고유 `84`건, M-P2 공개 유지).

## 3. Stage 2 — 전체 5-Crate + Feature-Gated 단위 규율 라벨 스위트

| 엔트리 | Exit | Groups | Passed | Failed | Ignored | 소요(s) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `rodas5p-core` | 0 | 70+0 | 372 | 0 | 23 | 315.20 |
| `rodas5p-krylov` | 0 | 41+0 | 190 | 0 | 0 | 218.83 |
| `vigilode-coupled` | 0 | 28+0 | 218 | 0 | 1 | 293.04 |
| `vigilode` | 0 | 151+0 | 874 | 0 | 7 | 3363.33 |
| `vigilode_features_polynomial_events_structured` | 0 | 38+0 | 285 | 0 | 54 | 906.63 |
| `rodas5p-integrators` | 101 | 343+5 | 1828 | 5 | 82 | 3772.87 |

- 합계: `3767` passed, `5` failed, `167` ignored, 총 `8869.91s`.
- 공식 expected-red 5/5 정확 일치:
  - `rodas5p-integrators::ppsw1_6b_contracts::g3_protected_sources_are_byte_identical` (`HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206`)
  - `rodas5p-integrators::ptsw2b_contracts::h2_protected_sources_are_byte_identical` (`HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206`)
  - `rodas5p-integrators::mol_cartesian_contracts::c1_*` (`MOL_R1_OPEN`, `mol_r1_closed_by_epoch_v2=false`)
  - `rodas5p-integrators::mol_reaction_contracts::c7_*` (`MOL_R1_OPEN`, `mol_r1_closed_by_epoch_v2=false`)
  - `rodas5p-integrators::mol_sphere_contracts::c2_*` (`MOL_R1_OPEN`, `mol_r1_closed_by_epoch_v2=false`)

## 4. Stage 3 — OD-3 Sharded `spatial_adjoint_contracts` (`--profile measurement`)

- 상태: `PASS_58_OF_58_MEASUREMENT_SHARDED` (`58/58` PASS, `bijection_ok=True`, 소요 `349.36s`).

## 5. Stage 4 — 작업트리 위생 (`B7`)

- `worktree_tracked_files_clean`: `True` (단위 디렉터리 외부 추적 파일 변형 `0`건).
