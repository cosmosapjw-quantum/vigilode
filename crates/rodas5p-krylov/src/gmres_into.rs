//! GMRES writing into caller storage with a declared workspace capacity
//! (research node `research/rnext02_gmres_into_20261003`, remaining-only DAG
//! node R-NEXT-02).
//!
//! Same algorithm, stopping rule, true-residual checks and work counters as
//! [`crate::solve_gmres_with_workspace_and_residual_scale`]. Two things
//! differ. The small least-squares problem is solved once per cycle (the
//! existing loop solves it after every column but uses only the last
//! solution), on the same Hessenberg prefix with the same routine, so the
//! correction is bitwise the same. And the solution is written into `output`
//! only on success. One consequence is stated in the node's
//! preregistration: an intermediate least-squares solution that would have
//! been non-finite is never formed, so it cannot fail the solve; the final
//! one and the final true-residual check are unchanged.

use crate::{
    accounting::{LoopExit, ResidualAccounting, reuse_final_residual},
    common::{
        apply_left_with_raw, residual_threshold, selected_residual_norm, true_residual_into,
        validate_residual_scale, validate_system,
    },
    gmres::{GmresConfig, arnoldi_happy_breakdown},
    gmres_givens::RealGivens,
    kernels::{axpy, column_norm, linear_combination_into, normalize, two_pass_mgs_into},
    small::least_squares,
    workspace::{ArnoldiWorkspace, GmresWorkspace},
};
use rodas5p_core::{
    ApplyCategory, CoreError, CoreResult, LinearOperator, Preconditioner, PreconditionerSide,
    WorkCounters, apply_counted, apply_preconditioner, safe_l2,
};

/// What a solve may do when the workspace is smaller than it needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapacityGrowth {
    /// Fail with `KRYLOV_CAPACITY_EXCEEDED` before any operator application.
    Refuse,
    /// Grow the workspace and report it in [`GmresIntoReport::workspace_grew`].
    Allow,
}

/// The largest system a workspace is declared for: dimension and Arnoldi
/// columns per cycle (`min(restart, max_arnoldi, dimension)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GmresCapacity {
    pub max_dimension: usize,
    pub max_columns: usize,
    pub growth: CapacityGrowth,
}

impl GmresCapacity {
    /// Unbounded: any size, growth allowed and reported.
    pub fn unbounded() -> Self {
        Self {
            max_dimension: usize::MAX,
            max_columns: usize::MAX,
            growth: CapacityGrowth::Allow,
        }
    }
}

/// A solve's report without the solution (which is in the caller's output).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GmresIntoReport {
    pub residual_norm: f64,
    pub relative_residual: f64,
    pub iterations: u64,
    pub matvecs: u64,
    pub preconditioner_apps: u64,
    pub cycles: u64,
    /// Small least-squares solves (one per cycle; the existing loop does one
    /// per Arnoldi column).
    pub least_squares_solves: u64,
    /// The workspace's capacity grew during this solve.
    pub workspace_grew: bool,
    pub method: &'static str,
    /// The initial residual norm ||b - A x_0|| before any Krylov cycle.
    pub initial_residual_norm: f64,
}

impl GmresWorkspace {
    /// Size the workspace for systems up to `dimension` with up to `columns`
    /// Arnoldi columns per cycle, so later solves within that size do not
    /// grow it.
    pub fn reserve(&mut self, dimension: usize, columns: usize) -> CoreResult<()> {
        self.common.prepare(dimension);
        self.arnoldi.prepare(dimension, columns)?;
        self.arnoldi
            .hessenberg_prefix
            .resize_zeros(columns + 1, columns)?;
        self.arnoldi.hessenberg_prefix.resize_zeros(0, 0)?;
        Ok(())
    }
}

