# S03: frozen routing crossover discrimination

Decision: COMPLETED_SCOPED_NEGATIVE_INCREMENTAL_ECONOMY. Stop expanding the complex S02 selector in this tested Dirichlet family. It does identify valuable exceptions (strong spatial reaction and one thin geometry), but the frozen predictor is not an economic improvement over the much simpler rule on this predeclared discriminator. Do not promote either rule to default. No refit, posthoc hybrid, new production algorithm, release or additional DAG node.

Base S02 0b4a924517e6989c0941f33cbe1e68885b0e88c3. Released source 63012de3c23fa190d3e5c3c4b1797bac2c614ee0 and closed R2 d9748b44256e0dcec771be988e2e56c15b333c0c unchanged. Cases and native consumer frozen at 9477f6a1cf1fe6634eeabb8ad62343bc6a958409; campaign committed before first new native prediction or solve. S02 POLICY.json unchanged. All 12 native choices verified against descriptor-only independent Python calculations before any new reference or calibration; eight deliberately selected disagreement cases and four agreement controls. This is a purposive discrimination cohort, not a sample of application prevalence.

## Model crossing and mathematical implications

Dimensionless S02 semidiscrete Dirichlet box, identity mass, D and T varied, same x-fastest face stencil and initial state. f(u)=-Ka*u-.5*u+q*u*(1-u), q_i=q_scale*(1.125 or 1.875), J=-Ka-.5I+diag(q_i(1-2u_i)). Cell coefficient 2/(K+1) or 2K/(K+1), face arithmetic mean, wall cell coefficient. Same physical operator across all routes. PC uses mean initial reaction Jacobian, not a time-varying exact factor.

At fixed initial state and representative hbar=.01 (unchanged S02), let alpha=1/(hbar gamma)+.5+vbar, P=alpha I+K0, W=P+(Ka-K0)+(V-vbar I), V=-diag(q(1-2u)). Given positive alpha, |Ka-K0| in quadratic-form sense bounded by epsilon K0, epsilon=(K-1)/(K+1), and diagonal deviation delta=max|v-vbar|, define beta=lambda_max(K0)/(alpha+lambda_max(K0)), eta=delta/(alpha+lambda_min(K0)), z=epsilon beta+eta. S02's direct quadratic-form bound gives spectrum of H=P^(-1/2) W P^(-1/2) in [1-z,1+z], z<1. In the frozen cost model the PC predicted per-attempt per-DOF cost is c*ell*(A+B log((1+z)/(1-z))) with A=38.11393072253917, B=87.13703602892248, c=.017624083041384384. For fixed graph sparse predicted cost S, the model-only crossing is z*=tanh((S/(c ell)-A)/(2B)). When 0<=e*=(z*-eta)/beta<1, K*=(1+e*)/(1-e*). Independent Wolfram evaluator returned x for Log[(1+Tanh[x/2])/(1-Tanh[x/2])] under x real. WolframContext timed out; no context result relied on. A-family predicted crossing K*=1.8064679291944434; PC-vs-sparse only, not a true performance or full three-arm boundary. D and q enter features; T only changes actual integration, not frozen hbar. This is a genuine test of extrapolating fixed S02, not a revised model.

Further implication for a proposed next research unit (derived, not implemented): for exact SPD P,W with ||I-H||_2<=z<1, fixed shifted system, right-preconditioned B_r=W P^-1 = P^(1/2) H P^(-1/2). Polynomial p_j(x)=(1-x)^j has p_j(0)=1, and ||p_j(B_r) r0||_{P^-1} <= z^j ||r0||_{P^-1}. Thus ||p_j(B_r) r0||_2 <= sqrt(kappa_2(P))*z^j ||r0||_2. Exact unrestarted Euclidean GMRES minimizes residual over a space containing this polynomial; the same expression is a conservative sufficient residual bound for it, not a prediction of actual iterations. A cheap stationary correction x <- x+P^-1(b-Wx) with true-residual recheck could exploit small z if it actually reduces total stage work. A fixed one- or two-correction trial should be compared against existing GMRES, including all applications and fallback; no convergence guarantee for arbitrary non-SPD/nonlinear or inexact changing preconditioners. Do not conflate conditional linear-system residual bounds with global ODE error.

