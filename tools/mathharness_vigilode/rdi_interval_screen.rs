//! H1 research-example adapter. Each case uses the compiled ARK43 tableau and
//! the pre-existing directed-interval verifier. No solver or routing changes.
use rodas5p_core::frg_imex_algebra::{ARK4_3_6L2SA_TABLEAU, verify_partitioned_imex_order4};
use serde::Deserialize;
use serde_json::{Value, json};
use std::error::Error;
use std::io;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    recipe_id: String,
    edits: Vec<Edit>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    field: String,
    row: usize,
    column: Option<usize>,
    // Signed number of units 1/64, exactly representable in binary64.
    units: i8,
}

pub fn screen() -> Result<Value, Box<dyn Error>> {
    let cases: Vec<Case> = serde_json::from_reader(io::stdin().lock())?;
    if cases.is_empty() || cases.len() > 5 {
        return Err("H1 recipe batch must contain 1..=5 entries".into());
    }
    let mut rows = Vec::new();
    for case in cases {
        let mut tab = ARK4_3_6L2SA_TABLEAU;
        for edit in case.edits {
            let i = edit.row;
            let delta = f64::from(edit.units) / 64.0;
            if i >= 6 || edit.units.unsigned_abs() != 1 {
                return Err("invalid H1 edit".into());
            }
            let slot = match (edit.field.as_str(), edit.column) {
                ("a_exp", Some(j)) if j < i => &mut tab.a_exp[i][j],
                ("a_imp", Some(j)) if j < i => &mut tab.a_imp[i][j],
                ("b_hat", None) => &mut tab.b_hat[i],
                ("dense_d1", None) => &mut tab.dense_d1[i],
                ("dense_d2", None) => &mut tab.dense_d2[i],
                _ => return Err("unsupported field or a non-causal edit".into()),
            };
            *slot += delta;
        }
        let row = match verify_partitioned_imex_order4(&tab) {
            Ok(report) => json!({
                "recipe_id": case.recipe_id, "status": "finite_report",
                "passes": report.passes_order4_l_stable(1e-12), "report": report
            }),
            Err(error) => json!({
                "recipe_id": case.recipe_id, "status": "verifier_error",
                "passes": null, "error": error.to_string()
            }),
        };
        rows.push(row);
    }
    Ok(json!({"interval_reports": rows, "tolerance": 1e-12}))
}
