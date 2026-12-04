# W4 R4 — Competing Equations & Ablations for All 12 Proposals

### #01 `SHIFTED_STRUCTURE` `0882fbeab06e` — `REJECTED_PRIOR_WAVE02_EVIDENCE`
- **Parameters**: `{"kernel": "generic", "rank": 2, "refresh": "every-change"}`
- **Equations / Rationale**: Generic sparse LU + rank-2 Woodbury requires 3 full backsolves per stage + capacitance overhead (witness W-W2-01).

### #02 `CAUSAL_CHART` `61a893501583` — `DEFERRED_IDENTITY_CHART_NO_COORDINATE_TRANSPORT`
- **Parameters**: `{"chart": "identity", "window": 1, "degree": 4}`
- **Equations / Rationale**: Identity chart (P=I, c=0) performs no coordinate transport; #11 directly tests retrospective chart within budget=3.

### #03 `SOURCE_SPATIAL` `ccead4ea61ad` — `SELECTED_IMPLEMENTATION_CANDIDATE_1`
- **Parameters**: `{"geometry": "cartesian", "dimension": 1, "source_lift": "affine-phi"}`
- **Equations / Rationale**: SP-03: 1D Cartesian O(n) line solver + affine-phi stage-consistent source lift G_n=Lu+N_0+(t-t_n)sigma_1, F_n=N-N_0-(t-t_n)sigma_1.

### #04 `SHIFTED_STRUCTURE` `5dba194f8c88` — `SELECTED_IMPLEMENTATION_CANDIDATE_2`
- **Parameters**: `{"kernel": "checked-periodic", "rank": 0, "refresh": "every-change"}`
- **Equations / Rationale**: SS-04: Checked-periodic TwoSum CSC admission + zero-allocation paired-real FFT shifted solves (refresh=every-change).

### #05 `CAUSAL_CHART` `2c2f9b9b56ca` — `REFUTED_THEORY_SINGLE_THREAD_CAUSAL_SLAB`
- **Parameters**: `{"chart": "identity", "window": 4, "degree": 3}`
- **Equations / Rationale**: Under numerical_threads=1 and chart=identity, window=4 either amplifies whole-slab rollback 4x or multiplies work by sweep count K>=2; retro_nonlinear::Window is order<=2, MAX_N=32.

### #06 `SOURCE_SPATIAL` `16ee0b3019cb` — `DEFERRED_GEOMETRY_EXTENSION_NO_SOURCE_LIFT`
- **Parameters**: `{"geometry": "cartesian", "dimension": 2, "source_lift": "native"}`
- **Equations / Rationale**: source_lift=native introduces no temporal/source mechanism over SP-seed and has disjoint dimension=2; 2D Cartesian spatial/temporal separation verified in R7/C7.

### #07 `SHIFTED_STRUCTURE` `6245a8cbb33f` — `REJECTED_PRIOR_WAVE02_EVIDENCE`
- **Parameters**: `{"kernel": "generic", "rank": 1, "refresh": "every-change"}`
- **Equations / Rationale**: Generic sparse LU + rank-1 Woodbury requires 2 full backsolves per stage (witness W-W2-01).

### #08 `CAUSAL_CHART` `8d7e3233f15e` — `REFUTED_THEORY_SINGLE_THREAD_CAUSAL_SLAB`
- **Parameters**: `{"chart": "identity", "window": 2, "degree": 3}`
- **Equations / Rationale**: Under numerical_threads=1 and chart=identity, window=2 incurs the same serial slab/rollback penalty as #05.

### #09 `SOURCE_SPATIAL` `ff219de19bfb` — `REFUTED_THEORY_GEOMETRY_DOMAIN_MISMATCH`
- **Parameters**: `{"geometry": "spherical", "dimension": 1, "source_lift": "native"}`
- **Equations / Rationale**: Sphere S^2 has intrinsic dimension 2 (colatitude, longitude); SphereGrid requires rings>=2, longitudes>=2; 1D collapse erases nonzonal Y_1^1 and polar cap behavior.

### #10 `SHIFTED_STRUCTURE` `248a3c00d4a6` — `DEFERRED_ALREADY_BUILT_WAVE02_CONTROL`
- **Parameters**: `{"kernel": "band-lowrank", "rank": 0, "refresh": "every-change"}`
- **Equations / Rationale**: Already implemented in wave02 as ShiftedStructureBandLinear (SS-07); retained as cross-control arm ss-07.

### #11 `CAUSAL_CHART` `1e18904c0026` — `SELECTED_IMPLEMENTATION_CANDIDATE_3`
- **Parameters**: `{"chart": "retrospective", "window": 1, "degree": 3}`
- **Equations / Rationale**: CC-11: Retrospective degree-3 Lagrange stage-state chart c_n(theta) in JetTable(1,3) with residual-implicit ARK43 chart ODE z'=L(z+c_n)+N(c_n)-c_n' + [N(c_n+z)-N(c_n)], reusing cached (I-h*gamma*L).

### #12 `SOURCE_SPATIAL` `bc098ee71e4c` — `DEFERRED_GEOMETRY_EXTENSION_NO_SOURCE_LIFT`
- **Parameters**: `{"geometry": "cartesian", "dimension": 3, "source_lift": "native"}`
- **Equations / Rationale**: source_lift=native introduces no temporal/source mechanism over SP-seed and has disjoint dimension=3; 3D Cartesian spatial/temporal separation verified in R7/C7.

