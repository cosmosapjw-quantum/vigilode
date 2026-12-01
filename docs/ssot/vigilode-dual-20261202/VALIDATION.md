# Shared work-precision and evidence contract

1. B0 authenticates actual native source, physical/reference input and output
   schedule; pin exact comparator functions/config, derivative permissions,
   linear tolerance, physical weights and reference method. Existing historical
   data are regression/training, never a new untouched holdout. B0 runs small
   actual baseline pilots (not all later experiments) and binds CORPUS.json.
2. Use error E=max_{t_i,k}|u_k(t_i)-u_ref,k(t_i)|/(a_k+|u_ref,k(t_i)|) or the
   locked historical metric where provided; dimensionless new cases a_k=.001.
   Distinguish temporal semidiscrete reference from continuum truncation and
   goal error. Exact analytic solution preferred; nonlinear reference two
   independently implemented methods or one tightened ladder + independent
   physical check. Record reference disagreement delta as empirical proxy
   unless certified. Compare independent operator by backward-scaled action;
   cancellation-sensitive small output denominators cannot alone refuse a
   correct model. Check actual required output points and typed failures.
3. For a target eps and two arms with achieved errors E_A,E_B and proxies
   d_A,d_B, require upper bounds <=eps and max(d)<=eps/100. Positive lower
   bounds, max(E+d)/min(E-d)<=1.25 for matched-error performance. Use robust
   match: choose largest min lower then smallest ratio, then fixed lexical
   tolerance tuple. This is a comparison convention, not a theorem. Report
   best-under-ceiling work-precision separately (overaccuracy is not a strict
   matched speedup). If below-floor or unmatched, record no ratio; don't
   relax the gate after seeing results. For policy vs fixed arm comparison,
   choose each arm's calibrated rtol independent of timing. A policy that
   requires precomputed matched rtol is a conditional work-precision test,
   not a turnkey automatic tolerance selector.
4. Timing includes setup/compile excluded consistently, startup policy,
   feature/probe, solver, rejected/speculative/fallback, output and teardown.
   Use same host/compiler/profile/threads/pinning/requested outputs; CPU time
   secondary and wall primary for original G0. Use warm and cold regimes
   separately. Recompute actual paired ratios log(t_baseline/t_candidate).
   Case median then cohort median/geomean, worst, coverage; use seeded
   hierarchical paired bootstrap only when repeats/families justify it;
   report small-sample uncertainty, no invented CI. Record allocation count,
   peak memory if measured, JVP/RHS calls and vectors, factorizations,
   PC applies, Arnoldi columns, nonlinear work, accepted/rejected, fallback.
   Depth = longest dependency path of actual executed batches; distinguish
   concurrency throughput from critical depth and account failed branches.
5. Freeze training and new qualification population at B0; A4/G4 may only
   execute locked candidates and comparators, no tuning on outcomes. When an
   arm is unsupported/fails, preserve denominator, reason and work. No speedup
   for failed baseline or candidate; capability comparison separately.
   Existing RC2 declared pattern->banded is proper comparison for sparse route;
   protected sequential MF is proper G0 baseline. Compare stronger current
   P2/PC-reuse/S04 too, external maintained solvers optional if fair and
   available. Never rank internal BDF/Radau reference implementations as
   state-of-the-art external baselines.
6. Scientific claims separate from execution and publication: derived,
   literature-supported, numerical, implementation-verified, inconclusive,
   false, blocked. A passing scalar screen, compiler, schema or hash cannot
   certify nonlinear order or performance. User-specified original G0 metrics
   reported distinctly, even if partly met. Scope-specific improvement can
   be preserved without qualifying G0. Nonzero allocations never reject
   an otherwise valid method. Release recommendation and actual approval
   separated; no release action in this graph.
