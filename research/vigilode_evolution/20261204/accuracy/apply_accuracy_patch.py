from pathlib import Path
import hashlib,json
root=Path('/home/cosmosapjw/worktrees/vigilode-coevolution-20261204')
changed=[]
def edit(path,old,new,count=1):
    p=root/path;s=p.read_text();assert s.count(old)==count,(path,s.count(old),old[:100])
    before=hashlib.sha256(p.read_bytes()).hexdigest();p.write_text(s.replace(old,new));changed.append({'path':path,'before':before,'after':hashlib.sha256(p.read_bytes()).hexdigest()})

p='crates/rodas5p-integrators/src/rodas5p_fast.rs'
marker='    /// A fresh [\x60Self::attempt\x60] for the unit tests of sibling modules.'
edit(p,marker,'''    /// One auxiliary solve with the current step factors. The driver charges
    /// the solve; a client retains ownership of its direct/iterative work.
    /// This is used only by an explicitly requested interior estimator.
    pub(crate) fn solve_auxiliary_into(
        &mut self,
        b: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if b.len() != self.n {
            return Err(CoreError::Dimension(
                "RODAS5P auxiliary solve shape mismatch".into(),
            ));
        }
        counters.linear_solves += 1;
        if self.lu_kind == Rodas5pFastLu::Client {
            client_of(self.client.as_mut().expect("client workspace"))
                .solve_in_place(b, counters)?;
            if b.iter().all(|v| v.is_finite()) {
                Ok(())
            } else {
                Err(CoreError::LinearSolve(
                    "RODAS5P auxiliary client solve produced NaN/Inf".into(),
                ))
            }
        } else {
            counters.direct_solve_calls += 1;
            self.solve_into(b)
        }
    }

'''+marker)

p='crates/rodas5p-integrators/src/rodas5p_fast_dense.rs'
edit(p,'''        counters.linear_solves += 1;
        counters.direct_solve_calls += 1;
        work.solve_into(defect)?;''','''        work.solve_auxiliary_into(defect, counters)?;''')
edit(p,'''/// The W-filtered interior path is deliberately not supported here because
/// its ninth backsolve has a different client contract.''','''/// This compatibility entry always uses [\x60FastInteriorControl::Off\x60].
/// Use [\x60integrate_rodas5p_fast_client_dense_observed_with_interior\x60] to
/// explicitly authorize the additional client solve for an interior estimate.''')
old='''    let output = span_schedule(t_span)?;
    let mut sink = DenseSink::new(FastInteriorControl::Off, t_span.0, y0)?;
'''
new='''    integrate_rodas5p_fast_client_dense_observed_with_interior(
        problem, client, t_span, y0, adaptive, atol_vector, FastInteriorControl::Off,
    )
}

/// Native client dense output with explicit interior control.
/// [\x60FastInteriorControl::WFilteredEnforce\x60] performs one extra RHS and
/// one solve with the current factors per embedded-accepted attempt.
/// The caller authorizes this additional [\x60crate::StageLinearSystem::solve_in_place\x60]
/// call; the client must support an arbitrary auxiliary right-hand side and
/// charge its own direct/iterative work. No new factorization is requested.
#[allow(clippy::too_many_arguments)]
pub fn integrate_rodas5p_fast_client_dense_observed_with_interior(
    problem: &OdeProblem,
    client: Box<dyn crate::StageLinearSystem>,
    t_span: (f64, f64),
    y0: &[f64],
    adaptive: &AdaptiveStepConfig,
    atol_vector: &[f64],
    interior: FastInteriorControl,
) -> CoreResult<Rodas5pFastDenseResult> {
    let output = span_schedule(t_span)?;
    let mut sink = DenseSink::new(interior, t_span.0, y0)?;
'''
edit(p,old,new)
edit(p,'''    fast.driver = "rodas5p-fast-client-dense-v1";''','''    fast.driver = match interior {
        FastInteriorControl::Off => "rodas5p-fast-client-dense-v1",
        FastInteriorControl::WFilteredEnforce => "rodas5p-fast-client-dense-wfiltered-v1",
    };''')
edit('crates/rodas5p-integrators/src/lib.rs',
'''    integrate_rodas5p_fast_client_dense_observed, integrate_rodas5p_fast_dense_observed,''',
'''    integrate_rodas5p_fast_client_dense_observed,
    integrate_rodas5p_fast_client_dense_observed_with_interior,
    integrate_rodas5p_fast_dense_observed,''')
edit('crates/rodas5p-integrators/src/client_stage.rs',
'''/// allocate: they run inside the step loop.
///''','''/// allocate: they run inside the step loop.
///
/// The explicitly controlled client-dense entry
/// [\x60crate::integrate_rodas5p_fast_client_dense_observed_with_interior\x60]
/// additionally calls [\x60Self::solve_in_place\x60] for the interior estimate
/// after an embedded-accepted attempt. Clients passed to that opt-in entry
/// must support the additional arbitrary right-hand side with current factors.
/// Existing endpoint and Off dense entries retain their stage-only call contract.
///''')

