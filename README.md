> **2026-12-05 — Current candidate preparation:** W1–W6 completed at `f02d91fdcac409914fcef4bf66651e83559d8b45`. The active finite release-preparation unit is [VIGILODE-REL-PREP-20261205](RELEASE_SSOT.md), preparing **0.3.0-exp.2** as an opt-in experimental source candidate. Read its mathematical errata, API repairs and evidence limits before using historical claims below. Original G0 remains unachieved; package-wide production qualification remains HOLD.

# VigilODE

> **2026-11-30 — Active next-version plan:** [VigilODE v0.3 FRG SSOT](SSOT.md) defines the finite 14-node research/development program, detailed node contracts, and theory/coding ten-stage sketches. Canonical planning branch: `research/v0.3-frg-plan-20261130`. The frozen DAG retains its original planning snapshot; [SSOT.json](SSOT.json) identifies the current execution record and next ready node. Scientific claims and limitations are recorded in each executed node's closeout. The published [v0.2.0-scoped-rc2](https://github.com/cosmosapjw-quantum/vigilode/releases/tag/v0.2.0-scoped-rc2) remains the scoped endpoint baseline; original spatial failures and general production HOLD are preserved. Historical notices below retain their original dates and scopes.

**Current research checkpoint (2026-11-30):** V03-N01 is closed within its declared scope (`qualified_limited`); see the [N01 report](research/vigilode_v03/N01/REPORT_KO.md). The next selected node is **V03-N02**, as recorded in [SSOT.json](SSOT.json).

> **Research Status & Production Solver Qualification Notice (2026-11-06 / 2026-11-07):**
> VigilODE is undergoing formal production-solver qualification review (**Status: `HOLD_NOT_RELEASE_QUALIFIED`**).
> - **Live Dispatcher:** Operational adaptive routing during integration is managed by `DriveState` in `switching.rs`. `HybridRouteAutomaton` serves as an offline discrete verification model and formal contract reference (Node P8).
> - **Diagnostic Performance:** All wall-clock benchmarks on AMD Ryzen 9 5900X (pinned `taskset -c 0`) comparing VigilODE, Diffsol (Rust), SUNDIALS CVODE (C), Netlib DVODE (Fortran), Hairer RADAU5/RODAS, and Julia SciML are designated **`timing_authority: diagnostic_only`**.
> - **API & Result Semantics:** `SwitchingSolver::solve` and `ProductionSolver::solve` return `Ok(solution)` where `solution.success` can be `false` on early stops (preserving partial accepted trajectories and complete work accounting). Production callers should use `ProductionSolver::solve_checked` or `solution.ensure_completed()`.
> - **Error Characterization:** Global errors are evaluated against independent high-precision dual references (Hairer RADAU5 vs SUNDIALS CVODE at $rtol=10^{-12}$, dispute threshold $10^{-8}$). Validated continuous trajectory enclosures require verified outward intervals (`directed::Interval`) and remain under active research.

> **2026-10-28 polyalgorithm theory update:** The latest
> [research supplement](research/polyalgorithm_alternatives_20261028/REPORT_KO.md)
> reuses prior polynomial, causal and homotopy results and supplies 17 concrete
> alternatives, proved constants and registered exact-rational checks. Start
> local work with the updated
> [handoff](research/polyalgorithm_alternatives_20261028/LOCAL_CODEX_HANDOFF_KO.md)
> and [development DAG](research/polyalgorithm_alternatives_20261028/LOCAL_DEVELOPMENT_PLAN.json).

> **2026-10-24 general ODE selection:** The ordinary entry point `GeneralOde`
> selects RHS-only DOPRI5 for unknown/nonstiff problems, or RODAS5P for declared
> stiff problems with explicit derivative permission. Persistent DOPRI5
> sessions preserve the accepted state, controller, FSAL and cumulative budget.
> See the [audit](research/general_ode_selection_20261024/REPORT_KO.md),
> [decisions](research/general_ode_selection_20261024/DECISIONS.json), and the
> [formal general ODE design](docs/general_ode_design_20261024/DESIGN_KO.md).

## Solver entry points

Install this branch as a Cargo workspace path dependency (Rust 1.94.1). The public package is `vigilode`. Protected RODAS5P, the unified Auto dispatcher and the explicit method portfolio have distinct selection contracts.

