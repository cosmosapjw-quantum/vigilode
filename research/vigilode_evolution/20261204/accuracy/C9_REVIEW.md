# C9 independent review and bounded finding repair

Reviewer: parent /root. Scope: one independent code review, not a recursive review loop. The reviewer inspected actual changes to the native auxiliary solve, DenseSink/client dispatch, PreparedSparse ownership and facade metadata surfaces. It found no blocking sign/scaling/accounting/ownership defect, requested focused formatting, caller enumeration, historical Off parity, and a precise disposition of the separate private separable route.

## Algebra and accounting

With e=p-y and d=p'_t-f(p), e'=Je+d+O(e²). W=A/(hγ), Wq=(h/2)d implies E=q/(hγ); the current factor can be reused. Driver owns linear_solves, client owns direct/iterative work. The native dense/banded route retains direct solve charging. Endpoint estimate and interior indicator are distinct; max controls both acceptance and next h. Off forwarding remains explicit.

Independent R6/Wolfram exact identities are recorded in the integrated unit's SYMBOLIC_CHECK.json. These checks establish finite algebra identities, not a uniform dense error theorem.

## Caller enumeration

The source callsites were enumerated before finalization. solve_stage_client_internal with allow_dense=true is reached only by the PreparedSparse recovering helper. Existing public generic StageClient and verified-current sparse clients pass false. Thus an arbitrary old StageClient has not silently acquired a ninth solve.

The private solve_separable_allow_dense entry instead calls the legacy explicitly-Off low-level dense function. routing_a3 reaches it when FrgImexPencilTx selects SeparableVerifiedPaired. For the exact-declared route with contrast=1, q_scale=0 and supplied separable stages, the controller previously retained the requested non-Off Options while executing Off. The main native_dense_client route already has its own non-Off preflight refusal and is not classified as the same defect.

Parent authorized a narrow C9 repair: refuse non-Off only at solve_separable_allow_dense before its native callbacks. No new separable WFiltered algorithm, accounting model, or broad FrgImexPencilTx refusal was added. The new Unsupported::SeparableDenseInteriorControl carries that fact.

## Executed witness and failure classification

The first proposed routing fixture used periodic_box::<1>. The existing API supports two or three spatial axes, so C9_RED and the new case in GREEN_003 failed during fixture setup. These are not semantic RED witnesses.

The corrected fixture uses periodic_box::<2>([4,4], [1,1], [0.03,0.03]), exact reaction shift -0.5, constant y0, declared contrast1/q0 and public FrgImexPencilTx. In C9_RED_002 only the new five-line guard was temporarily removed from our own solve.rs. The corrected public test then failed because WFilteredEnforce returned a successful Off solve. A try/finally restored the exact source before the green build.

C9_GREEN_001 runs all13 prepared sparse/separable tests after restoration, exit0. Both WFiltered and Enforce get exactly the new typed refusal and zero RHS/JVP callbacks in this exact-declared witness. Off selects SeparableVerifiedPaired, succeeds and samples exp(-t/2). The zero-callback finding does not cover earlier route-selection probes under arbitrary descriptors.

Final solve.rs SHA256:
848d13a8c120f8e8c8a39cfdc6f75989d4f41c44fe4bf147abe08a19668ca3c3

Final prepared_sparse_interior_contracts.rs SHA256:
47f949fee2e3077066ee005889d501dace9b736edb1bb179d334774924d43f73

## Numerical preservation and limits

off_parity_final rebuilt the profiling example after the guard was restored. An old native binary and the final new binary each ran H01 / rodas-prepared-full / rtol1e-8 /12 samples /plain/fresh. Every returned trajectory float, requested/actual time float and selected additional numeric field matched by f64 bits:410 floats. Work/route and other scalar comparisons also matched:137 values. Source input hashes were unchanged. Timers and toolchain/process metadata were excluded explicitly; old Rust1.99.0 versus new1.94.1 forbids interpreting these diagnostic runtimes as a speed comparison.

Focused rustfmt had already been applied and checked on the relevant solve.rs change. The final added guard conforms to that formatting. No optional broad formatting/refactor followed.

PreparedSparseCache restores its symbolic client on ordinary Result success/error returns. Semantic identity of the caller's declared sparsity pattern remains an explicit inherited assumption. Panic or process termination is outside this recovery contract. The old public by-value solve_prepared_sparse signature still consumes its input on Err; only the internal recovering path provides the cache guarantee.

No additional review cycle or speculative test expansion is required by these findings. Accuracy builds and native jobs stopped after final parity, and the cost lane was notified before its timed campaign.
