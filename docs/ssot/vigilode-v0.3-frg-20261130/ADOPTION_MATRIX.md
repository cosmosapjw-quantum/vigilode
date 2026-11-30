# 첨부 FRG 연구 채택 대응표

첨부 원문과 bytes는 inputs/FRG_HANDOFF.zip 및 추출본에 보존한다. 아래 계약은 계획상의 owner이며 구현 성공 선언이 아니다.

| 첨부 계약 | owner | 직접 사용할 내용 |
|---|---|---|
| `attempt_context` | V03-N02 | target/epoch/tableau/metric와 true residual discrepancy |
| `stage_enclosure` | V03-N03 | V1 삼각 radius와 main/embedded/dense 분리 |
| `adaptive_guard` | V03-N04 | endpoint scale 변화, zero scale, full history·predicate |
| `signed_output` | V03-N05 | V2 signed center와 nonlinear/dual/evaluation 반경 |
| `typed_connection` | V03-N06 | V5 P/U, mass pencil, off-image 및 readout defect |
| `algebraic_reduction` | V03-N07 | V6 fixed-family row closure, localization·denominator·gain |
| `discrete_global_goal` | V03-N08 | V3 reference enum, τ, tangent/tube, unique defect ports |
| `continuous_global_goal` | V03-N09 | V4 whole-slab residual/jump, metric, first-exit |
| `nonlinear_or_event_adapter` | V03-N10 | nonlinear finite-step defect, curvature, transverse physical event |

## 수학적 결과와 실제 소비자

| 첨부 | 실제 기존 source | 계획 접점 |
|---|---|---|
| K-stage/잔차 V1/V2 | integrators/sequential.rs → finish_step → integrate.rs | N01–N05 |
| gain/metric | core/residual_gain.rs, norms.rs | N02–N06 |
| full adaptive state | integrators/adaptive.rs, coupled/switching.rs | N04/N11 |
| original-space 연결 | coupled/residual_first.rs, core/invariant_module.rs | N06/N07 |
| all-shift closure | integrators/polynomial_resolvent.rs | N07/N11 |
| signed/representation defects | core/laguerre_adjoint.rs, transform_bound.rs | N05/N08 |
| validated 2×2 slab | core/nonnormal_observers.rs | N09 |
| 오류예산 식52 | current inner forcing heuristic | N11 |

## 첨부를 실제로 활용한 이번 준비

- 원본 ZIP SHA 및 내부54개 manifest 항목 확인.
- 원 연구 9339224와 RC2 efcad405의 관련 수치13개파일 byte identity 확인.
- exact fixture31+22+114=167 assertions 재현; 원기록 미수정.
- typed mass-pencil와 guard scalar identity의 별도 Wolfram exact 확인.
- 원문 V1–V6,9계약과 현재 source mapping을 각 node의 입력·수용·실패·R/C10에 반영.
- 이 준비는 node 실행 또는 새 solver qualification 결과로 표시하지 않는다.
