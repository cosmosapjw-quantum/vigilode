//! Research-only matrix-free partition diagnostic. A stamp is a caller-owned
//! accepted-state identity, not a certificate of hidden callback immutability.
pub type Result<T> = std::result::Result<T, String>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    F,
    G,
    Jf,
    Jg,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decl {
    pub owner: u64,
    pub epoch: u64,
    pub n: usize,
    pub fixed_linear: bool,
    pub jvp: bool,
}
pub struct Snapshot<'a> {
    pub owner: u64,
    pub epoch: u64,
    pub t: f64,
    pub y: &'a [f64],
    pub h: f64,
}
#[derive(Debug)]
pub struct Direction {
    pub comm: Vec<f64>,
    pub c: f64,
    pub f_ray: f64,
    pub g_ray: f64,
    pub stiffness: f64,
    pub denom: f64,
}
#[derive(Debug)]
pub struct Report {
    pub balance: Option<f64>,
    pub forcing: f64,
    pub directions: Vec<Direction>,
}
pub fn norm(v: &[f64]) -> f64 {
    if !v.iter().all(|x| x.is_finite()) {
        return f64::NAN;
    }
    let scale = v.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
    if scale == 0. {
        return 0.;
    }
    scale * v.iter().map(|x| (x / scale).powi(2)).sum::<f64>().sqrt()
}
pub fn normalized(v: &[f64]) -> Result<Vec<f64>> {
    if !v.iter().all(|x| x.is_finite()) {
        return Err("nonfinite direction".into());
    }
    let max = v.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
    if max == 0. {
        return Err("zero direction".into());
    }
    let mut a = v.iter().map(|x| x / max).collect::<Vec<_>>();
    let n = norm(&a);
    for x in &mut a {
        *x /= n;
    }
    Ok(a)
}
fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
fn checked_act(
    q: Action,
    v: &[f64],
    out: &mut [f64],
    act: &mut impl FnMut(Action, &[f64], &mut [f64]) -> Result<()>,
) -> Result<()> {
    // Detect an incompletely written output as well as NaN/Inf.
    out.fill(f64::NAN);
    act(q, v, out)?;
    if out.iter().any(|x| !x.is_finite()) {
        return Err("nonfinite or incomplete action".into());
    }
    Ok(())
}
pub fn probe(
    d: Decl,
    s: &Snapshot<'_>,
    v: &[Vec<f64>],
    mut act: impl FnMut(Action, &[f64], &mut [f64]) -> Result<()>,
) -> Result<Report> {
    if d.owner != s.owner
        || d.epoch != s.epoch
        || d.n == 0
        || d.n != s.y.len()
        || !d.fixed_linear
        || !d.jvp
    {
        return Err("invalid declaration, stale stamp or missing permission".into());
    }
    if !s.t.is_finite()
        || !s.h.is_finite()
        || s.h <= 0.
        || !s.y.iter().all(|x| x.is_finite())
        || v.is_empty()
        || v.len() > 3
    {
        return Err("invalid snapshot or direction count".into());
    }
    let dirs = v
        .iter()
        .map(|x| {
            if x.len() != d.n {
                Err("wrong direction dimension".into())
            } else {
                normalized(x)
            }
        })
        .collect::<Result<Vec<_>>>()?;
    let mut a = vec![0.; d.n];
    let mut b = a.clone();
    let mut ab = a.clone();
    let mut ba = a.clone();
    checked_act(Action::F, s.y, &mut a, &mut act)?;
    checked_act(Action::G, s.y, &mut b, &mut act)?;
    let sum = norm(&a) + norm(&b);
    for i in 0..d.n {
        ab[i] = a[i] + b[i]
    }
    let balance = if sum == 0. {
        None
    } else {
        Some(norm(&ab) / sum)
    };
    let forcing = s.h * (sum / norm(s.y).max(1e-30));
    if !sum.is_finite() || !forcing.is_finite() || balance.is_some_and(|x| !x.is_finite()) {
        return Err("unresolved balance scale".into());
    }
    let mut reports = Vec::new();
    for u in dirs {
        checked_act(Action::Jf, &u, &mut a, &mut act)?;
        checked_act(Action::Jg, &u, &mut b, &mut act)?;
        checked_act(Action::Jf, &b, &mut ab, &mut act)?;
        checked_act(Action::Jg, &a, &mut ba, &mut act)?;
        let denom = norm(&ab) + norm(&ba);
        let comm = ab.iter().zip(&ba).map(|(x, y)| x - y).collect::<Vec<_>>();
        let c = s.h * (s.h * norm(&comm));
        let f_ray = s.h * dot(&u, &a);
        let g_ray = s.h * dot(&u, &b);
        let stiffness = s.h * (norm(&a) + norm(&b));
        if ![denom, c, f_ray, g_ray, stiffness]
            .iter()
            .all(|x| x.is_finite())
        {
            return Err("unresolved commutator scale".into());
        }
        reports.push(Direction {
            comm,
            c,
            f_ray,
            g_ray,
            stiffness,
            denom,
        });
    }
    Ok(Report {
        balance,
        forcing,
        directions: reports,
    })
}