/// Options of [`solve_gmres_into_with_options`]. The default is
/// [`solve_gmres_into`] exactly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GmresIntoOptions {
    /// Skip the final diagnostic true residual (research node
    /// `research/alg04_coupled_target_v2_20261010`, arm `DupFix`). The loop
    /// leaves only after a true residual of the same iterate met the
    /// threshold (computed in the Krylov category, or `rhs` itself for a
    /// zero iterate), so the final residual repeats it: skipping it changes
    /// no solution bit, only the counters (one diagnostic operator
    /// application per successful solve). The report then carries the
    /// loop's residual norm.
    ///
    /// SP01 (`research/sp01_dupfix_adoption_20261010`) keeps this switch
    /// unchanged as the ALG04 research arm: it reuses the loop's residual at
    /// every exit (zero iterate and no-cycle exits included) and overrides
    /// the [`ResidualAccounting`] of [`solve_gmres_into_with_accounting`].
    /// The versioned contract is [`ResidualAccounting::ReuseConfirmed`],
    /// which reuses only a confirmed residual after at least one cycle.
    pub skip_final_residual: bool,
}

/// GMRES into caller storage; see the module documentation. `output` is
/// written only when the solve succeeds. Rust's borrow rules keep `output`
/// from aliasing `rhs`, `x0` or the workspace.
#[allow(clippy::too_many_arguments)]
pub fn solve_gmres_into(
    op: &dyn LinearOperator,
    pc: &dyn Preconditioner,
    rhs: &[f64],
    x0: Option<&[f64]>,
    config: &GmresConfig,
    residual_scale: Option<&[f64]>,
    output: &mut [f64],
    workspace: &mut GmresWorkspace,
    capacity: GmresCapacity,
    counters: &mut WorkCounters,
) -> CoreResult<GmresIntoReport> {
    solve_gmres_into_with_options(
        op,
        pc,
        rhs,
        x0,
        config,
        residual_scale,
        output,
        workspace,
        capacity,
        GmresIntoOptions::default(),
        counters,
    )
}

/// Solve GMRES into caller storage optionally preconditioned by a secant preconditioner.
///
/// When `secant` is `None`, this is bitwise identical to unpreconditioned
/// `solve_gmres_into` (G1 bit-identity).
#[allow(clippy::too_many_arguments)]
pub fn solve_gmres_into_with_secant(
    op: &dyn LinearOperator,
    secant: Option<&crate::SecantPreconditioner>,
    rhs: &[f64],
    x0: Option<&[f64]>,
    config: &GmresConfig,
    residual_scale: Option<&[f64]>,
    output: &mut [f64],
    workspace: &mut GmresWorkspace,
    capacity: GmresCapacity,
    counters: &mut WorkCounters,
) -> CoreResult<GmresIntoReport> {
    if let Some(pc) = secant {
        solve_gmres_into(
            op,
            pc,
            rhs,
            x0,
            config,
            residual_scale,
            output,
            workspace,
            capacity,
            counters,
        )
    } else {
        let identity = rodas5p_core::IdentityPreconditioner::new(rhs.len());
        solve_gmres_into(
            op,
            &identity,
            rhs,
            x0,
            config,
            residual_scale,
            output,
            workspace,
            capacity,
            counters,
        )
    }
}

/// [`solve_gmres_into`] with [`GmresIntoOptions`] (and the default
/// [`ResidualAccounting`]).
#[allow(clippy::too_many_arguments)]
pub fn solve_gmres_into_with_options(
    op: &dyn LinearOperator,
    pc: &dyn Preconditioner,
    rhs: &[f64],
    x0: Option<&[f64]>,
    config: &GmresConfig,
    residual_scale: Option<&[f64]>,
    output: &mut [f64],
    workspace: &mut GmresWorkspace,
    capacity: GmresCapacity,
    options: GmresIntoOptions,
    counters: &mut WorkCounters,
) -> CoreResult<GmresIntoReport> {
    solve_gmres_into_with_accounting(
        op,
        pc,
        rhs,
        x0,
        config,
        residual_scale,
        output,
        workspace,
        capacity,
        options,
        ResidualAccounting::DEFAULT,
        counters,
    )
}

