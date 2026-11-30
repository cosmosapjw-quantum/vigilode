# V03-N01 callback/work semantic mapping

## Identity, execution boundary and evidence status

Base: `6e4d94d1d5d004fb4707bcf715997e7305cf3a3b` on the canonical v0.3 planning branch. Runtime sources were read from the parent-captured `n01_work/source/` snapshots and from that same remote checkout. `SOURCE_SNAPSHOT.json` and the parent-owned `SOURCE_CLOSURE.json` bind current source identity. Additional historical tests are preserved in `callback_sources/MANIFEST.json`: `frontier_fatal_session_contracts.rs` (SHA256 `d8ca9c09589ba6862f74e2cb4d979f5c14cabffd96d871458be5f53471a15ec1`) and `production_rhs_contracts.rs` (SHA256 `0cb0f0807278a52c4b7cde895d18f4b860f623c0f07bbbdf033a704d95e503fa`). Both were byte-compared with RC2 by an actual read-only Git command and matched.

This is the R2/R9 and C2/C7 **source-inspection contribution**, not the final independent review. No Rust tests, benchmarks, solver mutations, commits or remote writes were performed by this investigator. Existing tests are evidence of specified behavior; their previous qualification is historical evidence, not a fresh test run in this node. The parent owns new focused tests and the final runtime status.

`skill_context_used`: PhysMath Research Loop 1.3.0, parent-supplied selected-stage definitions; `n01_work/POLICY_INTEGRATION.md`; N01 contract; `COMMON_CONTRACTS.md`. Scope: existing evidence reuse, actual call-chain mapping, semantic obligations and six bounded characterization modes. No recursive delegation/review.

## 1. Call-chain and permission boundary

`release_endpoint.rs:59–127` validates forward span and explicit derivative permission before routing. Forbidden derivatives or Nonstiff select Dopri5; Stiff with forbidden derivatives is refused. Finite-difference permission is explicit and limited to n≤8 and the dense resource cap. A nonautonomous implicit route needs supplied partial_t unless finite differences are authorized. MatrixFree routes to the explicit opt-in `VigilODE::solve_matrix_free(... ColumnTested)`; direct dense/band routes call `Rodas5p::solve`; only the admitted replay-safe larger unknown-regime case reaches `SwitchingSolver`.

The live switching facade is `crates/vigilode/src/switching.rs` (lib.rs:224,261). It is **not** `crates/vigilode-coupled/src/switching.rs`, although both belong to the repository. The coupled source's byte identity must not certify live facade switching. The actual facade file was additionally captured and its direct routing/status/accounting sections inspected, at parent-approved source slot 28 of the bounded ≤30 closure. Full captured source SHA256 is `5296d6272e9fd018eaa834d2e6656041e837063286e8cdfb3e62a0ef88f42f7d`; Git blob `1db70211ccac93087e281fd869b0f6aeffdcb592`; bytes match RC2. This is a scoped call-boundary inspection, not a new full switcher audit.

`Rodas5p` is reexported from `solve.rs` (lib.rs:260). `solve.rs:503–560` performs validation, constructs one per-solve `Arc<Guard>`, and calls `build`. `build:1501–1510` wraps RHS and supplied time derivative with `Guard::vector_call`; `1520–1543` wraps dense Jacobians with `call_charged`; `1569–1574` wraps JVP; `1614–1625` wraps band Jacobians. These are the actual facade-to-native callback boundaries.

Source-envelope correction is necessary: initial 19 files did not include `solve.rs`, `solution.rs`, `fd.rs` or native `problem.rs`, even though the first two are direct imports/reexports and the latter two implement the invoked operations. The parent authorized a finite direct-callee closure of at most 30 runtime files. This corrects the source inventory within N01; it adds no node or algorithm scope.

## 2. Three distinct meanings of work

### 2.1 Native attempted operation counters

`OdeProblem::eval_rhs_into` and `eval_rhs` validate shapes, then increment `rhs_calls` and `rhs_evaluations` before invoking the callback (`problem.rs:643–675`). Callback Err and output nonfiniteness therefore remain charged. These count attempted native callback operations. A later facade guard refusal can still prevent entry into actual user code.