| Call | Selection and evidence |
|---|---|
| `Rodas5p::solve` | Protected RODAS5P with dense, banded, JVP or declared sparse assembly as the problem and requested outputs permit. |
| `VigilODE::solve` | The standard options on this entry point select Auto. Auto can run DOPRI5 or RODAS5P using declarations and a charged trial. Inspect the actual route, accepted prefix and stop. |
| `VigilODE::solve_method` | Select a registered method using its ID and typed parameters. RHS-only BDF1/2 and Radau IIA3 use finite-difference dense Jacobians and Newton iterations. A Lawson residual requires its declared split. |
| `VigilODE::solve_cubic_decay`, `solve_coupled_cubic` | The optional `structured` Cargo feature exposes source-declared cubic problems, original residual checks, work limits and partial results. |

The protected nonlinear RODAS5P step evaluates the eight stage states in order. Matrix-free linear solves, pure split forcing, modal transfer, parallel spatial rows and parallel peer stages have different prerequisites. The [referee report and executable plan](research/unified_referee_20261124/REPORT_KO.md) give the applicable domains, negative results, and reproducible tests. Package-wide release qualification is **HOLD**.

## 8-Problem Benchmark Battery (`opt_baseline_battery`, Diagnostic Only)

Evaluated on AMD Ryzen 9 5900X (Single-Thread Pinned, Release Profile, `timing_authority: diagnostic_only`):

| Problem ID | Benchmark System | Dimension | Dominant Physics | Explicit (Dopri5) | Implicit (Rodas5p) | Switcher (Adaptive) | Switcher vs Winner | Autonomously Selected Route |
|:---|:---|:---:|:---|:---:|:---:|:---:|:---:|:---|
| **B01** | Nonstiff Mix | $n=2$ | Smooth non-stiff | **0.010 ms** | 0.016 ms | 0.015 ms | ~0.7x | DOPRI5 (Retained) |
| **B02** | Harmonic Oscillator ($\omega=50$) | $n=2$ | Undamped oscillatory | **0.90 ms** | 1.33 ms | 0.97 ms | ~0.9x | DOPRI5 (Retained) |
| **B03** | Van der Pol ($\mu=100$) | $n=2$ | Stiff relaxation | 3.01 ms | **0.18 ms** | **0.20 ms** | **0.94x ~ 0.99x** | RODAS5P (Instant Stiff Entry) |
| **B04** | Robertson Kinetics | $n=3$ | Stiff chemical kinetics | 25.9 ms (fail) | **0.045 ms** | **0.060 ms** | **0.76x ~ 0.94x** | RODAS5P (Instant Stiff Entry) |
| **B05** | HIRES (Photobiology) | $n=8$ | Multi-scale reaction | 3.91 ms | **0.14 ms** | **0.15 ms** | **0.95x ~ 0.98x** | RODAS5P (Instant Stiff Entry) |
| **B06** | Brusselator 1D | $n=100$ | Large reaction-diffusion | 1.64 ms | 114.4 ms (dense) | **3.58 ms** | **23× ~ 169× vs LU** | RODAS5P Krylov (Adaptive Switch) |
| **B07** | Stiff Forced Oscillation | $n=1$ | Non-autonomous forced | **0.91 ms** | 25.4 ms (stall) | **1.05 ms** | **0.87x ~ 1.02x** | DOPRI5 (Order-Reduction Defense) |
| **B08** | Pulse Order Reduction | $n=1$ | Transient forced stiff | **0.92 ms** | 25.7 ms (stall) | **1.05 ms** | **0.87x ~ 1.02x** | DOPRI5 (Order-Reduction Defense) |

---

## Adversarial Spatial Grid & Spherical Coordinate Benchmarks (2026-11-07, Diagnostic Only)

Evaluated on AMD Ryzen 9 5900X (Single-Thread Pinned `taskset -c 0`, `timing_authority: diagnostic_only`).
Dual reference solutions independently verified with Hairer RADAU5 and cross-checked against SUNDIALS CVODE BDF on a 101-point uniform evaluation grid under the pre-registered `adversarial_spatial_grid_v2` protocol (`bench/protocols/adversarial_spatial_grid_v2.json`).

### 1. Distinction Between Dense Jacobian and Dense Output

