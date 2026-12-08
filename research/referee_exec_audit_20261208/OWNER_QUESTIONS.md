# OWNER_QUESTIONS — audit of 2026-12-08, for the owner

Each question has a proposed answer. Where a default can be taken without harm it is marked
"default applies if unanswered"; the others block the step named. The coding session asks none of
these again and answers none of them itself.

**OQ-1** (AF-5, blocks the second mass gate). G-MF-4, the cost item, cannot resolve today: under
the approved Q5 it is INCONCLUSIVE without an admissible quiet-host timing design, the timing
authority registry holds none, and then the overall verdict cannot be PASS. A second attempt run
under the same Q5 fails or stalls for the same reason. Choices:
(a) keep Q5 and do not spend a fresh corpus until an admissible timing design exists;
(b) first build that design (paired quiet-host study under docs/TIMING_DESIGN_CONTRACT.md), as its
own work item, then run the second gate;
(c) judge cost by counted work (WorkModel V2 instructions) — the measured ratio is 1.007 while the
diagnostic wall speed-up is 3.03, so this metric does not register the route's gain and G-MF-4
would fail on a route that is faster;
(d) take cost out of the gate (correctness and allocation only) and record cost as a diagnostic —
this changes what a PASS means.
*Proposed: (a) now, (b) when you want the promotion question back. Default (a) applies if
unanswered; nothing of the second attempt runs.*

**OQ-2** (AF-5). A second attempt needs new confirmatory instances: the 48 cells of CM1..CM6 have
been generated and read and serve only as diagnostics now. Approve generating a fresh corpus (new
seed, new instance parameters, same families) after OQ-1 is settled and the draft is approved?
*No default: blocks corpus generation.*

**OQ-3** (AF-2). If none of L2Coupled's recorded failures (ALG01: semilin64 slope item, item 2 on
VIG cells; ALG04: items 2, 3, 4) reproduces under the current code and its D6/D7 errors meet the
rules, may the session draft a confirmation pre-registration on a fresh corpus? Registration as a
route variant would still need a new decision of yours (OD-R1 named three variants).
*Proposed: drafting yes; freezing and running no. Default applies if unanswered.*

**OQ-4** (AF-7d). Value of METHOD_CATALOG_VERSION after the bump. Precedent: the value is set by an
owner decision (OD-4 of 2026-12-01 set `uc-2026-12-01`; UC-P3 moved it to `uc-p3-2026-12-01`).
*Proposed: `rl-exec-2026-12-07` (the unit that added the entries). Default applies if unanswered;
edit the prompt before handing it over to choose another.*

**OQ-5** (AF-3). The re-measurements need the machine idle (1-minute load below 0.5, SMT siblings of
the pinned CPUs idle) for several hours in total. The session measures only inside such windows,
skips and records blocks that fail the precondition, and never stops, pauses or re-nices other
jobs. Is there a window you prefer, or jobs that must not be delayed?
*Default applies if unanswered: measure only when the precondition holds; otherwise leave AF-3
open.*

**OQ-6** (process, from AF-5). Adopt as a standing rule: "A BLOCKER or MAJOR finding of an
independent review that bears on an owner approval goes back to the owner before any holdout
corpus is generated or read." Where: AGENTS.md (your edit) or only in the prompts of later units.
*Default applies if unanswered: in the prompts only; AGENTS.md unchanged.*
