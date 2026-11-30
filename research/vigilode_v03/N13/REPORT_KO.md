# V03-N13: baseline retained, independent native control calibration

판정: completed / qualified_limited; BASELINE_RETAINED; no frozen optimized candidate; production HOLD, G0 NOT_REQUALIFIED. N11의 부정적 성능 결론을 바꾸기 위해 사후 후보를 생성하지 않았다.

## 실제 계산
동일 12 registered problem instances, 7 tolerance(1e-3 ... 1e-9), T=1, h0=.001, atol=rtol*.001, analytic JVP, identity mass, no forced acceptance/recycling. 동일한 standalone harness로 RC2 efcad405와 current base 18c83adb의 native protected sequential step 및 기존 controller를 호출했다. 이 bounded adaptive loop는 production facade 전체의 재검증이 아니다.

최초 shared Cargo target의 current build가 RC2 binary를 재사용(fresh=true)했다. 최초 current 84개 실행과 analysis01을 무효 처리하고 raw evidence 보존. RC2는 relevant four artifacts fresh=false였으므로 84개 실제 결과를 재사용. Current를 새 isolated target에서 실제 재컴파일(fresh=false four artifacts), 84개 replacement 실행했다. Distinct source paths, binary SHA256 and compile metadata checked. Valid matrix 168개; 실제 물리적 실행은 환경오류 84개 포함 252개로 원 calibration resource count를 초과했음을 명시. 추가 유효 case/optimization/timing 없음.

| 항목 | RC2 | current native |
|---|---:|---:|
| 완료 |84|84|
| attempts|2755|2755|
| accepted/rejected|2723/32|2723/32|
| RHS|24287|24287|
| JVP|185212|185212|
| linear solves|24608|24608|
| linear iterations|96314|96314|
| selected-step fallback trace|0|0|

84/84 endpoint bits, recorded attempt trace fields (t,h,embedded error,acceptance,trial endpoint bits,fallback) and complete exported WorkCounters equal. N11 36 baseline endpoint/work comparisons all equal. This does not compare all internal stage vectors or prove universal behavior equality. No new FRG activation. Actual max absolute endpoint inf error / input rtol .05673221189068598. All 168 <= input rtol; not global certificate. Independent rational analytic references: scaled alternating exp Taylor 48/49, outward dyadic rounding 384 bits, direct affine/Jordan/quadratic exact endpoint. Maximum internal rational reference width 2.6303595333065265e-62; display intervals have binary64 width. 24522 actual audit assertions including source-specific fresh artifact checks. Initial 24509 checks from invalid cache-reused control arm excluded.

## 36 qualification targets
Retained candidate denominator 36, 0 matched optimized candidates, 36 unmatched NO_FROZEN_CANDIDATE. Separately matched baseline controls 36/36 with rigorous interval ratio in [.8,1.25], both error upper <= target and reference width <= target/100. Largest jointly admissible tolerance in fixed grid, no timing selection. For targets 1e-4/1e-6/1e-8, actual control max errors 4.968909154158133e-6/9.594806600575576e-7/5.78699261313342e-9. Selected tolerance distribution at 1e-4: all12 use 1e-3; 1e-6: 8 use 1e-3,2 use 1e-4,2 use 1e-5; 1e-8: 3 each at 1e-4,1e-5,1e-6,1e-7. Control ratio bracket 0.9999999999999999–1.0000000000000002, accepted ratio 1, work parity. No candidate ratio/CI/speedup. All 36 rows present, no fabrication.

## Other evidence, not new promotion
N11 fixed-tol diagnostic: selected 397 certified forward/1062, 665 fallback per optional policy; JVP .9190814499888118 of native; elapsed ratios 2.7883301522590775/2.698111798044536; no signed admitted. Raw warm scalar success/reject allocation zero only, complete Certified 1000 alloc per100 each, native/fallback/error paths allocate. No new allocation measurement because no selected candidate and N11 source identity verified; no full-worker zero-allocation claim. N08 exact-stage and exact-ODE and N09 continuous reconstruction retained with 12 historical native/analytic goal bracket containment rechecks; no new adaptive global certificate. N12 original C1/C2/C7 spatial FAIL retained. Adaptive tolerance study is not method order. Stage count not DAG depth. No G0 temporal order/depth/speedup qualification in this node. External CVODE/Hairer adapter inventory checked; no selected candidate, no external run or exact external executable parity; optional anchor NOT_RUN. No paired timing/bootstrapping because comparison arm missing. Existing rc2 package remains untouched.

## Limitations
Native subagent unavailable; direct review and independent exact reference, not independent model reviewer. First shared-target error caught and corrected before final claim. Exact source hash, per-build compiler manifests, actual trace and work evidence stored. Initial raw and analysis preserved under explicit invalid-current disposition. No production source mutation; temporary test harness bytes archived as text under N13 and removed from both test directories so ordinary suites are not altered. N14 next only: per-capability decision, no automatic release/next version. Publication of research evidence is not publication of a solver version.