/// [`solve_gmres_into_with_options`] with an explicit [`ResidualAccounting`]
/// (research node `research/sp01_dupfix_adoption_20261010`). The solution,
/// the outcome and every report field are the same under both accountings.
/// `options.skip_final_residual` (ALG04) overrides the accounting.
#[allow(clippy::too_many_arguments)]
pub fn solve_gmres_into_with_accounting(
    op: &dyn LinearOperator,
    pc: &dyn Preconditioner,
    rhs: &[f64],
    x0: Option<&[f64]>,
    config: &GmresConfig,
    residual_scale: Option<&[f64]>,
    output: &mut [f64],
    workspace: &mut GmresWorkspace,
    capacity: GmresCapacity,
    options: GmresIntoOptions,
    accounting: ResidualAccounting,
    counters: &mut WorkCounters,
) -> CoreResult<GmresIntoReport> {
    config.validate()?;
    let n = validate_system(op, pc, rhs, x0)?;
    validate_residual_scale(residual_scale, n)?;
    if output.len() != n {
        return Err(CoreError::Dimension(
            "GMRES output length differs from the system dimension".into(),
        ));
    }
    let columns = config.restart.min(config.max_arnoldi).min(n.max(1));
    if capacity.growth == CapacityGrowth::Refuse
        && (n > capacity.max_dimension || columns > capacity.max_columns)
    {
        return Err(CoreError::InvalidInput(format!(
            "KRYLOV_CAPACITY_EXCEEDED: GMRES needs dimension {n} and {columns} columns, \
             the workspace is declared for {} and {}",
            capacity.max_dimension, capacity.max_columns
        )));
    }
    let capacity_before = workspace.capacity_f64();
    let matvecs_before = counters.linear_matvecs;
    let pc_apps_before = counters.preconditioner_apps;
    let right_norm = selected_residual_norm(rhs, residual_scale)?;
    let threshold = residual_threshold("GMRES", config.rtol, config.atol, right_norm)?;
    workspace.common.prepare(n);
    if let Some(initial) = x0 {
        workspace.common.x.copy_from_slice(initial);
    }

    let (mut total, mut cycles) = (0usize, 0u64);
    let mut initial_residual_norm = None;
    let exit = loop {
        let operator_residual = if workspace.common.x.iter().all(|value| *value == 0.0) {
            workspace.common.residual.copy_from_slice(rhs);
            false
        } else {
            true_residual_into(
                op,
                rhs,
                &workspace.common.x,
                &mut workspace.common.operator_output,
                &mut workspace.common.residual,
                counters,
                ApplyCategory::Krylov,
            )?;
            true
        };
        let residual_norm = if !operator_residual {
            right_norm
        } else {
            selected_residual_norm(&workspace.common.residual, residual_scale)?
        };
        if initial_residual_norm.is_none() {
            initial_residual_norm = Some(residual_norm);
        }
        if residual_norm <= threshold {
            break LoopExit {
                residual_norm,
                confirmed: operator_residual && cycles > 0,
            };
        }
        if total >= config.max_arnoldi {
            return Err(CoreError::LinearSolve(format!(
                "GMRES exhausted {} Arnoldi vectors",
                config.max_arnoldi
            )));
        }
        if pc.side() == PreconditionerSide::Right {
            workspace
                .common
                .preconditioned
                .copy_from_slice(&workspace.common.residual);
            let beta = if residual_scale.is_none() {
                residual_norm
            } else {
                safe_l2(&workspace.common.preconditioned)
            };
            if !(beta > f64::MIN_POSITIVE && beta.is_finite()) {
                return Err(CoreError::LinearSolve(
                    "GMRES right-preconditioned residual breakdown".into(),
                ));
            }
            let steps = config.restart.min(config.max_arnoldi - total).min(n.max(1));
            let iterations = cycle_right(op, pc, beta, steps, workspace, counters)?;
            apply_preconditioner(
                pc,
                &workspace.arnoldi.correction,
                &mut workspace.common.scratch_a,
                counters,
            )?;
            axpy(
                1.0,
                &workspace.common.scratch_a,
                &mut workspace.common.x,
                counters,
            )?;
            total += iterations;
            cycles += 1;
            counters.linear_iterations += iterations as u64;
        } else {
            apply_preconditioner(
                pc,
                &workspace.common.residual,
                &mut workspace.common.preconditioned,
                counters,
            )?;
            let beta = safe_l2(&workspace.common.preconditioned);
            if !(beta > f64::MIN_POSITIVE && beta.is_finite()) {
                return Err(CoreError::LinearSolve(
                    "GMRES preconditioned residual breakdown".into(),
                ));
            }
            let steps = config.restart.min(config.max_arnoldi - total).min(n.max(1));
            let iterations = cycle(op, pc, beta, steps, workspace, counters)?;
            axpy(
                1.0,
                &workspace.arnoldi.correction,
                &mut workspace.common.x,
                counters,
            )?;
            total += iterations;
            cycles += 1;
            counters.linear_iterations += iterations as u64;
        }
    };

    let residual_norm = if reuse_final_residual(accounting, exit, options.skip_final_residual) {
        exit.residual_norm
    } else {
        true_residual_into(
            op,
            rhs,
            &workspace.common.x,
            &mut workspace.common.operator_output,
            &mut workspace.common.residual,
            counters,
            ApplyCategory::Diagnostic,
        )?;
        selected_residual_norm(&workspace.common.residual, residual_scale)?
    };
    if !residual_norm.is_finite() || residual_norm > threshold {
        return Err(CoreError::LinearSolve(format!(
            "GMRES true residual {residual_norm:.3e} exceeds {threshold:.3e}"
        )));
    }
    counters.linear_solves += 1;
    let matvecs = counters.linear_matvecs - matvecs_before;
    let pc_apps = counters.preconditioner_apps - pc_apps_before;
    output.copy_from_slice(&workspace.common.x);
    Ok(GmresIntoReport {
        residual_norm,
        relative_residual: residual_norm / right_norm.max(f64::MIN_POSITIVE),
        iterations: total as u64,
        matvecs,
        preconditioner_apps: pc_apps,
        cycles,
        least_squares_solves: cycles,
        workspace_grew: workspace.capacity_f64() > capacity_before,
        method: "gmres-into",
        initial_residual_norm: initial_residual_norm.unwrap_or(residual_norm),
    })
}

