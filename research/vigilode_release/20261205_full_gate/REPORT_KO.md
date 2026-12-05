# VIGILODE 0.3.0-exp.2 Full Release Gate 실행 보고서

- **최종 판정 (`overall_release_gate_status`)**: **`FAIL_NOT_QUALIFIED`**
- **대상 소스 (`EXPECTED_SHA`)**: `2b479928d24ef4cff9a3bb325191af7ab9140618`
- **대상 트리 (`EXPECTED_TREE`)**: `67f6211c3ebb0717ec893a84ebfc676bffa76f3f`
- **원격 기준 브랜치**: `origin/research/vigilode-release-prep-20261205`
- **격리 실행 worktree / 브랜치**: `/home/cosmosapjw/worktrees/vigilode-full-release-gate-20261205` (`research/vigilode-full-release-gate-20261205`)
- **외부 보존 루트**: `/home/cosmosapjw/vigilode-preserved/20261205-full-release-gate/`
- **정본 구조화 결과**: `FULL_RELEASE_GATE_RESULT.json`, `SOURCE_AND_ENVIRONMENT_IDENTITY.json`, `MINIMAL_REPRODUCTIONS.json`, `ARTIFACT_MANIFEST.json`

---

## 1. 소스 격리, 계보 대조 및 실행 환경

1. **소스 및 아카이브 일치 확인 (`identity/PRE_GATE_IDENTITY.json`)**:
   - 원격 `origin/research/vigilode-release-prep-20261205` HEAD, `PUBLISHED_CLOSEOUT.json` (`sha256: 06b53389a49505f05f028ff77bbf322ac09643e9b30fbdb1bf5f7c4c59302fa3`), `FINAL_COMMIT.json`, `vigilode-0.3.0-exp.2-source.tar.gz.receipt.json`이 모두 `2b479928d24ef4cff9a3bb325191af7ab9140618` / 트리 `67f6211c3ebb0717ec893a84ebfc676bffa76f3f`와 일치하며, 라이브 아카이브 `vigilode-0.3.0-exp.2-source.tar.gz` (`13,905,689` bytes, `sha256: b648ff160217a63f031354115b6e79cc02768c7966a2b1684c1bad1bb9747013`)과 완전히 대조되었다.
   - 기존 완료 worktree(`/home/cosmosapjw/vigilode`, `vigilode-coevolution-20261204`, `vigilode-release-prep-20261205`)와 `/home/cosmosapjw/vigilode-preserved/20261205-release-prep/` 산출물은 단 한 바이트도 수정하지 않았다.
   - 기존 release-prep의 native 55개, Python 20개, paired 비교 2건, archive 복원 검증(`restoration/RESULT.json`, `benchmark/RUN_001/REPORT.json`)은 계보 연결만 기록했으며, full normal/ignored CI 또는 bench crate 테스트의 대체물로 사용하지 않았다.

2. **툴체인 및 실행 소유권 (`identity/ENV_PREP.json`)**:
   - 공유 `~/.rustup`에서 `llvm-tools-preview` 추가 시 미추적 `libLLVM-21-rust-1.94.1-stable.so` 충돌이 발생했으나, `~/.rustup`을 건드리지 않고 격리된 `RUSTUP_HOME`/`CARGO_HOME`에 공식 고정 툴체인 **`rustc 1.94.1`**, **`cargo 1.94.1`**, **`rustfmt 1.8.0-stable`**, **`clippy 0.1.94`**, **`llvm-tools` (`LLVM 21.1.8-rust-1.94.1-stable`)**을 설치해 해결했다.
   - 호스트에 `Ubuntu 24.04.5 LTS`, `gfortran 13.3.0`, `SUNDIALS 6.4.1`, `Python 3.12.3`이 모두 존재함을 확인했다.
   - 전 단계에서 단일 Cargo 소유자 직렬 실행, `CARGO_BUILD_JOBS=2`, `RUST_TEST_THREADS=1`, `RAYON_NUM_THREADS=1`, `OMP_NUM_THREADS=1`, `OPENBLAS_NUM_THREADS=1`, `MKL_NUM_THREADS=1`, `CARGO_NET_OFFLINE=true`, `--locked`를 적용했고 `Cargo.lock`을 자동 갱신하지 않았다.
   - 공유 로컬 호스트에 VigilODE 외부의 무관한 Cargo/rustc 프로세스 2개가 관측되었으므로 이를 공개하며, 모든 실행 시간은 `"timing_authority": "diagnostic_only"`로 분류한다.

