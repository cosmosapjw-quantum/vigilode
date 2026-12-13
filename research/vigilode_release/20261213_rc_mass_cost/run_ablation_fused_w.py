#!/usr/bin/env python3
"""Controlled single-site H0 (fused_w) ablation for VIGILODE-RC-MASS-COST.

Builds an isolated clean copy of `bcc65791b` (RC-EXTENT) in `$WORK/lab-fused_w`,
applies ONLY the H0 optimization (single-pass original-W assembly + finiteness +
exact [lo, hi) row span + w_row_norm/row_max_op in `factor`, keeping
`solve_in_place` untouched from RC-EXTENT), saves the unified diff as
`fused_w.patch.gz`, verifies `mask.rs` and `boundary.rs`, and records a paired
diagnostic timing comparison on `n in {64, 65, 180}` into
`raw/ablation-fused-w.json`.
"""

from __future__ import annotations

import difflib
import gzip
import hashlib
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path
from statistics import median


ROOT = Path("/home/cosmosapjw/vigilode")
WT = Path("/home/cosmosapjw/worktrees/vigilode-rc-mass-cost-20261213")
WORK = Path("/home/cosmosapjw/vigilode-preserved/20261213-rc-mass-cost/work")
PACKET = WT / "research/vigilode_release/20261213_rc_mass_cost"
BASE_COMMIT = "bcc65791b599f34635eb5f2356292f3ae06c9e79"


