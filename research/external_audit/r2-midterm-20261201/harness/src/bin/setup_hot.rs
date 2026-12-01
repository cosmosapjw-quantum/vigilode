//! E5c: split setup vs hot-loop allocations for the greedy and the six-colour plan (N05 rule "no alloc regression except setup explicitly accounted").
#[path = "../../../../../../crates/vigilode/tests/uc_sphere_problems/mod.rs"]
mod uc_sphere_problems;
use r2_audit_harness::*;
use serde_json::json;
use std::sync::Arc;
use uc_sphere_problems::{Variable, field};
use vigilode::spatial::DiffusionGrid;
use vigilode::{Atol, Jacobian, Options, SparseLuPath, VigilODE};
use rodas5p_core::{WorkCounters, load_rodas5p_coefficients};
use rodas5p_integrators::{OdeProblem, StageLinearSystem, stage_clients::{SparseLuStageClient, assembly::SparsityPattern}};
#[global_allocator]
static GLOBAL: Audit = Audit;
fn main() {
    let a: Vec<String> = std::env::args().collect(); let (nt, np): (usize, usize) = (a[1].parse().unwrap(), a[2].parse().unwrap()); let six = a[3] == "six";
    let grid = DiffusionGrid::sphere(nt, np, 1.0, 1.0).unwrap(); let op = Variable::new(&grid, nt, np, 0.0, 1.5); let y0 = field(&grid, np); let n = y0.len();
    let p = op.problem(None); let f = p.rhs_fn().clone(); let Jacobian::Jvp(j) = p.jacobian_provider() else { panic!() }; let j = j.clone();
    let ode = OdeProblem::new("audit", n, Arc::new(move |t, y, o| f(t, y, o).map_err(|e| rodas5p_core::CoreError::InvalidInput(e.to_string()))), None, None, Some(Arc::new(move |t, y, v, o| j(t, y, v, o).map_err(|e| rodas5p_core::CoreError::InvalidInput(e.to_string())))), None, true, None, None).unwrap();
    let pat = grid.sparsity_pattern().unwrap(); let rows = (0..n).map(|i| pat.row(i).to_vec()).collect::<Vec<_>>(); let sp = SparsityPattern::from_rows(n, &rows).unwrap();
    count_begin();
    let mut client = if six { SparseLuStageClient::with_colouring(&sp, SparseLuPath::FlopThreshold, &grid.sphere_sparse_coloring().unwrap()).unwrap() } else { SparseLuStageClient::with_path(&sp, SparseLuPath::FlopThreshold).unwrap() };
    let setup = count_end();
    let gamma = load_rodas5p_coefficients().unwrap().gamma; let mut w = WorkCounters::default(); let mut b = vec![1.0; n];
    count_begin(); client.linearize(&ode, 0., &y0, &mut w).unwrap(); let lin = count_end();
    count_begin(); client.factor(1. / (gamma * 1e-2), &mut w).unwrap(); let fac = count_end();
    count_begin(); client.solve_in_place(&mut b, &mut w).unwrap(); let sol = count_end();
    count_begin(); for _ in 0..8 { client.factor(1. / (gamma * 1e-2), &mut w).unwrap(); } let fac8 = count_end();
    println!("{}", json!({"nt": nt, "np": np, "six": six, "colours": client.colours(), "setup(alloc,dealloc,realloc,bytes,peak)": setup, "linearize": lin, "first_factor": fac, "solve": sol, "next_8_factors": fac8, "jvp_per_linearization": w.jvp_calls}));
}
