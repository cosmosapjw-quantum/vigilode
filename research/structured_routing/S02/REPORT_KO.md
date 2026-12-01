# S02: frozen cost predictor transfer to unseen linear/nonlinear boxes

## Decision

COMPLETED_SCOPED_DIAGNOSTIC. No production routing change, release, or revival of closed R2/FRG DAG. The S01-trained model picks the fastest fixed route in all eight frozen new cases, including six variable logistic-reaction cases. But it makes **exactly the same choices as the simple K=1/2D/3D rule**. Keep the latter as strong research baseline; neither is promoted to production.

Base S01 e2b856c70b3ea8d84d1691af2b08b5c25e618577, published source 63012de3c23fa190d3e5c3c4b1797bac2c614ee0. Model frozen at 67666496802125fc1190368be4bcb3a134823e0f before holdout computation; native consumer d3cab2b8; reference/campaign frozen at 4e521adecaabaf39b4dd2d7178d05c25efc08945. No holdout refit.

## Mathematical construction

Dimensionless unit Dirichlet boxes, identity mass, x fastest, h_i=1/(m_i+1), D=.03, rho=.5, T=.2. A=-Ka-rho I, Ka=B^T Ga B including boundary faces. K=1 or half-block checkerboard a=2/(K+1) or 2K/(K+1), mean 1. Initial sine product + .1 and alternating +/-.03. Logistic q_i=1.125 or 1.875 on opposite x halves. f(u)=Au+q*u*(1-u), J=A+diag(q*(1-2u)). Actual PC uses constant mean diffusivity and linear rate -rho-vbar at y0, v_i=-q_i(1-2y0_i). Same physical operator for all routes.

s=1/(h gamma), alpha=s+rho+vbar>0, P=alpha I+K0, W=P+(Ka-K0)+(V-vbar I). With m K0 <= Ka <= M K0, m<=1<=M, delta=max|v_i-vbar|, spectrum of P^(-1/2) W P^(-1/2) lies in [1-(1-m)beta-eta,1+(M-1)beta+eta], beta=lambda_max(K0)/(alpha+lambda_max(K0)), eta=delta/(alpha+lambda_min(K0)). Proof by quadratic forms: Ka-K0 bounded by -(1-m)K0 and (M-1)K0; diagonal difference bounded by +/-delta I; congruence with P^(-1/2) gives interval. W eigenvalues bounded by alpha+m lambda_min(K0)-delta and alpha+M lambda_max(K0)+delta. K0 extrema from exact tensor-product sine eigenvalues. Positive lower bounds checked. Right-preconditioned WP^-1 is similar to a symmetric SPD matrix, not necessarily Euclidean-symmetric. These are sampled-state/shift features, not GMRES work bounds, adaptive global errors or timing guarantees. hbar=.01 is representative, not the actual step sequence.

Wolfram fixture: three cells, four face incidence rows (1,0,0),(-1,1,0),(0,-1,1),(0,0,-1); Ka weights (1/2,3/2,1,1/2); alpha=3; diagonal difference (-1/5,0,1/5). Verified interval [.678079867129,1.321920132871] contains eigenvalues 1.134379710561,.940299292117,.886190562540; both Loewner differences PSD. Independent finite check of direct derivation.

Literature (abstract/excerpt context only): Exa, Data-driven Performance Modeling of Linear Solvers for Sparse Matrices, https://www.cs.umd.edu/~bhatele/pubs/pdf/2016/pmbs2016.pdf ; SciSpace, Bhowmick/Toth/Raghavan, Towards Low-Cost, High-Accuracy Classifiers for Linear Solver Selection, https://scispace.com/papers/towards-low-cost-high-accuracy-classifiers-for-linear-solver-18ivy82h1e ; Parallel search search_a56cd4c366f981a2fa52ef8876bd5b1f, iterative solver selection work https://oaciss.uoregon.edu/icpp18/views/includes/files/pos130s2-file1.pdf . Feature cost and iteration/per-iteration separation are useful context, not imported performance theorems. WolframContext found no relevant project result; separate evaluator gave exact fixture.

## Training and real MathHarness use

Eight S01 observations, four shape-held-out folds; direct versus factorized costs, sqrt versus log spectral proxies independently for the two iterative routes (eight candidates). Scaled NNLS. Actual authenticated MathHarness UCT evaluates all eight candidates once; reward negative mean log regret. All eight tied at zero mean log regret and max regret 1. The tie-break mean absolute log cost error selects factorized/log/log (0.183794). This exhaustive small search does not demonstrate an advantage from UCT itself. Historical q/Beta not modified.

Predictor ranks per-attempt per-DOF costs, assuming common attempts. Sparse uses recursive graph separator cube sum, not actual faer fill. P2 predicted JVP/attempt = 65.54558+36.70611 log(kappa_W); PC = 30.11393+87.13704 log(kappa_P); predicted PC application count is PC JVP+8 from training. PC cost fit has two zero coefficients; this is a small-data collinearity/identification issue, not a claim JVP and other work cost zero. No independent isolated transform/kernel timing.

## Actual holdout

