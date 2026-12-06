//! Bounded per-grid runtime decomposition probe for
//! `spatial_adjoint_contracts::source_owned_primal_replay_portfolio`.
//!
//! Preserves exact unmodified solver semantics, grids, initial data, budgets,
//! candidates, and assertions while decomposing execution by grid and emitting
//! compact JSON receipts instead of megabyte-scale raw state vectors.

use rodas5p_integrators::AdaptiveStepConfig;
use serde::Serialize;
use serde_json::json;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::fs;
use std::time::Instant;
use vigilode::spatial::{
    BoxTransform, DiffusionGrid, SpatialAdjointWork, SpatialPrimalReplayPlan as ReplayPlan,
    SpatialPrimalReplayPolicy as ReplayPolicy, SpatialPrimalReplayWorkspace, SpatialRows,
};
use vigilode::{Atol, Options, VigilODE};

const DURATION: f64 = 0.125;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
struct AllocCounts {
    alloc: u64,
    zeroed: u64,
    realloc: u64,
    requested_bytes: u64,
    dealloc: u64,
    dealloc_bytes: u64,
}

impl AllocCounts {
    fn requests(self) -> u64 {
        self.alloc + self.zeroed + self.realloc
    }
}

thread_local! {
    static TRACK: Cell<bool> = const { Cell::new(false) };
    static COUNT: Cell<AllocCounts> = const {
        Cell::new(AllocCounts {
            alloc: 0,
            zeroed: 0,
            realloc: 0,
            requested_bytes: 0,
            dealloc: 0,
            dealloc_bytes: 0,
        })
    };
}

fn record_alloc(kind: u8, bytes: usize) {
    if TRACK.try_with(Cell::get).unwrap_or(false) {
        let _ = COUNT.try_with(|cell| {
            let mut c = cell.get();
            match kind {
                0 => {
                    c.alloc += 1;
                    c.requested_bytes += bytes as u64;
                }
                1 => {
                    c.zeroed += 1;
                    c.requested_bytes += bytes as u64;
                }
                2 => {
                    c.realloc += 1;
                    c.requested_bytes += bytes as u64;
                }
                _ => {
                    c.dealloc += 1;
                    c.dealloc_bytes += bytes as u64;
                }
            }
            cell.set(c);
        });
    }
}

struct CountingAllocator;

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record_alloc(0, layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record_alloc(1, layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        record_alloc(2, new_size);
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        record_alloc(3, layout.size());
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOC: CountingAllocator = CountingAllocator;

struct TrackingGuard;

impl Drop for TrackingGuard {
    fn drop(&mut self) {
        TRACK.with(|v| v.set(false));
    }
}

fn measure_alloc<T>(f: impl FnOnce() -> T) -> (T, AllocCounts) {
    assert!(!TRACK.with(Cell::get));
    COUNT.with(|v| v.set(AllocCounts::default()));
    TRACK.with(|v| v.set(true));
    let guard = TrackingGuard;
    let out = f();
    drop(guard);
    (out, COUNT.with(Cell::get))
}

struct CliArgs {
    grid_filter: String,
    goal_filter: String,
    budget_filter: String,
    out_path: Option<String>,
}

fn parse_args() -> Result<CliArgs, String> {
    let mut grid_filter = "all".to_string();
    let mut goal_filter = "all".to_string();
    let mut budget_filter = "all".to_string();
    let mut out_path = None;
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let val = args
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--grid" => grid_filter = val,
            "--goal" => goal_filter = val,
            "--budget" => budget_filter = val,
            "--out" => out_path = Some(val),
            _ => return Err(format!("unknown argument: {flag}")),
        }
    }
    Ok(CliArgs {
        grid_filter,
        goal_filter,
        budget_filter,
        out_path,
    })
}

