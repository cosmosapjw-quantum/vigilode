//! A2: Rigorous Thomson truncation-order selector.
//!
//! Eliminates floating-point under-certification and false cap refusals without
//! relying on `ln`/`exp`:
//! - Tier 1: Directed outward `f64` interval `[lo, hi]` using Knuth TwoSum and
//!   FMA exact-residual `mul`/`div` (purely rational `B_L`, zero `sqrt`).
//! - Tier 2: Exact base-2^32 `BigUint` dyadic-rational comparison whenever the
//!   interval straddles `budget` or an intermediate exits normal `f64` range.
//!
//! Unverifiable extreme bit-widths return `ChooseError::UnverifiableExtremeScale`
//! instead of guessing.

use std::cmp::Ordering;
use std::io::{self, BufRead, Write};

use crate::a1_choose_audit::{fmt_f64_hex, parse_f64_exact};

pub const MAX_L: usize = 64;
const MAX_BIGUINT_LIMBS: usize = 256; // 8192 bits max guard

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChooseError {
    NonFiniteOrNegative,
    UnsupportedDomain,
    BudgetBelowFloor,
    UnresolvedInitialTail,
    OrderCapExceeded,
    UnverifiableExtremeScale,
}

impl ChooseError {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NonFiniteOrNegative => "nonfinite or negative input",
            Self::UnsupportedDomain => "unsupported scales",
            Self::BudgetBelowFloor => "budget below floor 1e-13",
            Self::UnresolvedInitialTail => "unresolved initial radiation (missing >= budget)",
            Self::OrderCapExceeded => "tail order exceeds resource cap",
            Self::UnverifiableExtremeScale => "unverifiable extreme scale (bit guard exceeded)",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CertificationPath {
    OutwardInterval,
    ExactRationalFallback,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RigorousChoice {
    pub l: usize,
    pub path_hi: f64,
    pub damp_hi: Option<f64>,
    pub total_lo: f64,
    pub total_hi: f64,
    pub used_exact_fallback: bool,
    pub certification_path: CertificationPath,
}

#[inline]
fn next_up(x: f64) -> f64 {
    if x.is_nan() || x == f64::INFINITY {
        return x;
    }
    if x == 0.0 {
        return f64::from_bits(1);
    }
    if x > 0.0 {
        f64::from_bits(x.to_bits() + 1)
    } else {
        f64::from_bits(x.to_bits() - 1)
    }
}

#[inline]
fn next_down(x: f64) -> f64 {
    if x.is_nan() || x == f64::NEG_INFINITY {
        return x;
    }
    if x == 0.0 {
        return -f64::from_bits(1);
    }
    if x > 0.0 {
        f64::from_bits(x.to_bits() - 1)
    } else {
        f64::from_bits(x.to_bits() + 1)
    }
}

#[inline]
fn add_down(a: f64, b: f64) -> Option<f64> {
    let s = a + b;
    let bb = s - a;
    if !s.is_finite() || !bb.is_finite() {
        return None;
    }
    let e = (a - (s - bb)) + (b - bb);
    if !e.is_finite() {
        return None;
    }
    Some(if e < 0.0 { next_down(s) } else { s })
}

#[inline]
fn add_up(a: f64, b: f64) -> Option<f64> {
    let s = a + b;
    let bb = s - a;
    if !s.is_finite() || !bb.is_finite() {
        return None;
    }
    let e = (a - (s - bb)) + (b - bb);
    if !e.is_finite() {
        return None;
    }
    Some(if e > 0.0 { next_up(s) } else { s })
}

#[inline]
fn mul_down(a: f64, b: f64) -> Option<f64> {
    if a == 0.0 || b == 0.0 {
        return Some(0.0);
    }
    let p = a * b;
    if !p.is_normal() {
        return None;
    }
    let e = a.mul_add(b, -p);
    if !e.is_finite() {
        return None;
    }
    Some(if e < 0.0 { next_down(p) } else { p })
}

#[inline]
fn mul_up(a: f64, b: f64) -> Option<f64> {
    if a == 0.0 || b == 0.0 {
        return Some(0.0);
    }
    let p = a * b;
    if !p.is_normal() {
        return None;
    }
    let e = a.mul_add(b, -p);
    if !e.is_finite() {
        return None;
    }
    Some(if e > 0.0 { next_up(p) } else { p })
}

#[inline]
fn div_down(a: f64, b: f64) -> Option<f64> {
    if a == 0.0 {
        return Some(0.0);
    }
    let q = a / b;
    if !q.is_normal() {
        return None;
    }
    let qb = q * b;
    if !qb.is_normal() {
        return None;
    }
    let r = (-q).mul_add(b, a);
    if !r.is_finite() {
        return None;
    }
    Some(if r < 0.0 { next_down(q) } else { q })
}

#[inline]
fn div_up(a: f64, b: f64) -> Option<f64> {
    if a == 0.0 {
        return Some(0.0);
    }
    let q = a / b;
    if !q.is_normal() {
        return None;
    }
    let qb = q * b;
    if !qb.is_normal() {
        return None;
    }
    let r = (-q).mul_add(b, a);
    if !r.is_finite() {
        return None;
    }
    Some(if r > 0.0 { next_up(q) } else { q })
}

/// Minimal exact unsigned big integer in little-endian base 2^32.
#[derive(Clone, Debug, PartialEq, Eq)]
struct BigUint {
    limbs: Vec<u32>, // no trailing zeros; zero is empty vec
}

impl BigUint {
    fn zero() -> Self {
        Self { limbs: Vec::new() }
    }
    fn one() -> Self {
        Self { limbs: vec![1] }
    }
    fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }
    fn from_u64(mut v: u64) -> Self {
        let mut limbs = Vec::new();
        while v != 0 {
            limbs.push((v & 0xffff_ffff) as u32);
            v >>= 32;
        }
        Self { limbs }
    }
    fn trim(&mut self) {
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
    }
    fn check_cap(&self) -> Result<(), ChooseError> {
        if self.limbs.len() > MAX_BIGUINT_LIMBS {
            Err(ChooseError::UnverifiableExtremeScale)
        } else {
            Ok(())
        }
    }
    fn mul_u64(&self, k: u64) -> Result<Self, ChooseError> {
        if k == 0 || self.is_zero() {
            return Ok(Self::zero());
        }
        if k == 1 {
            return Ok(self.clone());
        }
        let mut out = self.clone();
        if k <= u32::MAX as u64 {
            let kk = k as u64;
            let mut carry = 0u64;
            for limb in &mut out.limbs {
                let prod = (*limb as u64) * kk + carry;
                *limb = prod as u32;
                carry = prod >> 32;
            }
            if carry != 0 {
                out.limbs.push(carry as u32);
            }
            out.check_cap()?;
            Ok(out)
        } else {
            self.mul(&Self::from_u64(k))
        }
    }
    fn mul(&self, other: &Self) -> Result<Self, ChooseError> {
        if self.is_zero() || other.is_zero() {
            return Ok(Self::zero());
        }
        if self.limbs.len() + other.limbs.len() > MAX_BIGUINT_LIMBS + 1 {
            return Err(ChooseError::UnverifiableExtremeScale);
        }
        let mut out = vec![0u32; self.limbs.len() + other.limbs.len()];
        for (i, &a) in self.limbs.iter().enumerate() {
            let mut carry = 0u64;
            let au = a as u64;
            for (j, &b) in other.limbs.iter().enumerate() {
                let cur = out[i + j] as u64 + au * (b as u64) + carry;
                out[i + j] = cur as u32;
                carry = cur >> 32;
            }
            let mut idx = i + other.limbs.len();
            while carry != 0 {
                let cur = out[idx] as u64 + carry;
                out[idx] = cur as u32;
                carry = cur >> 32;
                idx += 1;
            }
        }
        let mut res = Self { limbs: out };
        res.trim();
        res.check_cap()?;
        Ok(res)
    }
    fn shl_bits(&self, bits: u32) -> Result<Self, ChooseError> {
        if bits == 0 || self.is_zero() {
            return Ok(self.clone());
        }
        let word_shift = (bits / 32) as usize;
        let bit_shift = bits % 32;
        if self.limbs.len() + word_shift + usize::from(bit_shift != 0) > MAX_BIGUINT_LIMBS {
            return Err(ChooseError::UnverifiableExtremeScale);
        }
        let mut out = vec![0u32; word_shift];
        if bit_shift == 0 {
            out.extend_from_slice(&self.limbs);
        } else {
            let mut carry = 0u32;
            for &limb in &self.limbs {
                out.push((limb << bit_shift) | carry);
                carry = limb >> (32 - bit_shift);
            }
            if carry != 0 {
                out.push(carry);
            }
        }
        let mut res = Self { limbs: out };
        res.trim();
        res.check_cap()?;
        Ok(res)
    }
    fn pow(&self, exp: u32) -> Result<Self, ChooseError> {
        let mut base = self.clone();
        let mut acc = Self::one();
        let mut e = exp;
        while e > 0 {
            if e & 1 == 1 {
                acc = acc.mul(&base)?;
            }
            e >>= 1;
            if e > 0 {
                base = base.mul(&base)?;
            }
        }
        Ok(acc)
    }
    fn cmp_val(&self, other: &Self) -> Ordering {
        match self.limbs.len().cmp(&other.limbs.len()) {
            Ordering::Equal => {
                for (a, b) in self.limbs.iter().rev().zip(other.limbs.iter().rev()) {
                    match a.cmp(b) {
                        Ordering::Equal => continue,
                        ord => return ord,
                    }
                }
                Ordering::Equal
            }
            ord => ord,
        }
    }
}

/// Exact representation `mant * 2^exp` for a finite nonnegative `f64`.
fn decode_dyadic(x: f64) -> (u64, i32) {
    debug_assert!(x.is_finite() && x >= 0.0);
    if x == 0.0 {
        return (0, 0);
    }
    let bits = x.to_bits();
    let exp_bits = ((bits >> 52) & 0x7ff) as i32;
    let frac = bits & ((1u64 << 52) - 1);
    let (mut m, mut e) = if exp_bits == 0 {
        (frac, -1074)
    } else {
        ((1u64 << 52) | frac, exp_bits - 1023 - 52)
    };
    let tz = m.trailing_zeros();
    m >>= tz;
    e += tz as i32;
    (m, e)
}

/// Compare two positive dyadics `lhs_num * 2^lhs_exp <= rhs_num * 2^rhs_exp`.
fn cmp_dyadic(lhs_num: &BigUint, lhs_exp: i64, rhs_num: &BigUint, rhs_exp: i64) -> Result<Ordering, ChooseError> {
    if lhs_num.is_zero() && rhs_num.is_zero() {
        return Ok(Ordering::Equal);
    }
    if lhs_num.is_zero() {
        return Ok(Ordering::Less);
    }
    if rhs_num.is_zero() {
        return Ok(Ordering::Greater);
    }
    // Check approximate bit length gap first so extreme tiny/huge exponents resolve in O(1)!
    let bit_len = |b: &BigUint| -> i64 {
        let top = *b.limbs.last().unwrap();
        ((b.limbs.len() - 1) as i64) * 32 + (32 - top.leading_zeros() as i64)
    };
    let lhs_hi = bit_len(lhs_num) + lhs_exp;
    let rhs_hi = bit_len(rhs_num) + rhs_exp;
    if lhs_hi <= rhs_hi - 2 {
        return Ok(Ordering::Less);
    }
    if rhs_hi <= lhs_hi - 2 {
        return Ok(Ordering::Greater);
    }
    let min_e = lhs_exp.min(rhs_exp);
    let ls = lhs_exp - min_e;
    let rs = rhs_exp - min_e;
    if ls > (MAX_BIGUINT_LIMBS as i64) * 32 || rs > (MAX_BIGUINT_LIMBS as i64) * 32 {
        return Err(ChooseError::UnverifiableExtremeScale);
    }
    let l = lhs_num.shl_bits(ls as u32)?;
    let r = rhs_num.shl_bits(rs as u32)?;
    Ok(l.cmp_val(&r))
}

/// Exact subtraction `budget - missing` (for `budget > missing >= 0`) as `(BigUint, exp2)`.
fn exact_positive_diff(budget: f64, missing: f64) -> Result<(BigUint, i64), ChooseError> {
    let (bm, be) = decode_dyadic(budget);
    let (mm, me) = decode_dyadic(missing);
    if mm == 0 {
        return Ok((BigUint::from_u64(bm), be as i64));
    }
    let min_e = (be as i64).min(me as i64);
    let bs = (be as i64) - min_e;
    let ms = (me as i64) - min_e;
    if bs > (MAX_BIGUINT_LIMBS as i64) * 32 || ms > (MAX_BIGUINT_LIMBS as i64) * 32 {
        // Fallback: if missing is unimaginably tiny compared to budget, cannot form exact diff cheaply.
        return Err(ChooseError::UnverifiableExtremeScale);
    }
    let b = BigUint::from_u64(bm).shl_bits(bs as u32)?;
    let m = BigUint::from_u64(mm).shl_bits(ms as u32)?;
    // Subtract b - m
    let mut out = b.limbs.clone();
    let mut borrow = 0i64;
    for (i, limb) in out.iter_mut().enumerate() {
        let mi = if i < m.limbs.len() { m.limbs[i] as i64 } else { 0 };
        let diff = (*limb as i64) - mi - borrow;
        if diff < 0 {
            *limb = (diff + (1i64 << 32)) as u32;
            borrow = 1;
        } else {
            *limb = diff as u32;
            borrow = 0;
        }
    }
    assert_eq!(borrow, 0);
    let mut res = BigUint { limbs: out };
    res.trim();
    Ok((res, min_e))
}

fn exact_b_l_num_den(l: usize) -> Result<(BigUint, BigUint), ChooseError> {
    let mut num = BigUint::one();
    let mut den = BigUint::one();
    for j in 2..=l {
        let jj = (j + 1) as u64;
        num = num.mul_u64(jj * jj)?;
        den = den.mul_u64(((2 * j + 1) * (2 * j + 3)) as u64)?;
    }
    Ok((num, den))
}

fn exact_path_le_slack(
    t: f64,
    norm0: f64,
    slack: &(BigUint, i64),
    l: usize,
) -> Result<bool, ChooseError> {
    if t == 0.0 || norm0 == 0.0 {
        return Ok(true);
    }
    let r = (l - 1) as u32;
    let (tm, te) = decode_dyadic(t);
    let (nm, ne) = decode_dyadic(norm0);
    let (bn, bd) = exact_b_l_num_den(l)?;
    let mut fact = BigUint::one();
    for k in 2..=(2 * r as u64) {
        fact = fact.mul_u64(k)?;
    }
    let t_pow = BigUint::from_u64(tm).pow(2 * r)?;
    let lhs_num = BigUint::from_u64(nm).mul(&bn)?.mul(&t_pow)?;
    let lhs_exp = (ne as i64) + (2 * r as i64) * (te as i64);
    let rhs_num = slack.0.mul(&bd)?.mul(&fact)?;
    let rhs_exp = slack.1;
    Ok(cmp_dyadic(&lhs_num, lhs_exp, &rhs_num, rhs_exp)? != Ordering::Greater)
}

fn exact_damp_le_slack(
    t: f64,
    nu: f64,
    norm0: f64,
    slack: &(BigUint, i64),
    l: usize,
) -> Result<bool, ChooseError> {
    if t == 0.0 || norm0 == 0.0 {
        return Ok(true);
    }
    if nu == 0.0 {
        return Ok(false);
    }
    let r = (l - 1) as u32;
    let (tm, te) = decode_dyadic(t);
    let (vm, ve) = decode_dyadic(nu);
    let (nm, ne) = decode_dyadic(norm0);
    let (bn, bd) = exact_b_l_num_den(l)?;
    let nu_pow = BigUint::from_u64(vm).pow(2 * r - 1)?;
    let lhs_num = BigUint::from_u64(nm).mul(&bn)?.mul_u64(tm)?;
    let lhs_exp = (ne as i64) + (te as i64);
    let rhs_num = slack.0.mul(&bd)?.mul(&nu_pow)?;
    let rhs_exp = slack.1 + ((2 * r - 1) as i64) * (ve as i64);
    Ok(cmp_dyadic(&lhs_num, lhs_exp, &rhs_num, rhs_exp)? != Ordering::Greater)
}

fn step_interval(
    lo: Option<f64>,
    hi: Option<f64>,
    num: f64,
    den: f64,
) -> (Option<f64>, Option<f64>) {
    let nlo = lo.and_then(|v| mul_down(v, num)).and_then(|v| div_down(v, den));
    let nhi = hi.and_then(|v| mul_up(v, num)).and_then(|v| div_up(v, den));
    (nlo, nhi)
}

/// Rigorous Thomson truncation-order selector matching S24's domain guards and formula.
pub fn choose_rigorous(
    t: f64,
    nu: f64,
    norm0: f64,
    missing: f64,
    budget: f64,
) -> Result<RigorousChoice, ChooseError> {
    if ![t, nu, norm0, missing, budget]
        .iter()
        .all(|x| x.is_finite() && *x >= 0.0)
    {
        return Err(ChooseError::NonFiniteOrNegative);
    }
    if t > 128.0 || nu > 1000.0 || norm0 > 4.0 {
        return Err(ChooseError::UnsupportedDomain);
    }
    if budget < 1e-13 {
        return Err(ChooseError::BudgetBelowFloor);
    }
    if missing >= budget {
        return Err(ChooseError::UnresolvedInitialTail);
    }

    // Track outward intervals for path_L and damp_L (None means interval escaped normal f64 range).
    let mut path_lo = Some(norm0);
    let mut path_hi = Some(norm0);
    let mut damp_lo = if nu > 0.0 {
        mul_down(norm0, t).and_then(|v| mul_down(v, nu))
    } else {
        None
    };
    let mut damp_hi = if nu > 0.0 {
        mul_up(norm0, t).and_then(|v| mul_up(v, nu))
    } else {
        None
    };
    let mut used_exact = false;

    for l in 2..=MAX_L {
        let r = (2 * (l - 1)) as f64;
        let j = (l + 1) as f64;
        let b_num = j * j;
        let b_den = (2 * l + 1) as f64 * (2 * l + 3) as f64;

        // path *= B_L_step * (t / r) * (t / (r - 1))
        (path_lo, path_hi) = step_interval(path_lo, path_hi, b_num, b_den);
        (path_lo, path_hi) = step_interval(path_lo, path_hi, t, r);
        (path_lo, path_hi) = step_interval(path_lo, path_hi, t, r - 1.0);

        if nu > 0.0 {
            (damp_lo, damp_hi) = step_interval(damp_lo, damp_hi, b_num, b_den);
            (damp_lo, damp_hi) = step_interval(damp_lo, damp_hi, 1.0, nu);
            (damp_lo, damp_hi) = step_interval(damp_lo, damp_hi, 1.0, nu);
        }

        // Compute outward total = missing + min(path, damp) when intervals stay normal.
        let tail_lo = match (path_lo, nu > 0.0, damp_lo) {
            (Some(p), false, _) => Some(p),
            (Some(p), true, Some(d)) => Some(p.min(d)),
            _ => None,
        };
        let tail_hi = match (path_hi, nu > 0.0, damp_hi) {
            (Some(p), false, _) => Some(p),
            (Some(p), true, Some(d)) => Some(p.min(d)),
            (Some(p), true, None) => Some(p),
            (None, true, Some(d)) => Some(d),
            _ => None,
        };

        let tot_lo = tail_lo.and_then(|v| add_down(missing, v));
        let tot_hi = tail_hi.and_then(|v| add_up(missing, v));

        let decided = match (tot_lo, tot_hi) {
            (Some(_), Some(hi)) if hi <= budget => Some((true, false)),
            (Some(lo), _) if lo > budget => Some((false, false)),
            _ => {
                // Ambiguous straddle or subnormal/overflow exit: switch to exact BigUint comparison!
                used_exact = true;
                let slack = exact_positive_diff(budget, missing)?;
                let pass = exact_path_le_slack(t, norm0, &slack, l)?
                    || exact_damp_le_slack(t, nu, norm0, &slack, l)?;
                Some((pass, true))
            }
        };

        if let Some((true, exact_here)) = decided {
            return Ok(RigorousChoice {
                l,
                path_hi: path_hi.unwrap_or(f64::INFINITY),
                damp_hi: if nu > 0.0 {
                    Some(damp_hi.unwrap_or(f64::INFINITY))
                } else {
                    None
                },
                total_lo: tot_lo.unwrap_or(missing),
                total_hi: tot_hi.unwrap_or(budget),
                used_exact_fallback: used_exact,
                certification_path: if exact_here {
                    CertificationPath::ExactRationalFallback
                } else {
                    CertificationPath::OutwardInterval
                },
            });
        }
    }
    Err(ChooseError::OrderCapExceeded)
}

/// CLI protocol: reads `t nu norm0 missing budget` lines on stdin.
/// Prints `OK <l> <path_hi_bits> <damp_hi_bits_or_-> <total_lo_bits> <total_hi_bits> <mode>` or `ERR <msg>`.
pub fn run_cli() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    for line in stdin.lock().lines() {
        let line = line.expect("stdin read");
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = t.split_whitespace().collect();
        if cols.len() != 5 {
            writeln!(out, "ERR bad input column count").unwrap();
            continue;
        }
        let parsed: Result<Vec<f64>, String> = cols.iter().map(|s| parse_f64_exact(s)).collect();
        match parsed {
            Ok(v) => match choose_rigorous(v[0], v[1], v[2], v[3], v[4]) {
                Ok(c) => {
                    let damp_s = c.damp_hi.map_or_else(|| "-".to_string(), fmt_f64_hex);
                    let mode_s = match c.certification_path {
                        CertificationPath::OutwardInterval => "interval",
                        CertificationPath::ExactRationalFallback => "exact",
                    };
                    writeln!(
                        out,
                        "OK {} {} {} {} {} {}",
                        c.l,
                        fmt_f64_hex(c.path_hi),
                        damp_s,
                        fmt_f64_hex(c.total_lo),
                        fmt_f64_hex(c.total_hi),
                        mode_s
                    )
                    .unwrap();
                }
                Err(e) => {
                    writeln!(out, "ERR {}", e.as_str()).unwrap();
                }
            },
            Err(e) => {
                writeln!(out, "ERR parse {e}").unwrap();
            }
        }
    }
    out.flush().unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_s24_t64_ok_and_t128_cap_refusal() {
        let c64 = choose_rigorous(64.0, 0.0, 1.0, 0.0, 1e-13).unwrap();
        assert!(c64.l <= MAX_L);
        assert_eq!(
            choose_rigorous(128.0, 0.0, 1.0, 0.0, 1e-13).unwrap_err(),
            ChooseError::OrderCapExceeded
        );
    }

