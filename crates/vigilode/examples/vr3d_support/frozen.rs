use rodas5p_core::{CoreError, CoreResult, WorkCounters};
use rodas5p_integrators::{OdeProblem, ParallelExecution};
#[allow(dead_code)]
mod radau {
    include!("../../../../docs/vigilode_vr3d_static_common_w_20261129/RADAU_STATIC.rs");
}
#[allow(dead_code)]
mod gauss {
    include!("../../../../docs/vigilode_vr3d_static_common_w_20261129/GAUSS_STATIC.rs");
}
#[allow(dead_code)]
mod d6 {
    include!("../../../../docs/vigilode_vr3d_static_common_w_20261129/D6_STATIC.rs");
}
#[derive(Clone, Copy)]
pub struct Table {
    pub stages: usize,
    pub depth: usize,
    pub gamma: f64,
    pub a: &'static [f64],
    pub c: &'static [f64],
    pub b: &'static [f64],
    pub e: &'static [f64],
    pub digest: &'static str,
}
pub fn table(name: &str) -> Table {
    macro_rules! get {
        ($m:ident,$depth:expr) => {
            Table {
                stages: $m::N,
                depth: $depth,
                gamma: $m::SHIFT,
                a: $m::A.as_flattened(),
                c: $m::C.as_flattened(),
                b: &$m::B,
                e: &$m::E,
                digest: $m::BITS_SHA,
            }
        };
    }
    match name {
        "RADAU" => get!(radau, 5),
        "GAUSS" => get!(gauss, 5),
        "D6" => get!(d6, 6),
        _ => panic!("unknown table"),
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct Audit {
    pub checks: u64,
    pub violations: u64,
    pub max_ratio: f64,
    pub jvp_calls: u64,
}
pub struct Workspace {
    pub tab: Table,
    pub y_new: Vec<f64>,
    pub error: Vec<f64>,
    pub audit: Audit,
}
impl Workspace {
    pub fn new(p: &OdeProblem, tab: Table, _threads: usize) -> CoreResult<Self> {
        Ok(Self {
            tab,
            y_new: vec![0.; p.dimension],
            error: vec![0.; p.dimension],
            audit: Audit::default(),
        })
    }
    pub fn attempt(
        &mut self,
        _p: &OdeProblem,
        _t: f64,
        _y: &[f64],
        _h: f64,
        _atol: f64,
        _rtol: f64,
        _w: &mut WorkCounters,
        _audit: bool,
    ) -> CoreResult<f64> {
        Err(CoreError::InvalidInput(
            "missing native stage engine".into(),
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    fn problem(fatal: bool) -> OdeProblem {
        OdeProblem::new(
            "scalar",
            1,
            Arc::new(move |_, y, o| {
                if fatal && y[0] != 1. {
                    return Err(CoreError::FatalCallback("stage failure".into()));
                }
                o[0] = -2. * y[0];
                Ok(())
            }),
            None,
            None,
            Some(Arc::new(|_, _, v, o| {
                o[0] = -2. * v[0];
                Ok(())
            })),
            None,
            true,
            None,
            None,
        )
        .unwrap()
    }
    #[test]
    fn actual_frozen_d6_step_matches_exact_scalar_rational() {
        let p = problem(false);
        let mut w = WorkCounters::default();
        let mut a = Workspace::new(&p, table("D6"), 3).unwrap();
        let y = [1.];
        let h = 0.05_f64;
        let z = -2. * h;
        let r = (1. - z + z * z / 6. + 5. * z.powi(3) / 54.
            - z.powi(4) / 72.
            - 23. * z.powi(5) / 3240.)
            / (1. - z / 3.).powi(6);
        a.attempt(&p, 0., &y, h, 1e-8, 1e-5, &mut w, true)
            .expect("native frozen tableau must advance");
        assert!((a.y_new[0] - r).abs() < 2e-12);
        assert_eq!(w.rhs_calls, 16);
        assert_eq!(w.linear_solves, 16);
        assert_eq!(a.audit.checks, 16);
        assert_eq!(a.audit.violations, 0);
    }
    #[test]
    fn failed_layer_charges_all_attempted_callbacks() {
        let p = problem(true);
        let mut w = WorkCounters::default();
        let mut a = Workspace::new(&p, table("RADAU"), 3).unwrap();
        let y = [1.];
        let e = a
            .attempt(&p, 0., &y, 0.05, 1e-8, 1e-5, &mut w, true)
            .unwrap_err();
        assert!(matches!(e, CoreError::FatalCallback(_)));
        assert_eq!(w.rhs_calls, 4);
        assert_eq!(w.linear_solves, 1);
        assert_eq!(a.audit.checks, 1);
        assert_eq!(y, [1.]);
    }
}
