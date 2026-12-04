# W5 R1 Research Contract (`GOAL_CONSTRAINT`, `DENSE_DEFECT`, `CAUSAL_CHART`)

- **Parent commit**: `8a4579e1b01a347eabe2264e6cba192df3cf76d2` (`research/vigilode-coevolution-20261204-wave04`)
- **Branch**: `research/vigilode-coevolution-20261204-wave05`
- **Implementation budget**: `3` selected native candidates (1 per `W5` grammar) out of `12` active `PROPOSED_UNBUILT` proposals (`0` inactive aliases).
- **Splits**: `train` (`NC2`, `NL2`, `PR2`, `IMEX-5`, `IMEX-6`) for matched `performance.jsonl` recording; `diagnostic` (`H07`, `H08` with `not_fresh_holdout=true`, `eligible_learning=false`).
- **Timing authority**: `diagnostic_only`; hard promotion gates rely on deterministic `WorkCounters`, `VG-1` `(0, 0)` hot-loop allocations, `VG-2` order/stiff checks, and `VG-3` outward `directed::Interval` bounds.
