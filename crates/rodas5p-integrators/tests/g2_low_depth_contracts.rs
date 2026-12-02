//! Contract tests for Dual-Track G2 constructive low-depth exact-J ROW drivers.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rodas5p_core::{CoreError, CoreResult, LinearSolverConfig, WorkCounters, safe_l2};
use rodas5p_integrators::{
    AdaptiveStepConfig, DriverStopReason, LowDepthRowConfig, LowDepthRowFastWorkspace,
    LowDepthRowKind, LowDepthRowTableau, OdeProblem, OutputSchedule, PhysicalKrylovConfig,
    RoutingOptions, StagePreconditioner,
};

struct ThreadCountingAlloc;

thread_local! {
    static COUNT_THIS_THREAD: Cell<bool> = const { Cell::new(false) };
}

static THREAD_ALLOCS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for ThreadCountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNT_THIS_THREAD.try_with(|c| c.get()).unwrap_or(false) {
            THREAD_ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if COUNT_THIS_THREAD.try_with(|c| c.get()).unwrap_or(false) {
            THREAD_ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if COUNT_THIS_THREAD.try_with(|c| c.get()).unwrap_or(false) {
            THREAD_ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL_ALLOC: ThreadCountingAlloc = ThreadCountingAlloc;

fn count_allocs_on_thread<T>(f: impl FnOnce() -> T) -> (T, usize) {
    // Prime TLS slot before enabling counting.
    COUNT_THIS_THREAD.with(|c| c.set(false));
    let before = THREAD_ALLOCS.load(Ordering::SeqCst);
    COUNT_THIS_THREAD.with(|c| c.set(true));
    let out = f();
    COUNT_THIS_THREAD.with(|c| c.set(false));
    let after = THREAD_ALLOCS.load(Ordering::SeqCst);
    (out, after.saturating_sub(before))
}

#[derive(Clone, Copy)]
struct C64(f64, f64);

impl C64 {
    fn add(self, o: Self) -> Self {
        Self(self.0 + o.0, self.1 + o.1)
    }
    fn sub(self, o: Self) -> Self {
        Self(self.0 - o.0, self.1 - o.1)
    }
    fn mul(self, o: Self) -> Self {
        Self(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0)
    }
    fn scale(self, s: f64) -> Self {
        Self(self.0 * s, self.1 * s)
    }
    fn div(self, o: Self) -> Self {
        let denom = o.0 * o.0 + o.1 * o.1;
        Self(
            (self.0 * o.0 + self.1 * o.1) / denom,
            (self.1 * o.0 - self.0 * o.1) / denom,
        )
    }
    fn abs(self) -> f64 {
        self.0.hypot(self.1)
    }
    fn exp(self) -> Self {
        let e = self.0.exp();
        let (s, c) = self.1.sin_cos();
        Self(e * c, e * s)
    }
}

fn eval_stability_functions(tab: &LowDepthRowTableau, z: C64) -> (C64, C64) {
    let s = tab.stages;
    let mut u = vec![C64(0.0, 0.0); s];
    let denom = C64(1.0, 0.0).sub(z.scale(tab.gamma));
    for i in 0..s {
        let mut y_stage = C64(1.0, 0.0);
        for (&uj, &aij) in u[..i].iter().zip(&tab.a[i][..i]) {
            if aij != 0.0 {
                y_stage = y_stage.add(uj.scale(aij));
            }
        }
        let mut rhs = z.scale(tab.gamma).mul(y_stage);
        for (&uj, &cij) in u[..i].iter().zip(&tab.c_matrix[i][..i]) {
            if cij != 0.0 {
                rhs = rhs.add(uj.scale(tab.gamma * cij));
            }
        }
        u[i] = rhs.div(denom);
    }
    let mut r_main = C64(1.0, 0.0);
    let mut r_emb = C64(1.0, 0.0);
    for ((&uj, &bm), &be) in u.iter().zip(tab.b_main).zip(tab.b_embedded) {
        r_main = r_main.add(uj.scale(bm));
        r_emb = r_emb.add(uj.scale(be));
    }
    (r_main, r_emb)
}

#[test]
fn exact_scalar_order_and_stability_for_both_g2_tableaus() {
    for (kind, order_main, order_emb, rho_emb_expected) in [
        (LowDepthRowKind::Row54S6D5, 5_usize, 4_usize, -0.25_f64),
        (LowDepthRowKind::Row43S5D4Pr3, 4_usize, 3_usize, -0.15_f64),
    ] {
        let tab = kind.tableau();

        // Scalar order check via z = 0.2, 0.1, 0.05 (real & imaginary).
        let zs = [0.2_f64, 0.1, 0.05];
        let mut main_errs = Vec::new();
        let mut emb_errs = Vec::new();
        for &z in &zs {
            let cz = C64(0.0, z);
            let (rm, re) = eval_stability_functions(tab, cz);
            let exact = cz.exp();
            main_errs.push(rm.sub(exact).abs());
            emb_errs.push(re.sub(exact).abs());
        }
        for k in 0..2 {
            let slope_main = (main_errs[k] / main_errs[k + 1]).log2();
            let slope_emb = (emb_errs[k] / emb_errs[k + 1]).log2();
            assert!(
                slope_main >= (order_main as f64) + 0.85,
                "{}: main scalar order slope {slope_main} < {}",
                tab.id,
                order_main + 1
            );
            assert!(
                slope_emb >= (order_emb as f64) + 0.85,
                "{}: embedded scalar order slope {slope_emb} < {}",
                tab.id,
                order_emb + 1
            );
        }

        // L-stability of main and A-stability of embedded at z = -1e9.
        let (r_inf_main, r_inf_emb) = eval_stability_functions(tab, C64(-1.0e9, 0.0));
        assert!(
            r_inf_main.abs() < 1.0e-7,
            "{}: |R(-1e9)| = {} >= 1e-7",
            tab.id,
            r_inf_main.abs()
        );
        assert!(
            (r_inf_emb.0 - rho_emb_expected).abs() < 1.0e-7 && r_inf_emb.1.abs() < 1.0e-12,
            "{}: R_hat(-1e9) = ({}, {}) != {rho_emb_expected}",
            tab.id,
            r_inf_emb.0,
            r_inf_emb.1
        );

        // Imaginary-axis A-stability across a dense 500-point grid y in [0, 1e4].
        for k in 0..=500 {
            let y = if k == 0 {
                0.0
            } else {
                10.0_f64.powf(-4.0 + 8.0 * (k as f64) / 500.0)
            };
            let (rm, re) = eval_stability_functions(tab, C64(0.0, y));
            assert!(
                rm.abs() <= 1.0 + 1.0e-12,
                "{}: |R(i*{y})| = {} > 1",
                tab.id,
                rm.abs()
            );
            assert!(
                re.abs() <= 1.0 + 1.0e-12,
                "{}: |R_hat(i*{y})| = {} > 1",
                tab.id,
                re.abs()
            );
        }
    }
}

struct NonautNonlinear3d;

impl NonautNonlinear3d {
    fn exact(t: f64) -> [f64; 3] {
        [
            1.0 + 0.3 * (2.0 * t).sin(),
            0.7 * (3.0 * t).cos() + 0.5,
            (-0.8 * t).exp() + 0.2 * t.sin(),
        ]
    }
    fn dexact(t: f64) -> [f64; 3] {
        [
            0.6 * (2.0 * t).cos(),
            -2.1 * (3.0 * t).sin(),
            -0.8 * (-0.8 * t).exp() + 0.2 * t.cos(),
        ]
    }
    fn d2exact(t: f64) -> [f64; 3] {
        [
            -1.2 * (2.0 * t).sin(),
            -6.3 * (3.0 * t).cos(),
            0.64 * (-0.8 * t).exp() - 0.2 * t.sin(),
        ]
    }
    fn rhs(t: f64, y: &[f64], out: &mut [f64]) {
        let ys = Self::exact(t);
        let dys = Self::dexact(t);
        let e0 = y[0] - ys[0];
        let e1 = y[1] - ys[1];
        let e2 = y[2] - ys[2];
        out[0] = dys[0] - 2.0 * e0 - 0.5 * (y[0] * y[0] - ys[0] * ys[0]) + 0.4 * t.cos() * e1;
        out[1] = dys[1] - 3.0 * e1 - 0.3 * (y[0] * y[1] - ys[0] * ys[1])
            + 0.25 * (y[2] * y[2] - ys[2] * ys[2]);
        out[2] = dys[2] - 4.0 * e2 + 0.6 * t.sin() * e0 - 0.2 * (y[2].powi(3) - ys[2].powi(3));
    }
    fn jvp(t: f64, y: &[f64], v: &[f64], out: &mut [f64]) {
        out[0] = (-2.0 - y[0]) * v[0] + 0.4 * t.cos() * v[1];
        out[1] = -0.3 * y[1] * v[0] + (-3.0 - 0.3 * y[0]) * v[1] + 0.5 * y[2] * v[2];
        out[2] = 0.6 * t.sin() * v[0] + (-4.0 - 0.6 * y[2] * y[2]) * v[2];
    }
    fn df_dt(t: f64, y: &[f64], out: &mut [f64]) {
        let ys = Self::exact(t);
        let dys = Self::dexact(t);
        let d2ys = Self::d2exact(t);
        let e0 = y[0] - ys[0];
        let e1 = y[1] - ys[1];
        out[0] =
            d2ys[0] + 2.0 * dys[0] + ys[0] * dys[0] - 0.4 * t.sin() * e1 - 0.4 * t.cos() * dys[1];
        out[1] =
            d2ys[1] + 3.0 * dys[1] + 0.3 * (dys[0] * ys[1] + ys[0] * dys[1]) - 0.5 * ys[2] * dys[2];
        out[2] = d2ys[2] + 4.0 * dys[2] + 0.6 * t.cos() * e0 - 0.6 * t.sin() * dys[0]
            + 0.6 * ys[2] * ys[2] * dys[2];
    }
    fn problem() -> OdeProblem {
        OdeProblem::new(
            "nonaut-nonlinear-3d",
            3,
            Arc::new(|t: f64, y: &[f64], out: &mut [f64]| {
                Self::rhs(t, y, out);
                Ok(())
            }),
            None,
            None,
            Some(Arc::new(|t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                Self::jvp(t, y, v, out);
                Ok(())
            })),
            Some(Arc::new(|t: f64, y: &[f64], out: &mut [f64]| {
                Self::df_dt(t, y, out);
                Ok(())
            })),
            false,
            None,
            None,
        )
        .expect("nonaut-nonlinear-3d")
    }
}

fn tight_linear() -> LinearSolverConfig {
    LinearSolverConfig {
        rtol: 1.0e-13,
        atol: 1.0e-15,
        ..RoutingOptions::default().matrix_free
    }
}

#[test]
fn nonautonomous_nonlinear_3d_order_and_embedded_distinctness() {
    let prob = NonautNonlinear3d::problem();
    let tf = 0.4;
    let y0 = NonautNonlinear3d::exact(0.0);
    let y_ref = NonautNonlinear3d::exact(tf);
    let cfg = LowDepthRowConfig {
        linear: tight_linear(),
        ..LowDepthRowConfig::default()
    };

    for (kind, min_global_slope, min_emb_local_slope) in [
        (LowDepthRowKind::Row54S6D5, 4.85_f64, 4.85_f64),
        (LowDepthRowKind::Row43S5D4Pr3, 3.85_f64, 3.85_f64),
    ] {
        let mut ws = LowDepthRowFastWorkspace::new(&prob, kind, &cfg).unwrap();
        let steps_list = [8_usize, 16, 32, 64];
        let mut global_errs = Vec::new();
        for &n_steps in &steps_list {
            let (ym, ye, _work, stats) = ws
                .integrate_fixed_steps(&prob, (0.0, tf), &y0, n_steps)
                .unwrap();
            assert_eq!(
                stats.max_executed_depth_per_attempt,
                kind.tableau().critical_depth
            );
            assert_ne!(ym, ye, "{}: main and embedded must be distinct", kind.id());
            let err: Vec<f64> = ym.iter().zip(&y_ref).map(|(a, b)| a - b).collect();
            global_errs.push(safe_l2(&err));
        }
        for k in 0..(steps_list.len() - 1) {
            let slope = (global_errs[k] / global_errs[k + 1]).log2();
            assert!(
                slope >= min_global_slope,
                "{}: nonaut nonlinear global slope {slope} < {min_global_slope} (errs={global_errs:?})",
                kind.id()
            );
        }

        // Single-step local error check for embedded order p_emb + 1 from exact state at t=0.1.
        let t_start = 0.1;
        let y_start = NonautNonlinear3d::exact(t_start);
        let hs = [0.02_f64, 0.01, 0.005];
        let mut emb_local_errs = Vec::new();
        for &h in &hs {
            let mut counters = WorkCounters::default();
            ws.attempt(
                &prob,
                t_start,
                &y_start,
                h,
                true,
                1e-12,
                1e-12,
                &mut counters,
            )
            .unwrap();
            let y_ex = NonautNonlinear3d::exact(t_start + h);
            let emb_err: Vec<f64> = ws
                .y_embedded()
                .iter()
                .zip(&y_ex)
                .map(|(a, b)| a - b)
                .collect();
            emb_local_errs.push(safe_l2(&emb_err));
        }
        for k in 0..(hs.len() - 1) {
            let slope = (emb_local_errs[k] / emb_local_errs[k + 1]).log2();
            assert!(
                slope >= min_emb_local_slope,
                "{}: embedded local slope {slope} < {min_emb_local_slope} (errs={emb_local_errs:?})",
                kind.id()
            );
        }
    }
}

#[test]
fn stiff_prothero_robinson_convergence() {
    let make_pr = |lambda: f64| {
        OdeProblem::new(
            "prothero-robinson",
            1,
            Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
                out[0] = lambda * (y[0] - t.sin()) + t.cos();
                Ok(())
            }),
            None,
            None,
            Some(Arc::new(
                move |_t: f64, _y: &[f64], v: &[f64], out: &mut [f64]| {
                    out[0] = lambda * v[0];
                    Ok(())
                },
            )),
            Some(Arc::new(move |t: f64, _y: &[f64], out: &mut [f64]| {
                out[0] = -lambda * t.cos() - t.sin();
                Ok(())
            })),
            false,
            None,
            None,
        )
        .unwrap()
    };

    let tf = 0.4_f64;
    let y0 = [0.0_f64];
    let exact_tf = tf.sin();
    let cfg = LowDepthRowConfig {
        linear: tight_linear(),
        ..LowDepthRowConfig::default()
    };

    // 1. At lam = -1e5, both methods decrease error monotonically and PR3-scoped cand2 beats cand1 by >20x.
    let prob_1e5 = make_pr(-1.0e5);
    let mut ws1_1e5 =
        LowDepthRowFastWorkspace::new(&prob_1e5, LowDepthRowKind::Row54S6D5, &cfg).unwrap();
    let mut ws2_1e5 =
        LowDepthRowFastWorkspace::new(&prob_1e5, LowDepthRowKind::Row43S5D4Pr3, &cfg).unwrap();
    let steps_1e5 = [8_usize, 16, 32, 64];
    let mut errs1_1e5 = Vec::new();
    let mut errs2_1e5 = Vec::new();
    for &n_steps in &steps_1e5 {
        let (ym1, _, _, _) = ws1_1e5
            .integrate_fixed_steps(&prob_1e5, (0.0, tf), &y0, n_steps)
            .unwrap();
        let (ym2, _, _, _) = ws2_1e5
            .integrate_fixed_steps(&prob_1e5, (0.0, tf), &y0, n_steps)
            .unwrap();
        errs1_1e5.push((ym1[0] - exact_tf).abs());
        errs2_1e5.push((ym2[0] - exact_tf).abs());
    }
    for k in 0..(steps_1e5.len() - 1) {
        assert!(
            errs1_1e5[k + 1] < errs1_1e5[k],
            "cand1 PR 1e5 error did not decrease: {errs1_1e5:?}"
        );
        assert!(
            errs2_1e5[k + 1] < errs2_1e5[k],
            "cand2 PR 1e5 error did not decrease: {errs2_1e5:?}"
        );
        let slope1 = (errs1_1e5[k] / errs1_1e5[k + 1]).log2();
        assert!(slope1 >= 0.95, "cand1 stiff PR 1e5 slope {slope1} < 0.95");
    }
    assert!(
        errs2_1e5[0] * 20.0 < errs1_1e5[0],
        "PR3-scoped cand2 should beat cand1 by >20x at lam=-1e5: cand2={} vs cand1={}",
        errs2_1e5[0],
        errs1_1e5[0]
    );

    // 2. Deep stiff limit lam = -1e9 (where O(h/|lam|) << O(h^4)): cand2 achieves stiff global slope >= 2.85.
    let prob_1e9 = make_pr(-1.0e9);
    let mut ws1_1e9 =
        LowDepthRowFastWorkspace::new(&prob_1e9, LowDepthRowKind::Row54S6D5, &cfg).unwrap();
    let mut ws2_1e9 =
        LowDepthRowFastWorkspace::new(&prob_1e9, LowDepthRowKind::Row43S5D4Pr3, &cfg).unwrap();
    let steps_1e9 = [4_usize, 8, 16];
    let mut errs1_1e9 = Vec::new();
    let mut errs2_1e9 = Vec::new();
    for &n_steps in &steps_1e9 {
        let (ym1, _, _, _) = ws1_1e9
            .integrate_fixed_steps(&prob_1e9, (0.0, tf), &y0, n_steps)
            .unwrap();
        let (ym2, _, _, _) = ws2_1e9
            .integrate_fixed_steps(&prob_1e9, (0.0, tf), &y0, n_steps)
            .unwrap();
        errs1_1e9.push((ym1[0] - exact_tf).abs());
        errs2_1e9.push((ym2[0] - exact_tf).abs());
    }
    for k in 0..(steps_1e9.len() - 1) {
        assert!(
            errs2_1e9[k + 1] < errs2_1e9[k],
            "cand2 PR 1e9 error did not decrease: {errs2_1e9:?}"
        );
        let slope2 = (errs2_1e9[k] / errs2_1e9[k + 1]).log2();
        assert!(
            slope2 >= 2.85,
            "cand2 stiff PR 1e9 slope {slope2} < 2.85 (errs={errs2_1e9:?})"
        );
        assert!(
            errs1_1e9[k + 1] < errs1_1e9[k],
            "cand1 PR 1e9 error did not decrease: {errs1_1e9:?}"
        );
        let slope1 = (errs1_1e9[k] / errs1_1e9[k + 1]).log2();
        assert!(slope1 >= 0.95, "cand1 stiff PR 1e9 slope {slope1} < 0.95");
    }
}

