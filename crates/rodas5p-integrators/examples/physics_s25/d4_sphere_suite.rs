//! D4: Benchmark suite across 6 sphere field families (constant, polar impulse,
//! equatorial impulse, strictly positive smooth, zero-grazing smooth, rotated quadrupole)
//! separating smooth interior order from zero-grazing order drop, plus explicit
//! `select_verified_sphere_route` refusing incompatible simultaneous guarantees.

use std::f64::consts::PI;
use std::time::Instant;

use crate::d3_sphere_fct::SphereFctFv4;
use rodas5p_integrators::mol::SphereGrid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SphereRouteRequest {
    pub need_nonnegative: bool,
    pub need_mass_conservation: bool,
    pub need_interior_4th_order: bool,
    pub declared_band_limited: bool,
    pub polar_ring_4th_order_required: bool,
    pub n_t: usize,
    pub n_p: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SphereRoute {
    SphereFctFv4Substepped,
    SphereLaplacian4FvR2,
    SphereLaplacianMarkovR1,
    GuardedPolarSpectral,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SphereRouteRefusal {
    PolarRingFourthOrderUnverified,
    GridTooSmallForFctFv4,
    BandLimitRequiredForSpectral,
}

impl SphereRouteRefusal {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PolarRingFourthOrderUnverified => "polar_ring_fourth_order_unverified",
            Self::GridTooSmallForFctFv4 => "grid_too_small_for_fct_fv4",
            Self::BandLimitRequiredForSpectral => "band_limit_required_for_spectral",
        }
    }
}

pub fn select_verified_sphere_route(req: SphereRouteRequest) -> Result<SphereRoute, SphereRouteRefusal> {
    if req.polar_ring_4th_order_required {
        return Err(SphereRouteRefusal::PolarRingFourthOrderUnverified);
    }
    if req.need_nonnegative {
        if req.need_interior_4th_order {
            if req.n_t < 6 || req.n_p < 5 {
                return Err(SphereRouteRefusal::GridTooSmallForFctFv4);
            }
            Ok(SphereRoute::SphereFctFv4Substepped)
        } else {
            Ok(SphereRoute::SphereLaplacianMarkovR1)
        }
    } else if req.declared_band_limited && req.need_interior_4th_order {
        Ok(SphereRoute::GuardedPolarSpectral)
    } else if req.need_interior_4th_order {
        Ok(SphereRoute::SphereLaplacian4FvR2)
    } else {
        Ok(SphereRoute::SphereLaplacianMarkovR1)
    }
}

fn neumaier_sum(xs: impl Iterator<Item = f64>) -> f64 {
    let (mut s, mut c) = (0.0, 0.0);
    for x in xs {
        let t = s + x;
        if s.abs() >= x.abs() {
            c += (s - t) + x;
        } else {
            c += (x - t) + s;
        }
        s = t;
    }
    s + c
}

fn smooth_pos_exact(th: f64, ph: f64, d: f64, t: f64) -> f64 {
    1.0 + 0.4 * (-6.0 * d * t).exp() * th.sin().powi(2) * (2.0 * ph).cos()
}

fn rotated_quad_exact(th: f64, ph: f64, d: f64, t: f64) -> f64 {
    // Rotate (x, y, z) by alpha = 0.63 rad around x-axis: y' = y cos a - z sin a
    let a = 0.63_f64;
    let x = th.sin() * ph.cos();
    let y = th.sin() * ph.sin();
    let z = th.cos();
    let yp = y * a.cos() - z * a.sin();
    1.0 + 0.4 * (-6.0 * d * t).exp() * (x * x - yp * yp)
}

fn zero_grazing_exact(th: f64, ph: f64, d: f64, t: f64) -> f64 {
    let x = th.sin() * ph.cos();
    (4.0 / 3.0) + 2.0 * (-2.0 * d * t).exp() * x + (-6.0 * d * t).exp() * (x * x - 1.0 / 3.0)
}

fn band_rel_l2(grid: &SphereGrid, u: &[f64], ex: &[f64], pred: impl Fn(usize, f64, f64) -> bool) -> f64 {
    let np = grid.longitudes();
    let (mut num, mut den) = (0.0, 0.0);
    for c in 0..grid.count() {
        let ring = c / np;
        let (th, ph) = grid.centre(c);
        if pred(ring, th, ph) {
            let a = grid.ring_area(ring);
            let e = u[c] - ex[c];
            num += a * e * e;
            den += a * ex[c] * ex[c];
        }
    }
    if den > 0.0 {
        (num / den).sqrt()
    } else {
        0.0
    }
}

