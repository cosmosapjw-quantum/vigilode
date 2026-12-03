# MathHarness-VigilODE 0.3.0+rdi

A runnable, project-specific extension for the fixed VIGILODE-DUAL-v1.0, VIGILODE-IMEX-FRG-v1 and VIGILODE-RDI-v1.0 research programs. This is not a new upstream
MathHarness General release and does not claim to replace its exact
proof/certificate authority.

## Changelog

### 0.3.0+rdi — H1 stage mutation replay

Run from the repository root with the existing H1 example built:

    export PYTHONPATH="$PWD/tools/mathharness_vigilode" PYTHONDONTWRITEBYTECODE=1
    python3 -m mathharness_vigilode rdi-audit --native-binary "$CARGO_TARGET_DIR/measurement/examples/rdi_h1"

The optional binary argument enables a separate run of the native directed
interval verifier with the ordered recipe IDs. A run without it records a null
native result. The H0 manifest identifies the baseline, asset map, references,
analysis and dense-history inputs. At fixed step 1/8 the two-round campaign
mutates the canonical six-stage ARK coefficients on the H0 matrix pair.
One pair of opposite explicit and implicit row shifts tests color sensitivity.
Transfers in embedded weights and interior dense weights separately test
output ownership. The second round composes blind spots observed on the
equal-scalar main-output projection. Recipe ordering, exact-identity masks,
inherited order screens and native results are preserved separately. H1
records have zero performance-reward updates.

The rational screen now encloses cubic extrema by isolating stationary
points. The old sample-and-float-root approach underestimated the supremum
of t−t³. The legacy key r_inf_max_abs_exact now bounds the constant-term
cubic. Interpreting it as a finite stiff-limit bound for every θ requires
all three leading coefficients to vanish exactly. The new boolean
finite_stiff_limit_all_theta_exact reports that condition. Tolerance-based
admission and true asymptotic limits are recorded independently. The legacy
passes_order4_l_stable flag and r_inf_main/r_inf_embedded keys use a tolerance
screen. For each main/embedded endpoint the new stiff_endpoint_limits_exact
entry reports the exact leading coefficient of z, its zero test and the exact
constant term. Its finite_limit is null for any nonzero leading coefficient. Native interval reports can
fail on unbounded stiff limits because the native interval type requires
finite endpoints. When this occurs the batch preserves the native error
and an independent exact stiff-leading-term calculation for that recipe.

### 0.2.0 — `VIGILODE-IMEX-FRG-v1` extension
- Added `screen --mode imex-ark` using Python standard-library
  `fractions.Fraction` exact rational arithmetic (zero third-party
  dependencies):
  - Row-sum checks `A_I e - c` and `A_E e - c`
  - All 14 two-colored partitioned trees through order 4 (`p1`, `p2`,
    `p3_bush`, `p3_AI`, `p3_AE`, `p4_c3`, `p4_cAIc`, `p4_cAEc`, `p4_AIc2`,
    `p4_AEc2`, `p4_AIAIc`, `p4_AIAEc`, `p4_AEAIc`, `p4_AEAEc`, covering
    noncommuting `[J_N, L] != 0`)
  - Embedded order-3 trees (`hat_p1..hat_p3_AE`)
  - Implicit stage-order-2 vector `tau_I^(2) = A_I c - c^2 / 2` and FRG
    Eq. (114) stiff error contamination
    `lim_{z->-inf} z (b - b_hat)^T (I - z A_I)^(-1) tau_I^(2)`
  - Exact `R_I(-inf)` and `R_hat_I(-inf)` limits
  - 3rd-order dense-output conditions (`d1 + d2 + d3 - b`,
    `D_k^T [e, c, c^2, A_I c, A_E c]`), `w_inf^T D_k` blowup check, and
    stiffly-bounded `R_I(theta, -inf)` polynomial screening
- Added `fixtures/ark4_3_6l2sa_imex.json` matching `ARK4_3_6L2SA_TABLEAU`
  and `VIGILODE-IMEX-FRG-v1` grammars (`ROS-IMEX`, `FrgCurrentW`,
  `FrgImexPencilTx`) in `MUTATION_GRAMMARS.json`.
- Focused test suite: `tests/test_imex_frg.py`.

## Why this version

The audit found scope-wide Beta penalties, allocation-heavy opportunity
weights and UCT calls that never changed native candidate selection. This
extension retains actual observations by implementation, scope, case,
target, reference, comparator, output, host, compiler profile and threads.
Its exact rational screen checks the autonomous scalar raw-U series for
exact J or an independent scalar W. It calculates actual coefficient-DAG
levels. It does not certify nonlinear colored-tree order, nonautonomous
order, A/L stability or actual numerical implementation. The proof kernel
remains a separate upstream authority. Mutate actual stage coefficients,
graph edges, gamma, output weights, Krylov recurrence/storage parameters,
projection dimensions or feature/abstention policy. Native legality and
order/stability obligations are supplied by the named research node.

## Run directly (Python 3.10+, standard library)

From repository root:
    export PYTHONPATH="$PWD/tools/mathharness_vigilode"
    export PYTHONDONTWRITEBYTECODE=1
    python3 -m mathharness_vigilode --version
    python3 -m unittest discover -s tools/mathharness_vigilode/tests -v
    python3 -m mathharness_vigilode screen fixtures/rodas5p_coefficients_snapshot.json --mode exact-J
    python3 -m mathharness_vigilode screen tools/mathharness_vigilode/fixtures/ark4_3_6l2sa_imex.json --mode imex-ark
    python3 -m mathharness_vigilode mutate-tableau fixtures/rodas5p_coefficients_snapshot.json --limit 12 --mode W

