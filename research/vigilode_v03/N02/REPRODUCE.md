# N02 재현

Published payload는 PUBLICATION_RECEIPT.json에서 읽는다. 전체 repository를 해당
commit으로 checkout하고 원본 Cargo.lock/rust-toolchain.toml을 유지한다.
소스 base는 35650deae0fa6bcfcfec65e3931214e5dcbb5e98이다.

## Exact rational fixture

Python3 standard library만 필요하다. 기록된 환경은 Python3.12.3이다.
아래 결과는 새 경로에 쓴다. Rust test는 기록된 EXACT_RESULTS.json을 include하므로
과거 근거 파일을 새 elapsed time 값으로 덮어쓰지 않는다.

~~~bash
python3 research/vigilode_v03/N02/exact_checks.py \
  --output /tmp/vigilode-n02-exact-reproduction.json
~~~

예상 결과는 PASS_EXACT_FINITE, 20 assertions 및 input_sha256
3c52338715f166eb721927b44df6572a5c765a63b2db9c7329a3e6173c1f49b0다.
비교 대상은 수학적 값·입력 hash이며 elapsed_seconds는 비교하지 않는다.
별도 독립 symbolic check는 independent_review/r6_symbolic_check.py이며
기록된 환경 Python3.12.14/SymPy1.14.0에서 실행됐다.
wolfram_exact.wl은 Wolfram Language exact 입력이다.

## Native Rust contracts

기록된 실제 compiler와 Cargo는1.94.1이다. setup을 완료한 offline vendor와
외부 Cargo target directory를 지정한다. 다음 명령은 repository root에서 실행한다.

~~~bash
export CARGO_TARGET_DIR=/absolute/path/to/cargo-target
export RAYON_NUM_THREADS=1
bash tools/cargo-offline.sh \
  --vendor-dir /absolute/path/to/verified/offline/vendor \
  test --frozen -p rodas5p-integrators --profile measurement -j 2 \
  --test frg_attempt_contract -- --test-threads=1 --nocapture
~~~

기록된 vendor:
 /home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor

최종 원자료는 implementation_evidence/attempt02/EXECUTION.json 및 test.stdout다.
14 passed /0 failed /0 ignored, input hashes unchanged를 확인했다.
기록된 실행에서는 build(600초·2jobs)를 별도로 수행한 후 생성된 binary에
address-space512MiB, CPU300초, suite wall timeout30초, test thread1을 적용했다.
run_contract.py는 당시 원자료 생성용 runner이며 고정 output directory를
재사용하지 못하도록 설계되어 있다. 재현에는 위 표준 명령을 쓰거나
복사한 runner의 output을 새 비어 있는 위치로 바꾼다. 기존 evidence를 덮어쓰지 않는다.

## 기존 public 경계 회귀

~~~bash
bash tools/cargo-offline.sh \
  --vendor-dir /absolute/path/to/verified/offline/vendor \
  test --frozen -p vigilode --profile measurement -j 2 \
  --test frg_representation_bridge -- --test-threads=1 --nocapture
~~~

이것은 기존 N01의3개 characterization test를 현재 runtime diff에서 다시
확인하는 한 개의 회귀 경계다. 새로운 convergence/performance campaign이 아니다.
결과는 evidence/public_regression/EXECUTION.json과 test.stdout에 있다.

## 계획 및 현재 실행 포인터

~~~bash
python3 tools/validate_vigilode_v03_plan.py
git diff --check
~~~

이 구조 검증은 고정 DAG/원본 첨부/생성 view/실행 record 링크를 확인하며
solver 정확도나 인증을 증명하지 않는다. --require-repo의 과거 core13
byte-equality 모드는 planning baseline source 비교용이다. N02는 허가된
sequential source 변경을 포함하므로 현재 source는 SOURCE_IDENTITIES.json,
최종 runtime manifest와 Git diff로 별도 결합한다. 원본 BASELINE_AUDIT와
역사적 입력은 고치지 않는다.

## 범위

Exact residual identity는 fixed attempt에 대한 대수식이다.
Native callback은 외부 matrix와의 동일성을 인증하지 않는다.
별도 norm의 κ, nonlinear derivative/tube, global error, speedup, order는
이 결과의 완료 주장이 아니다. 최초 실행 attempt01은 입력 변경과 잘못된
cwd의 version query를 보존한 nonauthoritative 기록이다. 최종은 attempt02다.

복구는 해당 N02 research commits를 revert하고 이전 SSOT pointer를 복원한다.
RC2, default main, 기존 release bytes와 legacy ledger의 migration은 없다.
