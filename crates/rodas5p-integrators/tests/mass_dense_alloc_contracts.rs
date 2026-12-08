//! Contracts for VIGILODE-REFEREE-EXEC-FIX-20261208 (AF-5):
//!
//! 1. Pre-edit baseline recording (`af5a_record_pre_edit_baseline`, ignored) captures
//!    the pre-edit faer `L\U` factors, row permutations, solve outputs, integration final
//!    states, `WorkCounters`, and pre-edit allocation counts at `n in {65, 128, 256}`.
//! 2. Post-edit contract (`mass_dense_zero_alloc_and_bit_identity_above_64`) verifies:
//!    - 0 heap allocation requests and 0 bytes over 12 prewarmed `factor + solve_in_place`
//!      cycles with varying `inv_h_gamma` at `n in {65, 128, 256}` (diagonal and dense M);
//!    - 0 heap allocation requests and 0 bytes per steady accepted-step interval during
//!      integration of 6 non-CM synthetic mass DAEs at `n in {65, 128, 256}`;
//!    - 100% bit-for-bit equality of combined `L\U` factor bits, permutations, solutions,
//!      final states, and `WorkCounters` against the recorded pre-edit baseline.
//! 3. Diagnostic report (`rl_n10_banded_and_sparse_mass_alloc_report`) measures, without
//!    modifying RL-N10 code, the steady hot-loop allocations of `BandedTightStageLu`,
//!    `BandedTwoWayStageLu` (`Serial`/`Join`), and `SparseLuStageClient`
//!    (`Simplicial`/`Supernodal`).

use std::alloc::{GlobalAlloc, Layout, System};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use rodas5p_core::{CoreResult, DenseMatrix, WorkCounters};
use rodas5p_integrators::stage_clients::assembly::SparsityPattern;
use rodas5p_integrators::stage_clients::{
    BandedTightStageLu, BandedTwoWayStageLu, MassDenseLuClient, SparseLuPath, SparseLuStageClient,
    StageMass, TwoWayExecution,
};
use rodas5p_integrators::{
    AcceptControl, AcceptedStepView, AdaptiveStepConfig, BandedJacobian, OdeProblem,
    OutputSchedule, StageLinearSystem,
    integrate_rodas5p_fast_client_observed_with_atol_and_control,
};
use serde_json::{Value, json};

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

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if ALLOC_ACTIVE.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

