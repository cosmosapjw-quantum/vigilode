# VigilODE `0.3.0-exp.2` 외부 감사 안내서 (`VIGILODE-ADV-BENCH-20261206`)

> [!IMPORTANT]
> **거버넌스 비혼동 선언 (Non-Conflation Banner)**
> - **대상 저장소 / 브랜치**: `https://github.com/cosmosapjw-quantum/vigilode.git` / `research/vigilode-adversarial-bench-20261206`
> - **대상 패키지**: `vigilode 0.3.0-exp.2`
> - **공식 릴리즈 상태**: **`HOLD`** (`official_release = "HOLD"`)
> - **원래 G0 달성 여부**: **`false`** (`original_G0_achieved = false`, `external_wins_substitute_for_G0 = false`)
> - **프로덕션 기본 솔버 변경 여부**: **`false`** (`production_default_changed = false`)
> - **자동 `wave07` 개설 금지**: **`true`** (`no_wave07 = true`)
> - **타이밍 권한**: **`diagnostic_only`** (외부 솔버 비교 결과는 어떠한 경우에도 원래 G0 게이트 또는 공식 릴리즈 자격을 대체하지 않음)

---

## 1. 커밋 계보 및 단위 구성

본 브랜치(`research/vigilode-adversarial-bench-20261206`)는 솔버 구현 기준선(`VIGILODE-OWNER-DECISIONS-20261206`)과 5-생태계 적대적 크로스-솔버 벤치마크(`VIGILODE-ADV-BENCH-20261206`) 및 압축 원시 증거 패키지를 단일 브랜치에 누적 보존한다.

| 단계 | 커밋 SHA | 내용 |
| --- | --- | --- |
| FRG 릴리즈 보존 | `341a1239222d17721e319c39c9abda23196a4f6d` | Dense cache 완료 및 릴리즈 HOLD 증거 보존 |
| 릴리즈 블로커 단위 | `3673ed96608060fe81d0ee47099fdce1b22c72a5` | `VIGILODE-REL-BLOCKERS-20261206` 마감 (HOLD) |
| 소유자 결정 Commit 1 | `dc938dd74c22eb995dab5eafa1d4df2baf833a08` | 결정 1 (`mol::v2_r2` opt-in), 결정 3 (`PROFILED_SHARDED_COVERAGE`), 결정 2 사전 컷오버 게이트 (`G-E2-1..5`) |
| **소유자 결정 솔버 기준선 (Commit 2)** | **`3c7a34b16c233ef834cf6ee23d2c6fa2dec2295b`** (Tree `0b57b946348295f7ddf5f5b3dbe21f95eca34e48`) | **Dual-Epoch v2 컷오버 완료 (`VIGILODE-OWNER-DECISIONS-20261206`, HOLD)** — 이 커밋 이후 `crates/**`, 루트 `Cargo.toml`/`Cargo.lock` 및 60개 불변 핀은 **`0` 바이트 변경** |
| **적대적 벤치마크 마감** | **`85f3387cf52ed2e49e57496705f3be60e8b70110`** (Tree `f5511bc4cb3801d497b65dd4ea0c1abb0e75153d`) | 5-생태계 러너(`benchmarks/adversarial_v03_exp2/**`), 20개 동결 결과·감사·자가검증 산출물(`research/vigilode_release/20261206_adversarial_bench/**`) |
| **외부 감사 원시 증거 패키징** | `HEAD` (본 커밋) | 원시 증거 `.xz` 4종(`raw_evidence/`), 호스트 독립 경로 보완, 무의존 독립 검증기(`verify_external_audit.py`), 매니페스트·안내서 추가 (**기존 20개 감사 산출물 `0` 바이트 변경**) |

---

## 2. 외부 감사자 1-명령 즉시 검증

클린 `git clone` (또는 git-less 아카이브 전개) 직후 외부 패키지 없이 Python 3 표준 라이브러리만으로 전체 해시·원시 데이터·집계 재생성·60개 불변 핀·diff 범위를 한 번에 검증할 수 있다.

```bash
git clone --branch research/vigilode-adversarial-bench-20261206 \
  https://github.com/cosmosapjw-quantum/vigilode.git
cd vigilode

# 1) 무의존 통합 외부 감사 검증 (약 10초, 외부 디렉터리 불필요)
python3 research/vigilode_release/20261206_adversarial_bench/verify_external_audit.py
```

