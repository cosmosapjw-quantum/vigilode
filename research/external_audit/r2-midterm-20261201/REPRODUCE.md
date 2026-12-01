# 재현 방법

읽는 사람은 이 감사 결과를 다시 확인하려는 기술자다. 모든 명령은 감사 worktree에서 실행한다. 기존 worktree, 브랜치, 보존 폴더, 동결 증거는 **읽기만** 한다.

## 1. 정체성과 환경

| 항목 | 값 |
|---|---|
| 감사 base | commit `6dc321626720806ff659edc54bd583ee52dae460` (tree `6dad86c299f709001599d771d0bf43c0cc224dc5`) |
| RC2 | commit `efcad405a62f8cdd6b4ca8afb84e2f3ea296cf76`, 공개 archive sha256 `402734a46f4a323ac5e1d9a66f3321bd54e20319e52127f4f9cafa4a796ea751`, 그 안의 source archive sha256 `3ec7c76ac91db5198d79ce676242542e9151f2da571984339c67db2292f96a4c` |
| 감사 시작 전 상태 | [SOURCE_IDENTITY.json](SOURCE_IDENTITY.json) (모든 worktree HEAD, 원격 ref, N06 binary, 보존 manifest, 로컬 `AGENTS.md` sha256). 저장소에는 추적되는 다른 `AGENTS.md`(commit `6e4d94d1`, sha256 `089f9a0f…`)가 있고 둘은 내용이 다르다 |
| 호스트 | AMD Ryzen 9 5900X(12 core/24 thread), Linux 7.0.0, 메모리 31 GiB |
| toolchain | rustc/cargo 1.94.1 (저장소 `rust-toolchain.toml`), `cargo --offline --locked` |
| 프로파일 | 실행·시간: `measurement`(release 상속, LTO 없음, codegen-units 16); 도달성: `dev`(최적화 없음, debug=0) |
| Python | 3.12.3, numpy 2.4.2, scipy 1.17.0, sympy 1.14.0, mpmath 1.3.0 |
| CVODE | SUNDIALS 6.4.1(KLU), gcc 13.3, `-O3 -march=native` (VigilODE 쪽은 기본 target-cpu) |
| 측정 도구 | `perf stat` 7.0.14 (`instructions:u`), `taskset` |

준비:

```bash
WT=<감사 worktree 경로>
AUD=$WT/research/external_audit/r2-midterm-20261201
export CARGO_TARGET_DIR=<별도 target 디렉터리>   # 저장소 안에 target을 만들지 않는다
cd $AUD/harness && cargo build --offline --profile measurement -j 2 --bin sphere_wp --bin alloc_cost --bin setup_hot --bin probe --bin probe_accuracy --bin pattern_check --bin mf_default
cd $AUD/scripts/c && gcc -O3 -march=native -I/usr/include/suitesparse cvode_sphere.c -o $S/cvode_sphere -lsundials_cvode -lsundials_nvecserial -lsundials_sunmatrixsparse -lsundials_sunlinsolklu -lklu -lamd -lcolamd -lbtf -lsuitesparseconfig -lm
```

`scripts/*.py`는 저장소 경로를 자기 위치에서 계산한다(다른 위치면 `AUDIT_REPO_ROOT`). N06 binary는 기존 target 폴더의 것을 쓰고 sha256을 먼저 대조한다(`e0b_rerun.py`).

binary sha256(이 감사):

