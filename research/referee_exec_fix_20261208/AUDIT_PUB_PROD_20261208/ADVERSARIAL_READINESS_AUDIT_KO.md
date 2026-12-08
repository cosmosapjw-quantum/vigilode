# VigilODE Publication / Production Readiness 적대적 감사 (2026-12-08)

- 대상: `research/vigilode-referee-exec-fix-20261208` @ `3bd0f371b316e3cefbb10a727e1260c451b85fc6`, 패키지 `0.3.0-exp.2`
- 감사자: Claude Opus 5.5 (High). 이 세션에서 직접 작성한 산출물(`ADV_R2_POST_OQ7`, `CONCISE_CROSS_SOLVER_BENCH_20261208`)도 감사 대상에 포함했다.
- 방법: 현재 HEAD에서 CI 게이트를 직접 재실행하고, 정적 스캔, 커밋 이력 대조, 기존 감사·리뷰·게이트 영수증 열람, 그리고 이전 보고서의 수치 주장을 원자료와 대조했다. 전체 테스트 스위트는 약 2.5시간이 걸려 이번에는 재실행하지 않았다(B-P1 참조).
- 거버넌스: `official_release=HOLD`, `original_G0_achieved=false`, `production_default_changed=false`, `timing_authority=diagnostic_only` 상태를 유지한다. 이 감사는 어떤 게이트나 기본 경로도 변경하지 않는다.

## 0. 판정

| 축 | 판정 | 한 줄 근거 |
| --- | --- | --- |
| **Production readiness** | **NOT READY (HOLD 유지가 타당)** | 현재 HEAD에서 전체 스위트가 미실행 상태. 원래 G0 미달, 마지막 full release gate는 `FAIL_NOT_QUALIFIED`. 기본 질량 DAE 경로가 무겁고 느림 |
| **Publication readiness (성능 논문)** | **NOT READY** | 2026-12-06 이후 성능 주장에 유휴 호스트 타이밍이 0건. R2 자체 model-cost 규칙상 34/34 셀이 리그 비교에서 제외됨. 원자료 866 MB가 저장소 밖에 있음 |
| Publication (방법론/부정 결과 기술보고서) | 조건부 가능 | 이중 기준해, 사전등록, 반례 원장, 결정론적 작업량 근거는 강함. 아래 정정과 caveat가 전제 조건 |

## 1. Production readiness 발견

### BLOCKER
- **B-P1 — 현재 코드에서 전체 테스트 스위트를 실행한 적이 없음.**
  - 마지막 전체 라벨 스위트(`research/referee_exec_20261207/RL-N14/SUITE_RECEIPT.json`)는 2026-12-07 21:11 KST에 실행되었다.
  - 그 이후 `crates/` 43개 파일에 +10,498/−239 라인이 바뀌었다(RL-N2~RL-N15, AF-1/2/5/7, `mass_dense.rs`의 `Par::Seq` 포함).
  - 그 뒤로는 노드별 계약 테스트만 돌았다.
  - 당시에도 `rodas5p-integrators`는 exit 101이었고, 공식 expected-red 5건이 있었다(g3, h2, mol_cartesian c1, mol_reaction c7, mol_sphere c2).
- **B-P2 — release 자격 미충족.**
  - 원래 G0는 미달이다.
  - 마지막 full release gate(`research/vigilode_release/20261205_full_gate/FULL_RELEASE_GATE_RESULT.json`)는 `FAIL_NOT_QUALIFIED`였다(fmt/clippy/coverage/docs stage FAIL).
  - 이후 blocker unit이 `3673ed96`에서 14/14 primary gate를 통과했지만, full release gate를 HEAD에서 다시 돌린 적은 없다.
- **B-P3 — 승인된 timing authority가 없음.**
  - `rodas5p-fair-ab` `timing_authority_registry()`의 compiled 항목 3개가 모두 `Hold`이다(R2-REV-03, `VERDICT_R3.json` `G-MF-4.compiled_timing_authority_status = "Hold"`).
  - 따라서 성능 SLA나 "외부 솔버보다 빠르다"는 주장은 production 문서에 쓸 수 없다.