---

## 2. Full Release Gate 단계별 실행 결과 요약

| 단계 | 범위 / 프로파일 | 예산 (s) | 소요 (s) | 종료 / 시그널 / 타임아웃 | 판정 | 실패 분류 | 핵심 결과 |
| :--- | :--- | ---: | ---: | :--- | :--- | :--- | :--- |
| **Stage 1a: `fmt`** | 4개 패키지 (`vigilode`, `rodas5p-core`, `rodas5p-krylov`, `rodas5p-integrators`) | 900 | 10.73 | `exit 1` | **FAIL** | `implementation` | 2개 파일, 7개 diff hunk (`imex_frg_unified_suite.rs`, `prepared_sparse_interior_contracts.rs`) |
| **Stage 1b: `clippy`** | `vigilode`, `rodas5p-core`, `--all-targets --locked --no-deps -- -D warnings` | 2,700 | 49.71 | `exit 101` | **FAIL** | `implementation` | `rodas5p-core` lib에서 9개 에러로 중단 (`frg_connection.rs`, `residual_gain.rs:1504`); `repro 03`에서 `vigilode` lib 32개 에러 추가 확인 |
| **Stage 2 (원본 시도)** | 5개 패키지 `--full true`, 기본 `debuginfo=2` + coverage | 18,000 | — | 중단 (보존) | **BLOCKED (superseded)** | `environment` | 149개 바이너리가 13.56 GiB (`188 MiB/bin`), 전체 ~110 GiB > NVMe 여유 ~92 GiB; `/mnt/extdrive` NTFS FUSE 행 (`request_wait_answer`) |
| **Stage 2 (공개 실행)** | 5개 패키지 `--full true`, `dev debug=0` + `CARGO_INCREMENTAL=0` + `-C instrument-coverage` | 18,000 | 18,000.03 | `exit -15` (`SIGTERM`, timeout) | **FAIL** | `incomplete`, `numerical`, `provenance`, `implementation` | 611개 바이너리(19.0 GiB), 550/620 명령 시작, 546개 요약(**2,834 passed, 6 failed, 105 ignored**); `vigilode::r2_preview_sphere_regression` 중 타임아웃. `outcome.json`/`map.json` 미생성 (`coverage_complete=false`) |
| **Stage 3: `docs/doctests/examples`** | `production.yml` 13개 개별 명령 (`target-plain`) | 2,700 | 690.95 | 12/13 `exit 0`, 1/13 `exit 101` | **FAIL** | `implementation` | `01_cargo_doc` (`RUSTDOCFLAGS="-D warnings"`) 실패 (15개 에러: `primal_replay.rs` `missing_docs` 13개 + `imex_spatial.rs` intra-doc link 2개). doctests (`4+1+0 ok`), 114개 example 빌드(228 바이너리), 10개 example/template/JSON 실행은 모두 `exit 0` |
| **Stage 4a: ignored reachability & selection** | `check_ignored_tests_in_ci.py`, 7개 패키지 `--full true` (`measurement` + coverage) | 900 | 0.43 | `exit 0` | **PASS** | — | `176/176` ignored 테스트 도달 가능 (`0` 제외), 7개 패키지 전체 선택, 두 negative control 타겟 존재 확인 (`yes`/`yes`) |
| **Stage 4: Negative Control 1** | `dense_wfiltered_contracts::prothero_robinson_wfiltered_enforce_kill_gate` | 1,800 | 124.63 | `exit 101` (no timeout/signal) | **Control Gate PASS** (`raw: FAILED`) | — | 기대 literal `KILL GATE: 2.143x the Off accepted-step count > 1.3x` 정확 일치 |
| **Stage 4: Negative Control 2** | `stage_clients_krylov_contracts::merged_hook_solution_meets_the_protected_threshold` | 1,800 | 1.07 | `exit 101` (no timeout/signal) | **Control Gate PASS** (`raw: FAILED`) | — | 기대 literal `the merged hook accepted a stage solution with residual` 정확 일치 |
| **Stage 4b: ignored full** | 7개 패키지 `--profile measurement` + coverage (검증된 2개 control만 `--skip`) | 19,670 (잔여) | 19,670.03 | `exit -15` (`SIGTERM`, timeout) | **FAIL** | `incomplete` | 650개 바이너리(9.57 GiB), 306개 명령 시작, 302개 요약(**49 passed, 0 failed, 1,740 filtered out**); `ppsw1_linear_backend_contracts::c5_measured_crossover_paired_interleaved`에서 >4시간 24분 정체 후 타임아웃. `outcome.json`/`map.json` 미생성 (`coverage_complete=false`) |
| **Stage 5: `bench crate`** | `cargo test --manifest-path crates/vigilode-bench/Cargo.toml --locked` | 5,400 | 0.26 | `exit 101` | **FAIL** | `provenance`, `implementation` | `crates/vigilode-bench/Cargo.lock`이 워크스페이스 크레이트를 `0.2.0`으로 고정(`0.3.0-exp.2`와 불일치 → `--locked` 즉시 거부) + `Cargo.toml:6` `rust-version = "1.99.0"` vs 워크플로 `1.94.1` |
| **Stage 6: `semver`** | `production.yml:183-210` (PR 전용, `continue-on-error: true`) | — | — | 미실행 | **NOT_APPLICABLE** (non-blocking) | — | PR base SHA 미제공 및 오프라인 `cargo-semver-checks 0.51.0` 미설치; 임의 커밋 대체 금지 규칙 준수 |

