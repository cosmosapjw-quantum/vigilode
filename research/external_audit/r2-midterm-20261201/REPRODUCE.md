# 재현 방법

읽는 사람은 이 감사 결과를 다시 확인하려는 기술자다. 모든 명령은 감사 worktree에서 실행한다. 기존 worktree, 브랜치, 보존 폴더, 동결 증거는 **읽기만** 한다.

## 1. 정체성과 환경

| 항목 | 값 |
|---|---|
| 감사 base | commit `6dc321626720806ff659edc54bd583ee52dae460` (tree `6dad86c299f709001599d771d0bf43c0cc224dc5`) |
| RC2 | commit `efcad405a62f8cdd6b4ca8afb84e2f3ea296cf76`, 공개 archive sha256 `402734a46f4a323ac5e1d9a66f3321bd54e20319e52127f4f9cafa4a796ea751` |
| 감사 시작 전 상태 | [SOURCE_IDENTITY.json](SOURCE_IDENTITY.json) (모든 worktree HEAD, 원격 ref, N06 binary, 보존 manifest, 로컬 `AGENTS.md` sha256) |
| 호스트 | AMD Ryzen 9 5900X(12 core/24 thread), Linux 7.0.0, 메모리 31 GiB |
| toolchain | rustc/cargo 1.94.1 (저장소 `rust-toolchain.toml`), `cargo --offline --locked` |
| 프로파일 | 실행·시간: `measurement`(release 상속, LTO 없음, codegen-units 16); 도달성: `dev`(최적화 없음, debug=0) |
| Python | 3.12.3, numpy 2.4.2, scipy 1.17.0, sympy 1.14.0, mpmath 1.3.0 |
| CVODE | SUNDIALS 6.4.1(KLU), gcc 13.3 |
| 측정 도구 | `perf stat` 7.0.14 (`instructions:u`), `taskset` |

준비:

```bash
WT=<감사 worktree 경로>
AUD=$WT/research/external_audit/r2-midterm-20261201
export CARGO_TARGET_DIR=<별도 target 디렉터리>   # 저장소 안에 target을 만들지 않는다
cd $AUD/harness && cargo build --offline --profile measurement -j 2 --bin sphere_wp --bin alloc_cost --bin setup_hot --bin probe --bin probe_accuracy --bin pattern_check
```

binary sha256(이 감사): sphere_wp `294c14c5…`, alloc_cost `651443b3…`, setup_hot `c234a2d4…`, probe `7328e079…`, probe_accuracy `382f7952…`, pattern_check `6a1af39a…`.

## 2. 실험별 명령

`$S`는 쓰기 가능한 임시 폴더, `$TB`는 `$CARGO_TARGET_DIR/measurement`다. `$E2`는 저장 reference를 풀어 만든 binary 폴더다(`python3 scripts/export_refs.py evidence/e2 $E2`, 파일 이름 `cv_<nt>_1e-13.bin`; 감사 때 쓴 binary와 bit까지 같음을 확인).