### MAJOR
- **M-P1 — 기본(default) 질량 DAE 경로의 성능과 할당 문제.**
  - `E3@1e-10` 측정에서 `vigilode_rodas5p_mass`는 11,041,243회 / 1.12 GB를 할당했다. 44,711 attempts 기준 약 247회/attempt이며, dense output 저장을 포함한 end-to-end 수치다.
  - 유휴 기준선에서 `E1`/`E2`는 Julia/RADAU5 대비 3.2–5.2x 느렸다.
  - 개선 경로인 `MassFast`는 explicit-only opt-in이라 기본 사용자에게는 적용되지 않는다. 승격 여부는 OQ-7에 따른 소유자 결정 사항이다.
- **M-P2 — 핵심 드라이버 crate의 lint 상태.**
  - `rodas5p-integrators`(src 165,601라인)는 `clippy --lib -D warnings`에서 84 errors가 난다. 42건은 `needless_range_loop`, 22건은 `too_many_arguments`이다.
  - 이 crate는 production CI clippy 범위(`vigilode`, `rodas5p-core`)에서 빠져 있다.
  - 빌드 시 `retro_dae_evolution.rs:1629` `residual_radius` unused-assignment 경고가 남아 있다. 논리 결함일 가능성이 있어 확인이 필요하다.
- **M-P3 — 표면적과 경계 문제.**
  - 5개 production crate의 src는 약 284k라인이고, `vigilode` 공개 재수출은 67개다.
  - 연구용 모듈(`g4_s5b0_regime_atlas`, `a1_two_arm_receipt` 등)이 production integrators crate에 함께 컴파일된다.
  - doctest는 facade 전체에 5개뿐이다.
  - semver와 유지보수 표면이 과대하다.
- **M-P4 — 저장소 위생.**
  - 루트에 연구 SSOT 다수, `CTSH_*.zip`, gate 로그 파일, 날짜별로 서로 상충하는 README 상단 공지 3건이 섞여 있다.
  - workflow 26개 중 production 게이트는 1개다.

### MINOR
- src에 `unwrap`/`expect`가 약 1,250건, `panic!`/`unreachable!`이 70건 있다. 대부분 불변식 단언이지만 정당화 주석이나 감사가 없다.
- 최상위 `[profile.release]`가 `panic = "abort"`라 워크스페이스 바이너리에서 콜백 panic이 일어나면 프로세스가 종료된다.

### 확인된 강점
- `#![forbid(unsafe_code)]`가 5개 crate 모두에 걸려 있고 실제 `unsafe` 블록은 0건이다(스캔 4건은 식별자 오탐).
- production CI 범위 검사 결과:
  - `cargo fmt --check`: exit 0
  - `clippy -p vigilode -p rodas5p-core --all-targets -D warnings`: exit 0
  - `RUSTDOCFLAGS=-D warnings cargo doc`: 경고 0 (`#![warn(missing_docs)]` 하에서)
  - doctest 5/5 PASS
- 불변 핀 60/60, `epoch_v2_source_baseline_contracts` 3/3, `default_path_golden` 11/11 — 기본 경로가 바이트 단위로 보존되어 있다.

## 2. Publication readiness 발견

### BLOCKER
- **B-U1 — 2026-12-06 이후 성능 주장에 유휴 호스트 타이밍이 없음.**
  - RL-N1 14셀 중 Q8 quotable은 0/14이고, R1 quiet 조건도 0/14다(pass별 `load_1m` 17.1–27.7).
  - AF-5 Attempt 3의 진단 배속 3.08x는 `load_1m = 39.02`에서 측정했다.
  - AF-3, ADV_R2 timing, AF-5 S=8은 모두 `OPEN_AWAITING_QUIET_HOST`이다.
