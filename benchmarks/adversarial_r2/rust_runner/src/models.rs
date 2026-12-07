//! Canonical physical models matching `spec/EQUATIONS.md` identically across all 5 languages.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct FixtureFile {
    pub cases: Vec<CaseSpec>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct CaseSpec {
    pub id: String,
    pub suite: String,
    pub kind: String,
    #[serde(default)]
    pub subkind: Option<String>,
    #[serde(default)]
    pub n: Option<usize>,
    #[serde(default)]
    pub nx: Option<usize>,
    #[serde(default)]
    pub ny: Option<usize>,
    #[serde(default)]
    pub ml: Option<usize>,
    #[serde(default)]
    pub mu: Option<usize>,
    pub t0: f64,
    pub t1: f64,
    #[serde(default)]
    pub t_eval: Vec<f64>,
    #[serde(default)]
    pub y0: Vec<f64>,
    #[serde(default)]
    pub params: Value,
    #[serde(default = "default_atol_factor")]
    pub atol_factor: f64,
    #[serde(default = "default_atol_floor")]
    pub atol_floor: f64,
    #[serde(default)]
    pub probe_t: Option<f64>,
    #[serde(default)]
    pub probe_y: Vec<f64>,
    #[serde(default)]
    pub probe_v: Vec<f64>,
    #[serde(default = "default_wall_cap")]
    pub wall_cap_s: f64,
}

fn default_atol_factor() -> f64 {
    1.0e-2
}
fn default_atol_floor() -> f64 {
    1.0e-12
}
fn default_wall_cap() -> f64 {
    15.0
}

impl CaseSpec {
    pub fn atol_for(&self, rtol: f64) -> f64 {
        (rtol * self.atol_factor).max(self.atol_floor)
    }

    pub fn dim(&self) -> usize {
        self.n.unwrap_or(self.y0.len())
    }
}

#[derive(Clone, Debug)]
pub struct PhysModel {
    pub id: String,
    pub n: usize,
    pub nx: usize,
    pub ny: usize,
    pub ml: Option<usize>,
    pub mu: Option<usize>,
    pub param_mu: f64,
    pub param_b: f64,
    pub autonomous: bool,
    /// When true (default in R2, fixing AUDIT RL-A3), C1/C2 spatial trig
    /// coefficients are hoisted once at model construction, matching Julia
    /// and Fortran. Set false via `--legacy-unhoisted-c1c2` for parity checks.
    pub hoist_c1c2: bool,
    pub c1c2_dp: Vec<f64>,
    pub c1c2_dm: Vec<f64>,
    pub c1c2_ai: Vec<f64>,
}

impl PhysModel {
    pub fn from_spec(spec: &CaseSpec) -> Self {
        Self::from_spec_with_hoist(spec, true)
    }

    pub fn from_spec_with_hoist(spec: &CaseSpec, hoist_c1c2: bool) -> Self {
        let n = spec.dim();
        let param_mu = spec
            .params
            .get("mu")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let param_b = spec.params.get("b").and_then(Value::as_f64).unwrap_or(3.0);
        let autonomous = spec.id != "E3_transistor_amplifier_dae";
        let (c1c2_dp, c1c2_dm, c1c2_ai) = if spec.id == "C1_imex6_noncommuting_band_n256"
            || spec.id == "C2_imex6_noncommuting_band_n1024"
        {
            let dx = 1.0 / (n as f64 + 1.0);
            let mut dp = Vec::with_capacity(n);
            let mut dm = Vec::with_capacity(n);
            let mut ai = Vec::with_capacity(n);
            for i in 0..n {
                let xi = (i as f64 + 1.0) * dx;
                dp.push(0.02 + 0.08 * (PI * (xi + 0.5 * dx)).sin().powi(2));
                dm.push(0.02 + 0.08 * (PI * (xi - 0.5 * dx)).sin().powi(2));
                ai.push(0.5 * (2.0 * PI * xi).cos());
            }
            (dp, dm, ai)
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        };
        Self {
            id: spec.id.clone(),
            n,
            nx: spec.nx.unwrap_or(0),
            ny: spec.ny.unwrap_or(0),
            ml: spec.ml,
            mu: spec.mu,
            param_mu,
            param_b,
            autonomous,
            hoist_c1c2,
            c1c2_dp,
            c1c2_dm,
            c1c2_ai,
        }
    }

    pub fn with_b(&self, b: f64) -> Self {
        let mut m = self.clone();
        m.param_b = b;
        m
    }

    pub fn rhs_with_b(&self, b: f64, t: f64, y: &[f64], dy: &mut [f64]) {
        self.rhs(t, y, dy);
        if self.id.starts_with("C4_brusselator_")
            || self.id.starts_with("C5_brusselator_")
            || self.id.starts_with("C6_brusselator_")
        {
            let db = b - self.param_b;
            if db != 0.0 {
                let ncells = self.nx * self.ny;
                for p in 0..ncells {
                    let u = y[2 * p];
                    dy[2 * p] -= db * u;
                    dy[2 * p + 1] += db * u;
                }
            }
        }
    }

    pub fn jvp_with_b(&self, b: f64, t: f64, y: &[f64], v: &[f64], out: &mut [f64]) {
        self.jvp(t, y, v, out);
        if self.id.starts_with("C4_brusselator_")
            || self.id.starts_with("C5_brusselator_")
            || self.id.starts_with("C6_brusselator_")
        {
            let db = b - self.param_b;
            if db != 0.0 {
                let ncells = self.nx * self.ny;
                for p in 0..ncells {
                    let vu = v[2 * p];
                    out[2 * p] -= db * vu;
                    out[2 * p + 1] += db * vu;
                }
            }
        }
    }

    pub fn is_banded(&self) -> Option<(usize, usize)> {
        match (self.ml, self.mu) {
            (Some(ml), Some(mu)) => Some((ml, mu)),
            _ => None,
        }
    }

