# Native completed dense-row cache status — 2026-12-06

This follow-up supersedes the earlier proposal-only implementation status in CACHE_CONSUMER_DERIVATION.md without rewriting that historical R2–R6 record.

## Implemented and observed

The parent first built and preserved the unchanged baseline probe binary (SHA-256 aab63fe4a0cbf655c28f5bfa21351c0a09acc35b54d4e39e21ecc45bef173288). After the parent's application signal, the private C2/C3 completed-row cache was applied only to crates/vigilode/src/evo_wave06.rs. The frozen candidate source SHA-256 is 1f9b0e0b3bd552791f6ab7acb257df7c579421d85b48105dceac839e860ba243. The original k/u row arithmetic function bodies remain byte-identical; the source-specific matrices and summation order are unchanged. evo_wave05.rs, containing captured s4_half and quintic basis construction, is byte-identical to the baseline (SHA-256 30fb4119835ccc8c74c211cbcf154e6ab8c13a911f378949c6a2da57f0656f9f). The three probe example sources and existing allocator instrumentation remained at their frozen digests.

C2 materializes rows only after final stage correction and successful endpoint acceptance when an interior query exists. C3 materializes them after final fallback/suffix replay and before its mandatory midpoint probe. All public configs, results and solver routes are unchanged. A constructor-allocated Vec<[f64; 3]> adds 24n data bytes per workspace; endpoint-only C2 keeps zero row builds and zero lazy lift solves, but the extra setup allocation is explicitly charged.

The parent, as sole Cargo owner, executed CACHE_NATIVE_REGRESSIONS_01 using the measurement profile and --test-threads=1. Direct inspection of its stdout and receipt confirms exit 0, no source changes during execution, and four passing tests: C2 m=0/1/16 and repeated workspace use; C3 real suffix-replay body followed by cached/reference dense parity; actual adaptive rejections/retries; and midpoint fatal-callback output rollback plus next-call cache rebuild. Every output-array comparison asserts equal lengths before iterating over paired sample rows. The command took 113.15965939697344 seconds including compilation; the Rust test runner reported 0.00 seconds for the four tests. Receipt source-manifest SHA-256: ae6ad94032961c6e0d4c8b9065d59a3f291618bfd8b75ef22f3fdd1ffcffea5b.

The suffix replay test uses a private cfg(test) one-shot trigger to enter the existing causal replay implementation even when the easy case's numerical diagnostic would already accept it. Production force_replay is constant false. This validates cache placement after that real mutation path; it does not claim that the chosen model naturally exceeds the fallback threshold. The fatal callback is injected at the midpoint after cache construction, so it checks preservation of outputs and subsequent rebuilding rather than fabricating a successful output-validation step.

## Admission repair and remaining performance status

One independent review identified empty-grid acceptance in the initial paired analyzer. That implementation is preserved, and ADMISSION_REPAIR.md records the repaired exact-grid/hash-bound interface and the three isolated negative controls. The synthetic positive and negative controls are checker regressions only; they contain no measured solver performance.

The real full-campaign claims remain pending until the parent's preserved five AB/BA blocks are supplied to the repaired analyzer. Its mandatory plan/campaign inputs bind ten timing arms with 144 records each, two warmups and two allocation arms with 48 records each, individual completion, sample shapes, all raw file digests, binary digests, build-receipt digests and source-manifest digests. Model construction is recorded separately, and teardown/JSON/reference work is outside the solver phase clock. These are shared-host diagnostics, not whole-application or G0 qualification.

No solver threshold, G0 target, physical equation, production default or release authority was changed. The implementation and the four native branch regressions are verified; general speed superiority, solver-order improvement and a generic continuous nonlinear certificate are not conclusions of this task.
