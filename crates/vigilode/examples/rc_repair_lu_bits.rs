//! Inspect actual LU slots from the original and validity state from the guard.
use rodas5p_core::WorkCounters;
use rodas5p_integrators::{StageLinearSystem, stage_clients::MassDenseLuClient};
use serde_json::json;

fn main() {
    let n = 65;
    let inv = 1.0 / (2.0_f64.powi(-16) * 0.21193756319429014);
    for (name, exponent) in [("assembly", 1010), ("elimination", 1005), ("zero", 0)] {
        let scale = 2.0_f64.powi(exponent);
        let mut mass = vec![0.0; n * n];
        if name != "zero" {
            for i in 0..n {
                mass[i * n + i] = scale;
            }
        }
        if name == "elimination" {
            mass[1] = scale;
            mass[n] = scale;
            mass[n + 1] = -scale;
        }
        let mut client = MassDenseLuClient::new(n, &mass).unwrap();
        let mut work = WorkCounters::default();
        let factor = client.factor(inv, &mut work);
        let snapshot = client.faer_factor_bits().map(|(bits, _, _)| {
            let diag: Vec<_> = (0..n).map(|i| bits[i * (n + 1)]).collect();
            json!({
                "first_two_pivots_hex": diag[..2].iter().map(|x| format!("{x:016x}")).collect::<Vec<_>>(),
                "zero_pivots": diag.iter().filter(|&&x| f64::from_bits(x) == 0.0).count(),
                "nonfinite_factor_slots": bits.iter().filter(|&&x| !f64::from_bits(x).is_finite()).count(),
            })
        });
        if name != "zero" {
            client.factor(1.0, &mut work).unwrap();
            assert!(
                client
                    .faer_factor_bits()
                    .unwrap()
                    .0
                    .into_iter()
                    .all(|x| f64::from_bits(x).is_finite())
            );
        }
        let invalid_mass = [f64::INFINITY, f64::NEG_INFINITY, f64::NAN].map(|bad| {
            let mut invalid = mass.clone();
            invalid[0] = bad;
            MassDenseLuClient::new(n, &invalid).is_err()
        });
        assert_eq!(invalid_mass, [true; 3]);
        println!(
            "{}",
            json!({"case": name, "observed_factor": snapshot,
            "factor_err": factor.err().map(|e| format!("{e:?}")),
            "nonfinite_mass_rejected": invalid_mass })
        );
    }
}
