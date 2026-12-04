#!/usr/bin/env python3
"""Generate an explicitly scoped consumer using frozen native fixture code verbatim.
The historical rdi_validation driver is never edited. Existing model equations,
backends and observation times remain byte-identical in the copied prefix.
"""
from pathlib import Path
import hashlib, json
ROOT = Path(__file__).resolve().parents[3]
SOURCE = ROOT / "crates/vigilode/examples/rdi_validation.rs"
DEST = ROOT / "crates/vigilode/examples/rdi_dense_validation.rs"
source = SOURCE.read_text()
prefix = source[:source.index("fn solve(")]
fixture = source[source.index("fn fixture("):source.index("fn singular(")]
header = "//! Dense repair 002 scoped consumer; generated frozen fixtures, explicit observation modes.\n"
prefix = header + prefix[prefix.index("\n")+1:]
driver = r'''
fn solve(name: &str, arm: &str, rtol: f64) -> R<Value> {
    let begin = Instant::now();
    let m = make_model(name, 0)?;
    let input_seconds = begin.elapsed().as_secs_f64();
    let allowed = ["ark43-full", "ark43-sampled", "ark548-cubic", "ark548-quartic"];
    if !allowed.contains(&arm) { return Err("unknown dense-repair arm".into()); }
    if !m.supported {
        return Ok(json!({"case":name,"arm":arm,"rtol":rtol,"status":"unsupported",
            "message":"fixed-L permission absent","n":m.n,"T":m.tf}));
    }
    let cfg = AdaptiveStepConfig {rtol, atol:0.01*rtol, initial_step:1e-4,
        max_attempts:10000, ..Default::default()};
    let ts: Vec<f64> = OFF.iter().map(|q| q*m.tf).collect();
    let schedule = OutputSchedule::new(ts.clone())?;
    let start = Instant::now();
    let cpustart = cpu_ns();
    let mut lin = baseline(&m)?;
    let n = m.n;
    let (states, actual_times, work, attempts, accepted, rejected, success, message, extra) =
        if arm.starts_with("ark43") {
            let mut ws = ImexRosenbrockWorkspace::new(n)?;
            let (mut o, observation) = if arm=="ark43-full" {
                let endpoints = OutputSchedule::new(vec![0.,m.tf])?;
                let (mut o,dense) = ws.integrate_dense_observed(&m.imex,lin.as_mut(),
                    (0.,m.tf),&m.y,&cfg,&endpoints,&ImexRosenbrockConfig::default())?;
                let observation = json!({
                    "policy":"native cubic; endpoint-only integration then arbitrary-time evaluation",
                    "storage":dense.storage_stats(),
                    "native_times":dense.times(),
                    "native_final_t":dense.times().last().copied(),
                    "interior_boundary_hits":ts[1..ts.len()-1].iter().filter(|t| dense.times().contains(t)).count()
                });
                if o.observed.success {
                    if o.observed.t != vec![0.,m.tf] ||
                        dense.times().last().copied()!=Some(m.tf) {
                        return Err("full dense clock did not reach terminal time".into());
                    }
                    o.observed.y = ts.iter().map(|&t| {
                        let mut y=vec![0.;n]; dense.evaluate_into(t,&mut y)?; Ok(y)
                    }).collect::<CoreResult<Vec<_>>>()?;
                    o.observed.t = ts.clone();
                }
                (o,observation)
            } else {
                let (o,stats)=ws.integrate_sampled_dense_observed(&m.imex,lin.as_mut(),
                    (0.,m.tf),&m.y,&cfg,&schedule,&ImexRosenbrockConfig::default())?;
                (o,json!({"policy":"requested-only native cubic; no output-time clipping",
                    "storage":stats}))
            };
            let observation = json!({"observation":observation,
                "output_clipped_steps":o.observed.output_clipped_steps,
                "critical_depth":o.critical_depth,"defect_sweeps":o.defect_sweeps_applied});
            (std::mem::take(&mut o.observed.y),std::mem::take(&mut o.observed.t),
                o.observed.counters,o.attempts,o.accepted_steps,o.rejected_steps,
                o.observed.success,o.observed.message,observation)
        } else {
            let mode=if arm=="ark548-quartic" {peers::ArkDenseOutputMode::QuarticHermite}
                else {peers::ArkDenseOutputMode::CubicHermite};
            let mut ws=peers::ArkPeerWorkspace::<8>::new(n)?;
            let mut flat=vec![f64::NAN;ts.len()*n];
            let o=ws.integrate_adaptive_into_with_dense_output(&peers::ARK5_4_8L2SA_TABLEAU,
                &m.imex,lin.as_mut(),(0.,m.tf),&m.y,&cfg,&ts,&mut flat,mode)?;
            // Retain only complete finite prefix rows, including on failure.
            let states:Vec<Vec<f64>>=flat.chunks_exact(n)
                .take_while(|row|row.iter().all(|x|x.is_finite())).map(|row|row.to_vec()).collect();
            let actual_times=ts[..states.len()].to_vec();
            let observation=json!({"policy":if arm=="ark548-quartic" {
                "opt-in quartic Hermite; c=2/3 RHS correction; no stiff-uniform guarantee"
            } else {"legacy cubic Hermite"},"requested_output_payload_bytes":flat.capacity()*8,
                "retained_segments":0,"extra_probe_workspace_bytes":0});
            (states,actual_times,o.counters,o.attempts,o.accepted_steps,o.rejected_steps,
                o.success,o.message.into_owned(),observation)
        };
    let wall_seconds=start.elapsed().as_secs_f64();
    let cpu_seconds=(cpu_ns()-cpustart) as f64*1e-9;
    let valid=actual_times==ts && states.len()==ts.len() &&
        states.iter().all(|r|r.len()==n&&r.iter().all(|v|v.is_finite()));
    let status=if success && valid {"success"} else if success {"false_success"}
        else if message.contains("wall cap") {"timeout"} else {"incomplete"};
    Ok(json!({"schema":"vigilode-dense-repair-002-native-v1","case":name,"arm":arm,"rtol":rtol,
        "n":n,"T":m.tf,"times":ts,"actual_output_times":actual_times,"states":states,
        "final_t":actual_times.last(),"status":status,"message":message,
        "attempts":attempts,"accepted":accepted,"rejected":rejected,"work":work,"extra":extra,
        "wall_seconds":wall_seconds,"cpu_seconds":cpu_seconds,"input_seconds":input_seconds,
        "complete_seconds":begin.elapsed().as_secs_f64(),"peak_rss_kib":peak()}))
}
fn main() -> R<()> {
    let a:Vec<String>=std::env::args().collect();
    let result=match a.get(1).map(String::as_str) {
        Some("solve")=>solve(a.get(2).ok_or("case required")?,
            a.get(3).ok_or("arm required")?,a.get(4).ok_or("rtol required")?.parse()?),
        Some("fixture")=>fixture(a.get(2).ok_or("case required")?,0),
        _=>return Err("usage: rdi_dense_validation solve CASE ARM RTOL | fixture CASE".into())
    };
    match result {
        Ok(v)=>println!("{}",serde_json::to_string(&v)?),
        Err(e)=>println!("{}",json!({"case":a.get(2),"arm":a.get(3),
            "status":"typed_failure","message":e.to_string()}))
    }
    Ok(())
}
'''
DEST.write_text(prefix+driver+fixture)
receipt = {
    "historical_driver":str(SOURCE.relative_to(ROOT)),
    "historical_driver_sha256":hashlib.sha256(SOURCE.read_bytes()).hexdigest(),
    "copied_model_prefix_sha256":hashlib.sha256(source[:source.index("fn solve(")].encode()).hexdigest(),
    "copied_fixture_function_sha256":hashlib.sha256(fixture.encode()).hexdigest(),
    "generated_driver":str(DEST.relative_to(ROOT)),
    "generated_pre_rustfmt_sha256":hashlib.sha256(DEST.read_bytes()).hexdigest(),
    "purpose":"same frozen equations and backends; changes limited to observation consumers",
    "note":"rustfmt may normalize generated formatting; model semantics retained"
}
(Path(__file__).parent/"CONSUMER_ORIGIN.json").write_text(json.dumps(receipt,indent=2)+"\n")
print(json.dumps(receipt))