`eval_partial_t`, `eval_partial_t_into` increment `ft_calls` before the autonomous zero return (`738–792`). Thus `ft_calls` is the number of partial_t evaluations requested by the numerical method, **not universally the number of user time-derivative callback entries**. Supplied nonautonomous callbacks are entries; autonomous zero evaluations enter no user callback. With no supplied partial_t, central differencing adds two actual RHS requests at t±sqrt(eps) max(1,|t|), unless an earlier failure prevents the second (`800–847`).

`dense_jacobian_into`/`dense_jacobian` count attempted `jacobian_builds` before callback evaluation (`880–914`). A dense Jacobian assembled from a JVP additionally counts each attempted column in both `jvp_calls` and `jvp_vectors`, before calling it (`916–938`). `linearize` marks explicit matrix products as `jacobian_matvecs` and true callback products as JVP work (`941–967`). No conversion should relabel a matrix product as a user JVP.

For batch/stage-row RHS, `problem.rs:695–719` counts the scheduled batch and all scheduled scalar evaluations before execution. Those scheduled vector counts must not be presented as measured completed callback entries if early failure or parallel scheduling changes actual entries.

### 2.2 Facade callback errors and extras

`CallbackWork` (`solution.rs:251–267`) contains only aggregate recoverable errors, fatal errors and defensive short circuits, including the RHS subset. It is not an exhaustive per-kind success/entry/exit record.

Finite-difference Jacobian callbacks are counted in `Guard::fd_rhs` before invoking the facade RHS guard (`fd.rs:229–234`). `FiniteDifferenceWork` tracks attempted builds and these RHS requests, including failures (`solution.rs:240–248`).

Compressed sparse-band JVP entries are recorded **inside** the guarded user closure (`solve.rs:1645–1653`), so interrupted coloring is charged by actual entered color calls. The public merge is:

```
Stats.counters = driver_counters
Stats.counters.rhs_calls       += finite_difference.rhs_calls
Stats.counters.rhs_evaluations += finite_difference.rhs_calls
Stats.counters.jvp_vectors     += compressed_jvp_entries
```

Source: `solve.rs:1194–1201`. The compressed addition does not add to `jvp_calls`. Therefore `jvp_calls`, `jvp_vectors`, explicit Jacobian products and user entries are intentionally different observables; `number_of_colors × attempted_builds` is invalid when a build is interrupted.

The documentation formula `rhs_calls − short_circuited_rhs_calls` (`solution.rs:264–265`) accounts for fatal-latch refusals. A future general per-entry witness must also distinguish library/guard pre-entry invalid-state rejection (`fd.rs:113–123`), rather than inferring universally exact user entries from aggregate counts.

### 2.3 Private bounded-trial callback units

`Guard::charge` uses unit cost 1 for RHS/JVP/time derivative and n for dense/band Jacobian calls (`fd.rs:65–97`; `solve.rs:1525,1539,1619`). It is a private bounded-trial cost convention.

`Guard::call_charged` charges on Ok and Recoverable, but the explicit Fatal branch latches/returns without calling `charge` (`fd.rs:170–195`). Public native counters have already counted the attempted operation. Short-circuited calls likewise do not enter the private charge path. Consequently the private ceiling metric must not be labeled a complete receipt of all attempted callback work or be substituted for public work counters. Because a fatal is terminal, this distinction does not by itself show a continuation-budget defect; the smallest N01 correction is to name the metrics separately.

## 3. Error classification and output contracts