    pub fn mass_matrix(&self) -> Option<Vec<f64>> {
        match self.id.as_str() {
            "E1_robertson_dae" => Some(vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0]),
            "E2_akzo_nobel_dae" => {
                let mut m = vec![0.0; 36];
                for i in 0..5 {
                    m[i * 6 + i] = 1.0;
                }
                Some(m)
            }
            "E3_transistor_amplifier_dae" => {
                let mut m = vec![0.0; 64];
                let c1 = 1.0e-6;
                let c2 = 2.0e-6;
                let c3 = 3.0e-6;
                let c4 = 4.0e-6;
                let c5 = 5.0e-6;
                m[0] = -c1;
                m[1] = c1;
                m[8] = c1;
                m[9] = -c1;
                m[2 * 8 + 2] = -c2;
                m[3 * 8 + 3] = -c3;
                m[3 * 8 + 4] = c3;
                m[4 * 8 + 3] = c3;
                m[4 * 8 + 4] = -c3;
                m[5 * 8 + 5] = -c4;
                m[6 * 8 + 6] = -c5;
                m[6 * 8 + 7] = c5;
                m[7 * 8 + 6] = c5;
                m[7 * 8 + 7] = -c5;
                Some(m)
            }
            _ => None,
        }
    }

    pub fn df_dt(&self, t: f64, _y: &[f64], out: &mut [f64]) {
        out.fill(0.0);
        if self.id == "E3_transistor_amplifier_dae" {
            let ue_dot = 20.0 * PI * (200.0 * PI * t).cos();
            out[0] = -ue_dot / 1000.0;
        }
    }

    pub fn rhs(&self, t: f64, y: &[f64], dy: &mut [f64]) {
        match self.id.as_str() {
            "A1_robertson_1e11" => {
                dy[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
                dy[1] = 0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
                dy[2] = 3.0e7 * y[1] * y[1];
            }
            "A2_hires" => {
                dy[0] = -1.71 * y[0] + 0.43 * y[1] + 8.32 * y[2] + 0.0007;
                dy[1] = 1.71 * y[0] - 8.75 * y[1];
                dy[2] = -10.03 * y[2] + 0.43 * y[3] + 0.035 * y[4];
                dy[3] = 8.32 * y[1] + 1.71 * y[2] - 1.12 * y[3];
                dy[4] = -1.745 * y[4] + 0.43 * y[5] + 0.43 * y[6];
                dy[5] = -280.0 * y[5] * y[7] + 0.69 * y[3] + 1.71 * y[4] - 0.43 * y[5]
                    + 0.69 * y[6];
                dy[6] = 280.0 * y[5] * y[7] - 1.81 * y[6];
                dy[7] = -280.0 * y[5] * y[7] + 1.81 * y[6];
            }
            "A3_oregonator" => {
                let s = 77.27;
                let w = 0.161;
                let q = 8.375e-6;
                dy[0] = s * (y[1] - y[0] * y[1] + y[0] - q * y[0] * y[0]);
                dy[1] = (-y[1] - y[0] * y[1] + y[2]) / s;
                dy[2] = w * (y[0] - y[2]);
            }
            "A4_vdp_mu10" | "A5_vdp_mu1000" | "A6_vdp_mu1e6" | "B2_midpoint_bubble_vdp50" => {
                dy[0] = y[1];
                dy[1] = self.param_mu * (1.0 - y[0] * y[0]) * y[1] - y[0];
            }
            "A7_pollution20" => pollution_rhs(y, dy),
            "A8_e5_ultrascale" => {
                let a = 7.89e-10;
                let b = 1.1e7;
                let c = 1.13e3;
                let m = 1.0e6;
                dy[0] = -a * y[0] - b * y[0] * y[2];
                dy[1] = a * y[0] - m * c * y[1] * y[2];
                dy[2] = a * y[0] - b * y[0] * y[2] - m * c * y[1] * y[2] + c * y[3];
                dy[3] = b * y[0] * y[2] - c * y[3];
            }
            "A9_regime_burst_oscillator" => {
                let z = y[2];
                let sig = burst_sigma(z);
                dy[0] = y[1];
                dy[1] = -y[0] - sig * (y[1] - z.cos()) - z.sin() + 0.35 * (2.3 * z).sin();
                dy[2] = 1.0;
            }
            "A10_kreiss_nonnormal_zerocross" => {
                for i in 0..16 {
                    let d = -0.5 - 3.0 * ((i as f64) / 15.0).powi(2);
                    let mut val = d * y[i] - 0.05 * y[i] * y[i] * y[i];
                    if i + 1 < 16 {
                        val += 18.0 * y[i + 1];
                    }
                    if i % 2 == 0 {
                        val += 6.0 * y[i + 1];
                    } else {
                        val -= 6.0 * y[i - 1];
                    }
                    dy[i] = val;
                }
            }
            "B1_midpoint_bubble_prothero" => {
                let lam = -1.0e4;
                dy[0] = lam * (y[0] - y[1].cos()) - y[1].sin();
                dy[1] = 1.0;
            }
            id if id.starts_with("B3_query_density_") || id.starts_with("B4_query_density_") => {
                let n = self.n;
                let dx = 1.0 / (n as f64 + 1.0);
                let c = 0.05 / (dx * dx);
                for i in 0..n {
                    let l = if i > 0 { y[i - 1] } else { 0.0 };
                    let r = if i + 1 < n { y[i + 1] } else { 0.0 };
                    dy[i] = c * (l - 2.0 * y[i] + r) + 2.0 * y[i] * (1.0 - y[i]);
                }
            }
            "C1_imex6_noncommuting_band_n256" | "C2_imex6_noncommuting_band_n1024" => {
                let n = self.n;
                let dx = 1.0 / (n as f64 + 1.0);
                let inv_dx2 = 1.0 / (dx * dx);
                let inv_2dx = 0.5 / dx;
                if self.hoist_c1c2 && self.c1c2_dp.len() == n {
                    for i in 0..n {
                        let dp = self.c1c2_dp[i];
                        let dm = self.c1c2_dm[i];
                        let ai = self.c1c2_ai[i];
                        let ul = if i > 0 { y[i - 1] } else { 0.0 };
                        let ur = if i + 1 < n { y[i + 1] } else { 0.0 };
                        let u = y[i];
                        let diff = (dp * (ur - u) - dm * (u - ul)) * inv_dx2;
                        let adv = -ai * (ur - ul) * inv_2dx;
                        let reac = 25.0 * u * (1.0 - u) * (u - 0.25);
                        dy[i] = diff + adv + reac;
                    }
                } else {
                    for i in 0..n {
                        let xi = (i as f64 + 1.0) * dx;
                        let dp = 0.02 + 0.08 * (PI * (xi + 0.5 * dx)).sin().powi(2);
                        let dm = 0.02 + 0.08 * (PI * (xi - 0.5 * dx)).sin().powi(2);
                        let ai = 0.5 * (2.0 * PI * xi).cos();
                        let ul = if i > 0 { y[i - 1] } else { 0.0 };
                        let ur = if i + 1 < n { y[i + 1] } else { 0.0 };
                        let u = y[i];
                        let diff = (dp * (ur - u) - dm * (u - ul)) * inv_dx2;
                        let adv = -ai * (ur - ul) * inv_2dx;
                        let reac = 25.0 * u * (1.0 - u) * (u - 0.25);
                        dy[i] = diff + adv + reac;
                    }
                }
            }
            "C3_periodic_burgers_react_n256" => {
                let n = self.n;
                let dx = 2.0 * PI / (n as f64);
                let c = 0.05 / (dx * dx);
                let inv_2dx = 0.5 / dx;
                for i in 0..n {
                    let ul = y[(i + n - 1) % n];
                    let ur = y[(i + 1) % n];
                    let u = y[i];
                    dy[i] = c * (ul - 2.0 * u + ur) - u * (ur - ul) * inv_2dx + 4.0 * u * (1.0 - u);
                }
            }
            id if id.starts_with("C4_brusselator_")
                || id.starts_with("C5_brusselator_")
                || id.starts_with("C6_brusselator_") =>
            {
                let (nx, ny) = (self.nx, self.ny);
                let inv_dx2 = (nx as f64) * (nx as f64);
                let inv_dy2 = (ny as f64) * (ny as f64);
                let a = 1.0;
                let b = self.param_b;
                let alpha = 0.02;
                for iy in 0..ny {
                    let ym = iy.saturating_sub(1);
                    let yp = (iy + 1).min(ny - 1);
                    for ix in 0..nx {
                        let xm = ix.saturating_sub(1);
                        let xp = (ix + 1).min(nx - 1);
                        let p = iy * nx + ix;
                        let u = y[2 * p];
                        let v = y[2 * p + 1];
                        let lap_u = (y[2 * (iy * nx + xm)] - 2.0 * u + y[2 * (iy * nx + xp)])
                            * inv_dx2
                            + (y[2 * (ym * nx + ix)] - 2.0 * u + y[2 * (yp * nx + ix)]) * inv_dy2;
                        let lap_v = (y[2 * (iy * nx + xm) + 1] - 2.0 * v
                            + y[2 * (iy * nx + xp) + 1])
                            * inv_dx2
                            + (y[2 * (ym * nx + ix) + 1] - 2.0 * v + y[2 * (yp * nx + ix) + 1])
                                * inv_dy2;
                        let u2v = u * u * v;
                        dy[2 * p] = alpha * lap_u + a + u2v - (b + 1.0) * u;
                        dy[2 * p + 1] = alpha * lap_v + b * u - u2v;
                    }
                }
            }
            id if id.starts_with("D6_c5_fisher_kpp_") => {
                let n = self.n;
                let dx = 1.0 / (n as f64 + 1.0);
                let inv = 1.0 / (dx * dx);
                for i in 0..n {
                    let l = if i > 0 { y[i - 1] } else { 0.0 };
                    let r = if i + 1 < n { y[i + 1] } else { 0.0 };
                    dy[i] = (l - 2.0 * y[i] + r) * inv + y[i] * (1.0 - y[i]);
                }
            }
            "D7_adr_2d_mf_n4096" => {
                let (nx, ny) = (self.nx, self.ny);
                let dx = 1.0 / (nx as f64 + 1.0);
                let dy_h = 1.0 / (ny as f64 + 1.0);
                let cx = 0.02 / (dx * dx);
                let cy = 0.02 / (dy_h * dy_h);
                let ax = 0.4 / (2.0 * dx);
                let ay = -0.3 / (2.0 * dy_h);
                for iy in 0..ny {
                    for ix in 0..nx {
                        let p = iy * nx + ix;
                        let u = y[p];
                        let ul = if ix > 0 { y[p - 1] } else { 0.0 };
                        let ur = if ix + 1 < nx { y[p + 1] } else { 0.0 };
                        let ud = if iy > 0 { y[p - nx] } else { 0.0 };
                        let uu = if iy + 1 < ny { y[p + nx] } else { 0.0 };
                        dy[p] = cx * (ul - 2.0 * u + ur) + cy * (ud - 2.0 * u + uu)
                            - ax * (ur - ul)
                            - ay * (uu - ud)
                            + 4.0 * u * (1.0 - u);
                    }
                }
            }
            "E1_robertson_dae" => {
                dy[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
                dy[1] = 0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
                dy[2] = y[0] + y[1] + y[2] - 1.0;
            }
            "E2_akzo_nobel_dae" => {
                let k1 = 18.7;
                let k2 = 0.58;
                let k3 = 0.09;
                let k4 = 0.42;
                let kk = 34.4;
                let kla = 3.3;
                let ks = 115.83;
                let pco2 = 0.9;
                let hh = 737.0;
                let s2 = y[1].max(0.0).sqrt();
                let r1 = k1 * y[0].powi(4) * s2;
                let r2 = k2 * y[2] * y[3];
                let r3 = (k2 / kk) * y[0] * y[4];
                let r4 = k3 * y[0] * y[3] * y[3];
                let r5 = k4 * y[5] * y[5] * s2;
                let fin = kla * (pco2 / hh - y[1]);
                dy[0] = -2.0 * r1 + r2 - r3 - r4;
                dy[1] = -0.5 * r1 - r4 - 0.5 * r5 + fin;
                dy[2] = r1 - r2 + r3;
                dy[3] = -r2 + r3 - 2.0 * r4;
                dy[4] = r2 - r3 + r5;
                dy[5] = ks * y[0] * y[3] - y[5];
            }
            "E3_transistor_amplifier_dae" => {
                let ub = 6.0;
                let uf = 0.026;
                let alpha = 0.99;
                let beta = 1.0e-6;
                let r0 = 1000.0;
                let rk = 9000.0;
                let ue = 0.1 * (200.0 * PI * t).sin();
                let g1 = beta * (((y[1] - y[2]) / uf).exp() - 1.0);
                let g2 = beta * (((y[4] - y[5]) / uf).exp() - 1.0);
                dy[0] = (y[0] - ue) / r0;
                dy[1] = y[1] / rk + (y[1] - ub) / rk + (1.0 - alpha) * g1;
                dy[2] = y[2] / rk - g1;
                dy[3] = (y[3] - ub) / rk + alpha * g1;
                dy[4] = y[4] / rk + (y[4] - ub) / rk + (1.0 - alpha) * g2;
                dy[5] = y[5] / rk - g2;
                dy[6] = (y[6] - ub) / rk + alpha * g2;
                dy[7] = y[7] / rk;
            }
            "E4_high_freq_oscillator_events" => {
                let omega = 3.0;
                let zeta = 0.05;
                dy[0] = y[1];
                dy[1] = -omega * omega * y[0] - 2.0 * zeta * omega * y[1];
            }
            "E5_grazing_double_root_events" => {
                dy[0] = y[1];
                dy[1] = -y[0];
            }
            other => panic!("unimplemented rhs for case {other}"),
        }
    }

    pub fn jac_entries(&self, _t: f64, y: &[f64], mut emit: impl FnMut(usize, usize, f64)) {
        match self.id.as_str() {
            "A1_robertson_1e11" => {
                emit(0, 0, -0.04);
                emit(0, 1, 1.0e4 * y[2]);
                emit(0, 2, 1.0e4 * y[1]);
                emit(1, 0, 0.04);
                emit(1, 1, -1.0e4 * y[2] - 6.0e7 * y[1]);
                emit(1, 2, -1.0e4 * y[1]);
                emit(2, 1, 6.0e7 * y[1]);
            }
            "A2_hires" => {
                emit(0, 0, -1.71);
                emit(0, 1, 0.43);
                emit(0, 2, 8.32);
                emit(1, 0, 1.71);
                emit(1, 1, -8.75);
                emit(2, 2, -10.03);
                emit(2, 3, 0.43);
                emit(2, 4, 0.035);
                emit(3, 1, 8.32);
                emit(3, 2, 1.71);
                emit(3, 3, -1.12);
                emit(4, 4, -1.745);
                emit(4, 5, 0.43);
                emit(4, 6, 0.43);
                emit(5, 3, 0.69);
                emit(5, 4, 1.71);
                emit(5, 5, -280.0 * y[7] - 0.43);
                emit(5, 6, 0.69);
                emit(5, 7, -280.0 * y[5]);
                emit(6, 5, 280.0 * y[7]);
                emit(6, 6, -1.81);
                emit(6, 7, 280.0 * y[5]);
                emit(7, 5, -280.0 * y[7]);
                emit(7, 6, 1.81);
                emit(7, 7, -280.0 * y[5]);
            }
            "A3_oregonator" => {
                let s = 77.27;
                let w = 0.161;
                let q = 8.375e-6;
                emit(0, 0, s * (-y[1] + 1.0 - 2.0 * q * y[0]));
                emit(0, 1, s * (1.0 - y[0]));
                emit(1, 0, -y[1] / s);
                emit(1, 1, (-1.0 - y[0]) / s);
                emit(1, 2, 1.0 / s);
                emit(2, 0, w);
                emit(2, 2, -w);
            }
            "A4_vdp_mu10" | "A5_vdp_mu1000" | "A6_vdp_mu1e6" | "B2_midpoint_bubble_vdp50" => {
                emit(0, 1, 1.0);
                emit(1, 0, -2.0 * self.param_mu * y[0] * y[1] - 1.0);
                emit(1, 1, self.param_mu * (1.0 - y[0] * y[0]));
            }
            "A7_pollution20" => pollution_jac(y, emit),
            "A8_e5_ultrascale" => {
                let a = 7.89e-10;
                let b = 1.1e7;
                let c = 1.13e3;
                let m = 1.0e6;
                emit(0, 0, -a - b * y[2]);
                emit(0, 2, -b * y[0]);
                emit(1, 0, a);
                emit(1, 1, -m * c * y[2]);
                emit(1, 2, -m * c * y[1]);
                emit(2, 0, a - b * y[2]);
                emit(2, 1, -m * c * y[2]);
                emit(2, 2, -b * y[0] - m * c * y[1]);
                emit(2, 3, c);
                emit(3, 0, b * y[2]);
                emit(3, 2, b * y[0]);
                emit(3, 3, -c);
            }
            "A9_regime_burst_oscillator" => {
                let z = y[2];
                let sig = burst_sigma(z);
                let sig_p = burst_sigma_prime(z);
                emit(0, 1, 1.0);
                emit(1, 0, -1.0);
                emit(1, 1, -sig);
                emit(
                    1,
                    2,
                    -sig_p * (y[1] - z.cos()) - sig * z.sin() - z.cos() + 0.35 * 2.3 * (2.3 * z).cos(),
                );
            }
            "A10_kreiss_nonnormal_zerocross" => {
                for (i, &yi) in y.iter().enumerate().take(16) {
                    let d = -0.5 - 3.0 * ((i as f64) / 15.0).powi(2);
                    emit(i, i, d - 0.15 * yi * yi);
                    if i + 1 < 16 {
                        let extra = if i % 2 == 0 { 6.0 } else { 0.0 };
                        emit(i, i + 1, 18.0 + extra);
                    }
                    if i % 2 == 1 {
                        emit(i, i - 1, -6.0);
                    }
                }
            }
            "B1_midpoint_bubble_prothero" => {
                let lam = -1.0e4;
                emit(0, 0, lam);
                emit(0, 1, lam * y[1].sin() - y[1].cos());
            }
            id if id.starts_with("B3_query_density_") || id.starts_with("B4_query_density_") => {
                let n = self.n;
                let dx = 1.0 / (n as f64 + 1.0);
                let c = 0.05 / (dx * dx);
                for (i, &yi) in y.iter().enumerate().take(n) {
                    if i > 0 {
                        emit(i, i - 1, c);
                    }
                    emit(i, i, -2.0 * c + 2.0 * (1.0 - 2.0 * yi));
                    if i + 1 < n {
                        emit(i, i + 1, c);
                    }
                }
            }
            "C1_imex6_noncommuting_band_n256" | "C2_imex6_noncommuting_band_n1024" => {
                let n = self.n;
                let dx = 1.0 / (n as f64 + 1.0);
                let inv_dx2 = 1.0 / (dx * dx);
                let inv_2dx = 0.5 / dx;
                if self.hoist_c1c2 && self.c1c2_dp.len() == n {
                    for (i, &u) in y.iter().enumerate().take(n) {
                        let dp = self.c1c2_dp[i];
                        let dm = self.c1c2_dm[i];
                        let ai = self.c1c2_ai[i];
                        if i > 0 {
                            emit(i, i - 1, dm * inv_dx2 + ai * inv_2dx);
                        }
                        let dr = 25.0 * (-3.0 * u * u + 2.5 * u - 0.25);
                        emit(i, i, -(dp + dm) * inv_dx2 + dr);
                        if i + 1 < n {
                            emit(i, i + 1, dp * inv_dx2 - ai * inv_2dx);
                        }
                    }
                } else {
                    for (i, &u) in y.iter().enumerate().take(n) {
                        let xi = (i as f64 + 1.0) * dx;
                        let dp = 0.02 + 0.08 * (PI * (xi + 0.5 * dx)).sin().powi(2);
                        let dm = 0.02 + 0.08 * (PI * (xi - 0.5 * dx)).sin().powi(2);
                        let ai = 0.5 * (2.0 * PI * xi).cos();
                        if i > 0 {
                            emit(i, i - 1, dm * inv_dx2 + ai * inv_2dx);
                        }
                        let dr = 25.0 * (-3.0 * u * u + 2.5 * u - 0.25);
                        emit(i, i, -(dp + dm) * inv_dx2 + dr);
                        if i + 1 < n {
                            emit(i, i + 1, dp * inv_dx2 - ai * inv_2dx);
                        }
                    }
                }
            }
            "C3_periodic_burgers_react_n256" => {
                let n = self.n;
                let dx = 2.0 * PI / (n as f64);
                let c = 0.05 / (dx * dx);
                let inv_2dx = 0.5 / dx;
                for i in 0..n {
                    let im = (i + n - 1) % n;
                    let ip = (i + 1) % n;
                    let u = y[i];
                    emit(i, im, c + u * inv_2dx);
                    emit(
                        i,
                        i,
                        -2.0 * c - (y[ip] - y[im]) * inv_2dx + 4.0 * (1.0 - 2.0 * u),
                    );
                    emit(i, ip, c - u * inv_2dx);
                }
            }
            id if id.starts_with("C4_brusselator_")
                || id.starts_with("C5_brusselator_")
                || id.starts_with("C6_brusselator_") =>
            {
                let (nx, ny) = (self.nx, self.ny);
                let inv_dx2 = (nx as f64) * (nx as f64);
                let inv_dy2 = (ny as f64) * (ny as f64);
                let alpha = 0.02;
                let b = self.param_b;
                for iy in 0..ny {
                    for ix in 0..nx {
                        let p = iy * nx + ix;
                        let u = y[2 * p];
                        let v = y[2 * p + 1];
                        let mut diag_lap = 0.0;
                        if ix > 0 {
                            emit(2 * p, 2 * (p - 1), alpha * inv_dx2);
                            emit(2 * p + 1, 2 * (p - 1) + 1, alpha * inv_dx2);
                            diag_lap -= alpha * inv_dx2;
                        }
                        if ix + 1 < nx {
                            emit(2 * p, 2 * (p + 1), alpha * inv_dx2);
                            emit(2 * p + 1, 2 * (p + 1) + 1, alpha * inv_dx2);
                            diag_lap -= alpha * inv_dx2;
                        }
                        if iy > 0 {
                            emit(2 * p, 2 * (p - nx), alpha * inv_dy2);
                            emit(2 * p + 1, 2 * (p - nx) + 1, alpha * inv_dy2);
                            diag_lap -= alpha * inv_dy2;
                        }
                        if iy + 1 < ny {
                            emit(2 * p, 2 * (p + nx), alpha * inv_dy2);
                            emit(2 * p + 1, 2 * (p + nx) + 1, alpha * inv_dy2);
                            diag_lap -= alpha * inv_dy2;
                        }
                        emit(2 * p, 2 * p, diag_lap + 2.0 * u * v - (b + 1.0));
                        emit(2 * p, 2 * p + 1, u * u);
                        emit(2 * p + 1, 2 * p, b - 2.0 * u * v);
                        emit(2 * p + 1, 2 * p + 1, diag_lap - u * u);
                    }
                }
            }
            id if id.starts_with("D6_c5_fisher_kpp_") => {
                let n = self.n;
                let dx = 1.0 / (n as f64 + 1.0);
                let inv = 1.0 / (dx * dx);
                for (i, &yi) in y.iter().enumerate().take(n) {
                    if i > 0 {
                        emit(i, i - 1, inv);
                    }
                    emit(i, i, -2.0 * inv + 1.0 - 2.0 * yi);
                    if i + 1 < n {
                        emit(i, i + 1, inv);
                    }
                }
            }
            "D7_adr_2d_mf_n4096" => {
                let (nx, ny) = (self.nx, self.ny);
                let dx = 1.0 / (nx as f64 + 1.0);
                let dy_h = 1.0 / (ny as f64 + 1.0);
                let cx = 0.02 / (dx * dx);
                let cy = 0.02 / (dy_h * dy_h);
                let ax = 0.4 / (2.0 * dx);
                let ay = -0.3 / (2.0 * dy_h);
                for iy in 0..ny {
                    for ix in 0..nx {
                        let p = iy * nx + ix;
                        let u = y[p];
                        if ix > 0 {
                            emit(p, p - 1, cx + ax);
                        }
                        if ix + 1 < nx {
                            emit(p, p + 1, cx - ax);
                        }
                        if iy > 0 {
                            emit(p, p - nx, cy + ay);
                        }
                        if iy + 1 < ny {
                            emit(p, p + nx, cy - ay);
                        }
                        emit(p, p, -2.0 * (cx + cy) + 4.0 * (1.0 - 2.0 * u));
                    }
                }
            }
            "E1_robertson_dae" => {
                emit(0, 0, -0.04);
                emit(0, 1, 1.0e4 * y[2]);
                emit(0, 2, 1.0e4 * y[1]);
                emit(1, 0, 0.04);
                emit(1, 1, -1.0e4 * y[2] - 6.0e7 * y[1]);
                emit(1, 2, -1.0e4 * y[1]);
                emit(2, 0, 1.0);
                emit(2, 1, 1.0);
                emit(2, 2, 1.0);
            }
            "E2_akzo_nobel_dae" => {
                let k1 = 18.7;
                let k2 = 0.58;
                let k3 = 0.09;
                let k4 = 0.42;
                let kk = 34.4;
                let kla = 3.3;
                let ks = 115.83;
                let y2_pos = y[1].max(1.0e-30);
                let s2 = y2_pos.sqrt();
                let dr1_0 = 4.0 * k1 * y[0].powi(3) * s2;
                let dr1_1 = 0.5 * k1 * y[0].powi(4) / s2;
                let dr2_2 = k2 * y[3];
                let dr2_3 = k2 * y[2];
                let dr3_0 = (k2 / kk) * y[4];
                let dr3_4 = (k2 / kk) * y[0];
                let dr4_0 = k3 * y[3] * y[3];
                let dr4_3 = 2.0 * k3 * y[0] * y[3];
                let dr5_1 = 0.5 * k4 * y[5] * y[5] / s2;
                let dr5_5 = 2.0 * k4 * y[5] * s2;

                emit(0, 0, -2.0 * dr1_0 - dr3_0 - dr4_0);
                emit(0, 1, -2.0 * dr1_1);
                emit(0, 2, dr2_2);
                emit(0, 3, dr2_3 - dr4_3);
                emit(0, 4, -dr3_4);

                emit(1, 0, -0.5 * dr1_0 - dr4_0);
                emit(1, 1, -0.5 * dr1_1 - 0.5 * dr5_1 - kla);
                emit(1, 3, -dr4_3);
                emit(1, 5, -0.5 * dr5_5);

                emit(2, 0, dr1_0 + dr3_0);
                emit(2, 1, dr1_1);
                emit(2, 2, -dr2_2);
                emit(2, 3, -dr2_3);
                emit(2, 4, dr3_4);

                emit(3, 0, dr3_0 - 2.0 * dr4_0);
                emit(3, 2, -dr2_2);
                emit(3, 3, -dr2_3 - 2.0 * dr4_3);
                emit(3, 4, dr3_4);

                emit(4, 0, -dr3_0);
                emit(4, 1, dr5_1);
                emit(4, 2, dr2_2);
                emit(4, 3, dr2_3);
                emit(4, 4, -dr3_4);
                emit(4, 5, dr5_5);

                emit(5, 0, ks * y[3]);
                emit(5, 3, ks * y[0]);
                emit(5, 5, -1.0);
            }
            "E3_transistor_amplifier_dae" => {
                let uf = 0.026;
                let alpha = 0.99;
                let beta = 1.0e-6;
                let r0 = 1000.0;
                let rk = 9000.0;
                let dg1 = (beta / uf) * ((y[1] - y[2]) / uf).exp();
                let dg2 = (beta / uf) * ((y[4] - y[5]) / uf).exp();
                emit(0, 0, 1.0 / r0);
                emit(1, 1, 2.0 / rk + (1.0 - alpha) * dg1);
                emit(1, 2, -(1.0 - alpha) * dg1);
                emit(2, 1, -dg1);
                emit(2, 2, 1.0 / rk + dg1);
                emit(3, 1, alpha * dg1);
                emit(3, 2, -alpha * dg1);
                emit(3, 3, 1.0 / rk);
                emit(4, 4, 2.0 / rk + (1.0 - alpha) * dg2);
                emit(4, 5, -(1.0 - alpha) * dg2);
                emit(5, 4, -dg2);
                emit(5, 5, 1.0 / rk + dg2);
                emit(6, 4, alpha * dg2);
                emit(6, 5, -alpha * dg2);
                emit(6, 6, 1.0 / rk);
                emit(7, 7, 1.0 / rk);
            }
            "E4_high_freq_oscillator_events" => {
                let omega = 3.0;
                let zeta = 0.05;
                emit(0, 1, 1.0);
                emit(1, 0, -omega * omega);
                emit(1, 1, -2.0 * zeta * omega);
            }
            "E5_grazing_double_root_events" => {
                emit(0, 1, 1.0);
                emit(1, 0, -1.0);
            }
            other => panic!("unimplemented jac for case {other}"),
        }
    }

    pub fn jac_dense_row_major(&self, t: f64, y: &[f64], out: &mut [f64]) {
        out.fill(0.0);
        let n = self.n;
        self.jac_entries(t, y, |i, j, v| {
            out[i * n + j] += v;
        });
    }

    pub fn jac_banded_row_major(&self, t: f64, y: &[f64], ml: usize, mu: usize, out: &mut [f64]) {
        out.fill(0.0);
        let w = ml + mu + 1;
        self.jac_entries(t, y, |i, j, v| {
            if j + ml >= i && j <= i + mu {
                out[i * w + (j + ml - i)] += v;
            }
        });
    }

    pub fn jvp(&self, t: f64, y: &[f64], v: &[f64], out: &mut [f64]) {
        out.fill(0.0);
        self.jac_entries(t, y, |i, j, aij| {
            out[i] += aij * v[j];
        });
    }

    pub fn sparsity_rows(&self) -> Vec<Vec<usize>> {
        let mut rows = vec![Vec::new(); self.n];
        let dummy = vec![0.37; self.n];
        self.jac_entries(0.1, &dummy, |i, j, _| {
            rows[i].push(j);
        });
        for (i, r) in rows.iter_mut().enumerate() {
            r.push(i);
            r.sort_unstable();
            r.dedup();
        }
        rows
    }
}

fn burst_sigma(z: f64) -> f64 {
    let w2 = 0.45 * 0.45;
    let mut s = 0.0;
    for c in [5.0, 15.0, 25.0] {
        let d = z - c;
        s += (-d * d / w2).exp();
    }
    1.0 + 4000.0 * s
}

fn burst_sigma_prime(z: f64) -> f64 {
    let w2 = 0.45 * 0.45;
    let mut s = 0.0;
    for c in [5.0, 15.0, 25.0] {
        let d = z - c;
        s += (-d * d / w2).exp() * (-2.0 * d / w2);
    }
    4000.0 * s
}

fn pollution_rhs(y: &[f64], dy: &mut [f64]) {
    const K: [f64; 25] = [
        0.350, 0.266e2, 0.123e5, 0.860e-3, 0.820e-3, 0.150e5, 0.130e-3, 0.240e5, 0.165e5, 0.900e4,
        0.220e-1, 0.120e5, 0.188e1, 0.163e5, 0.480e7, 0.350e-3, 0.175e-1, 0.100e9, 0.444e12,
        0.124e4, 0.210e1, 0.578e1, 0.474e-1, 0.178e4, 0.312e1,
    ];
    let r1 = K[0] * y[0];
    let r2 = K[1] * y[1] * y[3];
    let r3 = K[2] * y[4] * y[1];
    let r4 = K[3] * y[6];
    let r5 = K[4] * y[6];
    let r6 = K[5] * y[6] * y[5];
    let r7 = K[6] * y[8];
    let r8 = K[7] * y[8] * y[5];
    let r9 = K[8] * y[10] * y[1];
    let r10 = K[9] * y[10] * y[0];
    let r11 = K[10] * y[12];
    let r12 = K[11] * y[9] * y[1];
    let r13 = K[12] * y[13];
    let r14 = K[13] * y[0] * y[5];
    let r15 = K[14] * y[2];
    let r16 = K[15] * y[3];
    let r17 = K[16] * y[3];
    let r18 = K[17] * y[15];
    let r19 = K[18] * y[15];
    let r20 = K[19] * y[16] * y[5];
    let r21 = K[20] * y[18];
    let r22 = K[21] * y[18];
    let r23 = K[22] * y[0] * y[3];
    let r24 = K[23] * y[18] * y[0];
    let r25 = K[24] * y[19];

    dy[0] = -(r1 + r10 + r14 + r23 + r24) + (r2 + r3 + r9 + r11 + r12 + r22 + r25);
    dy[1] = -(r2 + r3 + r9 + r12) + (r1 + r21);
    dy[2] = -r15 + (r1 + r17 + r19 + r22);
    dy[3] = -(r2 + r16 + r17 + r23) + r15;
    dy[4] = -r3 + 2.0 * r4 + r6 + r7 + r13 + r20;
    dy[5] = -(r6 + r8 + r14 + r20) + (r3 + 2.0 * r18);
    dy[6] = -(r4 + r5 + r6) + r13;
    dy[7] = r4 + r5 + r6 + r7;
    dy[8] = -(r7 + r8);
    dy[9] = -r12 + r7 + r9;
    dy[10] = -(r9 + r10) + r8 + r11;
    dy[11] = r9;
    dy[12] = -r11 + r10;
    dy[13] = -r13 + r12;
    dy[14] = r14;
    dy[15] = -(r18 + r19) + r16;
    dy[16] = -r20;
    dy[17] = r20;
    dy[18] = -(r21 + r22 + r24) + r23 + r25;
    dy[19] = -r25 + r24;
}

fn pollution_jac(y: &[f64], mut emit: impl FnMut(usize, usize, f64)) {
    const K: [f64; 25] = [
        0.350, 0.266e2, 0.123e5, 0.860e-3, 0.820e-3, 0.150e5, 0.130e-3, 0.240e5, 0.165e5, 0.900e4,
        0.220e-1, 0.120e5, 0.188e1, 0.163e5, 0.480e7, 0.350e-3, 0.175e-1, 0.100e9, 0.444e12,
        0.124e4, 0.210e1, 0.578e1, 0.474e-1, 0.178e4, 0.312e1,
    ];
    let mut add = |row: usize, col: usize, val: f64| emit(row, col, val);
    // r1 = k1*y0: -f0, +f1, +f2
    add(0, 0, -K[0]);
    add(1, 0, K[0]);
    add(2, 0, K[0]);
    // r2 = k2*y1*y3: +f0, -f1, -f3
    add(0, 1, K[1] * y[3]);
    add(0, 3, K[1] * y[1]);
    add(1, 1, -K[1] * y[3]);
    add(1, 3, -K[1] * y[1]);
    add(3, 1, -K[1] * y[3]);
    add(3, 3, -K[1] * y[1]);
    // r3 = k3*y4*y1: +f0, -f1, -f4, +f5
    add(0, 4, K[2] * y[1]);
    add(0, 1, K[2] * y[4]);
    add(1, 4, -K[2] * y[1]);
    add(1, 1, -K[2] * y[4]);
    add(4, 4, -K[2] * y[1]);
    add(4, 1, -K[2] * y[4]);
    add(5, 4, K[2] * y[1]);
    add(5, 1, K[2] * y[4]);
    // r4 = k4*y6: +2 f4, -f6, +f7
    add(4, 6, 2.0 * K[3]);
    add(6, 6, -K[3]);
    add(7, 6, K[3]);
    // r5 = k5*y6: -f6, +f7
    add(6, 6, -K[4]);
    add(7, 6, K[4]);
    // r6 = k6*y6*y5: +f4, -f5, -f6, +f7
    for (r, sgn) in [(4, 1.0), (5, -1.0), (6, -1.0), (7, 1.0)] {
        add(r, 6, sgn * K[5] * y[5]);
        add(r, 5, sgn * K[5] * y[6]);
    }
    // r7 = k7*y8: +f4, +f7, -f8, +f9
    add(4, 8, K[6]);
    add(7, 8, K[6]);
    add(8, 8, -K[6]);
    add(9, 8, K[6]);
    // r8 = k8*y8*y5: -f5, -f8, +f10
    for (r, sgn) in [(5, -1.0), (8, -1.0), (10, 1.0)] {
        add(r, 8, sgn * K[7] * y[5]);
        add(r, 5, sgn * K[7] * y[8]);
    }
    // r9 = k9*y10*y1: +f0, -f1, +f9, -f10, +f11
    for (r, sgn) in [(0, 1.0), (1, -1.0), (9, 1.0), (10, -1.0), (11, 1.0)] {
        add(r, 10, sgn * K[8] * y[1]);
        add(r, 1, sgn * K[8] * y[10]);
    }
    // r10 = k10*y10*y0: -f0, -f10, +f12
    for (r, sgn) in [(0, -1.0), (10, -1.0), (12, 1.0)] {
        add(r, 10, sgn * K[9] * y[0]);
        add(r, 0, sgn * K[9] * y[10]);
    }
    // r11 = k11*y12: +f0, +f10, -f12
    add(0, 12, K[10]);
    add(10, 12, K[10]);
    add(12, 12, -K[10]);
    // r12 = k12*y9*y1: +f0, -f1, -f9, +f13
    for (r, sgn) in [(0, 1.0), (1, -1.0), (9, -1.0), (13, 1.0)] {
        add(r, 9, sgn * K[11] * y[1]);
        add(r, 1, sgn * K[11] * y[9]);
    }
    // r13 = k13*y13: +f4, +f6, -f13
    add(4, 13, K[12]);
    add(6, 13, K[12]);
    add(13, 13, -K[12]);
    // r14 = k14*y0*y5: -f0, -f5, +f14
    for (r, sgn) in [(0, -1.0), (5, -1.0), (14, 1.0)] {
        add(r, 0, sgn * K[13] * y[5]);
        add(r, 5, sgn * K[13] * y[0]);
    }
    // r15 = k15*y2: -f2, +f3
    add(2, 2, -K[14]);
    add(3, 2, K[14]);
    // r16 = k16*y3: -f3, +f15
    add(3, 3, -K[15]);
    add(15, 3, K[15]);
    // r17 = k17*y3: +f2, -f3
    add(2, 3, K[16]);
    add(3, 3, -K[16]);
    // r18 = k18*y15: +2 f5, -f15
    add(5, 15, 2.0 * K[17]);
    add(15, 15, -K[17]);
    // r19 = k19*y15: +f2, -f15
    add(2, 15, K[18]);
    add(15, 15, -K[18]);
    // r20 = k20*y16*y5: +f4, -f5, -f16, +f17
    for (r, sgn) in [(4, 1.0), (5, -1.0), (16, -1.0), (17, 1.0)] {
        add(r, 16, sgn * K[19] * y[5]);
        add(r, 5, sgn * K[19] * y[16]);
    }
    // r21 = k21*y18: +f1, -f18
    add(1, 18, K[20]);
    add(18, 18, -K[20]);
    // r22 = k22*y18: +f0, +f2, -f18
    add(0, 18, K[21]);
    add(2, 18, K[21]);
    add(18, 18, -K[21]);
    // r23 = k23*y0*y3: -f0, -f3, +f18
    for (r, sgn) in [(0, -1.0), (3, -1.0), (18, 1.0)] {
        add(r, 0, sgn * K[22] * y[3]);
        add(r, 3, sgn * K[22] * y[0]);
    }
    // r24 = k24*y18*y0: -f0, -f18, +f19
    for (r, sgn) in [(0, -1.0), (18, -1.0), (19, 1.0)] {
        add(r, 18, sgn * K[23] * y[0]);
        add(r, 0, sgn * K[23] * y[18]);
    }
    // r25 = k25*y19: +f0, +f18, -f19
    add(0, 19, K[24]);
    add(18, 19, K[24]);
    add(19, 19, -K[24]);
}