Fresh Cargo target, Rust 1.94.1 measurement build (exit 0, 119s). 232 actual native calls plus eight independent reference processes with 24 integrations. Model chosen before reference or calibration on each case. Independent face CSC, DOP853 1e-11 and 1e-12, Radau 1e-11, identical initial state. Native RHS/JVP comparison at y0 and .8*y0 in two directions, scaled by absolute matrix action, not cancellation-sensitive output. Reference disagreement is empirical, not a rigorous bound. Five nominal tolerances per route, 125 triples considered, all matched selected rtol=3e-5; equal attempts within every selected case, zero rejects. All eight matches retained. Actual auto executes selected route at its matched rtol without receiving reference or competitor timings; CPU includes policy parse/feature computation, common model/setup/solve/JSON. Static rule scored using corresponding fixed-route times, no separate branch overhead measurement. Three rotated repetitions; no confidence intervals or formal release claim.

Campaign 25.674s. Max backward-scaled action discrepancy 2.38611e-16; max empirical reference disagreement 1.9351e-09 (case C); max matched error-band ratio 1.04656705. Achieved error range 5.12398e-08 to 3.53236e-07, target 1e-6.

| id | shape | K | law | sparse CPU ms | P2 CPU ms | PC CPU ms | auto CPU ms | choice |
|---|---|---:|---|---:|---:|---:|---:|---|
|A|24x40|1|linear|18.294|20.822|11.268|10.625|pc|
|B|24x40|2|logistic|16.937|21.209|24.347|17.040|sparse|
|C|48x48|4|logistic|48.314|72.959|83.658|47.887|sparse|
|D|48x48|1|logistic|45.933|58.183|36.467|36.405|pc|
|E|12x12x12|2|logistic|69.791|24.306|64.064|35.128|p2|
|F|12x12x12|4|logistic|68.501|24.717|47.980|25.141|p2|
|G|32x12x6|1|linear|86.040|41.762|27.904|28.591|pc|
|H|32x12x6|4|logistic|80.142|47.662|81.353|47.360|p2|

| policy | median regret | max regret | geometric mean |
|---|---:|---:|---:|
|sparse|1.652500|3.083429|1.740902|
|p2|1.374430|1.847888|1.303683|
|pc|1.572189|2.635728|1.469438|
|auto|1.002191|1.445240|1.043413|
|dimension|1.000000|1.623536|1.150072|
|separability|1.000000|1.000000|1.000000|
|predicted_route_uncharged|1.000000|1.000000|1.000000|

Actual auto median regret 1.002191, max 1.445240. Ratios below one reflect measurement variability. Same eight choices as K=1 -> PC, otherwise 2D sparse / 3D P2. In case D, K=1 does NOT imply exact separability of J; this is a constant-diffusion heuristic. Sum of case medians auto 248.177ms, dimension 267.925ms, simple 237.575ms; dimension/auto 1.079572, auto/simple 1.044626. These are descriptive equal-case aggregates, not significance-tested speedup.

Selector wall time 19.587–37.872 microseconds, median 27.372; max ratio to selected process CPU 0.2723% (different clocks, diagnostic only). Case E auto 35.128 ms vs P2 24.306 ms; 33–38 microseconds selector; actual repeat ranges overlap (P2 24.027–34.881ms, auto 23.997–35.469ms), and exact endpoint/work parity. Cannot attribute 45% median difference to selector or identify a unique cause. No retiming to replace unfavorable observation. Holdout mean absolute log cost error 0.160308; maximum JVP-count relative absolute error 33.874%. Useful ranking, not exact cost forecast. No per-run allocation or memory measurement; cumulative child maxrss is not per-run RSS.

Independent Fraction audit PASS_SCOPED_REPLAY for all 240 records and 24 reference integrations; independently reconstruct features, all tolerance match choices, endpoint/work parity and charged regret. No independent native reviewer. No whole-workspace or release-profile tests, external solver benchmark, continuum convergence claim, or G0 requalification. No production change.

## Proposed next action S03 (not executed)

Strongest comparator is simple rule, not dimension-only or expensive prefix. The decisive missing domain is an actual crossover: continuous K near 1, varied D*T, variable reaction strength and thin shapes; a constant diffusion field with strong variable reaction need not favor PC. Freeze small discriminating population using descriptors and disagreement of frozen rules alone, not performance data, with controls. Test same achieved error and charged selection cost. If useful, compare a genuine cheap preconditioner correction or reusable single-stage probe, not three cold prefix solves. If there is no material incremental advantage over simple rule, stop complex selection in this scoped family; retain useful predictor without promoting it. Original Jacobian-free G0 remains unresolved, sparse assembles J. No automatic S03, no new release, no DAG proliferation.

## Reproduce

Pinned Rust 1.94.1, authenticated existing vendor tree, clean source at this branch in separate worktree and absent Cargo target. train.py uses authenticated S01 evidence and MathHarness archive; POLICY.json is frozen actual input, retrain not needed for replay. Build with tools/cargo-offline.sh --vendor-dir <vendor> build --frozen -p vigilode --profile measurement -j2 --example structured_routing_s02 --message-format=json; record stdout/stderr and actual exit. Run campaign.py with actual01 absent, one CPU/thread; 12s per native call, 40s reference, 300s campaign, 2GiB caps. RAW.jsonl.gz preserves exact output and all endpoint/reference arrays; source JSON files are the actual reference inputs. audit.py checks the stored outputs without repeating integration. No scientific release admission follows from replay.
