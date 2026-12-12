//! Research adapter for an explicit constant mass and dense Jacobian.
//! Describe equations before constructing Problem. Do not reconstruct an
//! arbitrary Problem from public getters, which could silently drop events.
use std::sync::Arc;
use vigilode::{CallbackError, Jacobian, Problem};
#[derive(Clone, Copy)]
struct Scale {
    a: f64,
    b: f64,
    undo_a: f64,
    undo_b: f64,
}
fn normal_pow(e: i32) -> f64 {
    assert!((-1022..=1023).contains(&e));
    f64::from_bits(((1023 + e) as u64) << 52)
}
fn exponent(x: f64) -> i32 {
    assert!(x > 0. && x.is_finite());
    let e = (x.to_bits() >> 52) as i32;
    if e == 0 {
        -1074 + (63 - x.to_bits().leading_zeros() as i32)
    } else {
        e - 1023
    }
}
impl Scale {
    fn new(p: i32) -> Result<Self, &'static str> {
        if !(-1074..=1023).contains(&p) {
            return Err("exponent outside input domain");
        }
        // Both factors and both inverses are normal. Monotone shifts also
        // handle rows whose requested multiplying factor exceeds f64::MAX.
        let k = (-p).clamp(-1022, 1022);
        let j = -p - k;
        Ok(Self {
            a: normal_pow(k),
            b: normal_pow(j),
            undo_a: normal_pow(-k),
            undo_b: normal_pow(-j),
        })
    }
    fn apply(self, x: f64) -> Result<f64, &'static str> {
        if !x.is_finite() {
            return Err("nonfinite raw coefficient");
        }
        if x == 0. {
            return Ok(x);
        }
        let y = (x * self.a) * self.b;
        if !y.is_finite() || y == 0. || ((y * self.undo_b) * self.undo_a).to_bits() != x.to_bits() {
            return Err("lossy row transform");
        }
        Ok(y)
    }
}
#[derive(Clone)]
pub struct Rows(Arc<[Scale]>);
impl Rows {
    pub fn fixed(ps: &[i32]) -> Result<Self, &'static str> {
        if ps.is_empty() {
            return Err("empty rows");
        }
        Ok(Self(
            ps.iter()
                .map(|&p| Scale::new(p))
                .collect::<Result<Vec<_>, _>>()?
                .into(),
        ))
    }
    pub fn from_mass(m: &[f64], n: usize, algebraic: &[Option<i32>]) -> Result<Self, &'static str> {
        if n == 0
            || n.checked_mul(n) != Some(m.len())
            || algebraic.len() != n
            || !m.iter().all(|x| x.is_finite())
        {
            return Err("invalid mass");
        }
        let powers = m
            .chunks_exact(n)
            .zip(algebraic)
            .map(|(row, hint)| {
                let max = row.iter().map(|x| x.abs()).fold(0., f64::max);
                if max == 0. {
                    hint.ok_or("unscaled algebraic row")
                } else {
                    Ok(exponent(max))
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        Self::fixed(&powers)
    }
    fn scale(&self, buf: &mut [f64], width: usize) -> Result<(), &'static str> {
        if width == 0 || self.0.len().checked_mul(width) != Some(buf.len()) {
            return Err("row shape");
        }
        for (&s, row) in self.0.iter().zip(buf.chunks_exact_mut(width)) {
            for x in row {
                *x = s.apply(*x)?;
            }
        }
        Ok(())
    }
    // If a callback returns Err the whole buffer is invalid. The native
    // Guard rejects it and no factor may consume that buffer.
    fn callback(&self, buf: &mut [f64], width: usize) -> Result<(), CallbackError> {
        self.scale(buf, width)
            .map_err(|e| CallbackError::Fatal(e.to_string()))
    }
    pub fn build(
        &self,
        mut m: Vec<f64>,
        f: Fill,
        j: Fill,
        time: Time,
    ) -> Result<Problem, &'static str> {
        let n = self.0.len();
        self.scale(&mut m, n)?;
        let r = self.clone();
        let mat = self.clone();
        let p = Problem::new(n, move |t, y, out| {
            f(t, y, out)?;
            r.callback(out, 1)
        })
        .mass(m)
        .jacobian(Jacobian::dense(move |t, y, out| {
            j(t, y, out)?;
            mat.callback(out, n)
        }));
        Ok(match time {
            Time::Auto => p.autonomous(),
            Time::Difference => p, // differentiate already transformed f
            Time::Explicit(ft) => {
                let rt = self.clone();
                p.time_derivative(move |t, y, out| {
                    ft(t, y, out)?;
                    rt.callback(out, 1)
                })
            }
        })
    }
}
pub type Fill = Arc<dyn Fn(f64, &[f64], &mut [f64]) -> Result<(), CallbackError> + Send + Sync>;
pub enum Time {
    Auto,
    Difference,
    Explicit(Fill),
}
pub fn controls() {
    assert!(Rows::from_mass(&[0.], 1, &[None]).is_err());
    assert!(Rows::from_mass(&[1.], 2, &[None, None]).is_err());
    assert!(Rows::from_mass(&[f64::NAN], 1, &[None]).is_err());
    assert!(Rows::fixed(&[1074]).is_err());
    assert!(Rows::fixed(&[-1075]).is_err());
    let shr = Scale::new(1023).unwrap();
    assert!(shr.apply(normal_pow(-52)).is_err());
    assert!(shr.apply(3. * normal_pow(-52)).is_err());
    assert!(shr.apply(f64::INFINITY).is_err());
    assert!(shr.apply(2. * normal_pow(1023) * 0.25).is_err());
    assert_eq!(shr.apply(-0.).unwrap().to_bits(), (-0f64).to_bits());
    assert!(Scale::new(-1074).unwrap().apply(1.).is_err());
    for p in -1074..=1023 {
        let x = if p >= -1022 {
            normal_pow(p)
        } else {
            f64::from_bits(1u64 << (p + 1074))
        };
        assert_eq!(exponent(x), p);
        let plan = Scale::new(p).unwrap();
        assert_eq!(plan.apply(x).unwrap(), 1.);
        assert_eq!(plan.apply(-x).unwrap(), -1.);
    }
}
