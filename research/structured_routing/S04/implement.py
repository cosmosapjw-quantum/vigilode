"""Apply minimal opt-in correction at the native U-form GMRES seam after observed red."""
from pathlib import Path
import hashlib
N=Path(__file__).resolve().parent;R=N.parents[2]
assert (N/'RED.exit').read_text().strip()=='101'
assert 'the exact inverse must be applied once per stage' in (N/'RED.stdout').read_text()
p=R/'crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs'
s=p.read_text()
def rep(a,b):
 global s
 assert s.count(a)==1,(a[:100],s.count(a))
 s=s.replace(a,b,1)
anchor='/// Work of the stage preconditioner in one integration (node UC-P2).'
rep(anchor,'''/// Actual work/disposition of the optional bounded S04 proposal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct DefectCorrectionStatistics {
    pub trials: u64,
    /// Direct admissions after one, two or three preconditioner applications.
    pub admitted: [u64; 3],
    pub warm_fallbacks: u64,
    pub cold_fallbacks: u64,
    pub applications: u64,
    pub residual_checks: u64,
}

#[derive(Clone, Default)]
struct DefectCorrectionWorkspace {
    coordinate: Vec<f64>,
    residual: Vec<f64>,
    warm_start: bool,
    statistics: DefectCorrectionStatistics,
}

impl DefectCorrectionWorkspace {
    // Solve in right-preconditioned coordinates v, with x = s P_unscaled^-1 v.
    // Reconstruct the actual physical iterate on every check. No residual,
    // coordinate or authority crosses a stage. Fallback retains only an
    // improving coordinate and ordinary GMRES rechecks it independently.
    #[allow(clippy::too_many_arguments)]
    fn propose(
        &mut self,
        op: &dyn LinearOperator,
        pc: &mut dyn StagePreconditioner,
        shift: f64,
        cap: u8,
        rhs: &[f64],
        config: &GmresConfig,
        output: &mut [f64],
        work: &mut StagePreconditionerWork,
        counters: &mut WorkCounters,
    ) -> CoreResult<Option<GmresIntoReport>> {
        self.warm_start = false;
        config.validate()?;
        if !rhs.iter().all(|x| x.is_finite()) {
            return Err(CoreError::NonFinite("defect correction RHS".into()));
        }
        let right_norm = safe_l2(rhs);
        let threshold = config.atol.max(config.rtol * right_norm);
        if !right_norm.is_finite() || !threshold.is_finite() {
            return Err(CoreError::InvalidInput("nonfinite defect correction target".into()));
        }
        let before = *counters;
        self.statistics.trials += 1;
        self.coordinate.clear();
        self.coordinate.extend_from_slice(rhs);
        self.residual.resize(rhs.len(), 0.0);
        let mut norm = right_norm;
        for j in 0..=cap {
            if j != 0 {
                for (v, r) in self.coordinate.iter_mut().zip(&self.residual) {
                    *v += r;
                }
            }
            if !self.coordinate.iter().all(|x| x.is_finite()) {
                self.statistics.cold_fallbacks += 1;
                return Ok(None);
            }
            output.copy_from_slice(&self.coordinate);
            self.statistics.applications += 1;
            work.applications += 1;
            counters.preconditioner_apps += 1;
            counters.preconditioner_vectors += 1;
            pc.apply(output)?;
            for x in output.iter_mut() {
                *x *= shift;
            }
            if !output.iter().all(|x| x.is_finite()) {
                return Err(CoreError::NonFinite("defect correction inverse action".into()));
            }
            self.statistics.residual_checks += 1;
            apply_counted(op, output, &mut self.residual, counters, ApplyCategory::Krylov)?;
            for (r, b) in self.residual.iter_mut().zip(rhs) {
                *r = b - *r;
            }
            norm = safe_l2(&self.residual);
            if norm.is_finite() && norm <= threshold {
                self.statistics.admitted[j as usize] += 1;
                counters.linear_solves += 1;
                return Ok(Some(GmresIntoReport {
                    residual_norm: norm,
                    relative_residual: norm / right_norm.max(f64::MIN_POSITIVE),
                    iterations: 0,
                    matvecs: counters.linear_matvecs - before.linear_matvecs,
                    preconditioner_apps: counters.preconditioner_apps - before.preconditioner_apps,
                    cycles: 0,
                    least_squares_solves: 0,
                    workspace_grew: false,
                    method: "s04-defect-correction",
                    initial_residual_norm: right_norm,
                }));
            }
        }
        self.warm_start = norm.is_finite() && norm < right_norm;
        if self.warm_start {
            self.statistics.warm_fallbacks += 1;
        } else {
            self.statistics.cold_fallbacks += 1;
        }
        Ok(None)
    }
}

'''+anchor)
rep('    preconditioner_scratch: Vec<f64>,\n}', '''    preconditioner_scratch: Vec<f64>,
    defect_corrections: u8,
    defect: DefectCorrectionWorkspace,
}''')
rep('''            preconditioner_work: self.preconditioner_work,
            preconditioner_scratch: Vec::new(),''','''            preconditioner_work: self.preconditioner_work,
            preconditioner_scratch: Vec::new(),
            defect_corrections: self.defect_corrections,
            defect: DefectCorrectionWorkspace::default(),''')