/// One Arnoldi cycle from the preconditioned residual in
/// `workspace.common.preconditioned` (norm `beta`); the correction is left in
/// `workspace.arnoldi.correction`. The operations and their order are those
/// of `arnoldi_augmented_with_workspace` without augmentation, except that
/// the small least-squares problem is solved once, after the last column.
fn cycle(
    op: &dyn LinearOperator,
    pc: &dyn Preconditioner,
    beta: f64,
    steps: usize,
    workspace: &mut GmresWorkspace,
    counters: &mut WorkCounters,
) -> CoreResult<usize> {
    run_cycle(op, pc, ColumnSide::Left, beta, steps, workspace, counters)
}

/// One Arnoldi cycle under right preconditioning from the true residual in
/// `workspace.common.preconditioned` (norm `beta`). The correction $\Delta u$
/// is computed in `workspace.arnoldi.correction` where $W P^{-1} u = b$,
/// and later converted to $\Delta x = P^{-1} \Delta u$ by the caller.
fn cycle_right(
    op: &dyn LinearOperator,
    pc: &dyn Preconditioner,
    beta: f64,
    steps: usize,
    workspace: &mut GmresWorkspace,
    counters: &mut WorkCounters,
) -> CoreResult<usize> {
    run_cycle(op, pc, ColumnSide::Right, beta, steps, workspace, counters)
}

/// Which product an Arnoldi column applies to `v_j`: `P^{-1} A v_j` (left)
/// or `A P^{-1} v_j` (right).
#[derive(Clone, Copy)]
pub(crate) enum ColumnSide {
    Left,
    Right,
}

/// The shared body of [`cycle`] and [`cycle_right`]: start, `steps` columns
/// (stopping at a happy breakdown), one least-squares solve.
fn run_cycle(
    op: &dyn LinearOperator,
    pc: &dyn Preconditioner,
    side: ColumnSide,
    beta: f64,
    steps: usize,
    workspace: &mut GmresWorkspace,
    counters: &mut WorkCounters,
) -> CoreResult<usize> {
    let n = workspace.common.preconditioned.len();
    begin_cycle(
        &mut workspace.arnoldi,
        &workspace.common.preconditioned,
        n,
        steps,
    )?;
    let mut actual = 0usize;
    for j in 0..steps {
        let happy_breakdown =
            arnoldi_column(op, pc, side, &mut workspace.arnoldi, j, counters, None)?;
        actual = j + 1;
        if happy_breakdown {
            break;
        }
    }
    least_squares_correction(workspace, actual, beta)?;
    Ok(actual)
}