fn build_grids() -> Vec<(&'static str, DiffusionGrid)> {
    vec![
        (
            "box2_small",
            DiffusionGrid::periodic_box([8, 4], [8.0, 4.0], [0.125, 0.25]).unwrap(),
        ),
        (
            "box3_small",
            DiffusionGrid::periodic_box([4, 4, 4], [4.0, 4.0, 4.0], [0.125, 0.25, 0.0625]).unwrap(),
        ),
        (
            "sphere_odd",
            DiffusionGrid::sphere(5, 9, 1.0, 0.64).unwrap(),
        ),
        (
            "sphere128",
            DiffusionGrid::sphere(8, 16, 1.0, 0.64).unwrap(),
        ),
        (
            "sphere512",
            DiffusionGrid::sphere(16, 32, 1.0, 0.16).unwrap(),
        ),
        (
            "holdout_sphere153",
            DiffusionGrid::sphere(9, 17, 1.0, 0.20).unwrap(),
        ),
    ]
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = parse_args().map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    let opts = Options {
        rtol: 1e-9,
        atol: Atol::Scalar(1e-11),
        h0: 0.001,
        dense_output: false,
        ..Default::default()
    };
    let adaptive = AdaptiveStepConfig {
        rtol: opts.rtol,
        atol: 1e-11,
        initial_step: opts.h0,
        max_attempts: opts.max_steps,
        ..Default::default()
    };

    let total_start = Instant::now();
    let mut grid_reports = Vec::new();
    let grids = build_grids();

    for (case, grid) in grids {
        if cli.grid_filter != "all" && cli.grid_filter != case {
            continue;
        }
        let grid_start = Instant::now();
        let n = grid.dimension();
        let problem = grid.problem(SpatialRows::Serial);
        let mut initial: Vec<f64> = Vec::with_capacity(4 * n);
        let mut old_endpoint: Vec<f64> = Vec::with_capacity(4 * n);
        let mut native_trials = Vec::with_capacity(4);

        for trial in 0..4_usize {
            let u: Vec<f64> = match trial {
                0 => vec![32.0; n],
                1 => vec![-16.0; n],
                2 => (0..n)
                    .map(|i| 32.0 + ((17 * i % 29) as f64 - 14.0) / 1024.0)
                    .collect(),
                _ => (0..n)
                    .map(|i| if i == n / 2 { -15.5 } else { -16.0 })
                    .collect(),
            };
            let t0 = Instant::now();
            let stages = grid
                .separable_stages(0.0)
                .unwrap()
                .with_box_transform(BoxTransform::PairedReal);
            let sol = VigilODE::solve_separable(&problem, (0.0, DURATION), &u, &opts, &stages)
                .unwrap()
                .ensure_success()
                .unwrap();
            let dt = t0.elapsed().as_secs_f64();
            native_trials.push(json!({
                "trial": trial,
                "wall_seconds": dt,
                "accepted_steps": sol.stats.accepted_steps,
                "rejected_steps": sol.stats.rejected_steps,
                "rhs_calls": sol.stats.counters.rhs_calls,
                "linear_solves": sol.stats.counters.linear_solves,
            }));
            initial.extend_from_slice(&u);
            old_endpoint.extend_from_slice(sol.final_state().unwrap());
        }

        let setup_start = Instant::now();
        let (mut workspace, setup_alloc) =
            measure_alloc(|| SpatialPrimalReplayWorkspace::new(&grid, DURATION, 4).unwrap());
        let setup_seconds = setup_start.elapsed().as_secs_f64();

        let mut endpoint = vec![17.0; 4 * n];
        let mut rec = [SpatialAdjointWork::default(); 4];
        let mut cells = Vec::new();

        for goal in ["mass", "local"] {
            if cli.goal_filter != "all" && cli.goal_filter != goal {
                continue;
            }
            let c = if goal == "mass" {
                (0..n)
                    .map(|i| grid.cell_measure(i).unwrap())
                    .collect::<Vec<_>>()
            } else {
                let mut w = vec![0.0; n];
                w[0] = 0.5;
                w[n / 2] = -0.25;
                w[n - 1] = 0.125;
                w
            };
            for (budget_label, budget) in [("1e-8", 1e-8_f64), ("1e-10", 1e-10_f64)] {
                if cli.budget_filter != "all" && cli.budget_filter != budget_label {
                    continue;
                }
                for (candidate, plan, replays) in [
                    ("Baseline", ReplayPlan::FixedSelective, 0_usize),
                    ("FixedUniform", ReplayPlan::FixedUniform, 3_usize),
                    ("FixedSelective", ReplayPlan::FixedSelective, 3_usize),
                    ("GuidedSelective", ReplayPlan::GuidedSelective, 3_usize),
                    ("CenteredSelective", ReplayPlan::CenteredSelective, 3_usize),
                    ("CenteredFirst", ReplayPlan::CenteredFirst, 3_usize),
                ] {
                    endpoint.fill(17.0);
                    rec.fill(SpatialAdjointWork::default());
                    let cell_start = Instant::now();
                    let (work, alloc) = measure_alloc(|| {
                        workspace.solve_budgeted_into(
                            &initial,
                            &c,
                            &adaptive,
                            ReplayPolicy {
                                budget,
                                max_replays: replays,
                                min_scale: 1e-4,
                                plan,
                            },
                            &mut endpoint,
                            &mut rec,
                        )
                    });
                    let cell_seconds = cell_start.elapsed().as_secs_f64();
                    let work = work.unwrap();
                    assert_eq!(
                        alloc.requests(),
                        0,
                        "{case}/{goal}/{budget_label}/{candidate}"
                    );
                    assert_eq!(work.solves, 4 + work.replays);
                    assert_eq!(work.accepted, work.accepted_pairs == 4);
                    let pairs = (0..4)
                        .map(|i| workspace.last_pair(i).unwrap())
                        .collect::<Vec<_>>();
                    if candidate == "Baseline" {
                        for (i, p) in pairs.iter().enumerate() {
                            assert_eq!(
                                p.endpoint,
                                &old_endpoint[i * n..(i + 1) * n],
                                "{case} baseline parity mismatch"
                            );
                        }
                    }
                    if work.accepted {
                        for (i, p) in pairs.iter().enumerate() {
                            assert!(p.accepted);
                            assert_eq!(p.endpoint, &endpoint[i * n..(i + 1) * n]);
                            assert_eq!(p.receipt.signed_goal_error, rec[i].signed_goal_error);
                        }
                    } else {
                        assert!(endpoint.iter().all(|v| *v == 17.0));
                        assert!(rec.iter().all(|v| v.actions == 0));
                    }
                    let cell_row = json!({
                        "case": case,
                        "n": n,
                        "goal": goal,
                        "budget": budget_label,
                        "candidate": candidate,
                        "wall_seconds": cell_seconds,
                        "qualified": work.accepted,
                        "accepted_pairs": work.accepted_pairs,
                        "solves": work.solves,
                        "replays": work.replays,
                        "centered_solves": work.centered_solves,
                        "primal_stops": work.primal_stops,
                        "floor_refusals": work.floor_refusals,
                        "adjoint_actions": work.adjoint_actions,
                        "alloc_requests": alloc.requests(),
                        "work": work,
                    });
                    println!("PROBE_CELL {}", cell_row);
                    cells.push(cell_row);
                }
            }
        }

        let grid_seconds = grid_start.elapsed().as_secs_f64();
        let grid_row = json!({
            "case": case,
            "n": n,
            "duration": DURATION,
            "grid_total_wall_seconds": grid_seconds,
            "setup_wall_seconds": setup_seconds,
            "setup_allocation": setup_alloc,
            "native_trials": native_trials,
            "cell_count": cells.len(),
            "cells": cells,
        });
        println!(
            "PROBE_GRID {}",
            json!({
                "case": case,
                "n": n,
                "grid_total_wall_seconds": grid_seconds,
                "setup_wall_seconds": setup_seconds,
                "cell_count": grid_row["cell_count"],
            })
        );
        grid_reports.push(grid_row);
    }

    let summary = json!({
        "schema": "vigilode.spatial-portfolio-probe.v1",
        "source_contract": "crates/vigilode/tests/spatial_adjoint_contracts.rs::source_owned_primal_replay_portfolio",
        "unmodified_solver_semantics": true,
        "grid_filter": cli.grid_filter,
        "goal_filter": cli.goal_filter,
        "budget_filter": cli.budget_filter,
        "total_wall_seconds": total_start.elapsed().as_secs_f64(),
        "grids": grid_reports,
    });

    if let Some(path) = cli.out_path {
        if let Some(parent) = std::path::Path::new(&path).parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, serde_json::to_string_pretty(&summary)?)?;
    }
    Ok(())
}