pub fn run_cli() {
    let d = 0.5;
    let r = 1.0;
    let t_end = 2e-4;
    println!(
        "field,nt,min_val,mass_tot,mass_drift,err_polar,err_transition,err_interior,err_global,err_near_zero,err_away_zero,limiter_ratio,steps,elapsed_ms"
    );

    for nt in [8usize, 16, 32] {
        let np = 2 * nt;
        let g = SphereGrid::new(nt, np, r).unwrap();
        let fct = SphereFctFv4::new(g.clone(), d).unwrap();
        let n = g.count();

        let make_field = |f: fn(f64, f64, f64, f64) -> f64, t: f64| -> Vec<f64> {
            (0..n)
                .map(|c| {
                    let (th, ph) = g.centre(c);
                    f(th, ph, d, t)
                })
                .collect()
        };

        let u_const = vec![1.0; n];
        let mut u_pol = vec![0.0; n];
        u_pol[0] = 1.0 / g.ring_area(0);
        let mut u_eq = vec![0.0; n];
        u_eq[(nt / 2) * np + (np / 2)] = 1.0 / g.ring_area(nt / 2);
        let u_sp0 = make_field(smooth_pos_exact, 0.0);
        let u_sp_ex = make_field(smooth_pos_exact, t_end);
        let u_rq0 = make_field(rotated_quad_exact, 0.0);
        let u_rq_ex = make_field(rotated_quad_exact, t_end);
        let u_zg0 = make_field(zero_grazing_exact, 0.0);
        let u_zg_ex = make_field(zero_grazing_exact, t_end);

        let families: [(&str, &Vec<f64>, Option<&Vec<f64>>); 6] = [
            ("constant", &u_const, Some(&u_const)),
            ("polar_impulse", &u_pol, None),
            ("eq_impulse", &u_eq, None),
            ("smooth_positive", &u_sp0, Some(&u_sp_ex)),
            ("zero_grazing_smooth", &u_zg0, Some(&u_zg_ex)),
            ("rotated_quadrupole", &u_rq0, Some(&u_rq_ex)),
        ];

        for (name, u0, exact_opt) in families {
            let t0 = Instant::now();
            let rep = fct.advance_ssp_rk2(u0, t_end, 0.5).unwrap();
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1e3;
            let mass_tot = neumaier_sum(rep.u.iter().enumerate().map(|(c, &v)| g.ring_area(c / np) * v));
            let (ep, et, ei, eg, enz, eaz) = if let Some(ex) = exact_opt {
                (
                    band_rel_l2(&g, &rep.u, ex, |_, th, _| th < PI / 6.0 || th > 5.0 * PI / 6.0),
                    band_rel_l2(&g, &rep.u, ex, |ring, _, _| {
                        ring == 1 || ring == 2 || ring + 3 == nt || ring + 2 == nt
                    }),
                    band_rel_l2(&g, &rep.u, ex, |_, th, _| (PI / 6.0..=5.0 * PI / 6.0).contains(&th)),
                    band_rel_l2(&g, &rep.u, ex, |_, _, _| true),
                    if name == "zero_grazing_smooth" {
                        let mut num = 0.0;
                        let mut den = 0.0;
                        for c in 0..n {
                            if u0[c] < 0.05 {
                                let a = g.ring_area(c / np);
                                num += a * (rep.u[c] - ex[c]).powi(2);
                                den += a * ex[c] * ex[c];
                            }
                        }
                        if den > 0.0 { (num / den).sqrt() } else { -1.0 }
                    } else {
                        0.0
                    },
                    if name == "zero_grazing_smooth" {
                        let mut num = 0.0;
                        let mut den = 0.0;
                        for c in 0..n {
                            if u0[c] >= 0.5 {
                                let a = g.ring_area(c / np);
                                num += a * (rep.u[c] - ex[c]).powi(2);
                                den += a * ex[c] * ex[c];
                            }
                        }
                        if den > 0.0 { (num / den).sqrt() } else { 0.0 }
                    } else {
                        0.0
                    },
                )
            } else {
                (f64::NAN, f64::NAN, f64::NAN, f64::NAN, f64::NAN, f64::NAN)
            };
            println!(
                "{name},{nt},{:.17e},{mass_tot:.17e},{:.17e},{ep:.17e},{et:.17e},{ei:.17e},{eg:.17e},{enz:.17e},{eaz:.17e},{:.17e},{},{elapsed_ms:.4}",
                rep.min_val, rep.mass_drift, rep.limiter_active_ratio, rep.steps
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_selector_refuses_incompatible_guarantees() {
        assert_eq!(
            select_verified_sphere_route(SphereRouteRequest {
                need_nonnegative: true,
                need_mass_conservation: true,
                need_interior_4th_order: true,
                declared_band_limited: false,
                polar_ring_4th_order_required: true,
                n_t: 16,
                n_p: 32,
            })
            .unwrap_err(),
            SphereRouteRefusal::PolarRingFourthOrderUnverified
        );
        assert_eq!(
            select_verified_sphere_route(SphereRouteRequest {
                need_nonnegative: true,
                need_mass_conservation: true,
                need_interior_4th_order: true,
                declared_band_limited: false,
                polar_ring_4th_order_required: false,
                n_t: 4,
                n_p: 8,
            })
            .unwrap_err(),
            SphereRouteRefusal::GridTooSmallForFctFv4
        );
        assert_eq!(
            select_verified_sphere_route(SphereRouteRequest {
                need_nonnegative: true,
                need_mass_conservation: true,
                need_interior_4th_order: true,
                declared_band_limited: false,
                polar_ring_4th_order_required: false,
                n_t: 16,
                n_p: 32,
            })
            .unwrap(),
            SphereRoute::SphereFctFv4Substepped
        );
        assert_eq!(
            select_verified_sphere_route(SphereRouteRequest {
                need_nonnegative: false,
                need_mass_conservation: true,
                need_interior_4th_order: true,
                declared_band_limited: true,
                polar_ring_4th_order_required: false,
                n_t: 16,
                n_p: 32,
            })
            .unwrap(),
            SphereRoute::GuardedPolarSpectral
        );
    }

    #[test]
    fn zero_grazing_exact_matches_zero_at_minus_x_pole() {
        assert!((zero_grazing_exact(PI / 2.0, PI, 0.5, 0.0)).abs() < 1e-15);
        assert!((rotated_quad_exact(0.3, 0.7, 0.5, 0.0) - (1.0 + 0.4 * ((0.3_f64.sin() * 0.7_f64.cos()).powi(2) - (0.3_f64.sin() * 0.7_f64.sin() * 0.63_f64.cos() - 0.3_f64.cos() * 0.63_f64.sin()).powi(2)))).abs() < 1e-15);
    }
}
