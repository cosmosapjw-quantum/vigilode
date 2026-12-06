use rodas5p_core::{CoreError, CoreResult, directed::Interval as Iv};
use vigilode::spatial::DiffusionGrid;
pub const Z: Iv = Iv { lo: 0., hi: 0. };
pub fn midpoint_bound(v: Iv) -> CoreResult<(f64, f64)> {
    let m = 0.5 * v.lo + 0.5 * v.hi;
    Ok((m, v.sub(Iv::point(m)?)?.mag()))
}
// Fixed rank proposal, with exact represented source and outward residual authority.
use rodas5p_core::{
    directed::{add_up, mul_up},
    polynomial_action::exp_neg_interval_enclosure,
};
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct ModeEvidence {
    pub decay: f64,
    pub residual_l1: f64,
    pub integrated_l1: f64,
}
pub struct ModePlan {
    n: usize,
    q: [Vec<f64>; 3],
    propagated: [Vec<Iv>; 3],
    gram: [[f64; 3]; 3],
    center: Vec<Iv>,
    pub evidence: [ModeEvidence; 3],
}
fn invalid(s: &str) -> CoreError {
    CoreError::InvalidInput(s.into())
}
fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
fn fit(mut a: [[f64; 3]; 3], mut b: [f64; 3]) -> CoreResult<[f64; 3]> {
    for k in 0..3 {
        let mut p = k;
        for j in k + 1..3 {
            if a[j][k].abs() > a[p][k].abs() {
                p = j;
            }
        }
        if a[p][k] == 0. || !a[p][k].is_finite() {
            return Err(invalid("modal rank"));
        }
        a.swap(k, p);
        b.swap(k, p);
        let (head, tail) = a.split_at_mut(k + 1);
        let pivot = &head[k];
        let bk = b[k];
        for (row, bi) in tail.iter_mut().zip(&mut b[k + 1..]) {
            let m = row[k] / pivot[k];
            for (aij, &akj) in row[k..].iter_mut().zip(&pivot[k..]) {
                *aij -= m * akj;
            }
            *bi -= m * bk;
        }
    }
    for i in (0..3).rev() {
        for j in i + 1..3 {
            b[i] -= a[i][j] * b[j];
        }
        b[i] /= a[i][i];
    }
    if b.iter().any(|v| !v.is_finite()) {
        return Err(invalid("modal fit"));
    }
    Ok(b)
}
impl ModePlan {
    pub fn new(g: &DiffusionGrid, basis: &[Vec<f64>; 3], t: f64) -> CoreResult<Self> {
        let n = g.dimension();
        if !t.is_finite()
            || t < 0.
            || basis
                .iter()
                .any(|q| q.len() != n || q.iter().any(|v| !v.is_finite()))
        {
            return Err(invalid("modal source shape/clock"));
        }
        let gram = std::array::from_fn(|i| std::array::from_fn(|j| dot(&basis[i], &basis[j])));
        let mut propagated = std::array::from_fn(|_| vec![Z; n]);
        let mut evidence = [ModeEvidence {
            decay: 0.,
            residual_l1: 0.,
            integrated_l1: 0.,
        }; 3];
        let mut v = vec![Z; n];
        for j in 0..3 {
            let q = &basis[j];
            v.fill(Z);
            // Exact real matrix entries are the represented edge rates. Accumulate transpose
            // without relying on a rounded diagonal, detailed balance or normality.
            for i in 0..n {
                for (k, r) in g
                    .represented_row(i)
                    .ok_or_else(|| invalid("missing source row"))?
                {
                    if i != k && r != 0. {
                        let d = Iv::point(q[i])?.scale(r)?;
                        v[i] = v[i].sub(d)?;
                        v[k] = v[k].add(d)?;
                    }
                }
            }
            let denom = gram[j][j];
            if denom <= 0. || !denom.is_finite() {
                return Err(invalid("modal zero norm"));
            }
            let a = (-q
                .iter()
                .zip(&v)
                .map(|(x, y)| x * (0.5 * y.lo + 0.5 * y.hi))
                .sum::<f64>()
                / denom)
                .max(0.);
            if !a.is_finite() {
                return Err(invalid("modal decay"));
            }
            let gain = exp_neg_interval_enclosure(Iv::point(t)?.scale(a)?)?;
            let mut r = 0.;
            for i in 0..n {
                r = add_up(r, v[i].add(Iv::point(q[i])?.scale(a)?)?.mag())?;
                propagated[j][i] = gain.scale(q[i])?;
            }
            // Avoid subtractive cancellation at small aT; T is always an upper bound.
            let integ = if a > 0. && a * t >= 0.01 {
                t.min(Iv::point(1.)?.sub(gain)?.div(Iv::point(a)?)?.hi.max(0.))
            } else {
                t
            };
            evidence[j] = ModeEvidence {
                decay: a,
                residual_l1: r,
                integrated_l1: mul_up(integ, r)?,
            };
        }
        Ok(Self {
            n,
            q: basis.clone(),
            propagated,
            gram,
            center: vec![Z; n],
            evidence,
        })
    }
    pub fn solve(&mut self, c: &[f64], initial: &[f64], out: &mut [Iv]) -> CoreResult<f64> {
        let n = self.n;
        if c.len() != n
            || initial.len() != n * out.len()
            || out.is_empty()
            || c.iter().chain(initial).any(|x| !x.is_finite())
        {
            return Err(invalid("modal input shape"));
        }
        let a = fit(self.gram, std::array::from_fn(|j| dot(&self.q[j], c)))?;
        let (mut tail, mut sumc) = (0., Z);
        for (i, &ci) in c.iter().enumerate().take(n) {
            let mut rem = Iv::point(ci)?;
            let mut ctr = Z;
            for (j, &aj) in a.iter().enumerate() {
                rem = rem.sub(Iv::point(self.q[j][i])?.scale(aj)?)?;
                ctr = ctr.add(self.propagated[j][i].scale(aj)?)?;
            }
            tail = add_up(tail, rem.mag())?;
            sumc = sumc.add(Iv::point(ci)?)?;
            self.center[i] = ctr;
        }
        for (j, &aj) in a.iter().enumerate() {
            tail = add_up(tail, mul_up(aj.abs(), self.evidence[j].integrated_l1)?)?;
        }
        for (u, o) in initial.chunks_exact(n).zip(out) {
            let lo = u.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = u.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let shift = 0.5 * lo + 0.5 * hi;
            let mut value = sumc.scale(shift)?;
            let mut norm = 0_f64;
            for (&x, &p) in u.iter().zip(&self.center) {
                let d = Iv::point(x)?.sub(Iv::point(shift)?)?;
                norm = norm.max(d.mag());
                value = value.add(p.mul(d)?)?;
            }
            let radius = mul_up(tail, norm)?;
            *o = value.add(Iv::new(-radius, radius)?)?;
        }
        Ok(tail)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn two_modes_exact_source_and_remainder() {
        let g = DiffusionGrid::periodic_box([4, 4], [4., 4.], [0.125, 0.25]).unwrap();
        let q = [
            vec![1. / 16.; 16],
            (0..16).map(|i| [1., 0., -1., 0.][i % 4] / 16.).collect(),
            (0..16).map(|i| [1., 0., -1., 0.][i / 4] / 16.).collect(),
        ];
        let c = (0..16)
            .map(|i| q[0][i] + 0.5 * q[1][i] - 0.25 * q[2][i])
            .collect::<Vec<_>>();
        let y = (0..16)
            .map(|i| 2. + [1., 0., -1., 0.][i % 4] + [1., 0., -1., 0.][i / 4])
            .collect::<Vec<_>>();
        let t = 0.5;
        let mut p = ModePlan::new(&g, &q, t).unwrap();
        let mut out = [Z];
        p.solve(&c, &y, &mut out).unwrap();
        let exact = 2. + 0.25 * (-0.25_f64 * t).exp() - 0.125 * (-0.5_f64 * t).exp();
        let (m, e) = midpoint_bound(out[0]).unwrap();
        assert!((m - exact).abs() < 1e-13 && e < 1e-12);
        // Arbitrary remainder is covered, not silently discarded.
        let mut bad = c.clone();
        bad[0] += 0.01;
        let r = p.solve(&bad, &y, &mut out).unwrap();
        assert!(r > 0.);
        assert!(midpoint_bound(out[0]).unwrap().1 > 1e-4);
    }
}
