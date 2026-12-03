# RDI H0 | common baseline and source lock
Outcome: COMPLETED_POSITIVE_SCOPED (baseline/reference only). No new solver,
candidate or holdout. Base 5841f4ad, tree f34bad0cdf5c462632ed32a5796fe05245c28f49.
Original G0 NOT_REQUALIFIED_ORIGINAL_COHORT_ISOLATED.

R1/R2: current IMEX-FRG source, internal/external raw JSON, source map and
dual terminal; literature excerpts only (LITERATURE.md), full theorem review H1/T2.
R3–R5: strict error proxy interval, ceiling frontier, full trajectory norm,
exact PR deviation equation and 10-model descriptors (THEORY.md, CORPUS.json).
R6/R7: NumPy and Wolfram exact commutator, independent reference and directional
Jacobian check, historical ratio recomputation. R8–R10: baseline decision,
three ports and H1 next.

C1–C8: fresh optimized measurement build, CPU0, 34 native calls all success.
Two repeated outputs per main parameter exactly equal as decoded arrays;
11 requested times. Two single unsplit diagnostic calls on IMEX-5. Cold cache
construction through returned outputs timed, no warmup, only two repetitions;
diagnostic wall time only. Independent Radau 2e-12/2e-13 and BDF 2e-13 on
independently assembled sparse operators; PR deviation equation, represented
native y0, nonzero initial deviation. Reference proxy IMEX-5 2.536e-12,
IMEX-6 1.856e-14; directional FD relative defects 8.215e-11 and 3.277e-12.
Empirical, not rigorous enclosure. Strict match 0/6, ceiling 4/6.
At target 1e-4 and 1e-6 IMEX-5 sparse/IMEX ratio .9484,1.1600; IMEX-6
.2156,.03890. At target 1e-8 no joint ceiling. IMEX-6 rtol1e-7 ARK43
2001 accepted, sparse35; errors 2.471e-8 and 7.285e-9, not matched.
No posthoc ladder tuning.

Historical 18 internal rows: median ratios 25.88893 vs Current-W,
34.09974 vs P2, 9.48622 vs sparse (ceiling-selected diagnostics).
G0 step excess 0/36 P2,6/36 Current-W,12/36 composite.
External per-cell replay: ARK548 dense .833872 (21), SBDF3 1.04507 (27),
ARK324 1.20486 (28), KenCarp4 FFT 1.13238 (13), Diffrax KenCarp4 FFT .959102 (14).
Prior response's KenCarp4 count 11 incorrect; actual count 13.
External /tmp environments absent, no new external execution; ARK548/SBDF3
historical controls not rerun. Original G0 cohort not reopened.
DENSE_HISTORICAL.json separates report dense diagnostic from endpoint.
Asset map source mentions only, not live consumer proof. MathHarness 0.2.0
unchanged, no new learning or candidate selection in baseline node.

C9/C10: first analysis failed due to lowercase g_holdout key; corrected
and reran, first failure retained. Historical dense table parser first
split at Markdown separator, corrected to section boundary. No native
subagent tool; serial fallback, no independent model review. No full
workspace/release test, no full 57-arm rerun, no new tableau proof.
Corpus descriptors fixed; native generator/reference implementation before
V1/V2, no new holdout outcomes. Graph, 30 new rows and caps are design choices.
Next H1 only.

Actual tests: native IMEX 5/5, MathHarness 20/20, H0 5/5; 36 source identities. Historical dense table 8/20 above target. Existing native compiler warning reset_verified_prefix unused, no solver change.