Literature context: Exa retrieved Gergelits/Mardal/Nielsen/Strakos, Laplacian Preconditioning of Elliptic PDEs: Localization of the Eigenvalues of the Discretized Operator, https://www.karlin.mff.cuni.cz/~strakos/download/2019_GerMarNieStr.pdf (FE stiffness eigenvalue localization and limits of condition-number-only descriptions, not this shifted FD/ODE cost model). SciSpace retrieved Nielsen/Tveito/Hackbusch, Preconditioning by inverting the Laplacian: an analysis of the eigenvalues, https://scispace.com/papers/preconditioning-by-inverting-the-laplacian-an-analysis-of-47qr866ttr . Parallel search search_ba9b1c6a91578ae463171f51821c32fc returned Vuik notes https://diamhomes.ewi.tudelft.nl/~kvuik/cemracs/lecture_notes_vuik.pdf and Gergelits et al.; spectral clustering vs preconditioner cost. Excerpt-level context only; direct algebra above, no novelty or universal time claim.

## Actual experiment

Measurement-profile fresh target Rust 1.94.1, build exit 0 (148s). One physical CPU affinity 0; actual simple and auto implemented in the same example, selection cost charged. DOP853 at 1e-11 and 1e-12 and Radau at 1e-11, independent face CSC and supplied initial state. Backward-scaled action at y0 and .8*y0, two directions. Empirical cross-solver reference discrepancy, not rigorous enclosure. Six nominal tolerances per arm, 216 possible triples. All 12 matched, all selected three arms have equal attempt count within each case and zero rejects. Actual auto and simple each run at chosen route's matched tolerance; here all three matched tolerances identical within each case. Five seeded rotated blocks of five routes, separate process user+system CPU includes common setup, selection, solve and JSON. Not a CI, a release qualification or a representative workload. No per-run memory or allocator data. No isolated kernel timing or production modifications.

Actual campaign 45.109933s, 552 process records (540 native, 12 reference subprocesses, 36 reference integrations). Calls by kind {'predict': 12, 'source': 12, 'reference': 12, 'calibration': 216, 'timed': 300}; all RETURNED. Max native action discrepancy 3.87371e-16; max reference proxy 1.2599e-10; achieved error range 1.76885e-07–7.99779e-07; max matched ratio 1.00135594. Independent Fraction audit of all calibration errors, fixed predictions, exact repeated endpoint/work and actual paired records PASS_SCOPED_REPLAY.

| case | K | D | q scale | T | auto/simple | observed fastest | auto CPU ms | simple CPU ms | median paired simple/auto |
|---|---:|---:|---:|---:|---|---|---:|---:|---:|
|A1|1.05|0.03|1|0.2|pc/sparse|sparse|40.449|27.933|0.689556|
|A2|1.5|0.03|1|0.2|pc/sparse|sparse|48.223|30.022|0.608953|
|A3|1.75|0.03|1|0.2|pc/sparse|sparse|54.830|29.619|0.545559|
|A4|2.0|0.03|1|0.2|sparse/sparse|sparse|27.742|30.043|1.007173|
|B1|1.05|0.03|1|0.2|pc/p2|p2|30.771|23.206|0.761377|
|B2|1.5|0.03|1|0.2|pc/p2|p2|72.942|44.861|0.596074|
|B3|1.75|0.03|1|0.2|p2/p2|p2|31.925|32.059|0.993879|
|C1|1.0|0.03|64|0.1|sparse/pc|sparse|24.550|44.524|1.827150|
|C2|1.0|0.015|32|0.1|p2/pc|p2|33.468|65.133|1.953082|
|D1|2.0|0.06|1|0.1|sparse/p2|sparse|30.277|35.003|1.159846|
|D2|1.25|0.015|8|0.4|p2/p2|sparse|51.747|51.918|0.995076|
|D3|1.0|0.03|1|0.4|pc/pc|pc|43.153|30.404|0.996446|

| cohort | matched | auto correct | simple correct | paired median | paired geometric mean | min/max |
|---|---:|---:|---:|---:|---:|---|
|all|12/12|6|8|0.994477|0.931561|0.545559/1.953082|
|disagreement|8/8|3|5|0.725466|0.899961|0.545559/1.953082|
|control|4/4|3|3|0.995761|0.998129|0.993879/1.007173|

