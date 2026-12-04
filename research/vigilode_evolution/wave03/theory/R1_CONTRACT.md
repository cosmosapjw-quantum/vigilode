# Wave03 R1: Calculable Question, Domain, Permissions & Finite Budget

- **Wave**: `W3` (`DENSE_DEFECT`, `PHI_SOURCE`, `RESIDUAL_LIFT`)
- **Parent Commit**: `2cb7dd4cd08221aa6cd0e28a0da1abd7577c2d76` (`wave02` closeout)
- **Calculable Questions**:
  1. (`DENSE_DEFECT`): On RODAS5P quartic continuous output with requested-only storage (`retained_segments == 0`, `output_can_clip_steps == false`), does replacing the single midpoint W-filtered defect probe (`1/2`) with 2 interior nodes (`1/3, 2/3`) eliminate midpoint-blind quartic error modes (`theta^2(1-theta)^2`) and improve matched-error work/accuracy vs `DD-seed` and `DD-off`?
  2. (`PHI_SOURCE`): For exact symmetric nonpositive fixed-`L` sparse operators, does 2-stage strong-stiff-order-2 VoC ETD2RK (`PS-03`, `degree=8, source_order=2`) lift accuracy/step efficiency over order-1 `PS-seed` at zero extra `phi` actions/step (2 vs 2) and cut wall cost vs 4-stage `PS-12` (2 vs 4 `phi` actions/step)?
  3. (`RESIDUAL_LIFT`): Across the RODAS5P split-`L` residual-lift sweep frontier `sweeps in {0, 1, 2}` (`omega = 1`), does `RL-04` (`sweeps = 1`) deliver a better loose/moderate-tolerance speed-accuracy trade-off than `RL-seed` (`sweeps = 0`) and `RL-02` (`sweeps = 2`)?
- **Budget**: 12 active proposals (+ 2 discarded aliases), max 3 native implementations, 120s/8GiB/10,000 attempts per IVP, 7,200s wave wall cap, `timing_authority = diagnostic_only`, fresh holdout sealed until `W6`.