| Boundary event | Actual behavior | Source |
|---|---|---|
| `CallbackError::Recoverable` | Increment recoverable count, charge private units, return `CoreError::NonFinite`; adaptive driver may shrink/retry | fd.rs:172–179 |
| `CallbackError::Fatal` | Store first callback/time/message, latch poisoned, return terminal `CoreError::FatalCallback` | fd.rs:181–195 |
| Callback after poisoned latch | No user entry; increment defensive short-circuit counters; terminal signal | fd.rs:160–168 |
| Vector callback receives nonfinite t/y | Refuse before user entry; numerical NonFinite, unless terminal latch already applies | fd.rs:113–123 |
| Vector callback returns Ok but incomplete/nonfinite output | NaN-poisoned output exposes invalid write; synthesize Fatal callback | fd.rs:125–135 |
| Dense/band Jacobian sparse writes | Supported, with zero-filled/documented buffers; not subjected to vector poison policy | solve.rs:1523–1542,1614–1621; fd.rs:103–104 |
| Dense/band Jacobian returns Ok with nonfinite matrix | Post-call `finite` check returns CoreError::NonFinite; this is distinct from malformed vector Fatal | solve.rs:1528,1542,1620 |

The distinction between malformed vector output and nonfinite matrix output is observed behavior. A semantic adapter must preserve it unless an explicitly scoped future behavior change is made.

## 4. Rejection, history and partial prefix

The fast native driver increments attempts before entering the attempt (`rodas5p_fast.rs:3041–3054`). A failed stage or local-error rejection keeps physical `(t,y)` unchanged, retains all accumulated work, and records one rejected attempt (`3079–3125`). A fatal attempt is also rejected, then exits immediately before any adaptive retry (`3082–3084,3127–3129`). Stop precedence is success, fatal, client stop, attempt budget, minimum step (`3184–3195`).

Cache/reuse is not globally rolled back: `fresh_state = work.lu_chosen`; a failed attempt invalidates it unless failure was only in a sink after a successful attempt (`3076–3093`). Local-error retries may reuse valid Jacobian/f0/ft at unchanged `(t,y)`. Claiming that every rejection restores every implementation field would be false. The retained physical prefix and declared reusable state are the right contract.

`adaptive.rs:649–705` records rejection state using represented `trial_h`. `PredictiveCapped2.rejection_pending` is set on rejection and survives an accepted output-clipped sliver; informative acceptance updates history. An FRG observer must not overwrite this history with a fresh synthetic controller state.

The protected matrix-free path separately snapshots and restores Krylov reuse state on retryable failures and rejected endpoints (`integrate.rs:917–941,1031–1033`), while counters are not restored. These route-specific policies cannot be inferred from stage-coordinate equivalence.

At the public facade, `solve.rs:1203–1217` gives first fatal callback priority, then work ceiling, then native success/stop classification. `1220–1258` retains StopRecord and appends the last accepted partial state when needed. Partial failures are normally `Ok(Solution { status: Failed, ... })`; pre-integration refusal or an unrecoverable driver Err lacking partial data remains `Err`. Event postprocessing is skipped after a fatal or ceiling hit (`1321–1324`).

Source-bound MOL keeps route-specific native outputs. `release_mol.rs:241–257` returns integration, optional DriverPartial and actual Krylov stats without restarting the trajectory. MatrixFree retains its native result (`114–116`). An arbitrary setup/driver Err can still have no receipt and should remain explicitly unavailable; the word “all” in an adapter may only refer to the work actually returned by that route.

The live `vigilode/src/switching.rs` explicitly distinguishes internally accepted work from committed physical state: segment records include discarded probes (`522–587`), global accepted counts include uncommitted probe steps (`592–616`), and `commit` alone advances public `(t,y)` (`2841–2864`). `charge` sums all returned segment work (`2866–2874`). Fatal active/probe paths stop without another driver (`2190–2195,2230–2235`); a fatal implicit entry pilot retains the accepted explicit state (`2497–2502`). A driver Err lacking its record sets `accounting_complete=false` and stops (`2505–2510,2633–2640`). Initial prescreen calls are added separately (`810–824`), so a generic assertion that every total equals only the sum of segment fields needs a zero-prescreen premise. The record list is in **disposition order**, not necessarily execution order: implicit replay may precede the explicit candidate it evaluated (`613–615`). A future event stream must not infer execution chronology from this list index. The integer/float routing work score is a deterministic proxy, not measured wall time or a global-accuracy equivalence (`559–560,745–758`).

## 5. Exactly six callback characterization modes