#[test]
fn exact_j_vs_perturbed_w_negative_control() {
    // Perturb J -> T = 0.5 * J while keeping exact RHS and df_dt.
    // An exact-J ROW5(4) method must suffer severe order loss (order < 2.5).
    let prob = OdeProblem::new(
        "nonaut-nonlinear-3d-perturbed-w",
        3,
        Arc::new(|t: f64, y: &[f64], out: &mut [f64]| {
            NonautNonlinear3d::rhs(t, y, out);
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(|t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            NonautNonlinear3d::jvp(t, y, v, out);
            for x in out.iter_mut() {
                *x *= 0.5;
            }
            Ok(())
        })),
        Some(Arc::new(|t: f64, y: &[f64], out: &mut [f64]| {
            NonautNonlinear3d::df_dt(t, y, out);
            Ok(())
        })),
        false,
        None,
        None,
    )
    .unwrap();

    let tf = 0.4;
    let y0 = NonautNonlinear3d::exact(0.0);
    let y_ref = NonautNonlinear3d::exact(tf);
    let cfg = LowDepthRowConfig {
        linear: tight_linear(),
        ..LowDepthRowConfig::default()
    };
    let mut ws = LowDepthRowFastWorkspace::new(&prob, LowDepthRowKind::Row54S6D5, &cfg).unwrap();
    let mut errs = Vec::new();
    for &n_steps in &[8_usize, 16, 32, 64] {
        let (ym, _, _, _) = ws
            .integrate_fixed_steps(&prob, (0.0, tf), &y0, n_steps)
            .unwrap();
        let diff: Vec<f64> = ym.iter().zip(&y_ref).map(|(a, b)| a - b).collect();
        errs.push(safe_l2(&diff));
    }
    let last_slope = (errs[2] / errs[3]).log2();
    assert!(
        last_slope < 2.5,
        "perturbed-W negative control unexpectedly retained high order {last_slope} (errs={errs:?})"
    );
}

