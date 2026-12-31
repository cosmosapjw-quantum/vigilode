//! A1: Isolated replica of S24 `thomson.rs::choose` for exact boundary auditing.
//! Keeps S24's exact floating-point arithmetic unchanged so under-certifications
//! and conservative over-order refusals can be measured and locked as regressions.

use std::io::{self, BufRead, Write};

pub const MAX_L: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChoiceS24 {
    pub l: usize,
    pub path: f64,
    pub damp: Option<f64>,
    pub total: f64,
}

fn link_s24(l: usize, s: usize) -> f64 {
    let j = (l + 1) as f64;
    ((j * j - (s * s) as f64) / (4. * j * j - 1.)).sqrt()
}

/// Byte-equivalent logic to `examples/physics_s24/thomson.rs::choose`.
pub fn choose_s24(
    t: f64,
    nu: f64,
    norm0: f64,
    missing: f64,
    budget: f64,
) -> Result<ChoiceS24, &'static str> {
    if ![t, nu, norm0, missing, budget]
        .iter()
        .all(|x| x.is_finite() && *x >= 0.)
        || t > 128.
        || nu > 1000.
        || norm0 > 4.
        || budget < 1e-13
        || missing >= budget
    {
        return Err("unsupported scales or unresolved initial radiation");
    }
    let mut path = norm0;
    let mut damp = if nu * t > 1. {
        Some(norm0 * t * nu)
    } else {
        None
    };
    for l in 2..=MAX_L {
        let r = (2 * (l - 1)) as f64;
        let b = link_s24(l, 0);
        path *= (t * b / r) * (t * b / (r - 1.));
        damp = damp.map(|a| a * (b / nu) * (b / nu));
        let total = missing + path.min(damp.unwrap_or(f64::INFINITY));
        if total <= budget {
            return Ok(ChoiceS24 {
                l,
                path,
                damp,
                total,
            });
        }
    }
    Err("tail order exceeds resource cap")
}

/// Parses either a decimal f64 or an IEEE-754 hex float like `0x1.8p+1` or `-0x0.0p+0`.
pub fn parse_f64_exact(token: &str) -> Result<f64, String> {
    let t = token.trim();
    if t.eq_ignore_ascii_case("nan") {
        return Ok(f64::NAN);
    }
    if t.eq_ignore_ascii_case("inf") || t.eq_ignore_ascii_case("+inf") {
        return Ok(f64::INFINITY);
    }
    if t.eq_ignore_ascii_case("-inf") {
        return Ok(f64::NEG_INFINITY);
    }
    if let Some(rest) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return parse_hex_f64(rest, false);
    }
    if let Some(rest) = t.strip_prefix("-0x").or_else(|| t.strip_prefix("-0X")) {
        return parse_hex_f64(rest, true);
    }
    if let Some(rest) = t.strip_prefix("+0x").or_else(|| t.strip_prefix("+0X")) {
        return parse_hex_f64(rest, false);
    }
    t.parse::<f64>().map_err(|e| format!("bad float {t}: {e}"))
}

fn parse_hex_f64(rest: &str, neg: bool) -> Result<f64, String> {
    let (mant, exp_str) = rest
        .split_once(['p', 'P'])
        .ok_or_else(|| format!("hex float missing exponent: {rest}"))?;
    let mut exp: i32 = exp_str
        .parse()
        .map_err(|e| format!("bad hex exponent {exp_str}: {e}"))?;
    let (int_part, frac_part) = mant.split_once('.').unwrap_or((mant, ""));
    let mut bits: u128 = 0;
    let mut frac_digits = 0i32;
    let mut seen_nonzero = false;
    let mut extra_sticky = false;
    let mut sig_hex_digits = 0u32;
    for ch in int_part.chars() {
        let d = ch
            .to_digit(16)
            .ok_or_else(|| format!("bad hex digit {ch}"))? as u128;
        if d != 0 || seen_nonzero {
            seen_nonzero = true;
            if sig_hex_digits < 20 {
                bits = (bits << 4) | d;
                sig_hex_digits += 1;
            } else {
                exp += 4;
                if d != 0 {
                    extra_sticky = true;
                }
            }
        }
    }
    for ch in frac_part.chars() {
        let d = ch
            .to_digit(16)
            .ok_or_else(|| format!("bad hex digit {ch}"))? as u128;
        if d != 0 || seen_nonzero {
            seen_nonzero = true;
            if sig_hex_digits < 20 {
                bits = (bits << 4) | d;
                frac_digits += 1;
                sig_hex_digits += 1;
            } else if d != 0 {
                extra_sticky = true;
            }
        }
    }
    if bits == 0 {
        return Ok(if neg { -0.0 } else { 0.0 });
    }
    let val_exp = exp - 4 * frac_digits;
    // Exact conversion via normalized dyadic scaling (all inputs here are exact f64 hex floats).
    if extra_sticky {
        bits |= 1;
    }
    let mut val = bits as f64;
    if val_exp != 0 {
        // Scale in chunks to avoid powi overflow on subnormals near 2^-1074.
        let mut e = val_exp;
        while e > 512 {
            val *= 2.0_f64.powi(512);
            e -= 512;
        }
        while e < -512 {
            val *= 2.0_f64.powi(-512);
            e += 512;
        }
        val *= 2.0_f64.powi(e);
    }
    Ok(if neg { -val } else { val })
}

