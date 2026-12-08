//! Non-confirmatory regression check verifying that `MassDenseLuClient` (`OQ-7(a)` `Par::Seq`)
//! performs 0 heap allocation requests and 0 bytes even inside `vigilode-adv-r2-runner`, where
//! `diffsol` enables `faer/rayon` + `spindle` via Cargo feature unification.
//!
//! Uses strictly the already-excluded AF-5a synthetic seed (`0xAF50_2026_1208_0001`) and orders
//! `{65, 128, 256}` (so `n = 256` crosses `faer`'s `128 * 128` `par_threshold`, where `256 * 192
//! = 49,152 > 16,384`) without consuming any new confirmatory problem parameters.

use std::alloc::{GlobalAlloc, Layout, System};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use rodas5p_core::{CoreResult, DenseMatrix, WorkCounters};
use rodas5p_integrators::stage_clients::MassDenseLuClient;
use rodas5p_integrators::{
    AcceptControl, AcceptedStepView, AdaptiveStepConfig, OdeProblem, OutputSchedule,
    StageLinearSystem, integrate_rodas5p_fast_client_observed_with_atol_and_control,
};
use serde_json::json;

struct CountingAlloc;

static ALLOC_ACTIVE: AtomicBool = AtomicBool::new(false);
static ALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if ALLOC_ACTIVE.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if ALLOC_ACTIVE.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if ALLOC_ACTIVE.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

const PRNG_SEED: u64 = 0xAF50_2026_1208_0001;
const DIMS: [usize; 3] = [65, 128, 256];
const CYCLES: usize = 12;

struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_signed(&mut self) -> f64 {
        let u = (self.next_u64() >> 11) as f64 * (1.0 / ((1u64 << 53) as f64));
        2.0 * u - 1.0
    }
}

fn seeded_pencil(n: usize, dense_mass: bool) -> (Vec<f64>, OdeProblem, Vec<f64>) {
    let tag = if dense_mass {
        0xD000_0000u64
    } else {
        0xA000_0000u64
    };
    let mut rng = SplitMix64(PRNG_SEED ^ ((n as u64) << 16) ^ tag);

    let mut mass = vec![0.0_f64; n * n];
    if dense_mass {
        for i in 0..n {
            for j in 0..n {
                mass[i * n + j] = 0.01 * rng.next_signed();
            }
            mass[i * n + i] = if i + 1 == n {
                0.0
            } else {
                2.0 + 0.25 * rng.next_signed().abs()
            };
        }
        for k in 0..n {
            mass[(n - 1) * n + k] = 0.0;
            mass[k * n + (n - 1)] = 0.0;
        }
    } else {
        for i in 0..n - 1 {
            mass[i * n + i] = 1.0 + 0.5 * rng.next_signed().abs();
        }
        mass[(n - 1) * n + (n - 1)] = 0.0;
    }

    let mut jac = vec![0.0_f64; n * n];
    for i in 0..n {
        for j in 0..n {
            jac[i * n + j] = 0.05 * rng.next_signed();
        }
        jac[i * n + i] = -3.0 - 0.5 * rng.next_signed().abs();
    }
    let rhs: Vec<f64> = (0..n).map(|_| rng.next_signed()).collect();

    let jac_arc = Arc::new(jac);
    let jac_into_ref = Arc::clone(&jac_arc);
    let jac_into = Arc::new(
        move |_t: f64, _y: &[f64], out: &mut DenseMatrix| -> CoreResult<()> {
            out.as_mut_slice().copy_from_slice(&jac_into_ref);
            Ok(())
        },
    );
    let jac_alloc_ref = Arc::clone(&jac_arc);
    let jac_alloc = Arc::new(move |_t: f64, _y: &[f64]| -> CoreResult<DenseMatrix> {
        DenseMatrix::new(n, n, (*jac_alloc_ref).clone())
    });
    let ode = OdeProblem::new(
        format!(
            "af5_rayon_pencil_{}_{n}",
            if dense_mass { "dense" } else { "diag" }
        ),
        n,
        Arc::new(move |_t, y, out| {
            out.copy_from_slice(y);
            Ok(())
        }),
        None,
        Some(jac_alloc),
        None,
        None,
        true,
        None,
        None,
    )
    .expect("pencil problem")
    .with_jacobian_into(jac_into);

    (mass, ode, rhs)
}