/// Size the Arnoldi workspace for `steps` columns and set `v_0 = start /
/// ||start||`.
pub(crate) fn begin_cycle(
    arnoldi: &mut ArnoldiWorkspace,
    start: &[f64],
    n: usize,
    steps: usize,
) -> CoreResult<()> {
    arnoldi.prepare_basis_only(n, steps)?;
    arnoldi.basis[0].copy_from_slice(start);
    if normalize(&mut arnoldi.basis[0])? == 0.0 {
        return Err(CoreError::LinearSolve("zero Arnoldi residual".into()));
    }
    Ok(())
}

/// Arnoldi column `j`: the product (by `side`) into `v_{j+1}`, two-pass MGS,
/// Hessenberg column `j`, and the breakdown test; `v_{j+1}` is normalized,
/// or zeroed on a happy breakdown (returned `true`).
pub(crate) fn arnoldi_column(
    op: &dyn LinearOperator,
    pc: &dyn Preconditioner,
    side: ColumnSide,
    arnoldi: &mut ArnoldiWorkspace,
    j: usize,
    counters: &mut WorkCounters,
    column_products: Option<&mut u64>,
) -> CoreResult<bool> {
    let (previous_basis, remaining_basis) = arnoldi.basis.split_at_mut(j + 1);
    let w = &mut remaining_basis[0];
    match side {
        ColumnSide::Left => apply_left_with_raw(
            op,
            pc,
            &previous_basis[j],
            w,
            &mut arnoldi.raw_operator_output,
            counters,
            ApplyCategory::Krylov,
        )?,
        ColumnSide::Right => {
            // Right preconditioning: apply P^-1 to basis vector, then apply W
            apply_preconditioner(
                pc,
                &previous_basis[j],
                &mut arnoldi.raw_operator_output,
                counters,
            )?;
            if let Some(count) = column_products {
                *count += 1;
            }
            apply_counted(
                op,
                &arnoldi.raw_operator_output,
                w,
                counters,
                ApplyCategory::Krylov,
            )?;
        }
    }
    two_pass_mgs_into(w, previous_basis, &mut arnoldi.h_column, counters)?;
    for i in 0..previous_basis.len() {
        arnoldi.hessenberg[(i, j)] = arnoldi.h_column[i];
    }
    let h_next = column_norm(w);
    arnoldi.hessenberg[(j + 1, j)] = h_next;
    let happy_breakdown =
        arnoldi_happy_breakdown(&arnoldi.h_column[..previous_basis.len()], h_next)?;
    if happy_breakdown {
        w.fill(0.0);
    } else {
        for value in w {
            *value /= h_next;
        }
    }
    Ok(happy_breakdown)
}