- **Dense Jacobian vs Banded Jacobian:** Refers strictly to linear algebra and storage representation of $\partial f/\partial y \in \mathbb{R}^{N \times N}$. Banded Jacobian representation ($M+1$ diagonals) achieves significant factorization speedups on 3D geometries ($N=302, M+1=25$: 2.4x ~ 4.9x scaling advantage across external solvers).
- **Dense Output (Continuous Interpolant) vs Grid-Clipped Stepping:** Refers to the continuous-time polynomial trajectory interpolant (`Solution::at`). In the qualified protocol (`ADVERSARIAL_SPATIAL_GRID_V2_REPORT.md`), endpoint-only arms (`vigilode-dense`, `vigilode-banded-dense`) step freely without grid constraints (`output_clipped_steps == 0`, taking 6 to 47 steps total), while baseline grid-clipped arms (`vigilode`, `vigilode-banded`) land steps on all 101 grid points (99 clipped steps) to serve strictly as continuity controls.

### 2. Multi-Solver Reference Validation & Dispute Accounting

| Problem ID | Physical System & Geometry | State Dim ($N$) | Bandwidth ($M+1$) | Dual Reference Agreement ($rtol=10^{-12}$) | Reference Status | Dispute Threshold |
|:---|:---|:---:|:---:|:---:|:---:|:---:|
| **Sphere-2D** | Cosmological Shear Photon Transport $(q, \mu)$ | $N=86$ | $M+1=7$ | $3.29 \times 10^{-12}$ | **PASS** | $10^{-10}$ |
| **Sphere-3D** | Full-Sphere Quadrupole Thomson Scattering $(q, \mu, \phi)$ | $N=302$ | $M+1=25$ | $2.10 \times 10^{-12}$ | **PASS** | $10^{-10}$ |
| **Grid-2D** | Semilinear Advection-Diffusion Grid ($8 \times 12$) | $N=96$ | $M+1=8$ | $1.07 \times 10^{-9}$ (at $10^{-10}$) | **REFERENCE_DISPUTED** | $10^{-10}$ |
| **Grid-3D** | Semilinear Advection-Diffusion Grid ($6 \times 6 \times 6$) | $N=216$ | $M+1=36$ | $1.15 \times 10^{-11}$ (at $10^{-12}$) | **REFERENCE_DISPUTED** | $10^{-10}$ |

*Protocol Findings & Fail-Closed Reporting:*
- **Independent Reference Fail-Closed Gate:** On Semilinear Advection-Diffusion 2D/3D grids, cross-family discrepancy at initial tolerance ($rtol=10^{-10}$) exceeded the strict $10^{-10}$ agreement threshold ($1.07 \times 10^{-9}$), correctly triggering `REFERENCE_DISPUTED`. All comparisons against disputed references are fail-closed marked `DIAGNOSTIC_ONLY`.
- **Matched-Error Work-Precision:** The later raw-data audit (EVD-09) counted 1,040 rows across the examined files, including 952 diagnostic and 88 matched rows. Refer to the named dataset and its reference status when comparing costs.

### 3. Allocation scope

The allocation measurements for `CollectiveRodas5pWorkspace::step_into` concern that kernel and its tested inputs. The unified facade and its drivers allocate route-specific workspace and returned trajectories.

### 4. Benchmark Artifacts

- **V3 Expanded Spatial Battery Report:** `bench/out/ADVERSARIAL_SPATIAL_BATTERY_V3_REPORT.md` (55 KB, SHA-256: `c0d84e3d...`)
- **V3 Raw Measurement Data:** `bench/out/adversarial_spatial_battery_v3_results.json` (6.4 MB, SHA-256: `e27526aa...`)
- **V3 Protocol Specification:** `bench/protocols/adversarial_spatial_battery_v3.json` (9 spatial PDE problems, 14 solver arms)
- **V2 Qualified Work-Precision Report:** `bench/out/ADVERSARIAL_SPATIAL_GRID_V2_REPORT.md` (305 KB, SHA-256: `89569b16...`)
- **V2 Raw Measurement Data:** `bench/out/adversarial_spatial_grid_v2_results.json` (3.7 MB, SHA-256: `79ec876a...`)
- **Historical Grid-Clipped Continuity Report:** `bench/out/ADVERSARIAL_SPATIAL_GRID_REPORT.md` (22 KB)