### 테스트 PASS 판정 vs 커버리지 완결성 분리 판정
- **Stage 2 (`normal full`)**: `test_pass = false` (6개 테스트 실패 + 70개 미시작 명령 + 18,000s 타임아웃), **`coverage_complete = false`** (`outcome.json` 및 `map.json` 미기록, `coverage_lost = null`, `did_not_run_its_tests` 판정 불가).
  - 요약 수 대조: 시작된 `550`개 명령 − 표준 `test result:` 줄을 출력하지 않는 커스텀 하네스 `audit*` 4개(`audit0930_reuse_certificate_contracts`, `audit2_real_client_authority_contracts`, `audit2_stage_certificate_contracts`, `audit2_structured_correction_contracts`) − 타임아웃 중단된 550번째 명령(`vigilode::r2_preview_sphere_regression`) + 2개 요약을 출력하는 `rodas5p-core --doc` 1개 = **`546`개 표준 요약**.
- **Stage 4b (`ignored full`)**: 실행 완료된 302개 요약에서는 실패가 `0`건(`49 passed`)이었으나 19,670s 타임아웃으로 미완료이므로 `test_pass = false`, **`coverage_complete = false`** (`outcome.json` 및 `map.json` 미기록).
  - 요약 수 대조: 시작된 `306`개 명령 − 커스텀 하네스 `audit*` 4개 − 타임아웃 중단된 306번째 명령(`ppsw1_linear_backend_contracts`) + `rodas5p-core --doc` 1개 = **`302`개 표준 요약**.

---

## 3. 분류된 7개 Release Gate Blocker 및 14개 최소 재현

모든 최소 재현 명령·환경·종료코드·소스/바이너리 SHA-256은 `MINIMAL_REPRODUCTIONS.json`과 `reproductions/01..14.*`에 보존되어 있다.

1. **`B1` — `fmt` 불일치 (`implementation`, `repro 01`)**:
   - `crates/vigilode/examples/imex_frg_unified_suite.rs` (4 hunks: L5603, 5610, 5621, 5629), `crates/vigilode/tests/prepared_sparse_interior_contracts.rs` (3 hunks: L1, 85, 352).