/// The small least-squares problem on the Hessenberg prefix of `actual`
/// columns with right-hand side `beta e_1`, and the correction `V y` in
/// `workspace.arnoldi.correction` (the reused least-squares workspace when
/// it is on, else the allocating reference).
fn least_squares_correction(
    workspace: &mut GmresWorkspace,
    actual: usize,
    beta: f64,
) -> CoreResult<()> {
    if actual == 0 {
        linear_combination_into(
            &workspace.arnoldi.basis[..0],
            &[],
            &mut workspace.arnoldi.correction,
        )?;
        return Ok(());
    }
    let arnoldi = &mut workspace.arnoldi;
    arnoldi.hessenberg_prefix.resize_zeros(actual + 1, actual)?;
    for row in 0..actual + 1 {
        for column in 0..actual {
            arnoldi.hessenberg_prefix[(row, column)] = arnoldi.hessenberg[(row, column)];
        }
    }
    arnoldi.rhs_small[..actual + 1].fill(0.0);
    arnoldi.rhs_small[0] = beta;

    if workspace.ls_solver == crate::workspace::GmresLeastSquaresSolver::GivensHessenberg {
        let mut givens_ok = true;
        for j in 0..actual {
            match RealGivens::from_pair(
                arnoldi.hessenberg_prefix[(j, j)],
                arnoldi.hessenberg_prefix[(j + 1, j)],
            ) {
                Ok((rot, _)) => {
                    for col in j..actual {
                        let mut first = arnoldi.hessenberg_prefix[(j, col)];
                        let mut second = arnoldi.hessenberg_prefix[(j + 1, col)];
                        rot.apply(&mut first, &mut second);
                        arnoldi.hessenberg_prefix[(j, col)] = first;
                        arnoldi.hessenberg_prefix[(j + 1, col)] = second;
                    }
                    arnoldi.hessenberg_prefix[(j + 1, j)] = 0.0;
                    let mut first = arnoldi.rhs_small[j];
                    let mut second = arnoldi.rhs_small[j + 1];
                    rot.apply(&mut first, &mut second);
                    arnoldi.rhs_small[j] = first;
                    arnoldi.rhs_small[j + 1] = second;
                }
                Err(_) => {
                    givens_ok = false;
                    break;
                }
            }
        }

        let mut max_diag = 0.0f64;
        for j in 0..actual {
            let diag = arnoldi.hessenberg_prefix[(j, j)].abs();
            if diag > max_diag {
                max_diag = diag;
            }
        }
        let singular = !givens_ok
            || !max_diag.is_finite()
            || max_diag == 0.0
            || (0..actual).any(|j| {
                let diag = arnoldi.hessenberg_prefix[(j, j)].abs();
                !diag.is_finite() || diag <= 100.0 * f64::EPSILON * max_diag
            });

        if singular {
            for row in 0..actual + 1 {
                for column in 0..actual {
                    arnoldi.hessenberg_prefix[(row, column)] = arnoldi.hessenberg[(row, column)];
                }
            }
            arnoldi.rhs_small[..actual + 1].fill(0.0);
            arnoldi.rhs_small[0] = beta;
            match workspace.least_squares.as_deref_mut() {
                Some(small) => {
                    let solution = &mut workspace.least_squares_solution;
                    small.solve_into(
                        &arnoldi.hessenberg_prefix,
                        &arnoldi.rhs_small[..actual + 1],
                        solution,
                    )?;
                    linear_combination_into(
                        &arnoldi.basis[..actual],
                        solution,
                        &mut arnoldi.correction,
                    )?;
                }
                None => {
                    let solution = least_squares(
                        &arnoldi.hessenberg_prefix,
                        &arnoldi.rhs_small[..actual + 1],
                    )?;
                    linear_combination_into(
                        &arnoldi.basis[..actual],
                        &solution,
                        &mut arnoldi.correction,
                    )?;
                }
            }
        } else {
            // Solve R * y = rhs_small[..actual] via backward substitution
            // in-place into rhs_small, then linear_combination_into.
            for i in (0..actual).rev() {
                let mut sum = arnoldi.rhs_small[i];
                for k in i + 1..actual {
                    sum -= arnoldi.hessenberg_prefix[(i, k)] * arnoldi.rhs_small[k];
                }
                arnoldi.rhs_small[i] = sum / arnoldi.hessenberg_prefix[(i, i)];
            }
            linear_combination_into(
                &arnoldi.basis[..actual],
                &arnoldi.rhs_small[..actual],
                &mut arnoldi.correction,
            )?;
        }
    } else {
        match workspace.least_squares.as_deref_mut() {
            Some(small) => {
                let solution = &mut workspace.least_squares_solution;
                small.solve_into(
                    &arnoldi.hessenberg_prefix,
                    &arnoldi.rhs_small[..actual + 1],
                    solution,
                )?;
                linear_combination_into(
                    &arnoldi.basis[..actual],
                    solution,
                    &mut arnoldi.correction,
                )?;
            }
            None => {
                let solution =
                    least_squares(&arnoldi.hessenberg_prefix, &arnoldi.rhs_small[..actual + 1])?;
                linear_combination_into(
                    &arnoldi.basis[..actual],
                    &solution,
                    &mut arnoldi.correction,
                )?;
            }
        }
    }
    Ok(())
}