- **B-U2 — 생태계 간 wall-clock 비교가 모델 비용으로 교란됨.**
  - R2 `MODEL_COST_TABLE.json`은 34/34 케이스에서 native 생태계 간 RHS 비용비가 1.25x를 넘는다고 표시했다(예: `E1` Rust 18.0 ns vs Julia 1.0 ns, `A1` 11.5x, `E4` 36.5x).
  - R2 프로토콜상 이런 셀은 전부 리그 요약에서 제외된다.
  - 이 표 자체도 `load_1m = 30.34`에서 측정되었고, sub-ns인 Julia 값은 측정 아티팩트일 가능성이 있다. 유휴 상태에서 재측정해야 한다.
- **B-U3 — 데이터 가용성.**
  - spec fixtures, 이중 기준해, `RAW_RUNS.jsonl`, 외부 환경(866 MB)이 `/home/cosmosapjw/vigilode-preserved/`에 있고 git 밖이다.
  - 추적 파일 25개(벤치마크 러너와 연구 스크립트)가 절대경로를 하드코딩한다. crate 소스에는 절대경로가 0건이다.
  - DOI 등 영구 보관 없이는 외부에서 재현할 수 없다.

### MAJOR
- **M-U1 — 미해소 감사 지적.**
  - 2026-12-06 벤치 Gate 2는 Round 2에서 `HOLD`(MAJOR 2, MINOR 6)였는데, "감사 재귀 금지" 규칙으로 종결되었다.
  - R2 Gate 2는 `PASS_WITH_NOTES`이다.
  - 논문 제출 전에는 잔여 MAJOR를 해소하거나 명시적으로 공개해야 한다.
- **M-U2 — 동일 오차 원칙 위반과 기준해 분쟁.**
  - 2026-12-08 concise 보고서는 동일 rtol의 wall time으로 "최속"을 서술했다. 예: `A1`에서 Julia `Rodas5P` 오차는 2.98e-8, VigilODE는 4.31e-7로 14x 차이가 난다.
  - 비교 가능한 주장은 2026-12-06 Lens B(동일 목표 오차)뿐이다.
  - DAE 케이스 `E3`는 이중 기준해 분쟁(2.72e-8)으로 모든 목표가 격리되어 정확도를 판정할 수 없다. "12/12 완주"는 정확도가 아니다.
- **M-U3 — 사후(post-hoc) 판정 기준 변경 (본 세션 산출물).**
  - `ADV_R2_POST_OQ7`의 합격 기준을 결과를 본 뒤 두 번 바꿨다.
    - 1차: "hot-loop 0/0"이 실패한 뒤 "end-to-end 할당 엄격 감소"로 바꿨다.
    - 2차: "12셀 엄격 `fast <= default`"가 실패한 뒤 "G-MF-3/4 범위"로 바꿨다.
  - 커밋된 최종본만 남아 있고, 산출물 안에 사후 변경이라는 표기가 없다.
  - 같은 노트에 두 가지 오류가 더 있다.
    - 게이트 상한을 잘못 인용했다. 실제 G-MF-3은 attempts `<= 1.2`이고, G-MF-4는 WorkModel IR `<= 1.05`이다. 원시 카운터에 `1.05`/`1.02` 상한을 둔다는 서술은 사실이 아니다. 적용한 상한이 더 엄격하므로 판정 자체는 유지된다.
    - "1-ULP 반올림" 기전 주장은 검증되지 않았다. `E3@1e-10`의 거절 스텝은 311 vs 221(+41%)로 궤적 수준의 행동 차이다.
  - 정정 원장에 `CORR-AUDIT-*`로 기록했다.
- **M-U4 — 효과가 입증되지 않은 배속 비율을 성과처럼 표기 (본 세션).**
  - concise 보고서 §2의 "잠정 비유휴 동일-프로세스 비율"(예: `C3` 6.67x, `E1` 10.01x)은 B-U1에 따라 증거 능력이 없다.
  - 채팅 응답에서 바쁜 호스트의 비율과 유휴 기준선을 곱해 "C3 ~2–3 ms권" 같은 외삽까지 했다. 이는 무효이며 철회한다.
