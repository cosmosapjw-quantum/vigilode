# F1 노트 · 통합 자기검증, 경고 제거, 회귀, 임시 복원 재생 및 원장 감사

- `f1_integration_gate.rs`에서 S25 전 단계의 검증 경로와 명시적 거부 가드 11묶음을 실제로 호출해 `examples/physics_s25`의 `rustc` `dead_code` 경고 **28건을 `#![allow]` 없이 0건으로 제거**했다.
- 통과 게이트:
  - S24 `results/SHA256SUMS` 및 `reproduce.sh`
  - `physics_s25`, `physics_s24`, `mol_v2_r2_contracts`
  - `zero_core_diff_guard` (`75f81d6fe..HEAD` 범위 내 `Cargo.toml/lock`, `crates/vigilode`, `src`, `tests`, `physics_s24`, `20261231_s24` 변경 0줄)
  - 임시 디렉터리 독립 재생(`$TMPDIR/f1_independent_replay`, 검증 후 삭제)
  - `physics_s25` `rustc` 경고 `0`, F1 변경 파일(`f1_integration_gate.rs`, `main.rs`) `clippy`·`rustfmt --check` 차이 `0`
  - Python 단위테스트 및 원장 19건(`S0..E3`) finite·SHA-256 감사
- **기준 SHA(`75f81d6fe`) 기존 상태 정직 기록(S25 변경 없음)**:
  - `epoch_v2_source_baseline_contracts`: 2/3 통과(`crates/vigilode/src/solve.rs` 133604 vs 동결핀 127741, 조상 커밋 `5fb90bcf1`에서 이미 변경됨).
  - `epoch_v3_source_baseline_contracts`: 1/2 통과(상속된 sparse-checkout에 `research/epoch_v3_mass_fast_20261209/SELECTED_EPOCH_V3_BASELINE.json` 미포함).
  - `mol_sphere_contracts` (3/4)·`mol_cartesian_contracts` (4/5): 기존 V11 자격 실패 기록으로 무수정 보존.
  - 기존 `rodas5p-integrators` lib의 Rust `1.100.1` clippy lint(99건) 및 이전 해시 고정 파일(`a1..e3`)의 포맷/스타일 린트(10건) 역시 원장 해시 보존을 위해 무수정 유지.
