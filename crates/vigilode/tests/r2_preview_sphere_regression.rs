//! Release-profile numerical regression using the external audit's archived
//! independent references. No new N06 qualification, performance inference,
//! or re-integration of the reference. Both routes use the same physical model.
mod uc_sphere_problems;
use serde_json::json;
use uc_sphere_problems::{Variable, field};
use vigilode::spatial::DiffusionGrid;
use vigilode::{Atol, Options, Rodas5p, SparseLuPath, VigilODE};

fn decode(bytes: &[u8]) -> Vec<f64> {
    assert_eq!(bytes.len() % 8, 0);
    bytes
        .chunks_exact(8)
        .map(|v| f64::from_le_bytes(v.try_into().unwrap()))
        .collect()
}
fn err(x: &[f64], r: &[f64]) -> f64 {
    assert_eq!(x.len(), r.len());
    assert!(x.iter().chain(r).all(|v| v.is_finite()));
    x.iter()
        .zip(r)
        .map(|(x, y)| (x - y).abs() / (0.001 + y.abs()))
        .fold(0., f64::max)
}
#[test]
fn preview_four_sphere_cases_preserve_supported_rc2_accuracy() {
    let rc: serde_json::Value = serde_json::from_str(include_str!(
        "../../../fixtures/r2_preview/RC2_DECLARED_PATTERN.json"
    ))
    .unwrap();
    for (nt, np, cv, rd) in [
        (
            64,
            128,
            include_bytes!("../../../fixtures/r2_preview/cvode_64.bin").as_slice(),
            include_bytes!("../../../fixtures/r2_preview/radau_64.bin").as_slice(),
        ),
        (
            96,
            192,
            include_bytes!("../../../fixtures/r2_preview/cvode_96.bin").as_slice(),
            include_bytes!("../../../fixtures/r2_preview/radau_96.bin").as_slice(),
        ),
    ] {
        let reference = decode(cv);
        let other = decode(rd);
        let proxy = err(&other, &reference);
        let grid = DiffusionGrid::sphere(nt, np, 1., 1.).unwrap();
        let p =
            Variable::new(&grid, nt, np, 0., 1.5).problem(Some(grid.sparsity_pattern().unwrap()));
        let y = field(&grid, np);
        for tol in [1e-4, 1e-6] {
            let opt = Options {
                rtol: tol,
                atol: Atol::Scalar(1e-3 * tol),
                h0: 1e-6,
                max_steps: 1_000_000,
                ..Default::default()
            };
            let band = Rodas5p::solve(&p, (0., 0.2), &y, &opt).unwrap();
            let sparse =
                VigilODE::solve_sparse(&p, (0., 0.2), &y, &opt, SparseLuPath::FlopThreshold)
                    .unwrap();
            assert!(band.is_success() && sparse.is_success());
            assert_eq!(band.t.last(), Some(&0.2));
            assert_eq!(sparse.t.last(), Some(&0.2));
            let eb = err(band.final_state().unwrap(), &reference);
            let es = err(sparse.final_state().unwrap(), &reference);
            let old = rc["rows"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["nt"].as_u64() == Some(nt as u64) && r["rtol"].as_f64() == Some(tol))
                .unwrap();
            let erc = old["E"].as_f64().unwrap();
            assert!(proxy <= tol / 100. && eb + proxy <= tol && es + proxy <= tol);
            assert!(erc > proxy && eb > proxy && es > proxy);
            for (a, b) in [(eb, erc), (es, erc), (es, eb)] {
                assert!((a - proxy) / (b + proxy) >= 0.8 && (a + proxy) / (b - proxy) <= 1.25);
            }
            assert_eq!(
                band.stats.accepted_steps as u64,
                old["accepted"].as_u64().unwrap()
            );
            assert_eq!(
                band.stats.rejected_steps as u64,
                old["rejected"].as_u64().unwrap()
            );
            assert_eq!(sparse.stats.accepted_steps, band.stats.accepted_steps);
            assert_eq!(sparse.stats.rejected_steps, band.stats.rejected_steps);
            println!(
                "PREVIEW_REGRESSION {}",
                json!({"nt":nt,"np":np,"rtol":tol,"reference_proxy":proxy,"E_RC2_audit":erc,"E_banded":eb,"E_sparse":es,"steps":band.stats.accepted_steps,"rejected":band.stats.rejected_steps,"banded_work":band.stats.counters,"sparse_work":sparse.stats.counters,"scope":"archived independent references, no timing claim"})
            );
        }
    }
}