struct DiagonalPc {
    d: Vec<f64>,
    shift: f64,
}

impl DiagonalPc {
    fn boxed(d: Vec<f64>) -> Box<dyn StagePreconditioner> {
        Box::new(Self { d, shift: f64::NAN })
    }
}

impl StagePreconditioner for DiagonalPc {
    fn dimension(&self) -> usize {
        self.d.len()
    }
    fn id(&self) -> &'static str {
        "g2-test-diagonal-pc"
    }
    fn prepare(&mut self, shift: f64) -> CoreResult<()> {
        if !shift.is_finite()
            || self
                .d
                .iter()
                .any(|d| !(shift - d).is_finite() || shift == *d)
        {
            return Err(CoreError::LinearSolve("invalid shift".into()));
        }
        self.shift = shift;
        Ok(())
    }
    fn apply(&mut self, x: &mut [f64]) -> CoreResult<()> {
        for (v, d) in x.iter_mut().zip(&self.d) {
            *v /= self.shift - d;
        }
        Ok(())
    }
    fn fork(&self) -> Box<dyn StagePreconditioner> {
        Box::new(Self {
            d: self.d.clone(),
            shift: f64::NAN,
        })
    }
}

#[test]
fn adaptive_rejections_finite_failure_depth_and_pc_exact_exit() {
    // 1. Adaptive rejections + state reuse + depth_stats on NonautNonlinear3d.
    let prob = NonautNonlinear3d::problem();
    let y0 = NonautNonlinear3d::exact(0.0);
    let tf = 0.4;
    let y_ref = NonautNonlinear3d::exact(tf);
    let adaptive = AdaptiveStepConfig {
        atol: 1.0e-10,
        rtol: 1.0e-8,
        initial_step: 0.39, // Deliberately large to trigger step rejections and state reuse
        max_attempts: 2_000,
        ..AdaptiveStepConfig::default()
    };
    let schedule = OutputSchedule::new(vec![0.0, tf]).unwrap();
    let cfg = LowDepthRowConfig::default();

    for (kind, expected_depth, expected_stages) in [
        (LowDepthRowKind::Row54S6D5, 5_usize, 6_usize),
        (LowDepthRowKind::Row43S5D4Pr3, 4_usize, 5_usize),
    ] {
        let mut ws = LowDepthRowFastWorkspace::new(&prob, kind, &cfg).unwrap();
        let res = ws
            .integrate_observed(&prob, (0.0, tf), &y0, &adaptive, &schedule)
            .unwrap();
        assert!(res.observed.success, "{}: adaptive run failed", kind.id());
        assert!(
            res.rejected_steps > 0 && res.state_reuses > 0,
            "{}: expected rejections and reuses, got rejected={}, reuses={}",
            kind.id(),
            res.rejected_steps,
            res.state_reuses
        );
        assert_eq!(res.depth_stats.theoretical_critical_depth, expected_depth);
        assert_eq!(res.depth_stats.stages_per_attempt, expected_stages);
        assert_eq!(
            res.depth_stats.max_executed_depth_per_attempt,
            expected_depth
        );
        assert_eq!(
            res.depth_stats.total_executed_levels,
            res.depth_stats.attempts_executed * (expected_depth as u64)
        );
        assert_eq!(res.depth_stats.fallback_attempts, 0);
        let y_end = res.observed.y.last().unwrap();
        let err: Vec<f64> = y_end.iter().zip(&y_ref).map(|(a, b)| a - b).collect();
        assert!(
            safe_l2(&err) < 1.0e-6,
            "{}: accuracy error {}",
            kind.id(),
            safe_l2(&err)
        );
    }

    // 2. Tiny max_attempts partial retention.
    let tiny_adaptive = AdaptiveStepConfig {
        atol: 1.0e-10,
        rtol: 1.0e-8,
        initial_step: 1.0e-3,
        max_attempts: 2,
        ..AdaptiveStepConfig::default()
    };
    let mut ws_tiny =
        LowDepthRowFastWorkspace::new(&prob, LowDepthRowKind::Row54S6D5, &cfg).unwrap();
    let tiny_res = ws_tiny
        .integrate_observed(&prob, (0.0, tf), &y0, &tiny_adaptive, &schedule)
        .unwrap();
    assert!(!tiny_res.observed.success);
    assert_eq!(
        tiny_res.partial.as_ref().map(|p| p.reason),
        Some(DriverStopReason::AttemptBudget)
    );

    // 3. Fatal/NaN callback partial retention.
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_rhs = Arc::clone(&calls);
    let fatal_prob = OdeProblem::new(
        "g2-fatal-callback",
        3,
        Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
            if calls_rhs.fetch_add(1, Ordering::Relaxed) >= 8 {
                return Err(CoreError::FatalCallback("deliberate fatal stop".into()));
            }
            NonautNonlinear3d::rhs(t, y, out);
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(|t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            NonautNonlinear3d::jvp(t, y, v, out);
            Ok(())
        })),
        Some(Arc::new(|t: f64, y: &[f64], out: &mut [f64]| {
            NonautNonlinear3d::df_dt(t, y, out);
            Ok(())
        })),
        false,
        None,
        None,
    )
    .unwrap();
    let mut ws_fatal =
        LowDepthRowFastWorkspace::new(&fatal_prob, LowDepthRowKind::Row43S5D4Pr3, &cfg).unwrap();
    let fatal_res = ws_fatal
        .integrate_observed(
            &fatal_prob,
            (0.0, tf),
            &y0,
            &AdaptiveStepConfig {
                initial_step: 0.05,
                max_attempts: 100,
                ..AdaptiveStepConfig::default()
            },
            &schedule,
        )
        .unwrap();
    assert!(!fatal_res.observed.success);
    assert_eq!(
        fatal_res.partial.as_ref().map(|p| p.reason),
        Some(DriverStopReason::FatalCallback)
    );

    // 4. Physical-PC exact exit (0 Arnoldi columns on diagonal system) + 0 allocations after warmup.
    let lambda: Vec<f64> = (0..40).map(|i| -(10.0_f64.powf(i as f64 / 10.0))).collect();
    let l_rhs = lambda.clone();
    let l_jvp = lambda.clone();
    let diag_prob = OdeProblem::new(
        "g2-diag-40",
        40,
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for ((o, l), v) in out.iter_mut().zip(&l_rhs).zip(y) {
                *o = l * v;
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            move |_t: f64, _y: &[f64], v: &[f64], out: &mut [f64]| {
                for ((o, l), x) in out.iter_mut().zip(&l_jvp).zip(v) {
                    *o = l * x;
                }
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let y0_diag = vec![1.0; 40];
    let pc_cfg = LowDepthRowConfig {
        physical_krylov: Some(PhysicalKrylovConfig {
            exact_exit: true,
            restart_cap: Some(40),
        }),
        ..LowDepthRowConfig::default()
    };

    for (kind, stages) in [
        (LowDepthRowKind::Row54S6D5, 6_u64),
        (LowDepthRowKind::Row43S5D4Pr3, 5_u64),
    ] {
        let mut ws_pc = LowDepthRowFastWorkspace::new(&diag_prob, kind, &pc_cfg).unwrap();
        ws_pc
            .set_stage_preconditioner(Some(DiagonalPc::boxed(lambda.clone())))
            .unwrap();
        let mut counters = WorkCounters::default();
        ws_pc
            .attempt(
                &diag_prob,
                0.0,
                &y0_diag,
                0.01,
                true,
                1e-9,
                1e-6,
                &mut counters,
            )
            .unwrap();
        assert_eq!(counters.linear_iterations, 0);
        assert_eq!(counters.linear_solves, stages);
        assert_eq!(ws_pc.depth_stats().exact_exit_stages, stages);
        assert_eq!(ws_pc.depth_stats().krylov_columns_total, 0);
        assert_eq!(ws_pc.pc_work().applications, stages);

        let bytes_before = ws_pc.workspace_bytes();
        let (res, allocs) = count_allocs_on_thread(|| {
            ws_pc.attempt(
                &diag_prob,
                0.01,
                &y0_diag,
                0.01,
                true,
                1e-9,
                1e-6,
                &mut counters,
            )
        });
        res.unwrap();
        assert_eq!(
            allocs,
            0,
            "{}: repeated PC attempt allocated {allocs} times",
            kind.id()
        );
        assert_eq!(ws_pc.workspace_bytes(), bytes_before);
    }

    // 5. Unpreconditioned zero-allocation check after 1 warmup attempt.
    let mut ws_unpc =
        LowDepthRowFastWorkspace::new(&prob, LowDepthRowKind::Row54S6D5, &cfg).unwrap();
    let mut c_unpc = WorkCounters::default();
    ws_unpc
        .attempt(&prob, 0.0, &y0, 0.02, true, 1e-9, 1e-6, &mut c_unpc)
        .unwrap();
    let bytes_after_warmup = ws_unpc.workspace_bytes();
    let (res2, allocs2) = count_allocs_on_thread(|| {
        ws_unpc.attempt(&prob, 0.02, &y0, 0.02, true, 1e-9, 1e-6, &mut c_unpc)
    });
    res2.unwrap();
    assert_eq!(
        allocs2, 0,
        "repeated unpreconditioned attempt allocated {allocs2} times"
    );
    assert_eq!(ws_unpc.workspace_bytes(), bytes_after_warmup);
}
