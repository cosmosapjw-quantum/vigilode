# VIGILODE-RC-ROWS-20261212

Research-only development of equation scaling before stage assembly for constant row-major mass. Base 330cfca17d32457ebbe360cd00d9904e9c2ac6f7. Guard unchanged. Exclude holdout and confirmatory data, defaults, new Epoch, G0 and release decisions. Rust 1.94.1, locked offline, one Cargo owner, at most 4 jobs, 600 s/build, 150 s/probe, one solver thread. Same source dependency build per profile, separate executables. No timing claim.

Finite questions

1. Reproduce p=1008/1023 DAE guard and stage-4 range failure. Compare p=0,1003,1004,1008,1023 with diagonal mass differential and zero algebraic row. Test the fixed-h shift boundary at 19 and 20 bits. Test explicit and differenced time derivatives and mixed row exponents. Keep endpoints, dense Off and WFiltered modes separate.
2. Test A/B and the new tiny diagonal (pilot already saw wrong answers) across LU sizes. Use the normal-input mixed-row problem with a=2^900, b=2^-200, c=1−λ, λ near .5894751544057045. Include unit and common-scale controls. Test rowwise weightings, exact reversibility and negative cases where a callback already lost information.
3. All accepted controls require actual final time, finite complete state, every component including passive entries, absolute endpoint error ≤1e-12 for the short manufactured problems. Record interior error/constraint separately on a 129-point grid and prevent admission if above 1e-12. No relative timing comparison. No classification of an incomplete run as an endpoint. Compare normalized vs unit results using ordered t/state bits and counters in each API. Constrain parity claims to exactly reversible data. Explicitly document any failed scope and classify source underflow/overflow.
4. Recheck pinned first-stage residuals in scaled coordinates, high-precision recurrence, synthetic evidence controls and archive. Only a research adapter may change. Failure or ambiguity keeps a HOLD. No claim of general DAE recovery.