| binary | sha256 |
|---|---|
| sphere_wp | `294c14c50fa2b38a467baff20131c2036379d09ff6c98233b0a5c907dd37fbe8` |
| alloc_cost | `651443b349a310cbd3a90115046600f1dec8d83bdc6257e77c1065b190e1bb5f` |
| setup_hot | `c234a2d42de891b52c08e08b6a410712055a8d55f113872b9815e1908157fb4b` |
| probe | `7328e07996db556274d82b420ad5bafc94acdf7ba4199a9c0d185517e399313b` |
| probe_accuracy | `382f795229096a72d91a5adf77c961b9b2330d0b6d2c13a25692f3135a56a9bd` |
| pattern_check | `6a1af39a93d34de7dbd1b088b06c64ea47da25ffe0e0528e42d89d7cd71711e5` |
| mf_default | `0c0ead0034b6a12a0e6ec4e6eeed7539fb70fa9161953f59b1a441b32064355f` |
| RC2 선언 pattern 실행기 | `3c8b5d0a9b8aea5ee27714b3cbcde843eb507b4b8fdd842e744f9ab46ae8fb1b` |
| cvode_sphere | `8097ccc81a20e54f58050642ff4b4835fbfb4ca7c2aad039fe77c53ed2ea2b8f` |

## 2. 실험별 명령

`$S`는 쓰기 가능한 임시 폴더, `$TB`는 `$CARGO_TARGET_DIR/measurement`다. `$E2`는 저장 reference를 풀어 만든 폴더다(`python3 scripts/export_refs.py evidence/e2 $E2`; CVODE `cv_<nt>_1e-13.bin`, Radau `rd_<nt>_1e-12.npy`; 감사 때 쓴 값과 bit까지 같음을 확인).

