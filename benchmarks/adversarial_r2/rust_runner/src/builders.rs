//! Public library of problem builders across all suites (A–E, including MOL)
//! for `VIGILODE-ADV-BENCH-R2-20261207` (`RL-N12`, contract item B7).
//!
//! Other runners (including `RL-N1`, `RL-N7`, `RL-N3`, and external verification
//! harnesses) can import `adv_r2_runner::builders::*` instead of duplicating
//! problem definitions.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use vigilode::coloring::SparsityPattern;
use vigilode::{CallbackError, Direction, Jacobian, Problem};

pub use crate::models::{CaseSpec, FixtureFile, PhysModel};
pub use crate::mol_suite::{export_all_mol_operators, run_vigilode_mol_case};

/// Load a `spec_fixtures.json` fixture bundle from disk.
pub fn load_fixtures(path: &Path) -> Result<FixtureFile, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))
}

/// Build a VigilODE `Problem` with dense Jacobian (and mass matrix if applicable).
pub fn build_vigilode_dense(model: &PhysModel) -> Problem {
    let m1 = Arc::new(model.clone());
    let m2 = Arc::clone(&m1);
    let m3 = Arc::clone(&m1);
    let mut p = Problem::new(model.n, move |t, y, dy| {
        m1.rhs(t, y, dy);
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(move |t, y, jac| {
        m2.jac_dense_row_major(t, y, jac);
        Ok(())
    }));
    if let Some(mass) = model.mass_matrix() {
        p = p.mass(mass);
    }
    if model.autonomous {
        p = p.autonomous();
    } else {
        p = p.time_derivative(move |t, y, out| {
            m3.df_dt(t, y, out);
            Ok(())
        });
    }
    p
}

/// Build a VigilODE `Problem` with finite-difference Jacobian (optionally banded).
pub fn build_vigilode_fd(model: &PhysModel, banded: bool) -> Problem {
    let m1 = Arc::new(model.clone());
    let m2 = Arc::clone(&m1);
    let mut p = Problem::new(model.n, move |t, y, dy| {
        m1.rhs(t, y, dy);
        Ok::<(), CallbackError>(())
    });
    if banded && let Some((ml, mu)) = model.is_banded() {
        p = p.banded(ml, mu);
    }
    if model.autonomous {
        p = p.autonomous();
    } else {
        p = p.time_derivative(move |t, y, out| {
            m2.df_dt(t, y, out);
            Ok(())
        });
    }
    p
}

/// Build a VigilODE `Problem` with analytic banded Jacobian.
pub fn build_vigilode_banded(model: &PhysModel) -> Result<Problem, String> {
    let (ml, mu) = model
        .is_banded()
        .ok_or_else(|| format!("case {} is not banded", model.id))?;
    let m1 = Arc::new(model.clone());
    let m2 = Arc::clone(&m1);
    let m3 = Arc::clone(&m1);
    let mut p = Problem::new(model.n, move |t, y, dy| {
        m1.rhs(t, y, dy);
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::banded(ml, mu, move |t, y, out| {
        m2.jac_banded_row_major(t, y, ml, mu, out);
        Ok(())
    }));
    if model.autonomous {
        p = p.autonomous();
    } else {
        p = p.time_derivative(move |t, y, out| {
            m3.df_dt(t, y, out);
            Ok(())
        });
    }
    Ok(p)
}

/// Build a VigilODE `Problem` with colored sparse JVP Jacobian and its `SparsityPattern`.
pub fn build_vigilode_sparse(model: &PhysModel) -> Result<(Problem, SparsityPattern), String> {
    let rows = model.sparsity_rows();
    let pattern = SparsityPattern::from_rows(model.n, &rows).map_err(|e| e.to_string())?;
    let m1 = Arc::new(model.clone());
    let m2 = Arc::clone(&m1);
    let m3 = Arc::clone(&m1);
    let mut p = Problem::new(model.n, move |t, y, dy| {
        m1.rhs(t, y, dy);
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::sparse_jvp(
        pattern.clone(),
        move |t, y, v, out| {
            m2.jvp(t, y, v, out);
            Ok(())
        },
    ));
    if model.autonomous {
        p = p.autonomous();
    } else {
        p = p.time_derivative(move |t, y, out| {
            m3.df_dt(t, y, out);
            Ok(())
        });
    }
    Ok((p, pattern))
}

/// Build a VigilODE `Problem` with matrix-free JVP Jacobian.
pub fn build_vigilode_jvp(model: &PhysModel) -> Problem {
    let m1 = Arc::new(model.clone());
    let m2 = Arc::clone(&m1);
    let m3 = Arc::clone(&m1);
    let mut p = Problem::new(model.n, move |t, y, dy| {
        m1.rhs(t, y, dy);
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::jvp(move |t, y, v, out| {
        m2.jvp(t, y, v, out);
        Ok(())
    }));
    if model.autonomous {
        p = p.autonomous();
    } else {
        p = p.time_derivative(move |t, y, out| {
            m3.df_dt(t, y, out);
            Ok(())
        });
    }
    p
}

/// Build a VigilODE `Problem` with sampled events attached for E4/E5.
pub fn build_vigilode_events(model: &PhysModel) -> Problem {
    let mut p = build_vigilode_dense(model);
    if model.id == "E4_high_freq_oscillator_events" {
        p = p.event(|_t, y| y[0] - 0.25, Direction::Either);
    } else if model.id == "E5_grazing_double_root_events" {
        p = p
            .event(|_t, y| (y[0] - 1.0) * (y[0] - 1.0), Direction::Either)
            .event(|_t, y| y[0] - 0.9999, Direction::Either);
    }
    p
}
