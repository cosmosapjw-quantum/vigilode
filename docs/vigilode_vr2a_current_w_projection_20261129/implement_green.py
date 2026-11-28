from pathlib import Path
import subprocess
# The observed behavior red must precede the integration changes.
d=Path('docs/vigilode_vr2a_current_w_projection_20261129')
assert (d/'red.exit').read_text().strip()=='101'
assert 'projection must reach real stage driver' in (d/'red.log').read_text()
p=Path('crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs')
s=p.read_text()
def rep(a,b):
    global s
    assert s.count(a)==1,(a,s.count(a));s=s.replace(a,b,1)
rep('use std::sync::{Arc, Mutex};','''#[path = "current_w_projection.rs"]
mod current_w_projection;
use current_w_projection::CurrentWProjection;

use std::sync::{Arc, Mutex};''')
rep('    current_w_projection: Option<(usize, f64)>,','    current_w_projection: Option<CurrentWProjection>,')
rep('            current_w_projection: self.current_w_projection,','            current_w_projection: self.current_w_projection.clone(),')
rep('        self.current_w_projection = config;','''        self.current_w_projection = config.map(|(rank, eta)| CurrentWProjection::new(self.n, rank, eta));''')
rep('    /// Accessor for the active shared Krylov basis, if configured.','''    /// Retained heap bytes of the opt-in projection workspace (not peak memory).
    pub fn current_w_projection_bytes(&self) -> usize {
        self.current_w_projection.as_ref().map_or(0, CurrentWProjection::bytes)
    }

    /// Accessor for the active shared Krylov basis, if configured.''')
rep('''        validate_strict(problem, &self.config)?;
        if self.directional_quadratic.is_some()''','''        validate_strict(problem, &self.config)?;
        if let Some(projection) = self.current_w_projection.as_mut() {
            if !self.gmres_into
                || self.config.method != LinearMethod::Gmres
                || self.config.preconditioner != PreconditionerKind::None
                || self.config.x0_strategy != InitialGuess::Zero
                || self.stage_solve_policy != MfStageSolvePolicy::ColumnTested
                || self.stage_target.policy != StageTargetPolicy::Legacy
                || self.shared_basis.is_some()
                || self.directional_quadratic.is_some()
            {
                return Err(CoreError::InvalidInput("current-W projection requires zero-start P1, Legacy target, no other proposal or preconditioner".into()));
            }
            // No pair crosses an attempt (including rejected retries or changes of h).
            projection.reset();
        }
        if self.directional_quadratic.is_some()''')
rep('''                let proposal_report = if let Some(proposal) = self.directional_quadratic {''','''                let x0 = if let Some(projection) = self.current_w_projection.as_mut() {
                    if projection.propose(&shifted, &self.stage_rhs, counters)? {
                        Some(projection.candidate())
                    } else {
                        x0
                    }
                } else {
                    x0
                };
                let proposal_report = if let Some(proposal) = self.directional_quadratic {''')
rep('''                        failed_confirmations,
                    });
                }
                continue;
            }
            let x0 = match self.start_policy''','''                        failed_confirmations,
                    });
                }
                if i + 1 < s {
                    if let Some(projection) = self.current_w_projection.as_mut() {
                        projection.insert(&shifted, stage, counters)?;
                    }
                }
                continue;
            }
            let x0 = match self.start_policy''')
p.write_text(s)