    #[test]
    fn fixes_a1_missing_absorption_counterexample() {
        let budget = 1.0_f64;
        let missing = f64::from_bits(budget.to_bits() - 1);
        let t = 2.0_f64.powi(-25);
        let c = choose_rigorous(t, 0.0, 1.0, missing, budget).unwrap();
        assert_eq!(c.l, 3);
        assert!(c.used_exact_fallback);
    }

    #[test]
    fn fixes_a1_over_order_counterexample() {
        // From A1: t=2.0, nu=0.0, norm0=1.0, missing=0.0, budget=0x1.64a893adcd260p-5 -> exact L=3
        let budget = parse_f64_exact("0x1.64a893adcd260p-5").unwrap();
        let c = choose_rigorous(2.0, 0.0, 1.0, 0.0, budget).unwrap();
        assert_eq!(c.l, 3);
    }

    #[test]
    fn rejects_invalid_and_unresolved_inputs() {
        assert_eq!(
            choose_rigorous(1.0, 1.0, 1.0, 0.1, 1e-5).unwrap_err(),
            ChooseError::UnresolvedInitialTail
        );
        assert_eq!(
            choose_rigorous(f64::NAN, 1.0, 1.0, 0.0, 1e-6).unwrap_err(),
            ChooseError::NonFiniteOrNegative
        );
        assert_eq!(
            choose_rigorous(2.0, -1.0, 1.0, 0.0, 1e-6).unwrap_err(),
            ChooseError::NonFiniteOrNegative
        );
        assert_eq!(
            choose_rigorous(1.0, 1.0, 1.0, 0.0, 1e-14).unwrap_err(),
            ChooseError::BudgetBelowFloor
        );
        assert_eq!(
            choose_rigorous(129.0, 0.0, 1.0, 0.0, 1e-6).unwrap_err(),
            ChooseError::UnsupportedDomain
        );
    }

    #[test]
    fn handles_subnormal_and_zero_edges() {
        assert_eq!(choose_rigorous(0.0, 1.0, 1.0, 0.0, 1e-6).unwrap().l, 2);
        assert_eq!(
            choose_rigorous(f64::from_bits(1), 0.0, 1.0, 0.0, 1e-13)
                .unwrap()
                .l,
            2
        );
        assert_eq!(
            choose_rigorous(1.0, f64::from_bits(1), 1.0, 0.0, 1e-13)
                .unwrap()
                .l,
            8
        );
        assert_eq!(choose_rigorous(10.0, 100.0, 0.0, 0.0, 1e-13).unwrap().l, 2);
    }
}
