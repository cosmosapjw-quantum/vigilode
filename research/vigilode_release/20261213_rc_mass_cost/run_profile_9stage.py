"""Build and run an isolated instrumented 9-stage full-WF cost breakdown (R2/C2)."""
import gzip
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path
from statistics import median


def patch_instrumented_lab(lab: Path) -> None:
    mod_path = lab / "crates/rodas5p-integrators/src/stage_clients/mod.rs"
    mod_txt = mod_path.read_text()
    if "rc_cost_prof" not in mod_txt:
        mod_path.write_text(mod_txt + "\npub use mass_dense::rc_cost_prof;\n")

    md_path = lab / "crates/rodas5p-integrators/src/stage_clients/mass_dense.rs"
    md = md_path.read_text()

    prof_mod = """
pub mod rc_cost_prof {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    pub struct Bucket { pub calls: AtomicU64, pub bytes: AtomicU64, pub ns: AtomicU64 }
    impl Bucket {
        pub const fn new() -> Self { Self { calls: AtomicU64::new(0), bytes: AtomicU64::new(0), ns: AtomicU64::new(0) } }
        #[inline] pub fn add(&self, bytes: usize, ns: u128) {
            self.calls.fetch_add(1, Relaxed);
            self.bytes.fetch_add(bytes as u64, Relaxed);
            self.ns.fetch_add(ns as u64, Relaxed);
        }
        pub fn reset(&self) { self.calls.store(0, Relaxed); self.bytes.store(0, Relaxed); self.ns.store(0, Relaxed); }
        pub fn get(&self) -> (u64, u64, u64) { (self.calls.load(Relaxed), self.bytes.load(Relaxed), self.ns.load(Relaxed)) }
    }
    pub static SETUP_CLIENT: Bucket = Bucket::new();
    pub static ASSEMBLY: Bucket = Bucket::new();
    pub static NONFINITE: Bucket = Bucket::new();
    pub static W_COPY: Bucket = Bucket::new();
    pub static ROW_SPAN_NORM: Bucket = Bucket::new();
    pub static PIVOT_LU: Bucket = Bucket::new();
    pub static TRI_SOLVE: Bucket = Bucket::new();
    pub static RESIDUAL_ETA: Bucket = Bucket::new();
    pub static RESIDUAL_CANCEL: Bucket = Bucket::new();
    pub static STAGE_RHS_CHECK: Bucket = Bucket::new();
    pub static DENSE_WF: Bucket = Bucket::new();
    pub fn reset_all() {
        for b in [&SETUP_CLIENT, &ASSEMBLY, &NONFINITE, &W_COPY, &ROW_SPAN_NORM, &PIVOT_LU, &TRI_SOLVE, &RESIDUAL_ETA, &RESIDUAL_CANCEL, &STAGE_RHS_CHECK, &DENSE_WF] {
            b.reset();
        }
    }
}
"""
    assert "use faer::dyn_stack::{MemBuffer, MemStack};" in md
    md = md.replace(
        "use faer::dyn_stack::{MemBuffer, MemStack};",
        prof_mod + "\nuse faer::dyn_stack::{MemBuffer, MemStack};",
        1,
    )

    # Setup
    assert "        let safe = safety_mode == MassSafetyMode::SafeDefault;\n        Ok(Self {" in md
    md = md.replace(
        "        let safe = safety_mode == MassSafetyMode::SafeDefault;\n        Ok(Self {",
        "        let _t_setup = std::time::Instant::now();\n        let safe = safety_mode == MassSafetyMode::SafeDefault;\n        let res = Ok(Self {",
        1,
    )
    assert "            last_defect: None,\n        })" in md
    md = md.replace(
        "            last_defect: None,\n        })",
        "            last_defect: None,\n        });\n        rc_cost_prof::SETUP_CLIENT.add(if safe { 3 * n * n * 8 } else { 2 * n * n * 8 }, _t_setup.elapsed().as_nanos());\n        res",
        1,
    )

    # linearize nonfinite
    md = md.replace(
        "        if self.safety_mode == MassSafetyMode::SafeDefault {\n            let n = self.n;",
        "        if self.safety_mode == MassSafetyMode::SafeDefault {\n            let _tnf = std::time::Instant::now();\n            let n = self.n;",
        1,
    )
    md = md.replace(
        "                    true,\n                ));\n            }\n        }\n        Ok(())\n    }\n\n    /// `W = M/(h gamma) - J`",
        "                    true,\n                ));\n            }\n            rc_cost_prof::NONFINITE.add(n * n * 8, _tnf.elapsed().as_nanos());\n        }\n        Ok(())\n    }\n\n    /// `W = M/(h gamma) - J`",
        1,
    )

    # faer factor
    md = md.replace(
        "        self.factored = false;\n        let jac = jacobian.as_slice();",
        "        self.factored = false;\n        let _t_asm = std::time::Instant::now();\n        let jac = jacobian.as_slice();",
        1,
    )
    md = md.replace(
        "        if safety_mode == MassSafetyMode::SafeDefault {\n            // Copy assembled W into row-major storage and run entry/row range checks.",
        "        rc_cost_prof::ASSEMBLY.add(2 * n * n * 8 + n * 8, _t_asm.elapsed().as_nanos());\n        if safety_mode == MassSafetyMode::SafeDefault {\n            let _tcopy = std::time::Instant::now();",
        1,
    )
    md = md.replace(
        "            validate_assembled_rows(n, mass, jac, inv_h_gamma, w_assembled, w_row_norm, span)?;\n        } else {",
        "            rc_cost_prof::W_COPY.add(2 * n * n * 8, _tcopy.elapsed().as_nanos());\n            let _tspan = std::time::Instant::now();\n            validate_assembled_rows(n, mass, jac, inv_h_gamma, w_assembled, w_row_norm, span)?;\n            rc_cost_prof::ROW_SPAN_NORM.add(2 * n * n * 8, _tspan.elapsed().as_nanos());\n        } else {\n            let _tnf = std::time::Instant::now();",
        1,
    )
    md = md.replace(
        "        faer_lu_factor::lu_in_place(",
        "        if safety_mode != MassSafetyMode::SafeDefault { rc_cost_prof::NONFINITE.add(n * n * 8, 0); }\n        let _tlu = std::time::Instant::now();\n        faer_lu_factor::lu_in_place(",
        1,
    )
    md = md.replace(
        "        self.factored = true;\n        Ok(())\n    }\n\n    fn solve_in_place",
        "        rc_cost_prof::PIVOT_LU.add(2 * n * n * 8, _tlu.elapsed().as_nanos());\n        self.factored = true;\n        Ok(())\n    }\n\n    fn solve_in_place",
        1,
    )

    # in_place factor
    md = md.replace(
        "        if self.in_place {\n            let target = self.w.as_mut_slice();",
        "        if self.in_place {\n            let _t_asm = std::time::Instant::now();\n            let target = self.w.as_mut_slice();",
        1,
    )
    md = md.replace(
        "            if self.safety_mode == MassSafetyMode::SafeDefault {\n                if let Some((idx, &val)) = target.iter().enumerate().find(|(_, v)| !v.is_finite()) {",
        "            rc_cost_prof::ASSEMBLY.add(2 * n * n * 8 + n * 8, _t_asm.elapsed().as_nanos());\n            if self.safety_mode == MassSafetyMode::SafeDefault {\n                let _tnf = std::time::Instant::now();\n                if let Some((idx, &val)) = target.iter().enumerate().find(|(_, v)| !v.is_finite()) {",
        1,
    )
    md = md.replace(
        "                self.w_assembled.copy_from_slice(target);",
        "                rc_cost_prof::NONFINITE.add(n * n * 8, _tnf.elapsed().as_nanos());\n                let _tcopy = std::time::Instant::now();\n                self.w_assembled.copy_from_slice(target);\n                rc_cost_prof::W_COPY.add(2 * n * n * 8, _tcopy.elapsed().as_nanos());\n                let _tspan = std::time::Instant::now();",
        1,
    )
    md = md.replace(
        "                if let Err(defect) = safe_lu_in_place(",
        "                rc_cost_prof::ROW_SPAN_NORM.add(2 * n * n * 8, _tspan.elapsed().as_nanos());\n                let _tlu = std::time::Instant::now();\n                if let Err(defect) = safe_lu_in_place(",
        1,
    )
    md = md.replace(
        "                    return Err(self.record_defect(defect, false));\n                }\n            } else {",
        "                    return Err(self.record_defect(defect, false));\n                }\n                rc_cost_prof::PIVOT_LU.add(n * n * 8, _tlu.elapsed().as_nanos());\n            } else {\n                let _tspan = std::time::Instant::now();",
        1,
    )
    md = md.replace(
        "                lu_research::zero_skipping(",
        "                rc_cost_prof::ROW_SPAN_NORM.add(n * n * 8, _tspan.elapsed().as_nanos());\n                let _tlu = std::time::Instant::now();\n                lu_research::zero_skipping(",
        1,
    )
    md = md.replace(
        "                    &mut self.l_start,\n                )?;\n            }",
        "                    &mut self.l_start,\n                )?;\n                rc_cost_prof::PIVOT_LU.add(n * n * 8, _tlu.elapsed().as_nanos());\n            }",
        1,
    )

    # solve_in_place: time nonfinite, tri_solve, residual_eta, residual_cancel outside 0..n
    marker_nf = "        if let Some((i, &val)) = b.iter().enumerate().find(|(_, v)| !v.is_finite()) {"
    assert marker_nf in md
    md = md.replace(
        marker_nf,
        "        let _tnf_rhs = std::time::Instant::now();\n" + marker_nf,
        1,
    )
    md = md.replace(
        "        let safe = self.safety_mode == MassSafetyMode::SafeDefault;",
        "        rc_cost_prof::NONFINITE.add(n * 8, _tnf_rhs.elapsed().as_nanos());\n        let _ttri = std::time::Instant::now();\n        let safe = self.safety_mode == MassSafetyMode::SafeDefault;",
        1,
    )
    md = md.replace(
        "        if !safe {\n            return Ok(());\n        }",
        "        rc_cost_prof::TRI_SOLVE.add(2 * n * 8, _ttri.elapsed().as_nanos());\n        if !safe {\n            return Ok(());\n        }",
        1,
    )
    # Time full post-solve residual loop cleanly; split residual_eta vs residual_cancel only if original RC-EXTENT loop present
    old_post = """        let eta_tol = RESIDUAL_TOL_FACTOR * ((n + 1) as f64) * U_MACH;
        let check_cancel = self.step_scale_configured;
        for k in 0..n {
            let (orig_row, u_kk) = if self.in_place {
                (self.perm_small[k], self.w.as_slice()[k * n + k].abs())
            } else {
                let faer = self.faer_in_place.as_ref().expect("faer");
                (faer.perm_forward[k], faer.lu[(k, k)].abs())
            };
            let (start, end) = self.residual_span[orig_row];
            let w_row = &self.w_assembled[orig_row * n + start..orig_row * n + end];
            let (eta, den_mant, den_exp) =
                row_componentwise_residual(w_row, &b[start..end], self.rhs_saved[orig_row]);
            // A singleton algebraic equation has a direct solution. Near a
            // zero boundary a tiny absolute LU error can have unit relative
            // residual. Require BOTH the old normwise gate and a local
            // forward check. Never use this exception on coupled equations.
            let fails = !eta.is_finite() || eta > eta_tol;
            let checked_boundary = fails
                && eta.is_finite()
                && check_cancel
                && start == orig_row
                && end == start + 1
                && matches!(&self.mass, MassStore::Diagonal(d) if d[orig_row]==0.0)
                && self.singleton_accurate(orig_row, w_row[0], b, eta_tol);
            if fails && !checked_boundary {
                self.invalidate_factors();
                return Err(self.record_defect(
                    MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::ComponentwiseResidualExceeded,
                        row: Some(orig_row),
                        col: Some(k),
                        metric: eta,
                        threshold: eta_tol,
                    },
                    false,
                ));
            }
            if check_cancel {
                let (eff_mant, eff_exp) = self.effective_scale_frexp(k, b[k].abs());
                if let Some(ratio) = cancellation_exceeds(
                    den_mant,
                    den_exp,
                    u_kk,
                    eff_mant,
                    eff_exp,
                    CANCELLATION_TOL,
                ) {
                    return Err(self.record_defect(
                        MassArithmeticDefect {
                            kind: MassArithmeticDefectKind::WithinRowCancellationLoss,
                            row: Some(orig_row),
                            col: Some(k),
                            metric: ratio,
                            threshold: CANCELLATION_TOL,
                        },
                        false,
                    ));
                }
                if rhs_bound_valid {
                    let bq = self.rhs_abs_bound_quarter[orig_row];
                    if bq != 0.0 {
                        let (bm, be) = if bq.is_finite() {
                            let (m, e) = frexp_pos(bq);
                            (m, e + 2)
                        } else {
                            (f64::INFINITY, 0)
                        };
                        if let Some(ratio) =
                            cancellation_exceeds(bm, be, u_kk, eff_mant, eff_exp, CANCELLATION_TOL)
                        {
                            return Err(self.record_defect(
                                MassArithmeticDefect {
                                    kind: MassArithmeticDefectKind::StageRhsCancellationLoss,
                                    row: Some(orig_row),
                                    col: Some(k),
                                    metric: ratio,
                                    threshold: CANCELLATION_TOL,
                                },
                                false,
                            ));
                        }
                    }
                }
            }
        }
        Ok(())"""

    if old_post in md:
        new_post = """        let _t_eta = std::time::Instant::now();
        let eta_tol = RESIDUAL_TOL_FACTOR * ((n + 1) as f64) * U_MACH;
        let check_cancel = self.step_scale_configured;
        let mut _res_bytes = 0usize;
        let mut dm_buf = [0.0_f64; 256];
        let mut de_buf = [0_i32; 256];
        for k in 0..n {
            let orig_row = if self.in_place {
                self.perm_small[k]
            } else {
                self.faer_in_place.as_ref().expect("faer").perm_forward[k]
            };
            let (start, end) = self.residual_span[orig_row];
            _res_bytes += (end - start) * 16 + 8;
            let w_row = &self.w_assembled[orig_row * n + start..orig_row * n + end];
            let (eta, den_mant, den_exp) =
                row_componentwise_residual(w_row, &b[start..end], self.rhs_saved[orig_row]);
            dm_buf[k] = den_mant;
            de_buf[k] = den_exp;
            let fails = !eta.is_finite() || eta > eta_tol;
            let checked_boundary = fails
                && eta.is_finite()
                && check_cancel
                && start == orig_row
                && end == start + 1
                && matches!(&self.mass, MassStore::Diagonal(d) if d[orig_row]==0.0)
                && self.singleton_accurate(orig_row, w_row[0], b, eta_tol);
            if fails && !checked_boundary {
                self.invalidate_factors();
                return Err(self.record_defect(
                    MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::ComponentwiseResidualExceeded,
                        row: Some(orig_row),
                        col: Some(k),
                        metric: eta,
                        threshold: eta_tol,
                    },
                    false,
                ));
            }
        }
        rc_cost_prof::RESIDUAL_ETA.add(_res_bytes, _t_eta.elapsed().as_nanos());
        if check_cancel {
            let _t_can = std::time::Instant::now();
            for k in 0..n {
                let (orig_row, u_kk) = if self.in_place {
                    (self.perm_small[k], self.w.as_slice()[k * n + k].abs())
                } else {
                    let faer = self.faer_in_place.as_ref().expect("faer");
                    (faer.perm_forward[k], faer.lu[(k, k)].abs())
                };
                let (eff_mant, eff_exp) = self.effective_scale_frexp(k, b[k].abs());
                if let Some(ratio) = cancellation_exceeds(
                    dm_buf[k],
                    de_buf[k],
                    u_kk,
                    eff_mant,
                    eff_exp,
                    CANCELLATION_TOL,
                ) {
                    return Err(self.record_defect(
                        MassArithmeticDefect {
                            kind: MassArithmeticDefectKind::WithinRowCancellationLoss,
                            row: Some(orig_row),
                            col: Some(k),
                            metric: ratio,
                            threshold: CANCELLATION_TOL,
                        },
                        false,
                    ));
                }
                if rhs_bound_valid {
                    let bq = self.rhs_abs_bound_quarter[orig_row];
                    if bq != 0.0 {
                        let (bm, be) = if bq.is_finite() {
                            let (m, e) = frexp_pos(bq);
                            (m, e + 2)
                        } else {
                            (f64::INFINITY, 0)
                        };
                        if let Some(ratio) =
                            cancellation_exceeds(bm, be, u_kk, eff_mant, eff_exp, CANCELLATION_TOL)
                        {
                            return Err(self.record_defect(
                                MassArithmeticDefect {
                                    kind: MassArithmeticDefectKind::StageRhsCancellationLoss,
                                    row: Some(orig_row),
                                    col: Some(k),
                                    metric: ratio,
                                    threshold: CANCELLATION_TOL,
                                },
                                false,
                            ));
                        }
                    }
                }
            }
            rc_cost_prof::RESIDUAL_CANCEL.add(n * 24, _t_can.elapsed().as_nanos());
        }
        Ok(())"""
        md = md.replace(old_post, new_post, 1)
    else:
        # For post-optimization `final`, time `check_post_solve_safety` as a whole in RESIDUAL_ETA
        marker = "        if let Err((defect, invalidate)) = self.check_post_solve_safety(b, rhs_bound_valid) {"
        assert marker in md, "post-optimization check_post_solve_safety marker not found"
        md = md.replace(
            marker,
            "        let _t_res = std::time::Instant::now();\n" + marker,
            1,
        )
        end_marker = "        Ok(())\n    }\n\n    fn stage_mass"
        assert end_marker in md, "solve_in_place end_marker not found"
        md = md.replace(
            end_marker,
            "        let _res_b: usize = self.residual_span.iter().map(|(lo, hi)| (hi - lo) * 16 + 8).sum();\n        rc_cost_prof::RESIDUAL_ETA.add(_res_b, _t_res.elapsed().as_nanos());\n        rc_cost_prof::RESIDUAL_CANCEL.add(n * 24, 0);\n        Ok(())\n    }\n\n    fn stage_mass",
            1,
        )

    md_path.write_text(md)

    rf_path = lab / "crates/rodas5p-integrators/src/rodas5p_fast.rs"
    rf = rf_path.read_text()
    rf = rf.replace(
        "            if has_mass {\n                for (bq, &rhs_v) in self",
        "            let _trhs0 = std::time::Instant::now();\n            if has_mass {\n                for (bq, &rhs_v) in self",
        1,
    )
    rf = rf.replace(
        "            if has_mass {\n                if !self.stage_rhs.iter().all(|v| v.is_finite()) {\n                    return Err(CoreError::NonFinite(\n                        \"RODAS5P mass stage RHS assembly produced NaN/Inf\".into(),\n                    ));\n                }\n                self.observe_client_rhs_assembly();\n            }",
        "            if has_mass {\n                if !self.stage_rhs.iter().all(|v| v.is_finite()) {\n                    return Err(CoreError::NonFinite(\n                        \"RODAS5P mass stage RHS assembly produced NaN/Inf\".into(),\n                    ));\n                }\n                self.observe_client_rhs_assembly();\n                crate::stage_clients::rc_cost_prof::STAGE_RHS_CHECK.add(n * 24, _trhs0.elapsed().as_nanos());\n            }",
        1,
    )
    rf_path.write_text(rf)

    rfd_path = lab / "crates/rodas5p-integrators/src/rodas5p_fast_dense.rs"
    rfd = rfd_path.read_text()
    rfd = rfd.replace(
        "        let n = work.n;\n        let dense_h = &self.segments.dense_h;",
        "        let _td0 = std::time::Instant::now();\n        let n = work.n;\n        let dense_h = &self.segments.dense_h;",
        1,
    )
    rfd = rfd.replace(
        "            let solved = work.solve_auxiliary_into(defect, counters);\n            work.set_client_auxiliary_rhs_scale(1.0);\n            solved?;",
        "            let _td_pre = _td0.elapsed().as_nanos();\n            let solved = work.solve_auxiliary_into(defect, counters);\n            let _td1 = std::time::Instant::now();\n            work.set_client_auxiliary_rhs_scale(1.0);\n            solved?;\n            crate::stage_clients::rc_cost_prof::DENSE_WF.add(n * 88, _td_pre + _td1.elapsed().as_nanos());",
        1,
    )
    rfd_path.write_text(rfd)