Use exact rational strings/integers for mathematical candidate coefficients.
The snapshot decimal strings are rounded published coefficients represented
as exact decimals; nonzero exact defects do not invalidate a correctly
rounded known method. A zero scalar defect does not prove general order.
The optional independent upstream scalar arithmetic path:
    python3 -m mathharness_vigilode screen fixtures/rodas5p_coefficients_snapshot.json --mode exact-J --archive /home/cosmosapjw/Dropbox/mathharness-general-3.1.0.zip --source /home/cosmosapjw/vigilode-preserved/20261125-final-preflight/harness/mathharness-general-3.1.0

The archive and 154 manifest source files are authenticated before actual
import. General 3.1.0 source belongs to its original local distribution;
this repository publishes only the new project extension, not a copy of
the upstream archive. The prior audit's 3.2.2 proofs are historical, not
claimed to have been rerun here. On another host pass the user's actual
archive and extracted source, not an assumed path. Prefer a fresh extracted
source without preexisting bytecode for a new independent proof run.

## Actual execution interface

- mutate SPEC.json --limit N: SPEC contains seed (family and parameters),
  axes keyed by existing parameter names, optional random_seed. Generates
  distinct changed internal recipes. MUTATION_GRAMMARS.json provides
  project-specific seeds for A1/A2/G1/G2/G3; they are not actual new native
  implementations. Choose at most the node's budget. Do not implement
  illegal combinations just because generated.
- screen and mutate-tableau: necessary exact scalar order / graph checks.
  Full mathematical order/stability and native implementation still needed.
- match CURVES.json: candidate/baseline rows each {id,status,error,proxy},
  target. Matching uses exact represented arithmetic, not timing.
- evaluate RECORD.json: returns matched/censored/failure/refused/unmatched
  classification and actual paired time vector summaries. No data are
  written. This classifies submitted evidence; it cannot certify that a
  human's status or code identity is true.
- record RECORD.json --ledger PATH --root REPO: verifies referenced evidence
  bytes, appends distinct observation and evaluation under local lock.
  One worker owns each ledger. Use an exact actual result source locator
  in the record context/case and evidence file. No fake trials.
- choose SPEC.json --ledger PATH --budget N: SPEC contains candidates,
  contexts (exact training comparison contexts), optional exploration.
  Each candidate includes recipe, recipe_id (canonical SHA-256), implementation
  (exact revision/config identity or null for unbuilt), baseline_implementation,
  legality (eligible/exploratory/refuted/unsupported) and prior {log_gain,
  uncertainty,basis}. Priors are hypotheses; real contextual training medians
  replace/shrink them with coverage. This is a heuristic, not Bayesian
  posterior. Only matching source/recipe/context/comparator training evidence
  changes selection. New implementation identity prevents stale reward reuse.
  Selection does not execute a candidate; the worker must use selected recipes
  as actual C5 trial inputs and return real evidence. When all are mandatory
  or budget includes every candidate, actual_budgeted_choice=false.
- pareto CONTEXT.json --ledger PATH: observed matched ranges and available work
  dimensions, conservative descriptive nondominance, no statistical claim.
- opportunity PHASE_SECONDS.json: time-only fractions and Amdahl ideal fixed
  remainder diagnostic; no allocation weight. None means eliminating all
  recorded time has undefined ratio, not infinite observed speedup.

See RECORD_SCHEMA.json for the complete input and example. A common context is
repeated in both arms and must be supported by real runner records. The
extension checks record equality but not the truth of untrusted manual
metadata. Do not attach evidence from different actual experiments. Native
work vector keys may be additional finite nonnegative counters or null if
unknown. Peak/alloc missing are not treated as zero. A failed/unsupported,
resource-censored, invalid or unmatched trial does not receive performance
reward; it remains recorded. Only train split matched observations affect
choice. Historical evidence and holdout do not become new learning updates.

## Coevolution protocol

Each node can update its track's versioned extension only for a concrete
observed defect or a useful new actual numerical algorithm. New recipe IDs
bind changed equations/coefficients. New implementation IDs bind exact
source/binary/compiled settings. Store each node's actual ledger and selection
receipt, if any, under research/vigilode_dual/nodes/ID/. Derive selection state
from observations, not 20 empty stage events. Keep a short version change
note with evidence ID, before/after API/algorithm and focused test; bump
package version when code/decision semantics change. Retain older Git bytes.
Do not overwrite proof kernels, historical posterior, frozen held-out
populations or observation split. Never use a held-out outcome to retune.
Merge compatible extension changes only at Z1 or an explicitly authorized
track checkpoint. No auto-addition of DAG nodes.

## Verification status at plan creation

Unit tests are synthetic behavior contracts, not performance data. The actual
historical S04 replay imports 32 matched comparisons (two correction recipes
x two baseline arms x eight cases) without new native solves or learning.
UPSTREAM_EXACT_CHECK.json independently compares exact polynomial coefficients
and graph depth using authenticated General 3.1.0. No new research node has
been executed. No evidence yet of performance superiority of this selection
heuristic. Use actual R/C work to evaluate it; do not manufacture UCT calls.
