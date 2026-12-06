//! Offline table reader: compiled immutable bit patterns, no coefficient reconstruction.
use rodas5p_core::{
    directed::{Interval as I, add_down, add_up, check_binary64_environment},
    residual_gain::{
        AssemblyUncertainty, DeclaredStructure, FrozenMetric, LinearTargetId, ResidualGainWitness,
    },
    rodas5p_coefficients, sha256_hex,
};
use serde_json::{Value, json};
#[allow(dead_code)]
mod table {
    include!("../../../docs/vigilode_vr3b_offline_w5_tableau_20261129/TABLE_STATIC.rs");
}
const F64: &[u8] =
    include_bytes!("../../../docs/vigilode_vr3b_offline_w5_tableau_20261129/TABLE_F64.json");
const EXACT: &[u8] =
    include_bytes!("../../../docs/vigilode_vr3b_offline_w5_tableau_20261129/TABLE_EXACT.json");
const BITS_SHA: &str =
    include_str!("../../../docs/vigilode_vr3b_offline_w5_tableau_20261129/STATIC_BITS_SHA256");
fn p(x: f64) -> I {
    I::point(x).unwrap()
}
fn plus(x: I, y: I) -> I {
    x.add(y).unwrap()
}
fn minus(x: I, y: I) -> I {
    x.sub(y).unwrap()
}
fn times(x: I, y: I) -> I {
    x.mul(y).unwrap()
}
fn div(x: I, y: I) -> I {
    x.div(y).unwrap()
}
fn dot(x: &[I], y: &[I]) -> I {
    x.iter()
        .zip(y)
        .fold(p(0.), |s, (&x, &y)| plus(s, times(x, y)))
}
fn rat(s: &str) -> I {
    let (a, b) = s.split_once('/').unwrap_or((s, "1"));
    div(p(a.parse().unwrap()), p(b.parse().unwrap()))
}
fn tree(t: &Value) -> Vec<I> {
    let ch = t[1].as_array().unwrap();
    if t[0].as_u64().unwrap() == 1 {
        let v = tree(&ch[0]);
        (0..table::N)
            .map(|i| dot(&table::GAMMA[i].map(p), &v))
            .collect()
    } else {
        let mut out = vec![p(1.); table::N];
        for c in ch {
            let v = tree(c);
            for (i, slot) in out.iter_mut().enumerate().take(table::N) {
                *slot = times(*slot, dot(&table::ALPHA[i].map(p), &v));
            }
        }
        out
    }
}
fn binomial(n: usize, k: usize) -> f64 {
    if k > n {
        return 0.;
    }
    let mut z = 1usize;
    for i in 0..k {
        z = z * (n - i) / (i + 1);
    }
    z as f64
}
fn bernstein(power: &[I]) -> Vec<I> {
    let d = power.len() - 1;
    (0..=d)
        .map(|i| {
            (0..=i).fold(p(0.), |s, k| {
                plus(
                    s,
                    times(power[k], div(p(binomial(i, k)), p(binomial(d, k)))),
                )
            })
        })
        .collect()
}
fn split(b: &[I]) -> (Vec<I>, Vec<I>) {
    let mut cur = b.to_vec();
    let mut l = vec![cur[0]];
    let mut r = vec![*cur.last().unwrap()];
    while cur.len() > 1 {
        cur = cur
            .windows(2)
            .map(|v| times(p(0.5), plus(v[0], v[1])))
            .collect();
        l.push(cur[0]);
        r.push(*cur.last().unwrap());
    }
    r.reverse();
    (l, r)
}
fn max_gain(a: &[Vec<f64>], g: &[Vec<f64>], b: &[f64], gamma: f64, depth: usize) -> Value {
    let n = b.len();
    let mut mat = vec![vec![p(0.); n]; n];
    for i in 0..n {
        for j in 0..i {
            mat[i][j] = div(plus(p(a[i][j]), p(g[i][j])), p(gamma));
        }
    }
    // Signed adjoint coefficients: (1-t) b^T sum_{k=0}^{d-1}(-t N/gamma)^k.
    let mut power = vec![vec![p(0.); depth + 1]; n];
    let mut row = b.iter().map(|&x| p(x)).collect::<Vec<_>>();
    for k in 0..depth {
        for j in 0..n {
            let v = times(p(if k % 2 == 0 { 1. } else { -1. }), row[j]);
            power[j][k] = plus(power[j][k], v);
            power[j][k + 1] = minus(power[j][k + 1], v);
        }
        row = (0..n)
            .map(|j| (0..n).fold(p(0.), |s, i| plus(s, times(row[i], mat[i][j]))))
            .collect();
    }
    let mut pieces = vec![power.iter().map(|p| bernstein(p)).collect::<Vec<_>>()];
    for _ in 0..8 {
        let mut next = Vec::new();
        for q in pieces {
            let (mut l, mut r) = (vec![], vec![]);
            for v in q {
                let (a, b) = split(&v);
                l.push(a);
                r.push(b);
            }
            next.push(l);
            next.push(r);
        }
        pieces = next;
    }
    let mut up = 0.0_f64;
    let mut lo = 0.0_f64;
    let mut where_i = 0usize;
    for (i, q) in pieces.iter().enumerate() {
        let a = q.iter().fold(0., |s, p| {
            add_up(s, p.iter().map(|v| v.mag()).fold(0., f64::max)).unwrap()
        });
        if a > up {
            up = a;
            where_i = i;
        }
        let z = q.iter().fold(0., |s, p| add_down(s, p[0].mig()).unwrap());
        lo = lo.max(z);
        let z = q
            .iter()
            .fold(0., |s, p| add_down(s, p[p.len() - 1].mig()).unwrap());
        lo = lo.max(z);
    }
    json!({"scope":"represented f64 k-form, scalar real negative exact-J, componentwise RHS residual, signed transfer", "lower_at_sample":lo,"upper_entire_negative_real_axis":up,"max_upper_piece":where_i,"subdivisions":256})
}
fn main() {
    check_binary64_environment().unwrap();
    assert_eq!(sha256_hex(F64), table::TABLE_SHA);
    let q: Value = serde_json::from_slice(EXACT).unwrap();
    let t: Value = serde_json::from_slice(F64).unwrap();
    assert_eq!(sha256_hex(EXACT), t["source_sha256"].as_str().unwrap());
    let mut bytes = Vec::new();
    let mut add = |v: f64| bytes.extend_from_slice(&v.to_bits().to_le_bytes());
    add(table::SHIFT);
    for m in [&table::ALPHA, &table::GAMMA, &table::RAW_A, &table::RAW_C] {
        for r in m {
            for &v in r {
                add(v)
            }
        }
    }
    for b in [&table::B, &table::BHAT, &table::RAW_B, &table::RAW_BHAT] {
        for &v in b {
            add(v)
        }
    }
    assert_eq!(sha256_hex(&bytes), BITS_SHA.trim());
    let mut max = 0.0_f64;
    let mut emb = 0.0_f64;
    let mut rows = vec![];
    for x in q["trees"].as_array().unwrap() {
        let v = tree(&x["tree"]);
        let a = minus(
            dot(&table::B.map(p), &v),
            rat(x["target"].as_str().unwrap()),
        );
        let b = minus(
            dot(&table::BHAT.map(p), &v),
            rat(x["embedded_target"].as_str().unwrap()),
        );
        max = max.max(a.mag());
        if x["order"].as_u64().unwrap() <= 4 {
            emb = emb.max(b.mag());
        }
        rows.push(json!({"tree":x["tree"],"main":[a.lo,a.hi],"embedded":[b.lo,b.hi]}));
    }
    assert!(max < 1e-9 && emb < 1e-9);
    let a = table::ALPHA.iter().map(|r| r.to_vec()).collect::<Vec<_>>();
    let g = table::GAMMA.iter().map(|r| r.to_vec()).collect::<Vec<_>>();
    let gain = max_gain(&a, &g, &table::B, table::SHIFT, 5);
    let c = rodas5p_coefficients().unwrap();
    let ar = (0..8)
        .map(|i| (0..8).map(|j| c.alpha[(i, j)]).collect())
        .collect::<Vec<Vec<f64>>>();
    let gr = (0..8)
        .map(|i| (0..8).map(|j| c.gamma_matrix[(i, j)]).collect())
        .collect::<Vec<Vec<f64>>>();
    let old = max_gain(&ar, &gr, &c.b, c.gamma, 8);
    // Use the existing certified current-W residual gain on each actual stage of a 2x2 Jordan test.
    let j = vec![vec![-3., 30.], vec![0., -3.]];
    let h = 0.02;
    let g0 = table::SHIFT;
    let id = LinearTargetId::shifted(
        &j,
        h,
        g0,
        FrozenMetric::new(&[1., 1.]).unwrap(),
        Some(1),
        AssemblyUncertainty::Exact,
        DeclaredStructure::Dense,
    )
    .unwrap();
    let w = ResidualGainWitness::new(id.clone()).unwrap();
    let mut k = vec![[0.; 2]; table::N];
    let mut worst = 0.0_f64;
    for i in 0..table::N {
        let mut y = [1., 0.25];
        let mut z = [0.; 2];
        for (l, kl) in k.iter().enumerate().take(i) {
            for r in 0..2 {
                y[r] += table::ALPHA[i][l] * kl[r];
                z[r] += table::GAMMA[i][l] * kl[r];
            }
        }
        let rhs = [
            h * (-3. * (y[0] + z[0]) + 30. * (y[1] + z[1])),
            h * (-3. * (y[1] + z[1])),
        ];
        let diag = 1. + 3. * h * g0;
        let x1 = rhs[1] / diag;
        let x0 = (rhs[0] + 30. * h * g0 * x1) / diag;
        k[i] = [x0, x1];
        let e = w.certify(&id, &rhs, &k[i]);
        let v = e
            .as_verified()
            .expect("specific represented W must be certified");
        worst = worst.max(v.weighted_inf_upper());
    }
    println!(
        "{}",
        json!({"static_bits_verified":true,"table_sha":table::TABLE_SHA,"rows":rows,"max_main_residual_interval_mag":max,"max_embedded_le4_residual_interval_mag":emb,"new_gain":gain,"rodas5p_gain":old,"specific_2x2_stage_witness_count":table::N,"max_local_forward_error_upper":worst,"scope":"offline native verification; no online coefficient build; residual gain certifies represented RHS/target, not full nonlinear global error"})
    );
}