fn synthetic_dae_problem(n: usize, dense_mass: bool) -> (String, Vec<f64>, OdeProblem, Vec<f64>) {
    let dx = 1.0 / ((n - 1) as f64);
    let diff = 0.04 / (dx * dx);
    let mut mass = vec![0.0_f64; n * n];
    if dense_mass {
        for i in 0..n - 1 {
            mass[i * n + i] = 2.0;
            if i > 0 {
                mass[i * n + (i - 1)] = 0.25;
            }
            if i + 1 < n - 1 {
                mass[i * n + (i + 1)] = 0.25;
            }
        }
    } else {
        for i in 0..n - 1 {
            mass[i * n + i] = 1.0;
        }
    }

    let (w0, w_prev) = if dense_mass { (0.35, 0.65) } else { (0.5, 0.5) };
    let mut y0 = vec![0.0_f64; n];
    for (i, slot) in y0.iter_mut().enumerate().take(n - 1) {
        let x = (i as f64) * dx;
        *slot = 0.4 + 0.3 * (std::f64::consts::PI * x).sin() + 0.1 * x;
    }
    y0[n - 1] = w0 * y0[0] + w_prev * y0[n - 2];

    let rhs = Arc::new(
        move |_t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
            for i in 0..n - 1 {
                let yl = if i > 0 { y[i - 1] } else { y[0] };
                let yr = if i + 1 < n - 1 { y[i + 1] } else { y[n - 1] };
                out[i] = diff * (yl - 2.0 * y[i] + yr) - 0.5 * y[i] * (1.0 + 0.2 * y[i]);
            }
            out[n - 1] = y[n - 1] - w0 * y[0] - w_prev * y[n - 2];
            Ok(())
        },
    );

    let fill_jac = move |y: &[f64], s: &mut [f64]| {
        s.fill(0.0);
        for i in 0..n - 1 {
            let row = &mut s[i * n..(i + 1) * n];
            let reac_d = -0.5 * (1.0 + 0.4 * y[i]);
            if i == 0 {
                row[0] = -diff + reac_d;
                row[1] = diff;
            } else {
                row[i - 1] = diff;
                row[i] = -2.0 * diff + reac_d;
                row[i + 1] = diff;
            }
        }
        let last = &mut s[(n - 1) * n..n * n];
        last[0] = -w0;
        last[n - 2] = -w_prev;
        last[n - 1] = 1.0;
    };

    let jac_into = Arc::new(
        move |_t: f64, y: &[f64], out: &mut DenseMatrix| -> CoreResult<()> {
            fill_jac(y, out.as_mut_slice());
            Ok(())
        },
    );
    let jac_alloc = Arc::new(move |_t: f64, y: &[f64]| -> CoreResult<DenseMatrix> {
        let mut m = DenseMatrix::zeros(n, n);
        fill_jac(y, m.as_mut_slice());
        Ok(m)
    });

    let id = format!("syn_{}_dae_{n}", if dense_mass { "dense" } else { "diag" });
    let ode = OdeProblem::new(
        id.clone(),
        n,
        rhs,
        None,
        Some(jac_alloc),
        None,
        None,
        true,
        None,
        None,
    )
    .expect("syn dae")
    .with_jacobian_into(jac_into);

    (id, mass, ode, y0)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out_path = args.get(1).map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(
            "research/referee_exec_fix_20261208/AF-5/FAER_RAYON_UNIFIED_ZERO_ALLOC_RECEIPT.json",
        )
    });

    let global_par = format!("{:?}", faer::get_global_parallelism());
    assert!(
        global_par.starts_with("Rayon("),
        "expected diffsol/faer rayon feature unification in vigilode-adv-r2-runner, got {global_par}"
    );

    let mut pencil_rows = Vec::new();
    for &n in &DIMS {
        for &dense_mass in &[false, true] {
            let (mass, ode, rhs0) = seeded_pencil(n, dense_mass);
            let mut client = MassDenseLuClient::new(n, &mass).expect("client");
            let mut counters = WorkCounters::default();
            let y_dummy = vec![0.0_f64; n];
            let mut b = rhs0.clone();

            // Prewarm once before counting steady hot-loop cycles (matches mass_dense_alloc_contracts.rs)
            client
                .linearize(&ode, 0.0, &y_dummy, &mut counters)
                .expect("warmup linearize");
            client.factor(4.0, &mut counters).expect("warmup factor");
            client
                .solve_in_place(&mut b, &mut counters)
                .expect("warmup solve");

            ALLOC_COUNT.store(0, Ordering::SeqCst);
            ALLOC_BYTES.store(0, Ordering::SeqCst);
            ALLOC_ACTIVE.store(true, Ordering::SeqCst);
            for k in 0..CYCLES {
                let ihg = 4.0 * (1.0 + 0.37 * (k as f64));
                b.copy_from_slice(&rhs0);
                client
                    .linearize(&ode, 0.0, &y_dummy, &mut counters)
                    .expect("linearize");
                client.factor(ihg, &mut counters).expect("factor");
                client.solve_in_place(&mut b, &mut counters).expect("solve");
            }
            ALLOC_ACTIVE.store(false, Ordering::SeqCst);
            let reqs = ALLOC_COUNT.load(Ordering::SeqCst);
            let bytes = ALLOC_BYTES.load(Ordering::SeqCst);
            assert_eq!(
                (reqs, bytes),
                (0, 0),
                "non-zero pencil alloc under {global_par} at n={n} dense={dense_mass}: ({reqs}, {bytes})"
            );
            pencil_rows.push(json!({
                "n": n,
                "mass_mode": if dense_mass { "dense" } else { "diagonal" },
                "cycles": CYCLES,
                "alloc_requests": reqs,
                "alloc_bytes": bytes
            }));
        }
    }

    let mut integration_rows = Vec::new();
    for &n in &DIMS {
        for &dense_mass in &[false, true] {
            let (id, mass, ode, y0) = synthetic_dae_problem(n, dense_mass);
            let adaptive = AdaptiveStepConfig {
                rtol: 1.0e-6,
                atol: 1.0e-8,
                initial_step: 1.0e-3,
                max_attempts: 200_000,
                ..AdaptiveStepConfig::default()
            };
            let atol_vec = vec![adaptive.atol; n];
            let schedule = OutputSchedule::new(vec![0.0, 0.25]).expect("schedule");
            let mut readings: Vec<(u64, u64)> = Vec::with_capacity(16_384);
            let mut control = |_view: &AcceptedStepView<'_>| {
                if readings.len() < 16_384 {
                    readings.push((
                        ALLOC_COUNT.load(Ordering::Relaxed),
                        ALLOC_BYTES.load(Ordering::Relaxed),
                    ));
                }
                AcceptControl::Continue
            };
            let client = Box::new(MassDenseLuClient::new(n, &mass).expect("client"));
            ALLOC_COUNT.store(0, Ordering::SeqCst);
            ALLOC_BYTES.store(0, Ordering::SeqCst);
            ALLOC_ACTIVE.store(true, Ordering::SeqCst);
            let (res, partial, client) =
                integrate_rodas5p_fast_client_observed_with_atol_and_control(
                    &ode,
                    client,
                    (0.0, 0.25),
                    &y0,
                    &adaptive,
                    &schedule,
                    &atol_vec,
                    &mut control,
                )
                .expect("integrate synthetic dae");
            ALLOC_ACTIVE.store(false, Ordering::SeqCst);
            drop(client);
            assert!(res.observed.success && partial.is_none());
            let between: Vec<(u64, u64)> = readings
                .windows(2)
                .map(|p| (p[1].0 - p[0].0, p[1].1 - p[0].1))
                .collect();
            let steady = if between.len() > 2 {
                &between[1..between.len() - 1]
            } else {
                &between[..]
            };
            let max_req = steady.iter().map(|&(r, _)| r).max().unwrap_or(0);
            let max_bytes = steady.iter().map(|&(_, b)| b).max().unwrap_or(0);
            assert_eq!(
                (max_req, max_bytes),
                (0, 0),
                "non-zero steady integration alloc under {global_par} on {id}: ({max_req}, {max_bytes})"
            );
            integration_rows.push(json!({
                "id": id,
                "n": n,
                "mass_mode": if dense_mass { "dense" } else { "diagonal" },
                "accepted_steps": res.accepted_steps,
                "steady_intervals": steady.len(),
                "alloc_requests": max_req,
                "alloc_bytes": max_bytes
            }));
        }
    }

    let receipt = json!({
        "schema": "vigilode.referee-exec-fix-20261208.af5-faer-rayon-zero-alloc.v1",
        "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
        "owner_decision": "OQ-7(a) explicit Par::Seq in FaerInPlaceLu",
        "governance": {
            "official_release": "HOLD",
            "original_G0_achieved": false,
            "production_default_changed": false,
            "no_wave07": true,
            "timing_authority": "diagnostic_only",
            "external_wins_substitute_for_G0": false
        },
        "runner_faer_global_parallelism": global_par,
        "prng_seed_hex": format!("{PRNG_SEED:#018x}"),
        "dimensions": DIMS,
        "all_zero_alloc": true,
        "pencils": pencil_rows,
        "integrations": integration_rows
    });
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(
        &out_path,
        format!("{}\n", serde_json::to_string_pretty(&receipt).unwrap()),
    )
    .unwrap();
    println!(
        "AF-5 faer/rayon feature-unified zero-alloc check PASS under {global_par} -> {}",
        out_path.display()
    );
}