2. **`B2` — `clippy -D warnings` 실패 (`implementation`, `repro 02, 03, 04`)**:
   - `rodas5p-core` lib (9개 에러): `frg_connection.rs` `needless_range_loop` 8건 + `residual_gain.rs:1504` `too_many_arguments` (8/7) 1건.
   - `vigilode` lib (32개 에러, Stage 1에서는 `rodas5p-core` 중단으로 가려졌으나 `repro 03`으로 노출): `spatial/adjoint.rs:963` `dead_code` (`new`, `with_pool`), `spatial/primal_replay.rs` `missing_docs` 13건, `explicit.rs:329`/`adjoint.rs`/`primal_replay.rs` `too_many_arguments`, `low_rank_endpoint.rs` `needless_range_loop`, `release_endpoint.rs:33`/`release_mol.rs:43` `large_enum_variant`, `routing_a1.rs` `type_complexity` 등.
   - `rodas5p-integrators` lib (`repro 04`, `production.yml` clippy 패키지 범위 외 진단): `output.rs:1080` `dead_code` (`reset_verified_prefix`) 및 clippy 경고 총 85건 (`BUILD.log` 경고와 일치 확인).
3. **`B3` — `cargo doc` (`RUSTDOCFLAGS="-D warnings"`) 실패 (`implementation`, `repro 05`)**:
   - `crates/vigilode/src/spatial/primal_replay.rs` `missing_docs` 13건(struct 2건: L545, L556; field 11건: L1018, 1021, 1024–1030, 1035–1036) + `crates/vigilode/src/imex_spatial.rs` intra-doc link 2건(L2 미해결 `VigilODE::solve_imex`, L20 private `DeclaredKernel`).
4. **`B4` — `normal full` 6개 테스트 실패 + 디스크/시간 예산 미완료 (`environment`, `incomplete`, `numerical`, `provenance`, `implementation`, `repro 06..11`)**:
   - **`numerical` (3건)**:
     - `mol_cartesian_contracts::c1_helmholtz_solution_converges_at_second_order_for_every_boundary`: min order `1.7849483342823311 < 1.9` (L344).
     - `mol_reaction_contracts::c7_reaction_diffusion_right_hand_sides_converge_at_second_order`: order `< 1.9` (L200).
     - `mol_sphere_contracts::c2_second_order_away_from_the_poles_and_first_order_pole_rings`: 극지방 외 영역 harmonic order `< 1.9` (L187).
   - **`provenance` (2건)**:
     - `ppsw1_6b_contracts::g3_protected_sources_are_byte_identical` (L1722) 및 `ptsw2b_contracts::h2_protected_sources_are_byte_identical` (L1124): `crates/rodas5p-integrators/src/sequential.rs` 현재 SHA-256 `3fb7a08a...` != 고정 해시 `98044965...` (이후 커밋 `f95b3cdf9`, `1403e1082`, `58acfeba3`, `b61707c32` 반영 결과).
   - **`implementation` (1건)**:
     - `imex_frg_router_contracts::d_a2_frg_pencil_selects_s04_dc1_on_mild_periodic_2d_and_supports_dense_output` (L1026): `Err(Unsupported(SeparableDenseInteriorControl))`.
   - **`environment` & `incomplete`**: 원본 `debuginfo=2` 디스크 부족(`~110 GiB > ~92 GiB`), 공개 `dev debug=0` + coverage 실행은 18,000s에서 `vigilode::r2_preview_sphere_regression` 실행 중 타임아웃.
5. **`B5` — `ignored full` 19,670s 시간 예산 초과 (`incomplete`, `repro 14`)**:
   - `rodas5p-integrators::ppsw1_linear_backend_contracts::c5_measured_crossover_paired_interleaved`가 단일 테스트로 >4시간 24분 정체되어 전체 잔여 예산 19,670s를 소진했다. 독립 30s 프로브(`repro 14`)에서도 `30.004s`에 출력 없이 `SIGTERM` 타임아웃을 재현했다.
6. **`B6` — `bench crate` lockfile 불일치 및 MSRV 충돌 (`provenance`, `implementation`, `repro 12, 13`)**:
   - `crates/vigilode-bench/Cargo.lock`이 `vigilode`, `rodas5p-core`, `rodas5p-integrators`, `rodas5p-krylov`를 `0.2.0`으로 고정하고 있어 `0.3.0-exp.2`에서 `--locked`가 즉시 실패(`exit 101`)한다.
   - 또한 `crates/vigilode-bench/Cargo.toml:6`이 `rust-version = "1.99.0"`을 요구해 `production.yml`의 `RUST_TOOLCHAIN: 1.94.1`과 충돌한다. (보조 프로브 `repro 13`은 호스트 `~/.rustup` `1.99.0` 툴체인의 manifest 부재 에러를 정직하게 기록했다.)
