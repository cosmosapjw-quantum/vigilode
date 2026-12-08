//! Lineage reproduction test for VIGILODE-REFEREE-EXEC-FIX-20261208 (AF-2):
//!
//! Runs `StageTargetPolicy::L2Coupled` (and the full ALG04 arm set required by
//! `tools/alg04_coupled_target_v2_check.py`) on the exact ALG01/ALG04 adaptive
//! cells (VIG item 2, robustness item 4) and `diagpr128`/`semilin128`/`semilin64`
//! ladders at budget 20,000 (item 3), reusing `mod alg01_common;` without
//! modifying `alg01_coupled_stage_target.rs` or `alg04_alg06.rs`.
//!
//! Run in release mode with:
//!   AF2_ALG04_RUNS=<path> AF2_ALG01_DIAG=<path> \
//!     cargo test --locked -p rodas5p-integrators --release --test af2_l2coupled_lineage -- --ignored --nocapture

#[allow(unused_imports)]
mod alg01_common;

use alg01_common::*;
use rodas5p_integrators::{
    StageTargetOptions, StageTargetPolicy, integrate_rodas5p_mf_fast_observed_with_stage_target,
};
use serde_json::{Map, Value, json};

fn timed<T>(label: &str, f: impl FnOnce() -> T) -> T {
    let start = std::time::Instant::now();
    let out = f();
    println!("{label} ({:.2} s)", start.elapsed().as_secs_f64());
    out
}

const C1_RTOLS: [f64; 2] = [1.0e-6, 1.0e-8];
const C2_RTOLS: [f64; 3] = [1.0e-9, 1.0e-10, 1.0e-11];
const C3_RTOLS: [f64; 3] = [1.0e-4, 1.0e-6, 1.0e-8];
const ALG04_LADDER_BUDGET: usize = PILOT_LADDER_BUDGET;

#[derive(Clone, Copy, Debug)]
struct CellSpec {
    group: &'static str,
    problem: usize,
    rtol: f64,
}

fn alg04_cells() -> (Vec<Problem>, Vec<CellSpec>) {
    let mut problems = spd07_problems();
    let mut cells = Vec::new();
    for (i, _) in problems.iter().enumerate() {
        for rtol in C1_RTOLS {
            cells.push(CellSpec {
                group: "C1",
                problem: i,
                rtol,
            });
        }
    }
    let index = |problems: &[Problem], id: &str| problems.iter().position(|p| p.id == id).unwrap();
    for id in ["hires", "robertson"] {
        let i = index(&problems, id);
        for rtol in C2_RTOLS {
            cells.push(CellSpec {
                group: "C2",
                problem: i,
                rtol,
            });
        }
    }
    let first_stress = problems.len();
    problems.extend(stress_problems());
    for i in first_stress..problems.len() {
        for rtol in C3_RTOLS {
            cells.push(CellSpec {
                group: "C3",
                problem: i,
                rtol,
            });
        }
    }
    for id in ["brusselator-1d-50", "hires"] {
        let i = index(&problems, id);
        for rtol in half_decades() {
            cells.push(CellSpec {
                group: "C5",
                problem: i,
                rtol,
            });
        }
    }
    (problems, cells)
}

fn legacy_run(p: &Problem, rtol: f64, budget: usize) -> Value {
    result_json(
        &rodas5p_integrators::integrate_rodas5p_mf_fast_observed_gmres_into(
            &p.problem,
            p.t_span,
            &p.y0,
            &gmres_config(budget),
            &p.adaptive(rtol),
            &p.schedule(),
        ),
    )
}

fn staged_run(p: &Problem, rtol: f64, options: StageTargetOptions, budget: usize) -> Value {
    if options.policy == StageTargetPolicy::Legacy {
        return legacy_run(p, rtol, budget);
    }
    let run = integrate_rodas5p_mf_fast_observed_with_stage_target(
        &p.problem,
        p.t_span,
        &p.y0,
        &gmres_config(budget),
        &p.adaptive(rtol),
        &p.schedule(),
        options,
    );
    match run {
        Ok(r) => {
            let mut record = result_json(&Ok(r.result));
            if options.policy.is_staged() {
                record["stage_statistics"] = serde_json::to_value(r.statistics).unwrap();
                record["charges"] = json!(
                    r.charges
                        .iter()
                        .map(|c| json!([c.t, c.h, c.error, c.charge, c.stages, c.charged]))
                        .collect::<Vec<_>>()
                );
            }
            record
        }
        Err(e) => result_json(&Err(e)),
    }
}