/// What the monitor of [`solve_gmres_into_right_monitored`] decides after
/// an Arnoldi column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GmresMonitorDecision {
    /// Take the iterate handed to the monitor as the solution.
    Accept,
    /// Build the next column (or restart, within `max_arnoldi`).
    Continue,
    /// Stop without a solution (the caller refreshes or falls back).
    Abandon,
}

/// The monitor of [`solve_gmres_into_right_monitored`]: column count over
/// all cycles, the iterate after that column, and the solve's counters.
pub type GmresColumnMonitor<'a> =
    dyn FnMut(u64, &[f64], &mut WorkCounters) -> CoreResult<GmresMonitorDecision> + 'a;

/// Monotone progress of the most recent monitored solve, available from
/// [`GmresWorkspace::monitored_progress`] after both `Ok` and `Err`.
/// Reset before input validation at the next monitored call. Failed calls
/// never erase their completed work or commit the output buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GmresMonitoredProgress {
    /// Column routines entered, including a column whose preconditioner,
    /// operator or orthogonalization subsequently failed.
    pub attempted_columns: u64,
    /// Columns whose Arnoldi construction completed; these are also added
    /// to `WorkCounters::linear_iterations` before least squares/monitor.
    pub completed_columns: u64,
    /// Operator applications begun inside columns, including failed ones;
    /// excludes cycle-start and caller-monitor residual applications.
    pub column_operator_applications: u64,
    /// Cycles initialized and entered (including an incomplete cycle).
    pub cycles: u64,
    pub least_squares_attempts: u64,
    pub completed_least_squares_solves: u64,
}

impl GmresWorkspace {
    /// Last monitored-call work, including progress retained on errors.
    pub fn monitored_progress(&self) -> GmresMonitoredProgress {
        self.monitored_progress
    }
}

/// Report of [`solve_gmres_into_right_monitored`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GmresMonitoredReport {
    /// The monitor accepted an iterate (written into `output`).
    pub accepted: bool,
    /// Arnoldi columns built, including those of an abandoned or
    /// exhausted solve.
    pub iterations: u64,
    pub cycles: u64,
    /// Small least-squares solves (one per column).
    pub least_squares_solves: u64,
}

