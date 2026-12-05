# VIGILODE-REL-PREP-20261205: bounded release-preparation contract

Date: 2026-12-05 Asia/Seoul. Authorized request: review completed local work and execute the research loop to prepare the next version.
Baseline: f02d91fdcac409914fcef4bf66651e83559d8b45, completed finite W1–W6.
Candidate: 0.3.0-exp.2, experimental opt-in source candidate. This unit does not open wave07.
Official version publication/tag and general production qualification are outside this preparation unit.
Existing research commit/push/readback and preservation authorization remains applicable.

## R1 — Question and output
Can the completed W1–W6 research code be prepared as a reproducible experimental source candidate after correcting demonstrated API defects and overstated mathematical/statistical claims?
Output is a tested source candidate, additive mathematical erratum, explicit support/claim map, repaired raw-pair evidence path, exact identities and executable handoff.
Original G0 and all historical failures remain unchanged.

## R2 — Evidence and primary sources
Use the actual W1–W6 reports, native code, ledgers and external archive at the baseline, not the stale root next-node pointer.
Primary mathematical support: Arnold Neumaier, Global, rigorous and realistic bounds for the solution of dissipative differential equations, Part I (1993), Proposition 2.11, equation (31), https://arnold-neumaier.at/ms/ode.pdf.
Use the Cargo Book package/dependency contracts for packaging scope. The workspace has unpublished path dependencies without registry versions, so prepare a whole-workspace source archive, not a crates.io package.
Independent review is partitioned into mathematics, native API behavior and benchmark preservation. This is one complementary review pass, followed by closure of concrete findings.

## R3 — Assumptions
State vector uses a finite-dimensional Euclidean norm for the resolvent/transport lemmas. s=h*gamma>0; Jacobians have inverse-time units.
A large ||L|| does not imply coercivity on slow/null modes. A resolvent norm bound alone does not bound stage Jacobian variation.
Fixed-L chart/residual APIs must reject a backend that declares time dependence before callbacks/output mutation.
Requested times are binary64 values; a representable interior time is not an endpoint. Strict maximum step applies to the represented step t_next-t.
Timing on the shared host is diagnostic_only. Target attainment is distinct from same-error matching. Historical W6 aggregate pairs are not raw observations.

## R4 — Alternatives and decision
A: Promote all W6 claims unchanged — rejected by exact counterexample, API paths and missing paired data.
B: Redesign a universal fifth-order/Jacobian-free solver — outside this bounded release unit and unsupported by evidence.
C: Repair actual API contracts, replace unsupported general claims with proved conditional lemmas, quarantine incomplete historical pair evidence, and prepare an opt-in experimental candidate — selected.

## R5 — Derivation
R_J-R_L = s R_J N R_L for J=L+N, with no commutativity assumption.
If mu_2(A)<=-alpha_A and 1+s*alpha_A>0, Cauchy–Schwarz gives ||(I-sA)x|| >= (1+s*alpha_A)||x||.
Thus ||R_J-R_L|| <= s||N||/[(1+s*alpha_J)(1+s*alpha_L)].
For nonlinear stage errors use T_ij=|a_ij|(chi+s*kappa*m_i)+kappa*|gamma*C_ij|, where ||R||<=kappa, ||R-I||<=chi and ||Jbar_i-J0||<=m_i.
The existing frozen-J allocation is a model-conditional diagnostic, not a general nonlinear error certificate.
Exact paired speed statistic is median(log(t_base_j/t_candidate_j)) followed by exp; ratios of separately aggregated medians do not reproduce the paired observations.

## R6 — Independent discriminating checks
For s=1/10, L=diag(-M,0), N=[[0,1],[0,-1]], exact inversion gives DeltaR_22=-1/11 for all M>1/4 despite dissipative J and noncommutation.
Independent Python Fraction checks M=100,10000,1000000 and a separate Wolfram symbolic evaluation agree.
For f(t,y)=-K*t*y, t0=0, frozen J0=0 while stage sensitivity contains -h^2*gamma*K*c1*a10; finite K can exceed a frozen-J beta. This is a stage-majorant counterexample, not a native accepted-trajectory failure.
For y'=1, exact requested output is the stored tq-t0; this distinguishes endpoint snapping at t0=1e12 without reference-solver uncertainty.

## R7 — Bounded computations
Mathbox exact-rational witnesses: finite listed matrices/coefficient fixture, no sampling, <=30s, one core/thread, <=1GiB address space.
Native RED/GREEN regressions: sample times, represented max-step, backend replacement, fixed-L refusal, cofactor epoch behavior. Compile cap 900s/job, test cap 300s/job, Cargo jobs <=2.
Two fixed IMEX-5 comparisons only: C1/ss-seed at rtol3e-6,target1e-4; C2/rl-seed at rtol1e-6,target1e-6.
Three warmups +15 alternating paired blocks, bootstrap10000 seed20261204, full raw stdout/clock/work/reference identity, run total <=180s. No fresh holdout tuning or broad campaign rerun.

## R8 — Scientific judgment
Original G0 remains unachieved. PR2 slopes remain finite observations, not a uniform order theorem.
C3 generic certified transport and complete exact-solution dense enclosure remain unresolved.
Historical W6 62 performance rows are summary-only and excluded from release learning/promotion; preserve their bytes.
The external 16-job archive is useful preservation evidence, not a same-error universal speed ranking.

## R9 — Equation/API contract
- Exact requested endpoint/interior classification in W4–W6 sampled consumers; actual represented h.
- Reuse the existing integrator clock/max-step policy via a narrow helper. Strict infeasible steps must stop explicitly; rejection cannot repeat an unshortened represented step indefinitely.
- Always let the supplied linear backend prepare/cache its own shifted matrix.
- Enforce documented fixed-L scope before mutation.
- Cofactor calibration must use a representable probe and return a typed failure if calibration is impossible, never panic from inverted clamp bounds; zero span needs no calibration.
- No change to protected RODAS/DOPRI coefficients, production defaults, original G0 or immutable W1–W6 evidence.
- Additive theory erratum and precise Rust API docs distinguish conditional solve-residual bounds from full solution certificates.
- New pair harness accepts raw block observations and exact source/binary/reference/output/permission identity, verifies replays and refuses summary-only/stale evidence.
- Candidate version/lock entries and current routing/docs change together; all path dependencies remain workspace source dependencies.

## R10 — Frozen implementation scope
Selected repairs are the R9 list. Freeze this contract before native edits; record SHA256 in THEORY_FREEZE.json.
No expansion to new solver algorithms, automatic mutation wave, new performance thresholds or official publication.
Implementation may resolve the identified defects within this contract. New unrelated findings are recorded without creating another review tree.

## C1–C10 execution plan
C1 reproduce native defects before fixes; preserve baseline/source/archive identity.
C2 map each defect to its equation/API and single owner.
C3 validate exact-time, precision, conditioning, residual and statistical assumptions.
C4 use disjoint native/math/benchmark ownership; one writer per file and serialized Cargo jobs.
C5 implement minimal contract repairs and new provenance harness.
C6 run discriminating regressions and affected W4–W6 contract/allocation tests; preserve failed runs.
C7 check analytic translation/limits and conditional mathematical witnesses.
C8 run the two fixed paired comparisons, exact replay, frozen-history and source/archive checks.
C9 close the independent findings against concrete diff/evidence; no recursive audit.
C10 write report/support map/handoff, commit/push authorized research branch, exact remote readback and source preservation.
Stop when this finite candidate preparation is complete. Any official tag/release is a separately reviewable next action.