fn staged_ladder_run(
    p: &Problem,
    rtol: f64,
    k: u32,
    budget: usize,
    options: StageTargetOptions,
) -> Value {
    if options.policy == StageTargetPolicy::Legacy {
        return ladder_mf(p, rtol, k, budget, &mut |_| {}, &mut |_, _| {});
    }
    let span = p.span();
    ladder_mf_finish(
        p,
        rtol,
        k,
        budget,
        &mut |work| {
            work.set_stage_target(options).unwrap();
            work.set_stage_target_span(span);
            work.clear_accepted_error();
        },
        &mut |work, err| work.record_accepted_error(err),
        &mut |work, record| {
            if options.policy.is_staged() {
                record["stage_statistics"] = serde_json::to_value(work.stage_statistics()).unwrap();
            }
        },
    )
}

fn alg04_arms() -> Vec<(&'static str, StageTargetOptions)> {
    [
        ("legacy", StageTargetPolicy::Legacy),
        ("dup_fix", StageTargetPolicy::DupFix),
        ("proj_l2", StageTargetPolicy::ProjL2),
        ("l2_coupled", StageTargetPolicy::L2Coupled),
        ("coupled_guarded", StageTargetPolicy::CoupledGuarded),
        ("coupled_guarded2", StageTargetPolicy::CoupledGuarded2),
    ]
    .into_iter()
    .map(|(name, policy)| (name, StageTargetOptions::new(policy)))
    .collect()
}

#[test]
#[ignore = "AF-2 lineage reproduction on ALG01/ALG04 cells; release build"]
fn export_af2_alg04_lineage() {
    if std::env::var("AF2_ALG04_RUNS").is_err() {
        println!("AF2_ALG04_RUNS is not set; export skipped");
        return;
    }
    let (problems, cells) = alg04_cells();
    let mut rows = Vec::new();
    for cell in &cells {
        let p = &problems[cell.problem];
        let label = format!("{} {} {:e}", cell.group, p.id, cell.rtol);
        let mut arms = Map::new();
        for (name, options) in alg04_arms() {
            arms.insert(
                name.into(),
                timed(&format!("{label} {name}"), || {
                    staged_run(p, cell.rtol, options, BUDGET)
                }),
            );
        }
        rows.push(json!({
            "group": cell.group,
            "case": p.id,
            "rtol": cell.rtol,
            "dimension": p.y0.len(),
            "arms": arms,
            "twin": timed(&format!("{label} twin"), || twin(p, cell.rtol)),
        }));
    }
    let mut ladder_rows = Vec::new();
    for ladder in ladders() {
        let p = &ladder.problem;
        for &rtol in &ladder.rtols {
            for &k in &ladder.rungs {
                let label = format!("C4 {} {rtol:e} k={k}", ladder.id);
                let mut arms = Map::new();
                for (name, options) in alg04_arms() {
                    arms.insert(
                        name.into(),
                        timed(&format!("{label} {name} {ALG04_LADDER_BUDGET}"), || {
                            staged_ladder_run(p, rtol, k, ALG04_LADDER_BUDGET, options)
                        }),
                    );
                }
                ladder_rows.push(json!({
                    "ladder": ladder.id,
                    "rtol": rtol,
                    "k": k,
                    "dimension": p.y0.len(),
                    "lu": ladder_lu(p, rtol, k),
                    "arms": arms,
                    "legacy_budget_200": timed(&format!("{label} legacy {BUDGET}"), || {
                        staged_ladder_run(p, rtol, k, BUDGET, StageTargetOptions::default())
                    }),
                }));
            }
        }
    }
    write_output(
        "AF2_ALG04_RUNS",
        &json!({
            "node": "alg04_coupled_target_v2_20261010",
            "export": "export_runs_alg04",
            "budget": BUDGET,
            "ladder_budget": ALG04_LADDER_BUDGET,
            "arms": alg04_arms().iter().map(|(name, o)| json!({"arm": name, "options": o})).collect::<Vec<_>>(),
            "rows": rows,
            "ladders": ladder_rows,
        }),
    );
}