p='crates/vigilode/src/error.rs'
marker='''    /// A mass matrix or dense output on a JVP-only problem.'''
edit(p,marker,'''    /// Prepared sparse dense output supports Off and WFilteredEnforce only.
    #[error("prepared sparse dense output does not implement InteriorError::Enforce")]
    PreparedSparseInteriorEnforce,
'''+marker)

p='crates/vigilode/src/solution.rs'
marker='''    /// The matrix-free U-form driver with a right preconditioner of its stage solves'''
edit(p,marker,'''    /// Prepared sparse dense output with W-filtered interior enforcement.
    /// The Off path retains its historical [\x60Self::SparseClient\x60] record.
    SparseClientDense {
        /// Attempts reusing the accepted state's Jacobian after rejection.
        jacobian_reuses: usize,
        /// Identifier of the sparse stage client.
        client: &'static str,
        /// Caller-selected numeric sparse LU path.
        lu_path: crate::SparseLuPathRecord,
        /// Compressed-JVP colour groups.
        colours: usize,
        /// Stored entries of the shifted matrix.
        stored_entries: usize,
        /// Work of the actually enforced interior estimator.
        interior: FastInteriorRecord,
        /// Number of accepted dense segments.
        segments: usize,
    },
'''+marker)
edit('crates/vigilode/src/selection/frontend.rs',
'''        DriverWork::SparseClient { .. } => FacadeRoute::SparseDirect,''',
'''        DriverWork::SparseClient { .. } | DriverWork::SparseClientDense { .. } => {
            FacadeRoute::SparseDirect
        }''')

p='crates/vigilode/src/solve.rs'
old='''        mut client: SparseLuStageClient,
    ) -> Result<(Solution, SparseLuStageClient), SolveError> {
        if !matches!(problem.jacobian, Jacobian::SparseJvp { .. })'''
new='''        client: SparseLuStageClient,
    ) -> Result<(Solution, SparseLuStageClient), SolveError> {
        let (result, client) =
            Self::solve_prepared_sparse_recovering(problem, t_span, y0, opts, client);
        result.map(|solution| (solution, client))
    }

    /// Preflight before a cache lends its client. No callback or mutation.
    pub(crate) fn validate_prepared_sparse(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        client_dimension: usize,
    ) -> Result<(), SolveError> {
        if opts.dense_output && opts.interior_error == InteriorError::Enforce {
            return Err(SolveError::Unsupported(Unsupported::PreparedSparseInteriorEnforce));
        }
        if !matches!(problem.jacobian, Jacobian::SparseJvp { .. })'''
edit(p,old,new)
old='''        if client.dimension() != problem.dimension {
            return Err(SolveError::InvalidInput(format!(
                "prepared sparse client dimension {} does not match problem dimension {}",
                client.dimension(),
                problem.dimension
            )));
        }
        client.reset_numeric_state();
'''
new='''        if client_dimension != problem.dimension {
            return Err(SolveError::InvalidInput(format!(
                "prepared sparse client dimension {} does not match problem dimension {}",
                client_dimension,
                problem.dimension
            )));
        }
        validate_with_jvp_dense(problem, t_span, y0, opts, true)?;
        Ok(())
    }

    /// Recover symbolic storage on every ordinary return, including native Err.
    pub(crate) fn solve_prepared_sparse_recovering(
        problem: &Problem,
        t_span: (f64, f64),
        y0: &[f64],
        opts: &Options,
        mut client: SparseLuStageClient,
    ) -> (Result<Solution, SolveError>, SparseLuStageClient) {
        if let Err(error) =
            Self::validate_prepared_sparse(problem, t_span, y0, opts, client.dimension())
        {
            return (Err(error), client);
        }
        client.reset_numeric_state();
'''
edit(p,old,new)
old='''        let (mut sol, returned_box) = Self::solve_stage_client_internal(
            problem,
            t_span,
            y0,
            opts,
            wrapped,
            Some((colours, stored_entries, lu_path)),
            true,
        )?;
        drop(returned_box);
'''
new='''        let result = Self::solve_stage_client_internal(
            problem,
            t_span,
            y0,
            opts,
            wrapped,
            Some((colours, stored_entries, lu_path)),
            true,
        )
        .map(|(solution, returned_box)| {
            drop(returned_box);
            solution
        });
'''
edit(p,old,new)
old='''        returned.reset_numeric_state();
        if let DriverWork::SparseClient {
            colours: c,
            stored_entries: s,
            lu_path: p,
            ..
        } = &mut sol.stats.driver_work
        {
            *c = colours;
            *s = stored_entries;
            *p = lu_path;
        }
        Ok((sol, returned))
    }

    /// Opt-in stage linear-system solve'''
new='''        returned.reset_numeric_state();
        (result, returned)
    }

    /// Opt-in stage linear-system solve'''
