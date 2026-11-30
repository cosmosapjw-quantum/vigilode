# N03 재현

## 기준과 원자료

Base commit: 231bfbb9d2c2ad00dc3ea7d53c30b568db4aab81.
Published payload는 PUBLICATION_RECEIPT.json에서 읽는다.
Cargo.lock과 rust-toolchain.toml을 유지한다. 기록된 compiler/Cargo는 1.94.1,
Python은 3.12.3, 독립 symbolic computation의 SymPy는 1.14.0이다.

## Exact oracle

~~~bash
python3 research/vigilode_v03/N03/exact_stage_checks.py \
  --output /tmp/vigilode-n03-exact-reproduction.json
~~~

예상 status는 PASS_EXACT_FINITE, cases 8, assertions 190이다.
ACTUAL_TABLEAU.json의 exact represented binary64 inputs를 Fraction으로 해석하고
16×16 block system을 직접 푼다. Original rational polynomial와 binary64
counterpart를 구분한다. EXACT_RESULTS.json은 Rust test의 include 입력이므로
재현 output으로 덮어쓰지 않는다.

별도 검토 원본은 independent_review/exact_independent.py와 run_bounded.py다.
Wolfram 입력은 wolfram_exact.wl이다. 서비스 응답은 WOLFRAM_EXACT.json에 있다.
원격 Wolfram 서비스의 host resource limit을 측정했다고 주장하지 않는다.

## Rust contracts

~~~bash
export CARGO_TARGET_DIR=/absolute/path/to/cargo-target
export RAYON_NUM_THREADS=1
bash tools/cargo-offline.sh \
  --vendor-dir /absolute/path/to/verified/offline/vendor \
  test --frozen -p rodas5p-integrators --profile measurement -j 2 \
  --test frg_stage_enclosure --test frg_attempt_contract \
  -- --test-threads=1 --nocapture
~~~

N03은 14 tests, N02 회귀도 14 tests다. 기록된 offline vendor는
/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor
이며 target directory는 repository 밖에 두었다.

실제 authoritative run은 build와 numerical suite를 분리했다.
Build는 600초·2 jobs, runtime은 address space 512 MiB, CPU 300초,
suite wall timeout 30초, 1 thread다. 구현 runner는 implementation_evidence/에
있지만 원자료 directory 재사용을 거부하도록 설계했다. 재현 시 빈 output
directory를 쓰고, 과거 evidence의 timestamp·로그·hash를 덮어쓰지 않는다.

attempt01은 당시 13개 N03 test와 14개 N02 회귀가 실제 통과한 기록이다.
attempt02_red는 제14 discriminator가 수정 전 successful infinity 반환을
관측하여 exit 101로 실패한 원자료다.
attempt03_final은 local finite-result guard를 적용한 최종 14/14 N03 결과다.
N02 relevant source/oracle가 같아 attempt01의 회귀 결과를 마지막 단계에서
재사용한 근거는 최종 EXECUTION.json에 명시했다. 동일 회귀를 재실행했다고
기록하지 않는다.

## 구조와 provenance

~~~bash
python3 tools/validate_vigilode_v03_plan.py
git diff --check
~~~

구조 검증은 fixed DAG, original attachment와 plan manifest, execution
overlay/port/readiness 일관성만 검사한다. Scientific/runtime PASS가 아니다.
--require-repo는 planning 당시 core13 byte-identity 가정에 대한 역사적
source inspection 옵션이다. N02의 승인된 sequential 변경이 이미 있으므로
현재 source는 SOURCE_IDENTITIES.json, runtime input hashes와 Git diff로
결합한다. 원본 BASELINE_AUDIT를 수정하거나 이 검증기를 약화하지 않았다.

Raw stdout의 terminal blank line 등 default whitespace findings가 있으면
PACKAGING_CHECKS.json에 그대로 기록한다. 그것을 숨기기 위해 원자료나
global whitespace policy를 바꾸지 않는다.

## 해석

Same-start exact numerical stages와 supplied candidates의 algebraic difference다.
h-sweep은 D,L 고정으로 implied M가 변하므로 fixed-IVP convergence가 아니다.
Actual rounded output assembly defect, LTE/global flow, adaptive equivalence와
performance economics는 이 결과에서 증명되지 않는다. 선언한 analytic
class에서 모든 leaf/identity가 유효할 때만 결과를 소비한다.

복구는 N03 research commits를 revert하여 기존 N02 SSOT pointer로 돌린다.
Negative evidence와 독립 검토를 보존한다. 별도 incremental Git bundle/changed
file archive의 정확한 복구 정보는 보존 경로의 RESTORE.md를 따른다.
