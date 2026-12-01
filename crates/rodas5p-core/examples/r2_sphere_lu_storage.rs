//! Diagnostic replay of the pinned faer path and numeric storage, NOT
//! production instrumentation. Debug fields are intentionally version-bound.
use faer::dyn_stack::{MemBuffer, MemStack};
use faer::sparse::linalg::{
    SupernodalThreshold,
    lu::{LuRef, LuSymbolicParams, NumericLu, factorize_symbolic_lu},
};
use faer::sparse::{SparseColMatRef, SymbolicSparseColMatRef};
use faer::{Conj, MatMut, Par};
use rodas5p_core::{SparseDirectSolver, SparseLuPath, WorkCounters};
use serde_json::{Value, json};
fn nums(v: &Value) -> Vec<f64> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap())
        .collect()
}
fn ints(v: &Value) -> Vec<usize> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_u64().unwrap() as usize)
        .collect()
}
fn field<'a>(debug: &'a str, name: &str) -> &'a str {
    let token = format!("{name}: [");
    let (_, suffix) = debug.split_once(&token).expect("pinned faer debug field");
    suffix.split_once(']').expect("flat debug vector").0
}
fn count(debug: &str, name: &str) -> usize {
    let s = field(debug, name);
    if s.trim().is_empty() {
        0
    } else {
        s.split(',').count()
    }
}
fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: r2_sphere_lu_storage LU_INPUTS.json");
    let doc: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    for row in doc["rows"].as_array().unwrap() {
        let nt = row["nt"].as_u64().unwrap();
        let np = row["np"].as_u64().unwrap();
        assert!((nt, np) == (16, 32) || (nt, np) == (32, 64));
        let n = row["n"].as_u64().unwrap() as usize;
        let ptr = ints(&row["col_ptr"]);
        let idx = ints(&row["row_idx"]);
        let val = nums(&row["values"]);
        let sym = SymbolicSparseColMatRef::new_checked(n, n, &ptr, None, &idx);
        let params = LuSymbolicParams {
            supernodal_flop_ratio_threshold: SupernodalThreshold(
                rodas5p_core::SPARSE_LU_FLOPS_PER_ENTRY / 40.,
            ),
            ..Default::default()
        };
        let symbolic = factorize_symbolic_lu(sym, params).unwrap();
        let sd = format!("{symbolic:?}");
        let actual = if sd.starts_with("SymbolicLu { raw: Supernodal(") {
            "supernodal"
        } else if sd.starts_with("SymbolicLu { raw: Simplicial {") {
            "simplicial"
        } else {
            panic!("unexpected pinned symbolic Debug")
        };
        let par = Par::Seq;
        let mut ns =
            MemBuffer::new(symbolic.factorize_numeric_lu_scratch::<f64>(par, Default::default()));
        let mut ss = MemBuffer::new(symbolic.solve_in_place_scratch::<f64>(1, par));
        let mut numeric = NumericLu::new();
        symbolic
            .factorize_numeric_lu(
                &mut numeric,
                SparseColMatRef::new(sym, &val),
                par,
                MemStack::new(&mut ns),
                Default::default(),
            )
            .unwrap();
        let nd = format!("{numeric:?}");
        assert!(nd.starts_with(if actual == "supernodal" {
            "NumericLu { raw: Supernodal("
        } else {
            "NumericLu { raw: Simplicial("
        }));
        let (upper, row_upper) = if actual == "supernodal" {
            ("ut_val", "ut_row_idx")
        } else {
            ("u_val", "u_row_idx")
        };
        let l = count(&nd, "l_val");
        let u = count(&nd, upper);
        let li = count(&nd, "l_row_idx");
        let ui = count(&nd, row_upper);
        let b = (0..n)
            .map(|i| 1. + (i % 13) as f64 / 16.)
            .collect::<Vec<_>>();
        let mut x = b.clone();
        let mut y = b.clone();
        let f = LuRef::new_unchecked(&symbolic, &numeric);
        f.solve_in_place_with_conj(
            Conj::No,
            MatMut::from_column_major_slice_mut(&mut x, n, 1),
            par,
            MemStack::new(&mut ss),
        );
        // Compare the pinned actual core wrapper on exactly the same represented CSC.
        let mut solver = SparseDirectSolver::try_new_symbolic_with_path(
            n,
            &ptr,
            &idx,
            SparseLuPath::FlopThreshold,
        )
        .unwrap();
        let mut w = WorkCounters::default();
        solver.refactorize(&ptr, &idx, &val, &mut w).unwrap();
        solver.solve_in_place(&mut y, &mut w).unwrap();
        assert!(x.iter().zip(&y).all(|(a, b)| a.to_bits() == b.to_bits()));
        let mut r = b.clone();
        for j in 0..n {
            for k in ptr[j]..ptr[j + 1] {
                r[idx[k]] -= val[k] * x[j];
            }
        }
        let rel = r.iter().map(|x| x.abs()).fold(0., f64::max)
            / b.iter().map(|x| x.abs()).fold(0., f64::max);
        assert!(rel < 1e-9);
        println!(
            "R5_LU {}",
            json!({"nt":nt,"np":np,"h":row["h"],"n":n,"input_nnz":idx.len(),"requested":"FlopThreshold","selected":actual,"numeric_l_value_slots":l,"numeric_u_value_slots":u,"numeric_l_index_slots":li,"numeric_u_index_slots":ui,"numeric_value_bytes":8*(l+u),"factor_storage_ratio":(l+u)as f64/idx.len()as f64,"factor_scratch_bytes":ns.len(),"solve_scratch_bytes":ss.len(),"wrapper_solution_bit_parity":true,"relative_residual_inf":rel,"scope":"source-compatible faer 0.24.4 replay of actual initial J at two shifts; Debug vector lengths, incl padding/reserved length, not logical nnz, not live per-attempt telemetry"})
        );
    }
}