edit(p,old,new)
old='''        let (entry_point, fast, partial, segments, returned_client) = if opts.dense_output {
            let dense_res = rodas5p_integrators::integrate_rodas5p_fast_client_dense_observed(
                &ode,
                client,
                t_span,
                y0,
                &adaptive,
                &component_atol,
            )
            .map_err(|e| driver_error(e, &guard))?;
            (
                "integrate_rodas5p_fast_client_dense_observed",
                dense_res.fast,
                dense_res.partial,
                Some(Extension::Fast(dense_res.segments)),
                None,
            )
'''
new='''        let (entry_point, fast, partial, segments, returned_client, interior) = if opts.dense_output {
            let (entry_point, dense_result) = match opts.interior_error {
                InteriorError::Off => (
                    "integrate_rodas5p_fast_client_dense_observed",
                    rodas5p_integrators::integrate_rodas5p_fast_client_dense_observed(
                        &ode, client, t_span, y0, &adaptive, &component_atol,
                    ),
                ),
                InteriorError::WFilteredEnforce => (
                    "integrate_rodas5p_fast_client_dense_observed_with_interior",
                    rodas5p_integrators::integrate_rodas5p_fast_client_dense_observed_with_interior(
                        &ode, client, t_span, y0, &adaptive, &component_atol,
                        FastInteriorControl::WFilteredEnforce,
                    ),
                ),
                InteriorError::Enforce => {
                    return Err(SolveError::Unsupported(Unsupported::PreparedSparseInteriorEnforce));
                }
            };
            let dense_res = dense_result.map_err(|e| driver_error(e, &guard))?;
            let interior = (opts.interior_error == InteriorError::WFilteredEnforce)
                .then_some((dense_res.interior, dense_res.segments.len()));
            (
                entry_point,
                dense_res.fast,
                dense_res.partial,
                Some(Extension::Fast(dense_res.segments)),
                None,
                interior,
            )
'''
edit(p,old,new)
old='''                Some(returned_client),
            )
        };

        let driver_work = match sparse_meta {
            Some((colours, stored_entries, lu_path)) => DriverWork::SparseClient {
                jacobian_reuses: fast.jacobian_reuses,
                client: SPARSE_LU_CLIENT_ID,
                lu_path,
                colours,
                stored_entries,
            },
'''
new='''                Some(returned_client),
                None,
            )
        };

        let driver_work = match sparse_meta {
            Some((colours, stored_entries, lu_path)) => match interior {
                Some((interior, segments)) => DriverWork::SparseClientDense {
                    jacobian_reuses: fast.jacobian_reuses,
                    client: SPARSE_LU_CLIENT_ID,
                    lu_path, colours, stored_entries,
                    interior: (&interior).into(),
                    segments,
                },
                None => DriverWork::SparseClient {
                    jacobian_reuses: fast.jacobian_reuses,
                    client: SPARSE_LU_CLIENT_ID,
                    lu_path, colours, stored_entries,
                },
            },
'''
edit(p,old,new)

p='crates/vigilode/src/routing_a2.rs'
old='''        let client = self
            .client
            .take()
            .ok_or_else(|| SolveError::InvalidInput("prepared sparse cache is empty".into()))?;
        let res = Rodas5p::solve_prepared_sparse(problem, t_span, y0, opts, client);
        match res {
            Ok((sol, mut returned)) => {
                returned.reset_numeric_state();
                self.client = Some(returned);
                Ok(sol)
            }
            Err(err) => Err(err),
        }
'''
new='''        let dimension = self.client.as_ref()
            .ok_or_else(|| SolveError::InvalidInput("prepared sparse cache is empty".into()))?
            .dimension();
        Rodas5p::validate_prepared_sparse(problem, t_span, y0, opts, dimension)?;
        let client = self.client.take().expect("preflight checked prepared client");
        let (result, mut returned) =
            Rodas5p::solve_prepared_sparse_recovering(problem, t_span, y0, opts, client);
        returned.reset_numeric_state();
        self.client = Some(returned);
        result
'''
edit(p,old,new)

p='crates/vigilode/src/api_policy.rs'
edit(p,'''/// Execute the caller's prepared sparse cache. Dense control is explicitly Off.''','''/// Execute the caller's prepared sparse cache. Retained output supports Off
/// and actual WFilteredEnforce; endpoints require Off.''')
old='''    require_off(family, request)?;
    let options_run = options_for(options, request)?;
    if !matches!(problem.jacobian, Jacobian::SparseJvp { .. })
'''
new='''    if matches!(request.output, OutputRequest::Endpoints)
        || request.interior_error == InteriorError::Enforce
    {
        require_off(family, request)?;
    }
    let options_run = options_for(options, request)?;
    if !matches!(problem.jacobian, Jacobian::SparseJvp { .. })
'''
edit(p,old,new)
edit('crates/vigilode/tests/api_policy_contracts.rs',
'''    for control in [InteriorError::WFilteredEnforce, InteriorError::Enforce] {''',
'''    for control in [InteriorError::Enforce] {''')
(root/'research/vigilode_evolution/20261204/accuracy/PATCH_RECEIPT.json').write_text(json.dumps(changed,indent=2)+'\n')
print(json.dumps({'changed':sorted(set(x['path'] for x in changed))},indent=2))