7. **`B7` — 테스트 실행 중 추적 중인 과거 `research/` 파일 4건 변조 (`provenance`)**:
   - 게이트 종료 후 worktree 검사(`identity/POST_GATE_IDENTITY.json`)에서 다음 4개 과거 연구 파일이 테스트에 의해 덮어쓰인 것이 포착되었다:
     - `research/production_audit_20261018/evidence/continuation_a01_lcert/oracle_stdout.json`
     - `research/production_audit_20261018/evidence/continuation_a01_unequal_reference/oracle_stdout.json`
     - `research/py01_laguerre_component_export_20261011/COMPONENTS.json` (`source_commit`을 `2b479928...`로 덮어씀)
     - `research/py02_laguerre_adjoint_bound_20261011/PLANS.json`
   - 정확한 diff를 `identity/TEST_MUTATED_TRACKED_FILES.patch` (`sha256: ff73fe37d7c9414412cf7b55aa191c72076cd98601c948b6cdb8ec3b3e49c5f2`)로 보존한 뒤 4개 파일을 모두 `2b479928d24ef4cff9a3bb325191af7ab9140618` 원본으로 복구했다.

---

## 4. 과학적·거버넌스 비주장 선언 (Non-Claims)

- 공식 태그/GitHub Release 생성 및 `cargo publish`는 수행하지 않았다 (`official_release_or_tag_created: false`, `cargo_publish_executed: false`).
- 기본값 승격(`production_default_changed: false`), 원 `G0` 달성(`original_G0_achieved: false`), 일반 `B_dual` 인증(`general_B_dual_certified: false`), 외부 solver 전반 우위(`external_universal_superiority: false`), 신규 `wave07` 시작(`new_wave_started: false`)을 주장하거나 수행하지 않는다.
- 향후 수리 커밋이 생성되면 `2b479928d24ef4cff9a3bb325191af7ab9140618`과 별도의 소스 identity로 기록해야 하며, 이전 커밋의 성공 숫자를 새 소스에 재사용하지 않는다.

---

## 5. 다음 최소 조치 (Minimal Next Actions)

1. `2b479928d24ef4cff9a3bb325191af7ab9140618`에서 별도 수리 브랜치를 분기해 새로운 소스 SHA로 작업한다.
2. **`B1`–`B3` (구현/린트/문서)**: 2개 파일 `rustfmt`, `rodas5p-core` (9건) 및 `vigilode` (32건) `clippy -D warnings` 해소(`spatial/adjoint.rs` `dead_code`, `spatial/primal_replay.rs` `missing_docs` 13건 포함), `rodas5p-integrators/src/output.rs:1080` `dead_code` 정리, `imex_spatial.rs:2,20` intra-doc link 수정.
3. **`B4` (Stage 2 실패 6건)**: MOL 2차 수렴 실패 3건의 수치적 원인 규명(**허용오차 완화 금지**), `src/sequential.rs` 보호 해시 테스트 2건의 정본 처리 결정, `imex_frg_router_contracts`의 `Unsupported(SeparableDenseInteriorControl)` 해결.
4. **`B6` (`bench crate`)**: `crates/vigilode-bench/Cargo.toml`의 `rust-version`을 `1.94.1`과 정합화하고 `crates/vigilode-bench/Cargo.lock`을 `0.3.0-exp.2`로 갱신한 뒤 `--locked` 전체 테스트 실행.
5. **`B7` (테스트 부작용)**: 과거 `research/` 추적 JSON을 직접 덮어쓰는 테스트를 임시 디렉터리(`tempdir`)로 격리.
6. **`B4`/`B5` (예산·완결성)**: `vigilode::r2_preview_sphere_regression`과 `ppsw1_linear_backend_contracts::c5_measured_crossover_paired_interleaved`의 장시간 정체 원인을 프로파일링하고, 여유 공간 `>= 150 GiB` 로컬 NVMe에서 원본 `debuginfo=2` 포함 전체 normal/ignored + coverage (`outcome.json`/`map.json` 완결)를 새 소스 SHA에서 재실행한다.