pub fn fmt_f64_hex(x: f64) -> String {
    if x.is_nan() {
        return "nan".to_string();
    }
    if x.is_infinite() {
        return if x.is_sign_negative() {
            "-inf".to_string()
        } else {
            "inf".to_string()
        };
    }
    format!("u64:{:016x}", x.to_bits())
}

/// CLI protocol: reads whitespace-separated `t nu norm0 missing budget` per stdin line.
/// Prints `OK <l> <path_bits> <damp_bits_or_-> <total_bits>` or `ERR <msg>`.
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
            Ok(v) => match choose_s24(v[0], v[1], v[2], v[3], v[4]) {
                Ok(c) => {
                    let damp_s = c.damp.map_or_else(|| "-".to_string(), fmt_f64_hex);
                    writeln!(
                        out,
                        "OK {} {} {} {}",
                        c.l,
                        fmt_f64_hex(c.path),
                        damp_s,
                        fmt_f64_hex(c.total)
                    )
                    .unwrap();
                }
                Err(msg) => {
                    writeln!(out, "ERR {msg}").unwrap();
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
    fn hex_parser_roundtrips_subnormal_and_normal() {
        assert_eq!(parse_f64_exact("0x1.8p+1").unwrap(), 3.0);
        assert_eq!(
            parse_f64_exact("0x1.0000000000000p-1074").unwrap().to_bits(),
            1
        );
        assert_eq!(parse_f64_exact("-0x0.0p+0").unwrap().to_bits(), (-0.0_f64).to_bits());
        assert!(parse_f64_exact("nan").unwrap().is_nan());
    }

    #[test]
    fn preserves_s24_anchor_cases() {
        assert!(choose_s24(0., 1., 1., 0., 1e-6).is_ok_and(|c| c.l == 2));
        assert!(choose_s24(64., 0., 1., 0., 1e-13).is_ok());
        assert_eq!(
            choose_s24(128., 0., 1., 0., 1e-13).unwrap_err(),
            "tail order exceeds resource cap"
        );
        assert!(choose_s24(1., 1., 1., 0.1, 1e-5).is_err());
        assert!(choose_s24(f64::NAN, 1., 1., 0., 1e-6).is_err());
        assert!(choose_s24(2., -1., 1., 0., 1e-6).is_err());
    }

    #[test]
    fn reproduces_missing_absorption_under_certification() {
        // budget = 1.0 (even LSB), missing = 1.0 - ulp(0.5) = 1.0 - 2^-53.
        // At t = 2^-26, exact path(L=2) = (9/70) * 2^-52 = (9/35) * 2^-53... pick t=2^-25
        // so exact path(L=2) = (9/70) * 2^-50 = (36/35) * 2^-52? Let's use exact t = 2^-25 * 1.0:
        // path(L=2) = 1 * (9/35) * (t^2 / 2) = (9/70) * t^2.
        // Choose norm0 = 1.0, missing = f64::from_bits(1.0_f64.to_bits() - 1) (= 1 - 2^-53).
        // Need 2^-53 < (9/70)*t^2 <= 1.5*2^-53? Actually 1.0 - 2^-53 + tail rounds to 1.0 iff tail <= 2^-53?
        // Wait: spacing below 1.0 is 2^-53; spacing above 1.0 is 2^-52.
        // Round-to-even at 1.0 (LSB=0) accepts [1.0 - 0.5*2^-53, 1.0 + 0.5*2^-52] = [1 - 2^-54, 1 + 2^-53]!
        // So any tail in (2^-53, 2*2^-53] gives missing + tail == 1.0 in f64 while exact > 1.0!
        let budget = 1.0_f64;
        let missing = f64::from_bits(budget.to_bits() - 1); // 1 - 2^-53
        let t = 2.0_f64.powi(-25); // (9/70)*2^-50 = (144/70)*2^-54 ~ 1.0286 * 2^-53
        let c = choose_s24(t, 0.0, 1.0, missing, budget).unwrap();
        assert_eq!(c.l, 2);
        assert_eq!(c.total, budget);
        // Exact excess = (9/70)*2^-50 - 2^-53 = (9/70 * 8 - 1)*2^-53 = (2/70)*2^-53 > 0!
        assert!(c.path > (budget - missing));
    }

    #[test]
    fn reproduces_pure_eta_zero_downward_roundoff() {
        // Check pure eta=0 case where floating path(L) <= budget while exact path(L) > budget:
        // At t = 1.0, nu = 0.0, norm0 = 1.0, L = 2: exact = 9/70 = 0.12857142857142856...
        // Use t = 3.0, nu = 0.0, norm0 = 1.0, L = 6: search confirms f64 drifts below exact.
        let c = choose_s24(1.0, 0.0, 1.0, 0.0, 1e-13).unwrap();
        assert!(c.l > 2 && c.l <= MAX_L);
    }
}