### 5. Historical spatial and spherical PDE battery

The spatial benchmark suite has been expanded into a comprehensive 9-problem PDE battery spanning diverse mathematical structures:

| Problem ID | Physical / Mathematical System | Topology | State Dim ($N$) | Bandwidth ($M+1$) | Key Numerical Characteristics |
|:---|:---|:---:|:---:|:---:|:---|
| **Sphere-2D** | Cosmological Shear Photon Transport | Sphere $(q, \mu)$ | $N=86$ | $M+1=7$ | Metric-weighted finite-volume Thomson scattering |
| **Sphere-3D** | Full-Sphere Quadrupole Thomson Scattering | Sphere $(q, \mu, \phi)$ | $N=302$ | $M+1=25$ | 3D angular-momentum transport on $S^2 \times \mathbb{R}^+$ |
| **Spherical-Diff-2D** | Spherical Surface Diffusion | Sphere $(\theta, \phi)$ on $S^2$ | $N=64$ | $M+1=8$ | Conservative metric weights $\Delta\Omega_j$, exact pole regularization |
| **Allen-Cahn-2D** | Phase-Field Interface Dynamics | Rectangular $[-1, 1]^2$ | $N=64$ | $M+1=8$ | Stiff cubic reaction $-(u^3-u)$, diffuse interface motion |
| **Gray-Scott-2D** | Spot-Dividing Reaction-Diffusion | Rectangular $[0, 1]^2$ | $N=128$ | $M+1=17$ | Turing pattern formation, coupled 2-field nonlinear reaction |
| **Burgers-2D** | Viscous Burgers Shock Waves | Rectangular $[0, 1]^2$ | $N=72$ | $M+1=13$ | Upwind hyperbolic advection + viscous diffusion shock layer |
| **Sine-Gordon-2D** | Nonlinear Wave Soliton Dynamics | Rectangular $[-L/2, L/2]^2$ | $N=72$ | $M+1=13$ | Hamiltonian system, measured energy drift |
| **Grid-2D** | Semilinear Advection-Diffusion | Rectangular $(8 \times 12)$ | $N=96$ | $M+1=8$ | Mixed hyperbolic-parabolic boundary layers |
| **Grid-3D** | Semilinear Advection-Diffusion | Box $(6 \times 6 \times 6)$ | $N=216$ | $M+1=36$ | 3D sparse banded coupling |


---

## Quick Start & Library Usage

Add VigilODE to your `Cargo.toml`:

```toml
[dependencies]
vigilode = { path = "/path/to/vigilode/crates/vigilode" }
```

### 1. Adaptive Polyalgorithm Integration (`SwitchingSolver`)

```rust
use vigilode::{
    Atol, CallbackError, DerivativeFallback, Jacobian, Options, Problem,
    SwitchingConfig, SwitchingSolver,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Robertson chemical kinetics (n = 3)
    let problem = Problem::new(3, |_t, y, dy| {
        dy[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
        dy[1] = 0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
        dy[2] = 3.0e7 * y[1] * y[1];
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(|_t, y, j| {
        j.copy_from_slice(&[
            -0.04, 1.0e4 * y[2], 1.0e4 * y[1],
            0.04, -1.0e4 * y[2] - 6.0e7 * y[1], -1.0e4 * y[1],
            0.0, 6.0e7 * y[1], 0.0,
        ]);
        Ok(())
    }))
    .autonomous();

    let options = Options {
        rtol: 1e-6,
        atol: Atol::Scalar(1e-10),
        h0: 1e-4,
        max_steps: 100_000,
        ..Default::default()
    };

    // Configure adaptive evidence-driven switcher with initial stiffness pre-screening
    let mut config = SwitchingConfig::adaptive_evidence(DerivativeFallback::ProvidedOnly);
    config.prescreen_initial_stiffness = true;

    let solution = SwitchingSolver::solve(
        &problem,
        (0.0, 1.0e5),
        &[1.0, 0.0, 0.0],
        &options,
        &config,
    )?;

    if !solution.success {
        eprintln!("Integration terminated early: {}", solution.message);
    }
    println!("Success: {}", solution.success);
    println!("Final time: {}", solution.final_time);
    println!("Final state: {:?}", solution.final_state);
    println!("Accounting complete: {}", solution.stats.accounting_complete);
    println!("RHS calls: {}", solution.stats.rhs_calls);
    println!("Switches: {}", solution.stats.switches);

    // Checked outcome helpers:
    // `solve` returns Ok(solution) even when integration stops early (e.g. attempt budget exhaustion
    // or callback failure) to preserve the partial accepted prefix and full work accounting.
    // Callers must inspect `solution.success`, `solution.final_time`, `solution.message`, and
    // `solution.stats.accounting_complete`, or use checked outcome helpers:
    assert!(solution.is_successful_endpoint(1.0e5));
    solution.ensure_completed()?;

    Ok(())
}
```