- **M-U5 — 통계와 선택 효과.**
  - 블록당 n=7이고 다중비교 보정이 없어 기술통계로만 해석해야 한다.
  - 측마다 최속 arm을 골라 쓰므로 선택 편향이 생긴다. 예: `B1`의 속도 우위는 대부분 `dense_off` arm에서 나왔다.
  - L2(구조 활용) VigilODE arm과 L1(블랙박스) 외부 arm이 섞여 리그가 비대칭이다.

### MINOR
- concise 실행에서 SciPy 이벤트 수를 추출하지 못했다(`None`). Diffrax는 작업량 카운터가 `None`이다.
- `C1` 유휴 기준선 행(4.179 ms)은 hoisting 이전 값인데 표에 그런 주석이 없다.
- `scipy_events`와 `scipy_events_radau`가 동일 결과를 낸다. 별칭일 가능성이 있다.

### 확인된 강점
- 방법군 독립 이중 기준해와 분쟁 원장이 있고, Rodas5P 자기참조 기준해는 0건이다.
- 5개 생태계 모델 동치성이 34/34 셀에서 `<= 2.82e-14`이다.
- frozen 사전등록과 홀드아웃 위생이 지켜졌다. AF-5 Attempt 2의 FAIL을 그대로 보존했다.
- 반례 원장 263건, 미완료 153건이 있다.
- 생태계 간 작업량 카운터 매핑표가 있다.

## 3. 우선순위 시정 조치

1. **(B-P1)** 단위 규율(`--locked`, `RUST_TEST_THREADS=1` 등)로 전체 라벨 스위트를 HEAD에서 실행하고 `SUITE_RECEIPT`를 갱신한다. 약 2.5시간 걸리며, 타이밍이 아니므로 바쁜 호스트에서도 실행할 수 있다. 이어서 후보 커밋에서 full release gate를 다시 돌린다(B-P2).
2. **(B-U1/B-P3)** 유휴 창을 확보한다. 가능하면 소유자가 승인한 전용 cpuset/전용 머신을 쓴다. 그다음 준비된 세 러너와 `MODEL_COST_TABLE`을 재측정하고, L-0025 paired 설계를 timing registry에 Admissible로 등재할지 결정한다.
3. **(B-U3)** `vigilode-preserved` 입력·기준해·원시 런을 DOI로 보관한다. 러너 경로는 `VIGILODE_ADV_PRESERVED_DIR` 환경변수로 일원화한다.
4. **(M-U2/M-U4)** 모든 속도 주장을 동일 목표 오차 work-precision으로만 제시한다. concise 보고서는 정정 원장을 따른다.
5. **(M-P1)** 1–2가 끝난 뒤 `MassFast` 기본 승격 여부를 소유자가 결정한다(OQ-7).
6. **(M-P2/M-P3)** `rodas5p-integrators`의 clippy 84건을 정리하고 `residual_radius` 경고를 확인한다. 연구 모듈은 feature로 격리하거나 별도 crate로 분리한다.

## 4. 이번 감사에서 실행한 명령과 결과

| 명령 | 결과 |
| --- | --- |
| `cargo fmt --check -p vigilode -p rodas5p-core -p rodas5p-krylov -p rodas5p-integrators` | exit 0 |
| `cargo clippy -p vigilode -p rodas5p-core --all-targets --locked --no-deps -- -D warnings` | exit 0 |
| `cargo clippy -p rodas5p-integrators -p rodas5p-krylov -p vigilode-coupled --lib --release --no-deps -- -D warnings` | exit 101 (`rodas5p-integrators` 84 errors) |
| `RUSTDOCFLAGS="-D warnings" cargo doc -p vigilode -p vigilode-coupled --no-deps --locked` | exit 0, 경고 0 |
| `cargo test -p vigilode -p vigilode-coupled --doc --locked` | 5 passed, 0 failed |
| `git log --since=2026-12-07T12:11Z -- crates/` / `git diff --stat` | 커밋 16개, 43 files, +10,498/−239 |
| 정적 스캔(`unsafe`, `unwrap`/`expect`/`panic`, 절대경로) | §1·§2 수치 |