def summarize(rows):
    stages = [
        "setup_client",
        "assembly",
        "nonfinite_check",
        "w_copy",
        "row_span_and_norm",
        "pivot_lu",
        "triangular_solve",
        "residual",
        "residual_eta",
        "residual_cancel",
        "stage_rhs_check",
        "dense_wf",
    ]
    out = {}
    for n in [64, 65, 180]:
        entry = {}
        for mode in ["legacy_guard", "safe_default"]:
            sub = [r for r in rows if r["n"] == n and r["mode"] == mode]
            sample = sub[0]
            st = {}
            for s in stages:
                st[s] = {
                    "calls": sample["stages"][s]["calls"],
                    "bytes": sample["stages"][s]["bytes"],
                    "ns_median": median(r["stages"][s]["ns"] for r in sub),
                }
            entry[mode] = {
                "total_ns_median": median(r["total_ns"] for r in sub),
                "jacobian_builds": sample["jacobian_builds"],
                "direct_factorizations": sample["direct_factorizations"],
                "direct_solve_calls": sample["direct_solve_calls"],
                "rhs_calls": sample["rhs_calls"],
                "interior_back_solves": sample["interior_back_solves"],
                "solves_ne_8x_factors": sample["direct_solve_calls"] != 8 * sample["direct_factorizations"],
                "stages": st,
            }
        # Excess safe_default - legacy_guard
        sd = entry["safe_default"]
        lg = entry["legacy_guard"]
        tot_exc = sd["total_ns_median"] - lg["total_ns_median"]
        excess = {}
        for s in ["assembly", "nonfinite_check", "w_copy", "row_span_and_norm", "pivot_lu", "triangular_solve", "residual", "residual_eta", "residual_cancel", "stage_rhs_check", "dense_wf"]:
            d = sd["stages"][s]["ns_median"] - lg["stages"][s]["ns_median"]
            excess[s] = {"ns": d, "share_of_total_excess": (d / tot_exc) if tot_exc > 0 else 0.0}
        h0_ns = excess["w_copy"]["ns"] + excess["row_span_and_norm"]["ns"]
        h1_ns = excess["residual"]["ns"]
        entry["excess_safe_over_legacy"] = {
            "total_excess_ns": tot_exc,
            "by_stage": excess,
            "H0_w_copy_plus_span_norm_ns": h0_ns,
            "H0_share": h0_ns / tot_exc if tot_exc > 0 else 0.0,
            "H1_residual_ns": h1_ns,
            "H1_share": h1_ns / tot_exc if tot_exc > 0 else 0.0,
        }
        out[str(n)] = entry
    h0_med = median(out[str(n)]["excess_safe_over_legacy"]["H0_share"] for n in [64, 65, 180])
    h1_med = median(out[str(n)]["excess_safe_over_legacy"]["H1_share"] for n in [64, 65, 180])
    return {
        "per_dim": out,
        "selection_rule": {
            "H0_median_excess_share": h0_med,
            "H1_median_excess_share": h1_med,
            "selected_dominant_site": "H1_residual_solve_in_place" if h1_med >= h0_med else "H0_fused_w_factor",
        },
    }