| 실험 | 명령 | 출력 | 한도·비고 |
|---|---|---|---|
| E0 | `python3 scripts/e0_rlimit.py evidence/e0/E0.json` | `evidence/e0/E0.json` | `RLIMIT_CPU` soft=hard이면 −9, soft<hard이면 −24(SIGXCPU). N06의 −9 4건과 부합 |
| E0b | `python3 scripts/e0b_rerun.py evidence/e0b`; RC2는 `--rc2` 추가 | `evidence/e0b*/SUMMARY.json` | N06 binary sha256을 먼저 대조. RC2 1행은 부하 시 174초 |
| E1 | `python3 scripts/e1_checker.py evidence/e1/E1.json` | `evidence/e1/E1.json` | mpmath 50자리, 수 초 |
| E2 | `python3 scripts/e2_radau.py 64 128 1e-12 $S/out.npy`; CVODE: `$S/cvode_sphere 64 128 1e-13 1e-3 $S/cv_64_1e-13.bin` | `evidence/e2/*` | 각 실행 cap 3600초. `OMP_NUM_THREADS=1` (Radau 1e-9 64x128의 CPU 3274초는 BLAS 다중 스레드 때문에 쓰지 않음) |
| E3 | `python3 scripts/e3_errors.py $E2 <출력 폴더>` | `evidence/e3/E3.json` | 세 규칙 A/B/C. 출력 폴더는 미리 만든다. 저장 reference만으로 다시 돌리면 `achieved_error`·비교 규칙은 같고, 여러 tolerance의 수렴표(`reference`)만 줄어든다(수렴표는 E2 전체 사다리를 다시 만들어야 같아진다) |
| E4 | `python3 scripts/e4_run.py $TB/sphere_wp $S/dump out.json $E2 7` 후 `e4_analysis.py` | `evidence/e4/E4_rows.json`, `E4_analysis.json` | 1차(부하 36~57, 시간 결론 없음). 1차 CPU banded/sparse: 64x128 6.93/5.98/6.27/6.43, 96x192 8.51/9.14/9.62/9.28; p2/sparse 1.53/1.42/1.45/1.28, 1.08/1.22/1.14/0.98; mf/sparse 95.5 |
| E4L | `python3 scripts/e4l_lowload.py $TB/sphere_wp $S/cvode_sphere $S/dump $E2 evidence/e4/E4L_rows.json 7` 후 `python3 scripts/e4l_analysis.py evidence/e4/E4L_rows.json evidence/e4/E4_rows.json evidence/e4/E4L_analysis.json` | `E4L_rows.json` 223행 | 1분 부하 8 이하인 행만. 약 10분. 반복: sparse·p2 5라운드×3, banded·CVODE 3×1, matrix-free 1 |
| MF_DEFAULT | `python3 scripts/mf_default_run.py $TB/mf_default $E2 evidence/e4/MF_DEFAULT.jsonl 11` | `evidence/e4/MF_DEFAULT.jsonl` | 약 6분. 시간 결론 없음 |
| E5 / E5b / E5L | `python3 scripts/e5_alloc.py …`, `e5b_interleaved.py …`, `python3 scripts/e5l_lowload.py $TB/alloc_cost evidence/e5/E5L_lowload.json 9 8` | `evidence/e5/*` | E5L은 부하 조건 있음, 약 5분. 1차(부하 62~108)의 전체 호출 CPU 비는 E5 1.266/1.159, E5b 1.155/1.071(64x128/96x192)이며 결론에 쓰지 않는다 |
| E5c | `setup_hot <nt> <np>` | `evidence/e5/E5c_setup_hot.jsonl` | hot 할당과 setup 분리 |
| E6 / E6b | `python3 scripts/e6_recompute.py evidence/e6/E6.json`; `python3 scripts/e6b_cluster.py evidence/e6/E6B_cluster.json` | `evidence/e6/*` | 입력 sha256은 E6.json `inputs` |
| E7 / E7b / E7c | `python3 scripts/e7_mathharness.py evidence/e7/E7.json evidence/e6/E6.json`; `python3 scripts/e7b_alternative.py evidence evidence/e7/E7B_alternative.json`; `python3 scripts/e7c_proposed_weights.py evidence/e7/E7.json evidence/e7/E7C_proposed_weights.json` | `evidence/e7/*` | 가중치 파일은 쓰지 않는다 |
| E8 / E8d | `python3 scripts/e8_n04.py evidence/e8/E8_N04.json`; `python3 scripts/e8d_majorant.py evidence/e8/E8D.json` | `evidence/e8/*` | 정확 유리수·SymPy. 허수축 정확 조건 포함 |
| MathHarness | MCP `prove`(4문장, `E8E_mathharness.json`의 formal 문자열과 domain), `ledger verify strict` | `evidence/e8/E8E_mathharness.json`, `MATHHARNESS_LEDGER_EXPORT.json` | MathHarness General 3.2.2 |
| E9 선택 test | `cargo test --offline --locked --profile measurement -p vigilode --test …` (목록은 `evidence/e9/tests_*.txt`) | | |
| E9 전체 | `cargo test --offline --locked -p vigilode --profile measurement -j 4 --no-fail-fast` (`RUST_TEST_THREADS=4`) | `evidence/e9/tests_vigilode_full.json` | 약 4분(빌드 포함) |
| E9 probe | `probe <scenario>`(목록은 소스), `probe_accuracy`, `pattern_check` | `evidence/e9/*.jsonl` | |
| E11 | `python3 scripts/e11_integrity.py evidence/e11/E11.json` | | manifest sha256과 payload commit blob 대조 |
| E12c | `python3 scripts/e12_recompute.py $WT evidence/e12/E12C_recompute.json` | | N11·UC-W1·mid-adversarial. 처음의 `E12.json`을 대신한다(`superseded_by`) |
| E12b | `cargo test --offline --locked -p rodas5p-integrators --profile measurement --no-fail-fast --test mol_cartesian_contracts --test mol_sphere_contracts --test mol_reaction_contracts -- --nocapture --test-threads=1` | `evidence/e12/E12B_spatial_orders.json` | 3개 test는 실패한다(의도된 재현) |
| S | 아래 3절 | `evidence/s/*` | |
| K1 | 아래 4절 | `evidence/k1_rc2/RC2_REPRODUCTION.json` | |
| RC2 선언 pattern | 아래 5절 | `evidence/k1_rc2/RC2_DECLARED_PATTERN.json`, `…_lowload.json` | N06 재분류가 아님 |
| API 호환 | `scripts/api_break/`의 `main.rs`를 RC2 소스와 R2 소스에 각각 path dependency로 붙여 `cargo check` | `evidence/k_api/API_BREAK.json` | RC2는 exit 0, R2는 E0063·E0004로 실패 |
| LOC | `python3 scripts/loc_count.py $WT evidence/loc/LOC.json` | | git object에서 계산 |
| 문헌 | 일반 웹 검색 4회 | `evidence/literature/SEARCH_RECORD.md` | 검색 요약만, 본문 미정독 |
| 검토 | Workflow 검토 결과와 처리 | `evidence/review/WAVE_A.json`, `WAVE_B.json`, `RESPONSES.md` | 재실행할 수 없다(에이전트 출력 기록) |