### 2. Production Solver & Checked Outcome API (`ProductionSolver`)

For production deployment contracts, [`ProductionSolver`] narrows permissions and enforces strict scheduling without implicit defaults:

```rust
use vigilode::{
    Options, Problem, ProductionConfig, ProductionSolver,
};

fn run_production(problem: &Problem, config: &ProductionConfig) -> Result<(), Box<dyn std::error::Error>> {
    // 1. Unchecked `solve`: preserves partial solution on early stop, returning Ok(solution) with success == false.
    let partial_ok = ProductionSolver::solve(problem, (0.0, 1.0), &[1.0], config)?;
    if !partial_ok.success {
        eprintln!(
            "Early stop at t = {} (accounting complete: {}): {}",
            partial_ok.final_time,
            partial_ok.stats.accounting_complete,
            partial_ok.message
        );
    }

    // 2. Checked `solve_checked`: returns Ok only when success && accounting_complete,
    // and returns typed Err(ProductionSolveError::Unsuccessful(partial)) otherwise.
    match ProductionSolver::solve_checked(problem, (0.0, 1.0), &[1.0], config) {
        Ok(solution) => {
            assert!(solution.is_successful_endpoint(1.0));
            println!("Target endpoint reached: {:?}", solution.final_state);
        }
        Err(err) => {
            if let Some(partial) = err.partial_solution() {
                eprintln!("Incomplete run preserved: final_time = {}, work = {} RHS",
                    partial.final_time, partial.stats.rhs_calls);
            }
        }
    }
    Ok(())
}
```

### 3. Running Benchmarks

```bash
# Run 8-problem battery benchmark
cargo run --release --example opt_baseline_battery > bench/out/opt_candidate.json

# Run A/B regression validator against baseline
python3 tools/compare_opt_battery.py bench/out/opt_candidate_current.json bench/out/opt_candidate.json

# Run adversarial multi-solver benchmark
cargo run --manifest-path crates/vigilode-bench/Cargo.toml --release -- wp \
  --corpus bench/protocols/adversarial_spatial_grid_v1.json \
  --out bench/out/adversarial_spatial_grid_rust_results.json
```

---

## Build reproducibility

A normal fresh clone uses Cargo's default configuration:

```bash
cargo metadata --locked --format-version 1
cargo test --workspace --all-targets --no-run --locked
```

No repository-external sibling directory is required by default. Network access is needed only when the pinned registry artifacts are not already present in the local Cargo cache.

For air-gapped or deliberately offline development, create a standard Cargo vendor directory and opt in explicitly:

```bash
cargo vendor --locked /absolute/path/to/vendor
bash ./tools/cargo-offline.sh \
  --vendor-dir /absolute/path/to/vendor \
  metadata --frozen --format-version 1
bash ./tools/cargo-offline.sh \
  --vendor-dir /absolute/path/to/vendor \
  test --workspace --all-targets --no-run --frozen
```

`tools/cargo-offline.sh` accepts either `--vendor-dir PATH` or the `VIGILODE_CARGO_VENDOR_DIR` environment variable. The vendor directory must be a standard Cargo directory source created by `cargo vendor`; the wrapper validates its structure, uses an isolated temporary Cargo home with an absolute vendor path, and leaves `Cargo.toml`, `Cargo.lock`, and tracked Cargo configuration unchanged.

The repository keeps `vendor/` untracked. `.cargo/config.offline.toml` is a documented template for users who prefer a repository-local `vendor/` directory and an explicit manual Cargo configuration.

---

## License

MIT