| 실험 | 명령 | 출력 | 한도·비고 |
|---|---|---|---|
| E0b | `python3 scripts/e0b_rerun.py evidence/e0b`; RC2는 `--rc2` 추가 | `evidence/e0b*/SUMMARY.json` | N06 binary sha256을 먼저 대조. RC2 1행은 고정된 120초 한도보다 긴 시간이 든다(부하 시 174초) |
| E0 | `RLIMIT_CPU` soft=hard=120초에서 CPU를 소비하는 프로세스를 실행하면 −9 | (서술) | N06 -9 4건과 부합 |
| E1 | `python3 scripts/e1_checker.py evidence/e1/E1.json` | `evidence/e1/E1.json` | mpmath 50자리 |
| E2 | `python3 scripts/e2_radau.py 64 128 1e-12 $S/out.npy`; CVODE: `cvode_sphere 64 128 1e-13 1e-3 $S/cv_64_1e-13.bin` | `evidence/e2/*` | 각 실행 cap 3600초. `OMP_NUM_THREADS=1` (Radau 1e-9 64x128의 CPU 3274초는 BLAS 다중 스레드 때문에 쓰지 않음) |
| E3 | `python3 scripts/e3_errors.py $S/e2 evidence/e3` | `evidence/e3/E3.json` | 세 규칙 A/B/C |
| E4 | `python3 scripts/e4_run.py $TB/sphere_wp $S/dump out.json $E2 7` 후 `e4_analysis.py` | `evidence/e4/E4_rows.json`, `E4_analysis.json` | 1차(부하 36~57, 시간 결론 없음) |
| E4L | `python3 scripts/e4l_lowload.py $TB/sphere_wp $S/cvode_sphere $S/dump $E2 evidence/e4/E4L_rows.json 7` 후 `python3 scripts/e4l_analysis.py evidence/e4/E4L_rows.json evidence/e4/E4_rows.json evidence/e4/E4L_analysis.json` | `E4L_rows.json` 223행 | 1분 부하 8 이하인 행만. 약 10분 |
| E5 / E5b / E5L | `python3 scripts/e5_alloc.py …`, `e5b_interleaved.py …`, `python3 scripts/e5l_lowload.py $TB/alloc_cost evidence/e5/E5L_lowload.json 9 8` | `evidence/e5/*` | E5L은 부하 조건 있음, 약 5분 |
| E5c | `setup_hot <nt> <np>` | `evidence/e5/E5c_setup_hot.jsonl` | hot 할당과 setup 분리 |
| E6 / E6b | `python3 scripts/e6_recompute.py evidence/e6/E6.json`; `python3 scripts/e6b_cluster.py evidence/e6/E6B_cluster.json` | `evidence/e6/*` | 입력 sha256은 E6.json `inputs` |
| E7 / E7b | `python3 scripts/e7_mathharness.py evidence/e7/E7.json evidence/e6/E6.json`; `python3 scripts/e7b_alternative.py evidence evidence/e7/E7B_alternative.json` | `evidence/e7/*` | 가중치 파일은 읽기만(E7b는 읽지도 않음) |
| E8 / E8d | `python3 scripts/e8_n04.py evidence/e8/E8_N04.json`; `python3 scripts/e8d_majorant.py evidence/e8/E8D.json` | `evidence/e8/*` | 정확 유리수·SymPy |
| MathHarness | MCP `prove`(4문장, `E8E_mathharness.json`의 formal 문자열과 domain), `ledger verify strict` | `evidence/e8/E8E_mathharness.json`, `MATHHARNESS_LEDGER_EXPORT.json` | MathHarness General 3.2.2 |
| E9 선택 test | `cargo test --offline --locked --profile measurement -p vigilode --test …` (목록은 `evidence/e9/tests_*.txt`) | | |
| E9 전체 | `cargo test --offline --locked -p vigilode --profile measurement -j 4 --no-fail-fast` (`RUST_TEST_THREADS=4`) | `evidence/e9/tests_vigilode_full.json` | 약 4분(빌드 포함) |
| E9 probe | `probe <scenario>`(목록은 소스), `probe_accuracy`, `pattern_check` | `evidence/e9/*.jsonl` | |
| E11 | `python3 scripts/e11_integrity.py evidence/e11/E11.json` | | manifest sha256과 payload commit blob 대조 |
| E12c | `python3 scripts/e12_recompute.py $WT evidence/e12/E12C_recompute.json` | | N11·UC-W1·mid-adversarial |
| E12b | `cargo test --offline --locked -p rodas5p-integrators --profile measurement --no-fail-fast --test mol_cartesian_contracts --test mol_sphere_contracts --test mol_reaction_contracts -- --nocapture --test-threads=1` | `evidence/e12/E12B_spatial_orders.json` | 3개 test는 실패한다(의도된 재현) |
| S | 아래 3절 | `evidence/s/*` | |
| K1 | 아래 4절 | `evidence/k1_rc2/RC2_REPRODUCTION.json` | |
| API 호환 | `scripts/api_break/`의 `main.rs`를 RC2 소스와 R2 소스에 각각 path dependency로 붙여 `cargo check` | `evidence/k_api/API_BREAK.json` | RC2는 exit 0, R2는 E0063·E0004로 실패 |
| LOC | `python3 scripts/loc_count.py $WT evidence/loc/LOC.json` | | git object에서 계산 |

## 3. 도달성(S)

```bash
cd $AUD/harness
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo build --offline -j 6 --bin reach_default --bin reach_facade
cargo build --offline -j 4 --features all --bin reach_features
python3 ../scripts/s_reachability.py $WT $CARGO_TARGET_DIR/debug/reach_default $CARGO_TARGET_DIR/debug/reach_facade $CARGO_TARGET_DIR/debug/reach_features ../evidence/s/REACHABILITY.json
python3 ../scripts/s_consumers.py $WT ../evidence/s/REACHABILITY.json ../evidence/s/CONSUMERS.json
```

binary는 실행하지 않는다(주소만 붙잡음). `nm`으로 남은 함수를 세므로 도달은 상한이다.

## 4. RC2 배포본 재현(K1)

```bash
mkdir $S/rc2 && cd $S/rc2 && tar xzf <보존 폴더>/vigilode-0.2.0-scoped-rc2-offline.tar.gz
cd vigilode-scoped-rc2-offline && python3 -B -I verify_delivery.py --extract-source build-input
cd build-input/vigilode-scoped
VENDOR=<같은 폴더>/../../vendor   # 배포본의 vendor
bash tools/cargo-offline.sh --vendor-dir "$VENDOR" run --frozen --profile measurement -p vigilode --example scoped_endpoint_quickstart
bash tools/cargo-offline.sh --vendor-dir "$VENDOR" test --frozen --profile measurement -p vigilode --test scoped_release_qualification --test release_endpoint_contracts --test release_mol_contracts --test low_rank_endpoint_contracts --test release_sparse_jvp_failure --test release_time_aware -- --test-threads=1
```

`verify_delivery.py`는 압축을 푼 직후의 폴더에서만 통과한다(추가 파일이 있으면 실패한다).

## 5. 검사

`python3 scripts/check_audit.py $WT $AUD` — JSON 유효성, 매트릭스 인용과 줄·hash, 보고서·gate 문서의 핵심 숫자와 evidence 대조, 감사 디렉터리 밖 변경 0(`git diff --name-only 6dc32162`), secret·개인정보 문자열 검사, 크기 상한(20 MB).

## 6. 재현하지 않은 것

1차 E4·E5의 CPU 시간(부하 17~108)은 재현 조건을 만들 수 없다. 클라우드 호스트의 UC-S1 시간, VR3D 시간, N01의 phase 시간은 저장 기록만 읽었다.
