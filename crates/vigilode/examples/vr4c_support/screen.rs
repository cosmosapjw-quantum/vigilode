use rodas5p_core::{CoreResult, directed::Interval as Iv};
pub const Z: Iv = Iv { lo: 0., hi: 0. };
use rodas5p_core::{
    CoreError,
    directed::{add_up, mul_up},
};
use rodas5p_integrators::FastDenseSegments;
use vigilode::spatial::DiffusionGrid;
fn fact(n: usize) -> f64 {
    (1..=n).product::<usize>() as f64
}
fn rat(a: f64, b: f64) -> CoreResult<Iv> {
    Iv::point(a)?.div(Iv::point(b)?)
}
#[cfg(test)]
pub fn moments(r: &[Iv; 5], j: usize) -> CoreResult<Iv> {
    let mut out = Z;
    for (k, &v) in r.iter().enumerate() {
        out = out.add(v.mul(rat(fact(k), fact(k + j + 1))?)?)?;
    }
    Ok(out)
}
const C: [[usize; 5]; 5] = [
    [1, 0, 0, 0, 0],
    [1, 1, 0, 0, 0],
    [1, 2, 1, 0, 0],
    [1, 3, 3, 1, 0],
    [1, 4, 6, 4, 1],
];
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct StepBound {
    pub raw: f64,
    pub moments: [f64; 3],
    pub best: f64,
    pub order: usize,
    pub weighted: [f64; 4],
    pub evaluated: usize,
}
pub struct Guard {
    rows: Vec<[(usize, f64); 6]>,
    norm: f64,
    p: Vec<[Iv; 5]>,
    r: Vec<[Iv; 5]>,
    v: Vec<Iv>,
    tmp: Vec<Iv>,
    acc: Vec<Iv>,
    bern: [[Iv; 5]; 5],
    moment: [[Iv; 5]; 3],
    weights: [[Iv; 5]; 4],
}
impl Guard {
    pub fn new(g: &DiffusionGrid) -> CoreResult<Self> {
        let n = g.dimension();
        let mut rows = Vec::with_capacity(n);
        let mut norm = 0_f64;
        for i in 0..n {
            let e = g
                .represented_row(i)
                .ok_or_else(|| CoreError::InvalidInput("missing source edge".into()))?;
            let mut exit = 0.;
            for &(j, a) in &e {
                if a < 0. || !a.is_finite() {
                    return Err(CoreError::InvalidInput("invalid represented rate".into()));
                }
                if j != i {
                    exit = add_up(exit, a)?;
                }
            }
            norm = norm.max(mul_up(2., exit)?);
            rows.push(e);
        }
        let mut bern = [[Z; 5]; 5];
        let mut moment = [[Z; 5]; 3];
        let mut weights = [[Z; 5]; 4];
        for j in 0..5 {
            for l in 0..=j {
                bern[j][l] = rat(C[j][l] as f64, C[4][l] as f64)?;
            }
        }
        for (j, row) in moment.iter_mut().enumerate() {
            for (k, slot) in row.iter_mut().enumerate() {
                *slot = rat(fact(k), fact(k + j + 1))?;
            }
        }
        for (m, row) in weights.iter_mut().enumerate() {
            for (j, slot) in row.iter_mut().enumerate() {
                *slot = rat(fact(4) * fact(4 - j + m), fact(4 - j) * fact(5 + m))?;
            }
        }
        Ok(Self {
            bern,
            moment,
            weights,
            rows,
            norm,
            p: vec![[Z; 5]; n],
            r: vec![[Z; 5]; n],
            v: vec![Z; n],
            tmp: vec![Z; n],
            acc: vec![Z; n],
        })
    }
    pub fn bound(
        &mut self,
        seg: &FastDenseSegments,
        k: usize,
        max_order: usize,
        allowance: Option<f64>,
    ) -> CoreResult<StepBound> {
        let n = self.rows.len();
        if seg.dimension() != n || k >= seg.len() {
            return Err(CoreError::InvalidInput("packet/source shape".into()));
        }
        let h = Iv::point(seg.t_new(k))?.sub(Iv::point(seg.t_old(k))?)?;
        if h.lo <= 0. {
            return Err(CoreError::InvalidInput("nonpositive exact clock".into()));
        }
        for i in 0..n {
            self.p[i] = seg.power_component(k, i)?;
        }
        let mut bmag = [0_f64; 5];
        for i in 0..n {
            for l in 0..5 {
                let mut v = Z;
                for &(j, a) in &self.rows[i] {
                    if j != i && a != 0. {
                        v = v.add(self.p[j][l].sub(self.p[i][l])?.scale(a)?)?;
                    }
                }
                self.r[i][l] = h.mul(v)?;
                if l < 4 {
                    self.r[i][l] = self.r[i][l].sub(self.p[i][l + 1].scale((l + 1) as f64)?)?;
                }
            }
            for (j, bm) in bmag.iter_mut().enumerate() {
                let mut v = Z;
                for l in 0..=j {
                    v = v.add(self.r[i][l].mul(self.bern[j][l])?)?;
                }
                *bm = bm.max(v.mag());
            }
        }
        // Integral of (1-s)^m times the Bernstein basis, exactly rational.
        let mut weighted = [0_f64; 4];
        for (m, wm) in weighted.iter_mut().enumerate().take(max_order + 1) {
            for (j, &bm) in bmag.iter().enumerate() {
                let w = self.weights[m][j];
                *wm = add_up(*wm, mul_up(w.hi, bm)?)?;
            }
        }
        if allowance.is_some_and(|a| weighted[0] <= a) {
            return Ok(StepBound {
                raw: weighted[0],
                moments: [weighted[0]; 3],
                best: weighted[0],
                order: 0,
                weighted,
                evaluated: 0,
            });
        }
        self.acc.fill(Z);
        let q = mul_up(h.hi, self.norm)?;
        let mut qpow = 1.;
        let mut bounds = [weighted[0]; 3];
        for j in 0..max_order {
            for i in 0..n {
                let mut v = Z;
                for l in 0..5 {
                    v = v.add(self.r[i][l].mul(self.moment[j][l])?)?;
                }
                self.v[i] = v;
            }
            for _ in 0..j {
                for i in 0..n {
                    let mut v = Z;
                    for &(l, a) in &self.rows[i] {
                        if i != l && a != 0. {
                            v = v.add(self.v[l].sub(self.v[i])?.scale(a)?)?;
                        }
                    }
                    self.tmp[i] = h.mul(v)?;
                }
                std::mem::swap(&mut self.v, &mut self.tmp);
            }
            let mut mag = 0_f64;
            for i in 0..n {
                self.acc[i] = self.acc[i].add(self.v[i])?;
                mag = mag.max(self.acc[i].mag());
            }
            qpow = mul_up(qpow, q)?;
            let rem = Iv::point(qpow)?
                .mul(Iv::point(weighted[j + 1])?)?
                .div(Iv::point(fact(j + 1))?)?
                .hi;
            bounds[j] = add_up(mag, rem)?;
            if allowance.is_some_and(|a| bounds[j] <= a) {
                return Ok(StepBound {
                    raw: weighted[0],
                    moments: bounds,
                    best: bounds[j],
                    order: j + 1,
                    weighted,
                    evaluated: j + 1,
                });
            }
        }
        let mut best = weighted[0];
        let mut order = 0;
        for (i, &b) in bounds.iter().enumerate() {
            if b < best {
                best = b;
                order = i + 1;
            }
        }
        Ok(StepBound {
            raw: weighted[0],
            moments: bounds,
            best,
            order,
            weighted,
            evaluated: max_order,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_residual_moments_retain_cancellation() {
        // r=1-2s has zero ordinary integral, but first weighted moment 1/6.
        let r = [Iv::point(1.).unwrap(), Iv::point(-2.).unwrap(), Z, Z, Z];
        assert!(moments(&r, 0).unwrap().contains_zero());
        let a = moments(&r, 1).unwrap();
        assert!(a.contains(1. / 6.) && a.mag() > 0.16 && a.mag() < 0.17);
        let r = [Iv::point(3.).unwrap(), Z, Z, Z, Z];
        assert!(moments(&r, 0).unwrap().contains(3.));
        assert!(moments(&r, 2).unwrap().contains(0.5));
    }
}
