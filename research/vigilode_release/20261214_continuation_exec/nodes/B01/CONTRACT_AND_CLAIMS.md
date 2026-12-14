# Node B01 — Hardened Schema & Status Taxonomy (`schema`)

- **Gate**: 역사 `103/518/6694` 재현, `native` 판정에 빈 증거나 `0` 활성 불허, 5단계 인식론적 상태 분리.
- **R1–R10 / C1–C10**: Implemented `harness/verify_b01_schema.py`, reproducing `NATIVE_TESTED=103`, `TYPE_REJECTED=518`, `UNBOUND=6694`, `PENDING=0` (`7,315` exact IDs) without mutating frozen M30 sources, validating `advisor.native()` positive/negative contracts, enforcing 5-tier separation (`research_completed`, `diagnosis_verified`, `implementation_verified`, `original_contract_passed`, `release_qualified`), and rejecting `10/10` synthetic negative controls.
- **Claim Classification**: `implementation_verified`.