def main() -> None:
    wt = Path(sys.argv[1]).resolve()
    lab = Path(sys.argv[2]).resolve()
    label = sys.argv[3]
    out_jsonl_gz = Path(sys.argv[4]).resolve()
    out_summary_json = Path(sys.argv[5]).resolve()

    if lab.exists():
        shutil.rmtree(lab)
    lab.mkdir(parents=True)

    # Copy selected crate sources from wt (never touching holdout/confirmatory)
    for rel in [".cargo", "Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "fixtures/rodas5p_coefficients_snapshot.json", "README.md", "LICENSE"]:
        src = wt / rel
        if src.is_dir():
            shutil.copytree(src, lab / rel)
        elif src.is_file():
            dst = lab / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src, dst)
    for crate_dir in sorted((wt / "crates").iterdir()):
        if not crate_dir.is_dir():
            continue
        for sub in ["Cargo.toml", "build.rs", "src"]:
            s = crate_dir / sub
            if s.is_dir():
                shutil.copytree(s, lab / "crates" / crate_dir.name / sub)
            elif s.is_file():
                dst = lab / "crates" / crate_dir.name / sub
                dst.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(s, dst)
    ex = wt / "crates/vigilode/examples/rc_repair_scaled_dae.rs"
    (lab / "crates/vigilode/examples").mkdir(parents=True, exist_ok=True)
    shutil.copy2(ex, lab / "crates/vigilode/examples/rc_repair_scaled_dae.rs")

    patch_instrumented_lab(lab)

    env = {
        **os.environ,
        "CARGO_TARGET_DIR": str(lab / "target"),
        "CARGO_NET_OFFLINE": "true",
        "CARGO_BUILD_JOBS": "4",
        "RUST_TEST_THREADS": "1",
        "OPENBLAS_NUM_THREADS": "1",
        "MKL_NUM_THREADS": "1",
        "OMP_NUM_THREADS": "1",
        "RAYON_NUM_THREADS": "1",
    }
    subprocess.run(
        ["cargo", "build", "--locked", "--offline", "--profile", "measurement", "-p", "vigilode", "--example", "rc_repair_scaled_dae"],
        cwd=lab,
        env=env,
        timeout=600,
        check=True,
    )
    dep = lab / "target/measurement/deps"
    probe_src = wt / "research/vigilode_release/20261213_rc_mass_cost/profile_9stage.rs"
    probe_bin = lab / "profile_9stage"
    cmd = ["rustc", "--edition", "2024", "-C", "opt-level=3", "-C", "panic=abort", "-L", f"dependency={dep}"]
    for lib in ["vigilode", "serde_json", "rodas5p_integrators", "rodas5p_core"]:
        matches = sorted(dep.glob(f"lib{lib}-*.rlib"))
        assert len(matches) == 1, f"Expected 1 rlib for {lib}, got {matches}"
        cmd += ["--extern", f"{lib}={matches[0]}"]
    cmd += [str(probe_src), "-o", str(probe_bin)]
    subprocess.run(cmd, env=env, timeout=150, check=True)

    affinity = sorted(os.sched_getaffinity(0))
    cpu = affinity[len(affinity) // 3]
    os.sched_setaffinity(0, {cpu})
    raw_out = subprocess.check_output([str(probe_bin), label, "21"], env=env, timeout=150)
    out_jsonl_gz.parent.mkdir(parents=True, exist_ok=True)
    out_jsonl_gz.write_bytes(gzip.compress(raw_out, mtime=0))
    rows = [json.loads(line) for line in raw_out.splitlines()]
    summary = summarize(rows)
    summary["cpu"] = cpu
    summary["build_label"] = label
    summary["reps_per_cell"] = 21
    out_summary_json.write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n")
    print(json.dumps(summary["selection_rule"], indent=2))
    for n in ["64", "65", "180"]:
        e = summary["per_dim"][n]["excess_safe_over_legacy"]
        sd = summary["per_dim"][n]["safe_default"]
        print(
            f"n={n}: fac={sd['direct_factorizations']} sol={sd['direct_solve_calls']} "
            f"total_excess={e['total_excess_ns']/1000:.1f}us | "
            f"H1_residual={e['H1_residual_ns']/1000:.1f}us ({100*e['H1_share']:.1f}%) | "
            f"H0_wcopy+span={e['H0_w_copy_plus_span_norm_ns']/1000:.1f}us ({100*e['H0_share']:.1f}%)"
        )


if __name__ == "__main__":
    main()