`verify_external_audit.py`가 자동으로 수행하는 7단계 검증:
1. `TRACEABILITY.json` 및 `EXTERNAL_AUDIT_MANIFEST.json`에 기록된 **20개 동결 벤치마크 산출물**의 바이트 수 및 SHA-256 검증.
2. `raw_evidence/` 4종(`.xz`)의 **압축 SHA-256** 및 메모리 해제 후 **비압축 SHA-256** 검증 (`mol_operators.tar.xz` 내부 `185`개 파일 개별 SHA-256 포함).
3. 해제된 `RAW_RUNS.jsonl` (`3,176`행, 중복 키 `0`건, 전 행 균일 `wall_cap_s` 적용 시 초과 정확히 `5`건 확인) 및 `REFERENCES.json` (`34`건, `Rodas5P` 시간적분 기준해 `0`건) 직접 감사.
4. `benchmarks/adversarial_v03_exp2/orchestrator/aggregate.py --raw-file .../RAW_RUNS.jsonl.xz --output-dir <tmp>`를 독립 실행하여 재생성된 `RESULT.json`과 `COUNTEREXAMPLE_LEDGER.json`이 커밋된 파일과 `generated_utc` 외 **전 필드 완전 일치**하는지 검증.
5. `research/vigilode_release/20261206_owner_decisions/scripts/verify_immutable_pins.py` 실행 (`60/60` 불변 핀 일치).
6. 거버넌스 비혼동 플래그(`official_release = "HOLD"` 등) 일치 확인.
7. `.git` 존재 시 `git diff --name-only 3c7a34b16c233ef834cf6ee23d2c6fa2dec2295b HEAD`가 허용 접두사(`benchmarks/adversarial_v03_exp2/`, `research/vigilode_release/20261206_adversarial_bench/`) 외 `0`건임을 확인.

### 원시 증거 수동 압축 해제 및 Rust 계약 재검증 (선택)

```bash
# 원시 증거 파일 수동 전개 (원본 .xz 유지)
xz -dkf research/vigilode_release/20261206_adversarial_bench/raw_evidence/RAW_RUNS.jsonl.xz
xz -dkf research/vigilode_release/20261206_adversarial_bench/raw_evidence/REFERENCES.json.xz
xz -dkf research/vigilode_release/20261206_adversarial_bench/raw_evidence/spec_fixtures.json.xz
mkdir -p /tmp/mol_operators && tar -xJf research/vigilode_release/20261206_adversarial_bench/raw_evidence/mol_operators.tar.xz -C /tmp/mol_operators

# Dual-Epoch v2 계약 테스트 (git-less 동작)
cargo test --offline -p rodas5p-integrators --test epoch_v2_source_baseline_contracts

# r=2 opt-in MOL 계약 테스트
cargo test --offline -p rodas5p-integrators --test mol_v2_r2_contracts

# 벤치마크 Rust 러너 Clippy 경고 0 확인 (Cargo 캐시 보유 환경)
RUSTFLAGS="-C target-cpu=native" cargo clippy --offline \
  --manifest-path benchmarks/adversarial_v03_exp2/rust_runner/Cargo.toml \
  --all-targets -- -D warnings
```

---

## 3. 감사 대상 핵심 문서 지도