def write_gz_bytes(path: Path, data: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("wb") as raw_f:
        with gzip.GzipFile(filename="", mode="wb", fileobj=raw_f, mtime=0) as gz:
            gz.write(data)


def apply_h0_patch(src: str) -> str:
    # 1. FaerInPlaceLu::assemble_and_factor diagonal SafeDefault fused pass
    old_faer = """        match mass {
            MassStore::Diagonal(d) => {
                for (j, &diag_m) in d.iter().enumerate() {
                    let col = self.lu.col_as_slice_mut(j);
                    for (i, w_ij) in col.iter_mut().enumerate() {
                        *w_ij = -jac[i * n + j];
                    }
                    col[j] += diag_m * inv_h_gamma;
                }
            }
            MassStore::Dense(m) => {
                for j in 0..n {
                    let col = self.lu.col_as_slice_mut(j);
                    for (i, w_ij) in col.iter_mut().enumerate() {
                        let idx = i * n + j;
                        *w_ij = m[idx] * inv_h_gamma - jac[idx];
                    }
                }
            }
            MassStore::Banded { .. } | MassStore::SparseCsc { .. } => {
                unreachable!("MassDenseLuClient stores Diagonal or Dense mass only");
            }
        }

        if safety_mode == MassSafetyMode::SafeDefault {
            // Copy assembled W into row-major storage and run entry/row range checks.
            for j in 0..n {
                let col = self.lu.col_as_slice(j);
                for (i, &w_ij) in col.iter().enumerate() {
                    if !w_ij.is_finite() {
                        return Err(MassArithmeticDefect {
                            kind: MassArithmeticDefectKind::AssemblyNonFinite,
                            row: Some(i),
                            col: Some(j),
                            metric: w_ij,
                            threshold: f64::MAX,
                        });
                    }
                    w_assembled[i * n + j] = w_ij;
                }
            }
            validate_assembled_rows(n, mass, jac, inv_h_gamma, w_assembled, w_row_norm, span)?;
        } else {
            for j in 0..n {
                for (i, &x) in self.lu.col_as_slice(j).iter().enumerate() {
                    if !x.is_finite() {
                        return Err(MassArithmeticDefect {
                            kind: MassArithmeticDefectKind::AssemblyNonFinite,
                            row: Some(i),
                            col: Some(j),
                            metric: x,
                            threshold: f64::MAX,
                        });
                    }
                }
            }
        }"""

    new_faer = """        if safety_mode == MassSafetyMode::SafeDefault {
            if let MassStore::Diagonal(d) = mass {
                // H0 single-pass fused original-W assembly, finiteness, exact span, and row norms.
                for i in 0..n {
                    let m_ii = d[i];
                    let ms = m_ii * inv_h_gamma;
                    let j_row = &jac[i * n..(i + 1) * n];
                    let w_row = &mut w_assembled[i * n..(i + 1) * n];
                    let mut lo = n;
                    let mut hi = 0usize;
                    let mut row_max_w = 0.0_f64;
                    let mut row_max_op = j_row[i].abs();
                    if m_ii != 0.0 {
                        row_max_op = row_max_op.max(ms.abs());
                    }
                    for j in 0..n {
                        let j_ij = j_row[j];
                        let w_ij = if j == i { -j_ij + ms } else { -j_ij };
                        if !w_ij.is_finite() {
                            return Err(MassArithmeticDefect {
                                kind: MassArithmeticDefectKind::AssemblyNonFinite,
                                row: Some(i),
                                col: Some(j),
                                metric: w_ij,
                                threshold: f64::MAX,
                            });
                        }
                        w_row[j] = w_ij;
                        self.lu[(i, j)] = w_ij;
                        if w_ij != 0.0 {
                            if lo == n {
                                lo = j;
                            }
                            hi = j + 1;
                            let aw = w_ij.abs();
                            row_max_w = row_max_w.max(aw);
                            if j != i {
                                row_max_op = row_max_op.max(aw);
                            }
                        }
                    }
                    if m_ii != 0.0 {
                        if m_ii.abs() < MIN_SAFE_SCALE {
                            return Err(MassArithmeticDefect {
                                kind: MassArithmeticDefectKind::MassEntryUnderflow,
                                row: Some(i),
                                col: Some(i),
                                metric: m_ii.abs(),
                                threshold: MIN_SAFE_SCALE,
                            });
                        }
                        if !ms.is_finite() {
                            return Err(MassArithmeticDefect {
                                kind: MassArithmeticDefectKind::MassShiftOverflow,
                                row: Some(i),
                                col: Some(i),
                                metric: ms,
                                threshold: f64::MAX,
                            });
                        }
                        if ms.abs() < MIN_SAFE_SCALE {
                            return Err(MassArithmeticDefect {
                                kind: MassArithmeticDefectKind::MassShiftUnderflow,
                                row: Some(i),
                                col: Some(i),
                                metric: ms.abs(),
                                threshold: MIN_SAFE_SCALE,
                            });
                        }
                    }
                    if row_max_w == 0.0 {
                        return Err(MassArithmeticDefect {
                            kind: MassArithmeticDefectKind::ZeroPencilRow,
                            row: Some(i),
                            col: None,
                            metric: 0.0,
                            threshold: MIN_SAFE_SCALE,
                        });
                    }
                    if row_max_w < MIN_SAFE_SCALE {
                        return Err(MassArithmeticDefect {
                            kind: MassArithmeticDefectKind::RowScaleUnderflow,
                            row: Some(i),
                            col: None,
                            metric: row_max_w,
                            threshold: MIN_SAFE_SCALE,
                        });
                    }
                    if row_max_op > 0.0 && row_max_w <= 4.0 * U_MACH * row_max_op {
                        return Err(MassArithmeticDefect {
                            kind: MassArithmeticDefectKind::PencilRowCancellation,
                            row: Some(i),
                            col: None,
                            metric: row_max_w / row_max_op,
                            threshold: 4.0 * U_MACH,
                        });
                    }
                    span[i] = (lo, hi);
                    w_row_norm[i] = row_max_w;
                }
            } else {
                match mass {
                    MassStore::Dense(m) => {
                        for j in 0..n {
                            let col = self.lu.col_as_slice_mut(j);
                            for (i, w_ij) in col.iter_mut().enumerate() {
                                let idx = i * n + j;
                                *w_ij = m[idx] * inv_h_gamma - jac[idx];
                            }
                        }
                    }
                    MassStore::Diagonal(_)
                    | MassStore::Banded { .. }
                    | MassStore::SparseCsc { .. } => {
                        unreachable!("MassDenseLuClient stores Diagonal or Dense mass only");
                    }
                }
                for j in 0..n {
                    let col = self.lu.col_as_slice(j);
                    for (i, &w_ij) in col.iter().enumerate() {
                        if !w_ij.is_finite() {
                            return Err(MassArithmeticDefect {
                                kind: MassArithmeticDefectKind::AssemblyNonFinite,
                                row: Some(i),
                                col: Some(j),
                                metric: w_ij,
                                threshold: f64::MAX,
                            });
                        }
                        w_assembled[i * n + j] = w_ij;
                    }
                }
                validate_assembled_rows(n, mass, jac, inv_h_gamma, w_assembled, w_row_norm, span)?;
            }
        } else {
            match mass {
                MassStore::Diagonal(d) => {
                    for (j, &diag_m) in d.iter().enumerate() {
                        let col = self.lu.col_as_slice_mut(j);
                        for (i, w_ij) in col.iter_mut().enumerate() {
                            *w_ij = -jac[i * n + j];
                        }
                        col[j] += diag_m * inv_h_gamma;
                    }
                }
                MassStore::Dense(m) => {
                    for j in 0..n {
                        let col = self.lu.col_as_slice_mut(j);
                        for (i, w_ij) in col.iter_mut().enumerate() {
                            let idx = i * n + j;
                            *w_ij = m[idx] * inv_h_gamma - jac[idx];
                        }
                    }
                }
                MassStore::Banded { .. } | MassStore::SparseCsc { .. } => {
                    unreachable!("MassDenseLuClient stores Diagonal or Dense mass only");
                }
            }
            for j in 0..n {
                for (i, &x) in self.lu.col_as_slice(j).iter().enumerate() {
                    if !x.is_finite() {
                        return Err(MassArithmeticDefect {
                            kind: MassArithmeticDefectKind::AssemblyNonFinite,
                            row: Some(i),
                            col: Some(j),
                            metric: x,
                            threshold: f64::MAX,
                        });
                    }
                }
            }
        }"""

    assert old_faer in src, "old_faer anchor not found"
    src = src.replace(old_faer, new_faer, 1)

    # 2. Small in_place diagonal SafeDefault fused pass
    old_small = """        if self.in_place {
            let target = self.w.as_mut_slice();
            match &self.mass {
                MassStore::Diagonal(d) => {
                    for (w, j) in target.iter_mut().zip(self.jacobian.as_slice()) {
                        *w = -j;
                    }
                    for (i, m) in d.iter().enumerate() {
                        target[i * n + i] += m * inv_h_gamma;
                    }
                }
                MassStore::Dense(m) => {
                    for ((w, j), mass) in target.iter_mut().zip(self.jacobian.as_slice()).zip(m) {
                        *w = mass * inv_h_gamma - j;
                    }
                }
                MassStore::Banded { .. } | MassStore::SparseCsc { .. } => {
                    unreachable!("MassDenseLuClient stores Diagonal or Dense mass only");
                }
            }
            if self.safety_mode == MassSafetyMode::SafeDefault {
                if let Some((idx, &val)) = target.iter().enumerate().find(|(_, v)| !v.is_finite()) {
                    return Err(self.record_defect(
                        MassArithmeticDefect {
                            kind: MassArithmeticDefectKind::AssemblyNonFinite,
                            row: Some(idx / n),
                            col: Some(idx % n),
                            metric: val,
                            threshold: f64::MAX,
                        },
                        false,
                    ));
                }
                self.w_assembled.copy_from_slice(target);
                if let Err(defect) = validate_assembled_rows(
                    n,
                    &self.mass,
                    self.jacobian.as_slice(),
                    inv_h_gamma,
                    &self.w_assembled,
                    &mut self.w_row_norm,
                    &mut self.residual_span,
                ) {
                    return Err(self.record_defect(defect, false));
                }
                for (i, &(_, end)) in self.residual_span.iter().enumerate() {
                    let last = end - 1; // zero rows were rejected above
                    self.row_end[i] = last.max(i);
                    self.l_start[i] = n;
                }"""

    new_small = """        if self.in_place {
            if self.safety_mode == MassSafetyMode::SafeDefault {
                let fused_defect: Option<MassArithmeticDefect> =
                    if let MassStore::Diagonal(d) = &self.mass {
                        let target = self.w.as_mut_slice();
                        let jac = self.jacobian.as_slice();
                        let mut err: Option<MassArithmeticDefect> = None;
                        for i in 0..n {
                            let m_ii = d[i];
                            let ms = m_ii * inv_h_gamma;
                            let j_row = &jac[i * n..(i + 1) * n];
                            let t_row = &mut target[i * n..(i + 1) * n];
                            let w_row = &mut self.w_assembled[i * n..(i + 1) * n];
                            let mut lo = n;
                            let mut hi = 0usize;
                            let mut row_max_w = 0.0_f64;
                            let mut row_max_op = j_row[i].abs();
                            if m_ii != 0.0 {
                                row_max_op = row_max_op.max(ms.abs());
                            }
                            for j in 0..n {
                                let j_ij = j_row[j];
                                let w_ij = if j == i { -j_ij + ms } else { -j_ij };
                                if !w_ij.is_finite() {
                                    err = Some(MassArithmeticDefect {
                                        kind: MassArithmeticDefectKind::AssemblyNonFinite,
                                        row: Some(i),
                                        col: Some(j),
                                        metric: w_ij,
                                        threshold: f64::MAX,
                                    });
                                    break;
                                }
                                t_row[j] = w_ij;
                                w_row[j] = w_ij;
                                if w_ij != 0.0 {
                                    if lo == n {
                                        lo = j;
                                    }
                                    hi = j + 1;
                                    let aw = w_ij.abs();
                                    row_max_w = row_max_w.max(aw);
                                    if j != i {
                                        row_max_op = row_max_op.max(aw);
                                    }
                                }
                            }
                            if err.is_some() {
                                break;
                            }
                            if m_ii != 0.0 {
                                if m_ii.abs() < MIN_SAFE_SCALE {
                                    err = Some(MassArithmeticDefect {
                                        kind: MassArithmeticDefectKind::MassEntryUnderflow,
                                        row: Some(i),
                                        col: Some(i),
                                        metric: m_ii.abs(),
                                        threshold: MIN_SAFE_SCALE,
                                    });
                                    break;
                                }
                                if !ms.is_finite() {
                                    err = Some(MassArithmeticDefect {
                                        kind: MassArithmeticDefectKind::MassShiftOverflow,
                                        row: Some(i),
                                        col: Some(i),
                                        metric: ms,
                                        threshold: f64::MAX,
                                    });
                                    break;
                                }
                                if ms.abs() < MIN_SAFE_SCALE {
                                    err = Some(MassArithmeticDefect {
                                        kind: MassArithmeticDefectKind::MassShiftUnderflow,
                                        row: Some(i),
                                        col: Some(i),
                                        metric: ms.abs(),
                                        threshold: MIN_SAFE_SCALE,
                                    });
                                    break;
                                }
                            }
                            if row_max_w == 0.0 {
                                err = Some(MassArithmeticDefect {
                                    kind: MassArithmeticDefectKind::ZeroPencilRow,
                                    row: Some(i),
                                    col: None,
                                    metric: 0.0,
                                    threshold: MIN_SAFE_SCALE,
                                });
                                break;
                            }
                            if row_max_w < MIN_SAFE_SCALE {
                                err = Some(MassArithmeticDefect {
                                    kind: MassArithmeticDefectKind::RowScaleUnderflow,
                                    row: Some(i),
                                    col: None,
                                    metric: row_max_w,
                                    threshold: MIN_SAFE_SCALE,
                                });
                                break;
                            }
                            if row_max_op > 0.0 && row_max_w <= 4.0 * U_MACH * row_max_op {
                                err = Some(MassArithmeticDefect {
                                    kind: MassArithmeticDefectKind::PencilRowCancellation,
                                    row: Some(i),
                                    col: None,
                                    metric: row_max_w / row_max_op,
                                    threshold: 4.0 * U_MACH,
                                });
                                break;
                            }
                            self.residual_span[i] = (lo, hi);
                            self.w_row_norm[i] = row_max_w;
                            self.row_end[i] = (hi - 1).max(i);
                            self.l_start[i] = n;
                        }
                        err
                    } else {
                        let target = self.w.as_mut_slice();
                        match &self.mass {
                            MassStore::Dense(m) => {
                                for ((w, j), mass) in
                                    target.iter_mut().zip(self.jacobian.as_slice()).zip(m)
                                {
                                    *w = mass * inv_h_gamma - j;
                                }
                            }
                            MassStore::Diagonal(_)
                            | MassStore::Banded { .. }
                            | MassStore::SparseCsc { .. } => {
                                unreachable!("MassDenseLuClient stores Diagonal or Dense mass only");
                            }
                        }
                        if let Some((idx, &val)) =
                            target.iter().enumerate().find(|(_, v)| !v.is_finite())
                        {
                            Some(MassArithmeticDefect {
                                kind: MassArithmeticDefectKind::AssemblyNonFinite,
                                row: Some(idx / n),
                                col: Some(idx % n),
                                metric: val,
                                threshold: f64::MAX,
                            })
                        } else {
                            self.w_assembled.copy_from_slice(target);
                            let r = validate_assembled_rows(
                                n,
                                &self.mass,
                                self.jacobian.as_slice(),
                                inv_h_gamma,
                                &self.w_assembled,
                                &mut self.w_row_norm,
                                &mut self.residual_span,
                            )
                            .err();
                            if r.is_none() {
                                for (i, &(_, end)) in self.residual_span.iter().enumerate() {
                                    let last = end - 1;
                                    self.row_end[i] = last.max(i);
                                    self.l_start[i] = n;
                                }
                            }
                            r
                        }
                    };
                if let Some(defect) = fused_defect {
                    return Err(self.record_defect(defect, false));
                }
                let target = self.w.as_mut_slice();"""

    assert old_small in src, "old_small anchor not found"
    src = src.replace(old_small, new_small, 1)

    old_else_small = """            } else {
                for (i, row) in target.chunks_exact(n).enumerate() {"""
    new_else_small = """            } else {
                let target = self.w.as_mut_slice();
                match &self.mass {
                    MassStore::Diagonal(d) => {
                        for (w, j) in target.iter_mut().zip(self.jacobian.as_slice()) {
                            *w = -j;
                        }
                        for (i, m) in d.iter().enumerate() {
                            target[i * n + i] += m * inv_h_gamma;
                        }
                    }
                    MassStore::Dense(m) => {
                        for ((w, j), mass) in target.iter_mut().zip(self.jacobian.as_slice()).zip(m) {
                            *w = mass * inv_h_gamma - j;
                        }
                    }
                    MassStore::Banded { .. } | MassStore::SparseCsc { .. } => {
                        unreachable!("MassDenseLuClient stores Diagonal or Dense mass only");
                    }
                }
                for (i, row) in target.chunks_exact(n).enumerate() {"""
    assert old_else_small in src, "old_else_small anchor not found"
    src = src.replace(old_else_small, new_else_small, 1)
    return src


def export_clean_crate_tree(commit: str, dest: Path) -> None:
    if dest.exists():
        shutil.rmtree(dest)
    dest.mkdir(parents=True)
    # Archive only selected library/example sources + .cargo offline config (OQ-6: zero test/holdout files)
    sources = [
        "crates/*/src/*",
        "crates/*/Cargo.toml",
        "crates/*/build.rs",
        "crates/vigilode/examples/rc_repair_scaled_dae.rs",
        ".cargo",
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
        "fixtures/rodas5p_coefficients_snapshot.json",
        "README.md",
        "LICENSE",
    ]
    proc = subprocess.run(
        ["git", "-C", str(ROOT), "archive", commit, "--", *sources],
        capture_output=True,
        check=True,
    )
    subprocess.run(["tar", "-x", "-C", str(dest)], input=proc.stdout, check=True)
    for p in list(dest.rglob("*")):
        if "holdout" in p.name.lower() or "confirmatory" in p.name.lower():
            raise RuntimeError(f"OQ-6 violation: unexpected path {p}")


def build_bins(lab_dir: Path, target_dir: Path, bins: list[tuple[str, Path]]) -> dict[str, Path]:
    env = dict(os.environ)
    env.update(
        {
            "CARGO_TARGET_DIR": str(target_dir),
            "CARGO_NET_OFFLINE": "true",
            "CARGO_BUILD_JOBS": "4",
            "RUST_TEST_THREADS": "1",
            "RAYON_NUM_THREADS": "1",
            "OPENBLAS_NUM_THREADS": "1",
            "MKL_NUM_THREADS": "1",
            "OMP_NUM_THREADS": "1",
        }
    )
    subprocess.run(
        [
            "cargo",
            "build",
            "--locked",
            "--offline",
            "--profile",
            "measurement",
            "-p",
            "vigilode",
            "--example",
            "rc_repair_scaled_dae",
        ],
        cwd=lab_dir,
        env=env,
        check=True,
        timeout=600,
    )
    dep = target_dir / "measurement/deps"
    flags = ["-C", "opt-level=3", "-C", "panic=abort", "-L", f"dependency={dep}"]
    for lib in ["vigilode", "serde_json", "rodas5p_integrators", "rodas5p_core"]:
        matches = sorted(dep.glob(f"lib{lib}-*.rlib"))
        assert len(matches) == 1, f"expected 1 rlib for {lib}, got {matches}"
        flags.extend(["--extern", f"{lib}={matches[0]}"])
    out: dict[str, Path] = {}
    for name, src_path in bins:
        bin_path = lab_dir / f"{name}-measurement"
        subprocess.run(
            ["rustc", "--edition", "2024", *flags, str(src_path), "-o", str(bin_path)],
            env=env,
            check=True,
            timeout=150,
        )
        out[name] = bin_path
    return out


def main() -> None:
    lab = WORK / "lab-fused_w"
    target = WORK / "target_fused_w"
    export_clean_crate_tree(BASE_COMMIT, lab)

    md_path = lab / "crates/rodas5p-integrators/src/stage_clients/mass_dense.rs"
    orig_src = md_path.read_text()
    patched_src = apply_h0_patch(orig_src)
    md_path.write_text(patched_src)

    # Save reproducible unified diff
    diff_lines = list(
        difflib.unified_diff(
            orig_src.splitlines(keepends=True),
            patched_src.splitlines(keepends=True),
            fromfile="a/crates/rodas5p-integrators/src/stage_clients/mass_dense.rs",
            tofile="b/crates/rodas5p-integrators/src/stage_clients/mass_dense.rs",
        )
    )
    diff_bytes = "".join(diff_lines).encode("utf-8")
    write_gz_bytes(PACKET / "fused_w.patch.gz", diff_bytes)

    rc_ext_dir = WT / "research/vigilode_release/20261213_rc_extent"
    built = build_bins(
        lab,
        target,
        [
            ("ablation_mask", rc_ext_dir / "mask.rs"),
            ("ablation_boundary", rc_ext_dir / "boundary.rs"),
            ("ablation_cost", rc_ext_dir / "cost.rs"),
        ],
    )

    env = dict(os.environ)
    env.update(
        {
            "RAYON_NUM_THREADS": "1",
            "OPENBLAS_NUM_THREADS": "1",
            "MKL_NUM_THREADS": "1",
            "OMP_NUM_THREADS": "1",
        }
    )

    # Verify mask.rs (108 rows: A 0 wrong / 48 stopped, B 48 accurate, exact match to frozen RC-EXTENT)
    mask_bytes = subprocess.check_output([str(built["ablation_mask"])], env=env, timeout=150)
    mask_ref = gzip.decompress((rc_ext_dir / "raw/final-mask.jsonl.gz").read_bytes())
    assert mask_bytes == mask_ref, "H0 ablation mask output differed from frozen RC-EXTENT!"
    mask_rows = [json.loads(line) for line in mask_bytes.decode().splitlines() if line.strip()]
    a_rows = [r for r in mask_rows if r.get("case") == "split" and r.get("arm") == "A"]
    b_rows = [r for r in mask_rows if r.get("case") == "split" and r.get("arm") == "B"]
    a_wrong = sum(1 for r in a_rows if r["state"] != "stopped")
    b_ok = sum(1 for r in b_rows if r["state"] == "accurate" and r["peak"] <= 1e-12)
    assert len(mask_rows) == 108 and len(a_rows) == 48 and a_wrong == 0 and b_ok == 48, (
        f"H0 ablation mask check failed: total={len(mask_rows)} a_wrong={a_wrong} b_ok={b_ok}"
    )

    # Verify boundary.rs (2 rows, both reach 0.5 in 9 attempts, exact match to frozen RC-EXTENT)
    bnd_bytes = subprocess.check_output([str(built["ablation_boundary"])], env=env, timeout=150)
    bnd_ref = gzip.decompress((rc_ext_dir / "raw/final-boundary.jsonl.gz").read_bytes())
    assert bnd_bytes == bnd_ref, "H0 ablation boundary output differed from frozen RC-EXTENT!"
    bnd_rows = [json.loads(line) for line in bnd_bytes.decode().splitlines() if line.strip()]
    assert len(bnd_rows) == 2 and all(
        r["ok"] and r["last"] == 0.5 and r["attempts"] == 9 for r in bnd_rows
    ), f"H0 ablation boundary check failed: {bnd_rows}"

    # Diagnostic timing (5 reps x 3 dims on single CPU) compared against rc_extent if available
    affinity = sorted(os.sched_getaffinity(0))
    cpu = affinity[len(affinity) // 3]
    os.sched_setaffinity(0, {cpu})

    wit = WORK / "ablation_fused_w.bits"
    diag_dims: dict[str, dict] = {}
    for n in [64, 65, 180]:
        totals = []
        facs = []
        sol8s = []
        w_sha = None
        for rep in range(9):
            wit.unlink(missing_ok=True)
            e2 = dict(env, WITNESS=str(wit))
            raw_json = subprocess.check_output(
                [str(built["ablation_cost"]), "fused_w", str(n), str(rep)],
                env=e2,
                timeout=150,
            )
            rec = json.loads(raw_json)
            assert rec["direct_alloc_requests"] == 0 and rec["direct_alloc_bytes"] == 0
            assert rec["steady_max_alloc_requests"] == 0 and rec["steady_max_alloc_bytes"] == 0
            sha = hashlib.sha256(wit.read_bytes()).hexdigest()
            if w_sha is None:
                w_sha = sha
            else:
                assert w_sha == sha
            totals.append(rec["total_solve_ns"])
            facs.append(rec["factor_ns_per_call"])
            sol8s.append(rec["solve_ns_per_8stages"])
        diag_dims[str(n)] = {
            "total_solve_ns_median": float(median(totals)),
            "factor_ns_per_call_median": float(median(facs)),
            "solve_ns_per_8stages_median": float(median(sol8s)),
            "witness_sha256": w_sha,
            "direct_alloc_requests": 0,
            "direct_alloc_bytes": 0,
            "steady_max_alloc_requests": 0,
            "steady_max_alloc_bytes": 0,
        }
    wit.unlink(missing_ok=True)

    result = {
        "ablation": "H0_fused_w_only",
        "base_commit": BASE_COMMIT,
        "patch_file": "fused_w.patch.gz",
        "patch_uncompressed_sha256": hashlib.sha256(diff_bytes).hexdigest(),
        "mask_rows": len(mask_rows),
        "mask_a_false_success": a_wrong,
        "mask_b_accurate": b_ok,
        "boundary_rows": len(bnd_rows),
        "boundary_all_9_attempts": True,
        "cpu": cpu,
        "reps_per_dim": 9,
        "per_dim": diag_dims,
        "note": "Non-selected single-site H0 ablation (solve_in_place unchanged from RC-EXTENT); NOT combined with H1 in final.",
    }
    out_path = PACKET / "raw/ablation-fused-w.json"
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