## 3. 도달성(S)

```bash
cd $AUD/harness
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
cargo build --offline -j 6 --bin reach_default --bin reach_facade
cargo build --offline -j 4 --features all --bin reach_features
python3 ../scripts/s_reachability.py $WT $CARGO_TARGET_DIR/debug/reach_default $CARGO_TARGET_DIR/debug/reach_facade $CARGO_TARGET_DIR/debug/reach_features ../evidence/s/REACHABILITY.json
python3 ../scripts/s_consumers.py $WT ../evidence/s/REACHABILITY.json ../evidence/s/CONSUMERS.json
python3 ../scripts/s_split.py $WT ../evidence/s/REACHABILITY.json ../evidence/s/REACHABILITY_SPLIT.json
```

binary는 실행하지 않는다(주소만 붙잡음). `nm`으로 남은 함수를 센다. 목록에 없는 공개 API와 타입만의 사용은 보이지 않으므로 도달 비율도 미도달 비율도 정확한 상한·하한이 아니다.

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

## 5. RC2 선언 pattern 실험

RC2 소스 트리를 4절처럼 푼 뒤 `scripts/rc2_declared_pattern/Cargo.toml.template`의 `RC2SRC`를 그 경로로 바꾸고 `main.rs`를 `src/main.rs`로, `uc_sphere_problems_mod.rs`를 두 단계 위 폴더에 둔다(`main.rs`의 `#[path]` 참조). 컴파일러 설정은 감사 harness의 `measurement`와 같다(LTO 없음, codegen-units 16, `panic = abort`).

```bash
cargo build --offline --release
python3 scripts/rc2_declared_pattern/run.py <rc2-declared-pattern binary> $E2 evidence/e4/E4L_rows.json evidence/k1_rc2/RC2_DECLARED_PATTERN.json 7
python3 scripts/rc2_declared_pattern/run_lowload.py <rc2-declared-pattern binary> $TB/sphere_wp $E2 evidence/k1_rc2/RC2_DECLARED_PATTERN_lowload.json 7
```

두 번째 명령은 프로세스마다 1분 부하가 8 이하가 될 때까지 기다린다. 첫 명령의 시간(부하 11~14)은 결론에 쓰지 않는다.

## 6. 검사

`python3 scripts/check_audit.py $WT $AUD` — JSON 유효성, 매트릭스 인용과 줄·hash, 보고서·gate 문서의 핵심 숫자와 evidence 대조, 감사 디렉터리 밖 변경 0(`git diff --name-only 6dc32162`), secret·개인정보 문자열 검사, 크기 상한(20 MB). 매트릭스는 `python3 scripts/build_matrix.py $WT $AUD`로 다시 만든다(인용 원문과 blob sha256을 git object에서 확인).

## 7. 재현하지 않은 것

1차 E4·E5의 CPU 시간(부하 17~108)은 재현 조건을 만들 수 없다. 클라우드 호스트의 UC-S1 시간, VR3-D 시간, N01의 phase 시간은 저장 기록만 읽었다. 같은 binary의 다시 실행이 bit까지 같다는 것은 결정성의 확인이지 독립 재현이 아니다.