These are the bounded C7 menu. Reuse unchanged prior evidence unless the parent changes an accounting boundary or needs a targeted characterization of the new verification code. These modes do not authorize a fresh full historical campaign.

| ID | Concrete scenario | Required observation | Reusable existing test |
|---|---|---|---|
| CB01 | One RHS callback returns Recoverable on a selected call, then resumes a finite scalar affine problem | Recoverable count increments; rejection retains physical prefix; all entered RHS requests remain counted; later acceptance possible | `frontier_fatal_session_contracts::terminal_callbacks_stop_once_and_preserve_prefix_on_supported_routes` includes recover→fatal sequence; pure recover continuation can be a tiny new characterization |
| CB02 | RHS returns Fatal after at least one accepted step | One fatal entry, no further callback entry, `Callback::Rhs`, fatal stop and last accepted prefix; terminal attempt remains charged/rejected | same frontier test; `release_endpoint_contracts::persistent_fatal_and_malformed_preserve_prefix_and_charge_every_callback` |
| CB03 | Dense or band Jacobian returns Fatal on its selected first/late build | Typed `Callback::Jacobian`; attempted build visible; accepted prefix retained; no RHS fallback or method restart after fatal | same frontier test, dense/band routes |
| CB04 | n=9 tridiagonal sparse JVP coloring: recoverable at color-call 2, fatal at total call 5 | Actual JVP entries/vector count =5, recoverable=1, fatal=1, no sixth entry; do not replace by color count×build count | `release_sparse_jvp_failure::recoverable_color_then_fatal_is_charged`; sibling tests cover each interrupted color and malformed color |
| CB05 | Supplied nonautonomous partial_t callback returns Fatal; retain a separate autonomous-zero control | Typed `Callback::TimeDerivative`; nonautonomous ft entry counted; autonomous `ft_calls` may be nonzero with zero user entries | frontier fatal test; `release_time_aware::declared_time_derivative_and_exact_nonautonomous_solution`; `production_rhs_contracts::incomplete_time_derivative_is_terminal` |
| CB06 | n=2 vector RHS returns Ok but leaves one component unwritten on a reused buffer | Malformed vector becomes Fatal; no stale finite buffer hides failure; sparse dense-Jacobian zero-buffer writes remain valid | `production_rhs_contracts::incomplete_rhs_stops_once_on_dense_and_finite_difference_routes` and `sparse_jacobian_writes_remain_supported` |

No fresh runtime PASS is asserted here. The RC2 historical `TEST_INVENTORY.txt` lists `frontier_fatal_session_contracts`, `release_endpoint_contracts`, `release_sparse_jvp_failure`, `release_time_aware` and `production_rhs_contracts`; `QUALIFICATION_RESULTS.json` reports the old vigilode binary totals. These sources and records can be cited with their original source/environment scope. Parent-owned new test logs determine the current N01 runtime result.

## 6. Minimum N02 consumer contract

The callback/work port can be **source-inspected** now. It must preserve:

1. Native counter namespace and route identity, including whether a count denotes a scheduled operation, attempted wrapper call, actual entered callback, vector operation or private work-ceiling unit.
2. Attempt identity, accepted/rejected/terminal outcome, partial-prefix identity, and counter deltas whenever the producing API actually exposes them. Aggregate Stats alone cannot reconstruct a full per-attempt/per-kind success/retry/fatal partition.
3. Typed callback status and first terminal cause, with an explicit missing/unavailable field when no route receipt exists. Do not synthesize missing successful-entry counts or per-rejection costs from stages×colors.
4. User derivative/replay authority and the actual callable/provider selected. A supplied provider alone grants no new permission.
5. Native controller/reuse state as observer inputs, with changes prohibited in observational mode. Coordinate equality of stages does not certify bitwise driver equivalence or equal callback ordering.

These restrictions are narrow source-derived corrections, not blockers to the representation bridge. No production adapter is necessary merely to name them. N02 can first consume the accurately typed native K-stage/fast-stage evidence and expose unavailable richer receipts until instrumentation is implemented within that node's declared boundary.