### A. 적대적 크로스-솔버 벤치마크 (`research/vigilode_release/20261206_adversarial_bench/`)
- **종합 보고서**: `REPORT_KO.md`
- **집계·반례·기준해·추적성**: `RESULT.json`, `COUNTEREXAMPLE_LEDGER.json` (`263`건 반례 + `153`건 미완료/실패), `REF_DISPUTE_LEDGER.json`, `PROTOCOL_MANIFEST.json`, `EXT_ENV_MANIFEST.json`, `SCALING_6T_SUMMARY.json`, `ALLOC_AUDIT_SUMMARY.json`, `TRACEABILITY.json`
- **외부 감사 패키지**: `EXTERNAL_AUDIT_MANIFEST.json`, `verify_external_audit.py`, `EXTERNAL_AUDIT_GUIDE_KO.md`, `HANDOFF_PROMPT_KO.txt`
- **압축 원시 증거 (`raw_evidence/`, 총 `17.22 MiB`)**:
  - `raw_evidence/RAW_RUNS.jsonl.xz` (`14.93 MiB` -> 비압축 `76,367,848 B`, `3,176`행, SHA-256 `8e903fa17bb5c76959bd0a8921ae64e0f5f0b46dd20145065a63f39607944c6e`)
  - `raw_evidence/REFERENCES.json.xz` (`1.78 MiB` -> 비압축 `11,960,784 B`, `34`개 이중 기준해, SHA-256 `5f3b4a54e62a66f64736a25eeee5b37e5c040ff030d346ba6fc043aca8767e1f`)
  - `raw_evidence/spec_fixtures.json.xz` (`0.27 MiB` -> 비압축 `1,507,812 B`, SHA-256 `26c788ed94c721374563574ff4259628f31831cd3ed61bc52ddec10460c72a9a`)
  - `raw_evidence/mol_operators.tar.xz` (`0.24 MiB` -> `185`개 Suite D MOL CSC 연산자 파일)
- **5종 사전 자가 검증 (`self_tests/`)**: `PARITY_SELF_VERIFY.json`, `DVODE_BUDGET_SELFTEST.json`, `NO_STEP_CLIPPING_SELFTEST.json`, `ARKODE_GAMMA_SELFTEST.json`, `ALLOC_AUDIT_SELFTEST.json`
- **`claude-opus-5-5-high` 외부 적대적 감사 원문 (`audit/`)**:
  - Gate 1 사전 감사: `AUDIT_GATE1A_RUNNERS_OPUS55.json`, `AUDIT_GATE1B_PROTOCOL_STATS_OPUS55.json`, `AUDIT_GATE1_OPUS55.json` (`3 BLOCKER + 24 MAJOR` 캠페인 전 전량 보완)
  - Gate 2 사후 감사 Round 1: `AUDIT_GATE2_INITIAL_OPUS55.json` (`HOLD`: `0 BLOCKER / 7 MAJOR / 7 MINOR / 3 NOTE`)
  - Gate 2 사후 감사 Round 2: `AUDIT_GATE2_FINAL_OPUS55.json` (`HOLD`: `0 BLOCKER / 2 서술 MAJOR / 6 서술 MINOR`, 전 수치·통계 표 일치 검증 완료)
  - Gate 2 보완 영수증: `AUDIT_GATE2_REMEDIATION_RECEIPT.json` (`AGENTS.md` 감사 재귀 금지 원칙에 따라 3차 재귀 루프를 열지 않고 서술·표 항목을 `REPORT_KO.md`에 반영했으며, 미발급 `PASS`를 주장하지 않고 Opus 판정 `HOLD`를 투명하게 유지함)

### B. 솔버 기준선 단위 (`research/vigilode_release/20261206_owner_decisions/`)
- 종합 보고서 및 인계문: `REPORT_KO.md`, `RESULT.json`, `TRACEABILITY.json`, `UNIT_CONTRACT.md`, `HANDOFF_PROMPT_KO.txt`, `BASELINE_IDENTITY.json`
- 결정 1 (`OPT_IN_R2_SBP_FV4`): `mol_v2_r2/{DERIVATION_AND_SPEC_KO.md,MOL_V2_R2_RESULT.json,SAME_ERROR_BENCH.json,SPHERE_TRANSITION_RING_IMPACT.json}`
- 결정 2 (`DUAL_EPOCH_V2`): `source_pins/{EPOCH_V2_DERIVATION_AND_GATES_KO.md,G_E2_PRECUTOVER_SUMMARY.json,SELECTED_EPOCH_V2_BASELINE.json,LIB_RS_SYMBOL_EXPORT_MANIFEST.json}`
- 결정 3 (`PROFILED_SHARDED_COVERAGE`): `coverage_sharded/{COVERAGE_DERIVATION_AND_REPORT_KO.md,SPATIAL_58_SHARDED_RESULT.json,C5_SHARDED_RESULT.json}`
- 독립 리뷰 및 불변 핀 검증: `review/{REVIEW_RESULT.json,REVIEW_KO.md}`, `scripts/verify_immutable_pins.py`