The relevant primary discriminator is eight disagreements, not the pooled median of all 12. Complex auto picks 3/8 correct, simple 5/8; controls both 3/4. Geometric mean paired speedup auto vs simple .899961, below one and below the practical 1.15 reference target. Auto total of medians 490.077ms, simple 444.725ms (all cases); descriptive equal-case sum, not pooled paired estimator. Case A1–A3 and B1–B2 every paired observation favors simple. C1/C2 every paired observation favors auto. D1 thin geometry 4/5 favor auto, one unfavorable; median 1.159846. D2 both wrong (sparse fastest fixed medians). D3 simple/auto same chosen route, ratio of marginal medians differs markedly from paired median; preserve raw variability and use paired metric primary.

| case | predicted PC JVP/attempt | actual PC JVP/attempt | actual P2 JVP/attempt | PC applications/attempt |
|---|---:|---:|---:|---:|
|A1|32.4733|48.5333|88.5333|56.5333|
|A2|43.4867|60.7500|89.1875|68.7500|
|A3|48.0742|64.5000|90.6875|72.5000|
|A4|51.9159|68.1875|92.1875|76.1875|
|B1|31.5223|44.9167|64.7500|52.9167|
|B2|35.0211|52.6667|66.0000|60.6667|
|B3|36.4711|55.2500|67.2500|63.2500|
|C1|84.4879|68.5909|73.6818|76.5909|
|C2|60.4111|62.6190|63.4762|70.6190|
|D1|63.8668|71.2143|102.1429|79.2143|
|D2|41.4849|62.8077|85.7692|70.8077|
|D3|30.9465|46.3125|107.3125|54.3125|

For near-one contrast the PC JVP prediction is systematically too low on five disagreement cases. A1 predicted 32.47 vs actual 48.53, actual 56.53 PC applications per attempt; this persists with equal step counts and equal error. S02 fit's per-application cost also not separately identified; these data do not uniquely attribute CPU differences to one kernel. Small spectral spread does not imply one iteration at finite residual target. Strong reaction at K=1 independently defeats simple rule: C1 (28x36, q scale64) sparse vs PC gives 1.82715 paired speedup, C2 (10x12x14,q scale32) P2 vs PC gives 1.95308. D1 shows thin-3D sparse crossover. No universal rule inferred.

auto selector wall ns min/median/max: 21509/32353.5/4425179. Max auto wall outlier 4.425ms retained; not CPU attribution.
simple selector wall ns min/median/max: 30/131.0/1002. Max auto wall outlier 4.425ms retained; not CPU attribution.

## Disposition and next action

Terminate expansion of this complex frozen selector for the tested family; retain it and the simple baseline as research assets, no default change. Store all 12 vector-valued observations; no global MathHarness q/Beta update. This was a comparison of fixed policies, not a new proposal search. Do not fit a posthoc K/reaction threshold and declare success on S03. The scientific next step should return to algorithm-internal economics: a bounded stage-level defect-correction experiment on genuinely weak-contrast operators, using the existing separable inverse and true residual, one/two correction candidates plus native P2/PC controls, accounting for every application and fallback. A real win must transfer to equal-achieved-error ODE integration; no forced zero allocation. Original G0 remains open. No automatic S04 execution or new DAG. No independent native subagent available; direct review, independent reference and exact arithmetic replay. Full workspace/release tests not rerun, no per-run memory data, no external solver superiority or continuum claim. Candidate threshold and experimental population decisions made within this node, no user-specific broader deployment approval.

## Reproduce

Separate worktree of this branch and absent Cargo target, Rust 1.94.1 and prior verified vendor. design.py builds descriptor-only CASES.json (do not overwrite original). Build using tools/cargo-offline.sh --vendor-dir <vendor> build --frozen -p vigilode --profile measurement -j2 --example structured_routing_s03 --message-format=json; preserve BUILD.stdout/stderr and actual exit. Run campaign.py with actual01 absent, threads=1. 12s per native, 40s reference, 420s campaign, 2GiB caps. RAW.jsonl.gz contains exact actual native and reference outputs; source JSONs are exact reference inputs. audit.py replays represented endpoint metrics, choices and timing records. No new scientific solve or release claim follows from replay.