/// Right-preconditioned GMRES whose stopping test belongs to the caller
/// (production wave-2 node `b1b-gmres`, `docs/plan/nodes/b1b-gmres.md`).
///
/// The Arnoldi cycle is that of [`solve_gmres_into`] under
/// [`PreconditionerSide::Right`] (cycle-start true residual, the same
/// column operations in the same order, `restart` and `max_arnoldi` as
/// there), with one difference: after every column `k` the small
/// least-squares problem is solved on the current Hessenberg prefix and
/// the iterate `x_k = x_cycle + P^{-1} V_k y_k` is handed to `monitor(k,
/// x_k, counters)` (`k` counts columns over all cycles). The monitor
/// decides; the configuration's `rtol` and `atol` are not used. At the
/// last column of a cycle the iterate is bitwise the one
/// [`solve_gmres_into`] would form. `output` is written only on
/// [`GmresMonitorDecision::Accept`]; an abandoned or exhausted solve
/// returns `accepted: false`. If a happy breakdown leaves no further
/// Arnoldi direction and the monitor still asks to continue, the call
/// likewise returns `accepted: false`; it does not claim convergence or
/// restart into an artificial zero-residual error. The workspace retains
/// [`GmresMonitoredProgress`] on errors. Existing non-monitored entry
/// points are unchanged.
#[allow(clippy::too_many_arguments)]
pub fn solve_gmres_into_right_monitored(
    op: &dyn LinearOperator,
    pc: &dyn Preconditioner,
    rhs: &[f64],
    x0: &[f64],
    config: &GmresConfig,
    output: &mut [f64],
    workspace: &mut GmresWorkspace,
    counters: &mut WorkCounters,
    monitor: &mut GmresColumnMonitor<'_>,
) -> CoreResult<GmresMonitoredReport> {
    workspace.monitored_progress = GmresMonitoredProgress::default();
    config.validate()?;
    if pc.side() != PreconditionerSide::Right {
        return Err(CoreError::InvalidInput(
            "monitored GMRES needs a right preconditioner".into(),
        ));
    }
    let n = validate_system(op, pc, rhs, Some(x0))?;
    if output.len() != n {
        return Err(CoreError::Dimension(
            "GMRES output length differs from the system dimension".into(),
        ));
    }
    workspace.common.prepare(n);
    workspace.common.x.copy_from_slice(x0);
    let (mut total, mut cycles, mut solves) = (0usize, 0u64, 0u64);
    while total < config.max_arnoldi {
        if workspace.common.x.iter().all(|value| *value == 0.0) {
            workspace.common.residual.copy_from_slice(rhs);
        } else {
            true_residual_into(
                op,
                rhs,
                &workspace.common.x,
                &mut workspace.common.operator_output,
                &mut workspace.common.residual,
                counters,
                ApplyCategory::Krylov,
            )?;
        }
        workspace
            .common
            .preconditioned
            .copy_from_slice(&workspace.common.residual);
        let beta = safe_l2(&workspace.common.preconditioned);
        if beta == 0.0 {
            // The caller's monitor has not admitted this iterate. There
            // is no residual direction to extend, so exhaust cleanly.
            break;
        }
        if !(beta > f64::MIN_POSITIVE && beta.is_finite()) {
            return Err(CoreError::LinearSolve(
                "GMRES right-preconditioned residual breakdown".into(),
            ));
        }
        let steps = config.restart.min(config.max_arnoldi - total).min(n.max(1));
        begin_cycle(
            &mut workspace.arnoldi,
            &workspace.common.preconditioned,
            n,
            steps,
        )?;
        cycles += 1;
        workspace.monitored_progress.cycles += 1;
        let mut actual = 0usize;
        let mut cannot_extend = false;
        let mut decision = GmresMonitorDecision::Continue;
        for j in 0..steps {
            workspace.monitored_progress.attempted_columns += 1;
            let happy_breakdown = arnoldi_column(
                op,
                pc,
                ColumnSide::Right,
                &mut workspace.arnoldi,
                j,
                counters,
                Some(&mut workspace.monitored_progress.column_operator_applications),
            )?;
            workspace.monitored_progress.completed_columns += 1;
            counters.linear_iterations += 1;
            actual = j + 1;
            // The least-squares solve of `cycle_right` on this prefix.
            workspace.monitored_progress.least_squares_attempts += 1;
            least_squares_correction(workspace, actual, beta)?;
            workspace.monitored_progress.completed_least_squares_solves += 1;
            solves += 1;
            apply_preconditioner(
                pc,
                &workspace.arnoldi.correction,
                &mut workspace.common.scratch_a,
                counters,
            )?;
            workspace
                .common
                .scratch_b
                .copy_from_slice(&workspace.common.x);
            axpy(
                1.0,
                &workspace.common.scratch_a,
                &mut workspace.common.scratch_b,
                counters,
            )?;
            decision = monitor(
                (total + actual) as u64,
                &workspace.common.scratch_b,
                counters,
            )?;
            if decision != GmresMonitorDecision::Continue || happy_breakdown {
                cannot_extend = happy_breakdown;
                break;
            }
        }
        total += actual;
        match decision {
            GmresMonitorDecision::Accept => {
                counters.linear_solves += 1;
                output.copy_from_slice(&workspace.common.scratch_b);
                return Ok(GmresMonitoredReport {
                    accepted: true,
                    iterations: total as u64,
                    cycles,
                    least_squares_solves: solves,
                });
            }
            GmresMonitorDecision::Abandon => break,
            GmresMonitorDecision::Continue => {
                if cannot_extend {
                    break;
                }
                let (x, candidate) = (&mut workspace.common.x, &workspace.common.scratch_b);
                x.copy_from_slice(candidate);
            }
        }
    }
    Ok(GmresMonitoredReport {
        accepted: false,
        iterations: total as u64,
        cycles,
        least_squares_solves: solves,
    })
}