fn measure_allocs<T>(f: impl FnOnce() -> T) -> (T, u64, u64) {
    ALLOC_COUNT.store(0, Ordering::SeqCst);
    ALLOC_BYTES.store(0, Ordering::SeqCst);
    ALLOC_ACTIVE.store(true, Ordering::SeqCst);
    let out = f();
    ALLOC_ACTIVE.store(false, Ordering::SeqCst);
    let reqs = ALLOC_COUNT.load(Ordering::SeqCst);
    let bytes = ALLOC_BYTES.load(Ordering::SeqCst);
    (out, reqs, bytes)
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

fn inv_h_gamma_for(k: usize) -> f64 {
    4.0 * (1.0 + 0.37 * (k as f64))
}

fn hex_bits(vals: &[f64]) -> Vec<String> {
    vals.iter()
        .map(|v| format!("{:016x}", v.to_bits()))
        .collect()
}

fn fnv1a_u64_hex(bits: &[u64]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bits {
        for byte in b.to_le_bytes() {
            h ^= u64::from(byte);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

fn fnv1a_usize_hex(vals: &[usize]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &v in vals {
        for byte in (v as u64).to_le_bytes() {
            h ^= u64::from(byte);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

/// Build a fixed deterministic random pencil `(mass_flat, jac_flat, rhs_init)`
/// plus a zero-allocating `OdeProblem` whose `dense_jacobian_into` copies `jac_flat`.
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
        // Make last row/column singular algebraic constraint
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
            "af5_pencil_{}_{n}",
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

/// Build a non-CM synthetic singular mass DAE problem with zero-alloc `with_jacobian_into`.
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

fn counters_json(c: &WorkCounters) -> Value {
    json!({
        "rhs_calls": c.rhs_calls,
        "rhs_evaluations": c.rhs_evaluations,
        "jacobian_builds": c.jacobian_builds,
        "linear_solves": c.linear_solves,
        "direct_factorizations": c.direct_factorizations,
        "direct_solve_calls": c.direct_solve_calls,
    })
}

fn run_all_benchmarks_and_collect() -> Value {
    let mut pencil_rows = Vec::new();
    for &n in &DIMS {
        for &dense_mass in &[false, true] {
            let mode = if dense_mass { "dense" } else { "diagonal" };
            let (mass, ode, rhs0) = seeded_pencil(n, dense_mass);
            let mut client = MassDenseLuClient::new(n, &mass).expect("client");
            let mut counters = WorkCounters::default();
            let y_dummy = vec![0.0_f64; n];

            // Prewarm once before counting steady hot-loop cycles
            client
                .linearize(&ode, 0.0, &y_dummy, &mut counters)
                .expect("warmup linearize");
            client
                .factor(inv_h_gamma_for(0), &mut counters)
                .expect("warmup factor");
            let mut b_warm = rhs0.clone();
            client
                .solve_in_place(&mut b_warm, &mut counters)
                .expect("warmup solve");

            // Measure 12 steady cycles with varying inv_h_gamma (allocation-free buffer reuse)
            let mut b = rhs0.clone();
            let mut steady_reqs_total = 0u64;
            let mut steady_bytes_total = 0u64;
            let mut cycle_records = Vec::with_capacity(CYCLES);
            for k in 0..CYCLES {
                let ihg = inv_h_gamma_for(k);
                b.copy_from_slice(&rhs0);
                let ((), reqs, bytes) = measure_allocs(|| {
                    client
                        .linearize(&ode, 0.0, &y_dummy, &mut counters)
                        .expect("linearize");
                    client.factor(ihg, &mut counters).expect("factor");
                    client.solve_in_place(&mut b, &mut counters).expect("solve");
                });
                steady_reqs_total += reqs;
                steady_bytes_total += bytes;
                let (lu_bits, pf, pi) = client
                    .faer_factor_bits()
                    .expect("faer factor bits for n > 64");
                cycle_records.push(json!({
                    "cycle": k,
                    "inv_h_gamma": ihg,
                    "alloc_requests": reqs,
                    "alloc_bytes": bytes,
                    "lu_bits_fnv1a": fnv1a_u64_hex(&lu_bits),
                    "lu_bits_len": lu_bits.len(),
                    "perm_fwd_fnv1a": fnv1a_usize_hex(&pf),
                    "perm_inv_fnv1a": fnv1a_usize_hex(&pi),
                    "solve_bits": hex_bits(&b),
                }));
            }
            // Also keep full factor bits of cycle 0 and cycle 11 for direct element-by-element diffing if needed
            pencil_rows.push(json!({
                "n": n,
                "mass_mode": mode,
                "cycles": CYCLES,
                "alloc_requests": steady_reqs_total,
                "alloc_bytes": steady_bytes_total,
                "cycle_records": cycle_records,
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
            let y_end = res.observed.y.last().expect("final state");
            integration_rows.push(json!({
                "id": id,
                "n": n,
                "mass_mode": if dense_mass { "dense" } else { "diagonal" },
                "accepted_steps": res.accepted_steps,
                "rejected_steps": res.rejected_steps,
                "attempts": res.attempts,
                "steady_intervals": steady.len(),
                "alloc_requests": max_req,
                "alloc_bytes": max_bytes,
                "counters": counters_json(&res.observed.counters),
                "final_state_bits": hex_bits(y_end),
                "final_state_fnv1a": fnv1a_u64_hex(&y_end.iter().map(|v| v.to_bits()).collect::<Vec<_>>()),
            }));
        }
    }

    json!({
        "schema": "vigilode.referee-exec-fix-20261208.af5-mass-bits.v1",
        "prng_seed_hex": format!("{PRNG_SEED:#018x}"),
        "dimensions": DIMS,
        "cycles": CYCLES,
        "pencils": pencil_rows,
        "integrations": integration_rows,
    })
}

fn baseline_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../research/referee_exec_fix_20261208/AF-5/PRE_EDIT_MASS_BASELINE_BITS.json")
}

#[test]
#[ignore = "one-time AF-5a pre-edit baseline recorder; run with AF5_RECORD_BASELINE set before editing mass_dense.rs"]
fn af5a_record_pre_edit_baseline() {
    let out_path = std::env::var("AF5_RECORD_BASELINE")
        .expect("set AF5_RECORD_BASELINE to absolute output path");
    let doc = run_all_benchmarks_and_collect();
    // Confirm the pre-edit path actually allocates > 0 requests for n > 64.
    for row in doc["pencils"].as_array().unwrap() {
        let reqs = row["alloc_requests"].as_u64().unwrap();
        assert!(
            reqs > 0,
            "expected pre-edit allocation > 0 for pencil {:?}",
            row["n"]
        );
    }
    for row in doc["integrations"].as_array().unwrap() {
        let reqs = row["alloc_requests"].as_u64().unwrap();
        assert!(
            reqs > 0,
            "expected pre-edit steady allocation > 0 for integration {:?}",
            row["id"]
        );
    }
    std::fs::write(
        &out_path,
        serde_json::to_string_pretty(&doc).unwrap() + "\n",
    )
    .expect("write baseline json");
    println!("AF-5a recorded pre-edit baseline to {out_path}");
}

#[test]
fn mass_dense_zero_alloc_and_bit_identity_above_64() {
    let base_text = std::fs::read_to_string(baseline_path())
        .expect("PRE_EDIT_MASS_BASELINE_BITS.json must exist before post-edit test");
    let baseline: Value = serde_json::from_str(&base_text).expect("parse baseline");
    let current = run_all_benchmarks_and_collect();

    let mut steady_summary = Vec::new();
    let mut bit_mismatches = Vec::new();

    for (b_row, c_row) in baseline["pencils"]
        .as_array()
        .unwrap()
        .iter()
        .zip(current["pencils"].as_array().unwrap().iter())
    {
        let n = c_row["n"].as_u64().unwrap();
        let mode = c_row["mass_mode"].as_str().unwrap();
        let reqs = c_row["alloc_requests"].as_u64().unwrap();
        let bytes = c_row["alloc_bytes"].as_u64().unwrap();
        assert_eq!(
            (reqs, bytes),
            (0, 0),
            "non-zero steady pencil allocations at n={n} mode={mode}: {reqs} reqs, {bytes} bytes"
        );
        steady_summary.push(json!({
            "kind": "pencil_12cycles",
            "n": n,
            "mass_mode": mode,
            "pre_edit_alloc_requests": b_row["alloc_requests"],
            "pre_edit_alloc_bytes": b_row["alloc_bytes"],
            "alloc_requests": reqs,
            "alloc_bytes": bytes,
        }));
        for (bc, cc) in b_row["cycle_records"]
            .as_array()
            .unwrap()
            .iter()
            .zip(c_row["cycle_records"].as_array().unwrap().iter())
        {
            for key in [
                "lu_bits_fnv1a",
                "perm_fwd_fnv1a",
                "perm_inv_fnv1a",
                "solve_bits",
            ] {
                if bc[key] != cc[key] {
                    bit_mismatches.push(format!(
                        "pencil n={n} mode={mode} cycle={} key={key}",
                        cc["cycle"]
                    ));
                }
            }
        }
    }

    for (b_row, c_row) in baseline["integrations"]
        .as_array()
        .unwrap()
        .iter()
        .zip(current["integrations"].as_array().unwrap().iter())
    {
        let id = c_row["id"].as_str().unwrap();
        let reqs = c_row["alloc_requests"].as_u64().unwrap();
        let bytes = c_row["alloc_bytes"].as_u64().unwrap();
        assert_eq!(
            (reqs, bytes),
            (0, 0),
            "non-zero steady integration allocations on {id}: {reqs} reqs, {bytes} bytes"
        );
        steady_summary.push(json!({
            "kind": "integration_steady_interval",
            "id": id,
            "n": c_row["n"],
            "mass_mode": c_row["mass_mode"],
            "steady_intervals": c_row["steady_intervals"],
            "pre_edit_alloc_requests": b_row["alloc_requests"],
            "pre_edit_alloc_bytes": b_row["alloc_bytes"],
            "alloc_requests": reqs,
            "alloc_bytes": bytes,
        }));
        for key in [
            "accepted_steps",
            "rejected_steps",
            "attempts",
            "counters",
            "final_state_bits",
            "final_state_fnv1a",
        ] {
            if b_row[key] != c_row[key] {
                bit_mismatches.push(format!("integration {id} key={key}"));
            }
        }
    }

    assert!(
        bit_mismatches.is_empty(),
        "AF-5 bit-identity mismatches against pre-edit baseline: {bit_mismatches:?}"
    );

    // Small-order (n <= 64) untouched path check at n = 32
    let (id32, mass32, ode32, y0_32) = synthetic_dae_problem(32, false);
    let mut client32 = MassDenseLuClient::new(32, &mass32).expect("client 32");
    let mut c32 = WorkCounters::default();
    client32.linearize(&ode32, 0.0, &y0_32, &mut c32).unwrap();
    client32.factor(4.0, &mut c32).unwrap();
    let mut b32 = vec![1.0; 32];
    client32.solve_in_place(&mut b32, &mut c32).unwrap();
    assert!(client32.faer_factor_bits().is_none());
    let ((), reqs32, bytes32) = measure_allocs(|| {
        for k in 0..CYCLES {
            b32.fill(1.0);
            client32.linearize(&ode32, 0.0, &y0_32, &mut c32).unwrap();
            client32.factor(inv_h_gamma_for(k), &mut c32).unwrap();
            client32.solve_in_place(&mut b32, &mut c32).unwrap();
        }
    });
    assert_eq!((reqs32, bytes32), (0, 0), "{id32} small path allocated");
    steady_summary.push(json!({
        "kind": "small_in_place_control",
        "id": id32,
        "n": 32,
        "alloc_requests": reqs32,
        "alloc_bytes": bytes32,
    }));

    if let Ok(path) = std::env::var("AF5_POST_RECEIPT") {
        let receipt = json!({
            "schema": "vigilode.referee-exec-fix-20261208.af5-post-alloc-parity.v1",
            "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
            "item": "AF-5c",
            "all_bit_identical": bit_mismatches.is_empty(),
            "bit_identity_summary": {
                "pencils_checked": 6,
                "pencil_cycles_per_case": CYCLES,
                "integrations_checked": 6,
                "mismatches": bit_mismatches,
            },
            "mass_dense_steady_cycles": steady_summary,
        });
        std::fs::write(path, serde_json::to_string_pretty(&receipt).unwrap() + "\n")
            .expect("write post receipt");
    }
}

fn tridiag_problem(
    n: usize,
) -> (
    OdeProblem,
    BandedJacobian,
    Vec<f64>,
    Vec<usize>,
    Vec<usize>,
    Vec<f64>,
) {
    let dx = 1.0 / (n as f64 + 1.0);
    let inv_dx = 1.0 / dx;
    let m_diag = 4.0 * dx / 6.0;
    let m_off = dx / 6.0;

    let mut mass_band = vec![0.0; n * 3];
    for i in 0..n {
        mass_band[i * 3 + 1] = m_diag;
        if i > 0 {
            mass_band[i * 3] = m_off;
        }
        if i + 1 < n {
            mass_band[i * 3 + 2] = m_off;
        }
    }

    let mut col_ptr = Vec::with_capacity(n + 1);
    let mut row_idx = Vec::with_capacity(3 * n);
    let mut vals = Vec::with_capacity(3 * n);
    col_ptr.push(0);
    for j in 0..n {
        if j > 0 {
            row_idx.push(j - 1);
            vals.push(m_off);
        }
        row_idx.push(j);
        vals.push(m_diag);
        if j + 1 < n {
            row_idx.push(j + 1);
            vals.push(m_off);
        }
        col_ptr.push(row_idx.len());
    }

    let rhs = Arc::new(
        move |_t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
            for i in 0..n {
                let yl = if i > 0 { y[i - 1] } else { 0.0 };
                let yr = if i + 1 < n { y[i + 1] } else { 0.0 };
                out[i] = inv_dx * (yl - 2.0 * y[i] + yr);
            }
            Ok(())
        },
    );
    let jvp = Arc::new(
        move |_t: f64, _y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
            for i in 0..n {
                let vl = if i > 0 { v[i - 1] } else { 0.0 };
                let vr = if i + 1 < n { v[i + 1] } else { 0.0 };
                out[i] = inv_dx * (vl - 2.0 * v[i] + vr);
            }
            Ok(())
        },
    );
    let band = BandedJacobian {
        lower: 1,
        upper: 1,
        fill: Arc::new(
            move |_t: f64, _y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                out.fill(0.0);
                for i in 0..n {
                    out[i * 3 + 1] = -2.0 * inv_dx;
                    if i > 0 {
                        out[i * 3] = inv_dx;
                    }
                    if i + 1 < n {
                        out[i * 3 + 2] = inv_dx;
                    }
                }
                Ok(())
            },
        ),
    };
    let ode = OdeProblem::new(
        format!("rl_n10_alloc_probe_{n}"),
        n,
        rhs,
        None,
        None,
        Some(jvp),
        None,
        true,
        None,
        None,
    )
    .expect("ode");

    (ode, band, mass_band, col_ptr, row_idx, vals)
}

fn tridiag_pattern(n: usize) -> SparsityPattern {
    let rows: Vec<Vec<usize>> = (0..n)
        .map(|i| {
            let mut r = Vec::with_capacity(3);
            if i > 0 {
                r.push(i - 1);
            }
            r.push(i);
            if i + 1 < n {
                r.push(i + 1);
            }
            r
        })
        .collect();
    SparsityPattern::from_rows(n, &rows).expect("pattern")
}

#[test]
fn rl_n10_banded_and_sparse_mass_alloc_report() {
    let mut rows = Vec::new();
    for &n in &[128usize, 256usize] {
        let (ode, band, mass_band, cp, ri, vals) = tridiag_problem(n);
        let pat = tridiag_pattern(n);
        let y = vec![1.0_f64; n];
        let mut b = vec![1.0_f64; n];
        let mut counters = WorkCounters::default();

        // 1. BandedTightStageLu (StageMass::Banded)
        {
            let mut client = BandedTightStageLu::new(n, &band)
                .unwrap()
                .with_mass(StageMass::Banded {
                    lower: 1,
                    upper: 1,
                    values: &mass_band,
                })
                .unwrap();
            client.linearize(&ode, 0.0, &y, &mut counters).unwrap();
            client.factor(inv_h_gamma_for(0), &mut counters).unwrap();
            b.fill(1.0);
            client.solve_in_place(&mut b, &mut counters).unwrap();
            let ((), reqs, bytes) = measure_allocs(|| {
                for k in 0..CYCLES {
                    b.fill(1.0);
                    client.linearize(&ode, 0.0, &y, &mut counters).unwrap();
                    client.factor(inv_h_gamma_for(k), &mut counters).unwrap();
                    client.solve_in_place(&mut b, &mut counters).unwrap();
                }
            });
            rows.push(json!({
                "client": "BandedTightStageLu",
                "variant": "StageMass::Banded",
                "n": n,
                "cycles": CYCLES,
                "total_alloc_requests": reqs,
                "total_alloc_bytes": bytes,
                "per_cycle_requests": (reqs as f64) / (CYCLES as f64),
                "per_cycle_bytes": (bytes as f64) / (CYCLES as f64),
            }));
        }

        // 2. BandedTwoWayStageLu (Serial and Join, StageMass::Banded)
        for (vname, exec) in [
            ("Serial", TwoWayExecution::Serial),
            ("Join", TwoWayExecution::Join),
        ] {
            let mut client = BandedTwoWayStageLu::new(n, &band, exec)
                .unwrap()
                .with_mass(StageMass::Banded {
                    lower: 1,
                    upper: 1,
                    values: &mass_band,
                })
                .unwrap();
            client.linearize(&ode, 0.0, &y, &mut counters).unwrap();
            client.factor(inv_h_gamma_for(0), &mut counters).unwrap();
            b.fill(1.0);
            client.solve_in_place(&mut b, &mut counters).unwrap();
            let ((), reqs, bytes) = measure_allocs(|| {
                for k in 0..CYCLES {
                    b.fill(1.0);
                    client.linearize(&ode, 0.0, &y, &mut counters).unwrap();
                    client.factor(inv_h_gamma_for(k), &mut counters).unwrap();
                    client.solve_in_place(&mut b, &mut counters).unwrap();
                }
            });
            rows.push(json!({
                "client": "BandedTwoWayStageLu",
                "variant": format!("{vname}+StageMass::Banded"),
                "n": n,
                "cycles": CYCLES,
                "total_alloc_requests": reqs,
                "total_alloc_bytes": bytes,
                "per_cycle_requests": (reqs as f64) / (CYCLES as f64),
                "per_cycle_bytes": (bytes as f64) / (CYCLES as f64),
            }));
        }

        // 3. SparseLuStageClient (Simplicial and Supernodal, StageMass::SparseCsc)
        for (pname, path) in [
            ("Simplicial", SparseLuPath::Simplicial),
            ("Supernodal", SparseLuPath::Supernodal),
        ] {
            let mut client = SparseLuStageClient::with_path(&pat, path)
                .unwrap()
                .with_mass(StageMass::SparseCsc {
                    col_ptr: &cp,
                    row_idx: &ri,
                    values: &vals,
                })
                .unwrap();
            client.linearize(&ode, 0.0, &y, &mut counters).unwrap();
            client.factor(inv_h_gamma_for(0), &mut counters).unwrap();
            b.fill(1.0);
            client.solve_in_place(&mut b, &mut counters).unwrap();
            let ((), reqs, bytes) = measure_allocs(|| {
                for k in 0..CYCLES {
                    b.fill(1.0);
                    client.linearize(&ode, 0.0, &y, &mut counters).unwrap();
                    client.factor(inv_h_gamma_for(k), &mut counters).unwrap();
                    client.solve_in_place(&mut b, &mut counters).unwrap();
                }
            });
            rows.push(json!({
                "client": "SparseLuStageClient",
                "variant": format!("{pname}+StageMass::SparseCsc"),
                "n": n,
                "cycles": CYCLES,
                "total_alloc_requests": reqs,
                "total_alloc_bytes": bytes,
                "per_cycle_requests": (reqs as f64) / (CYCLES as f64),
                "per_cycle_bytes": (bytes as f64) / (CYCLES as f64),
            }));
        }
    }

    let report = json!({
        "schema": "vigilode.referee-exec-fix-20261208.af5-rln10-alloc-report.v1",
        "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
        "item": "AF-5d",
        "note": "Diagnostic hot-loop allocation report for unmodified RL-N10 banded and sparse mass clients over 12 prewarmed linearize+factor+solve_in_place cycles (no RL-N10 code edited).",
        "rows": rows,
    });
    if let Ok(path) = std::env::var("AF5_RLN10_REPORT") {
        std::fs::write(path, serde_json::to_string_pretty(&report).unwrap() + "\n")
            .expect("write rl_n10 report");
    }
    assert_eq!(report["rows"].as_array().unwrap().len(), 10);
}