rep('''            preconditioner_work: StagePreconditionerWork::default(),
            preconditioner_scratch: Vec::new(),''','''            preconditioner_work: StagePreconditionerWork::default(),
            preconditioner_scratch: Vec::new(),
            defect_corrections: 0,
            defect: DefectCorrectionWorkspace::default(),''')
rep('''    /// S04 research scaffold (red test).
    pub fn set_defect_corrections(&mut self, cap: u8) -> CoreResult<()> {
        if cap > 2 { return Err(CoreError::InvalidInput("S04 cap".into())); }
        Ok(())
    }''','''    /// Research-only bounded proposal before the right-preconditioned GMRES.
    /// Zero disables it. One or two corrections follow the initial inverse
    /// application; the original residual target remains authoritative.
    pub fn set_defect_corrections(&mut self, cap: u8) -> CoreResult<()> {
        if cap > 2 {
            return Err(CoreError::InvalidInput("S04 cap must be 0, 1 or 2".into()));
        }
        self.defect_corrections = cap;
        Ok(())
    }

    pub fn defect_correction_statistics(&self) -> DefectCorrectionStatistics {
        self.defect.statistics
    }''')
rep('''        self.preconditioner_work = StagePreconditionerWork::default();
        if let Some(records)''','''        self.preconditioner_work = StagePreconditionerWork::default();
        self.defect.statistics = DefectCorrectionStatistics::default();
        if let Some(records)''')
rep('''        if self.stage_preconditioner.is_some()
            && (!self.gmres_into''','''        if self.defect_corrections != 0
            && (self.stage_preconditioner.is_none()
                || self.config.method != LinearMethod::Gmres
                || self.config.x0_strategy != InitialGuess::Zero)
        {
            return Err(CoreError::InvalidInput(
                "S04 correction requires the right-preconditioned zero-start GMRES slot".into(),
            ));
        }
        if self.stage_preconditioner.is_some()
            && (!self.gmres_into''')
rep('''                let proposal_report = if let Some(proposal) = self.directional_quadratic {''','''                let proposal_report = if self.defect_corrections != 0 {
                    self.defect.propose(
                        &shifted,
                        self.stage_preconditioner.as_mut().expect("validated slot").as_mut(),
                        preconditioner_shift,
                        self.defect_corrections,
                        &self.stage_rhs,
                        &gmres_config,
                        stage,
                        &mut self.preconditioner_work,
                        counters,
                    )?
                } else if let Some(proposal) = self.directional_quadratic {''')
rep('''                                &operator,
                                &self.stage_rhs,
                                None,
                                &gmres_config,''','''                                &operator,
                                &self.stage_rhs,
                                if self.defect_corrections != 0 && self.defect.warm_start {
                                    Some(&self.defect.coordinate)
                                } else {
                                    None
                                },
                                &gmres_config,''')
p.write_text(s)
p=R/'crates/rodas5p-integrators/src/lib.rs'
s=p.read_text();rep('    MfPreconditionedOptions, MfStageSolvePolicy, MfStageSolveRecord, MfStageSolveStatistics,','    DefectCorrectionStatistics, MfPreconditionedOptions, MfStageSolvePolicy, MfStageSolveRecord, MfStageSolveStatistics,')
p.write_text(s)
