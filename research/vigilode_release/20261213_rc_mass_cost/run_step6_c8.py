#!/usr/bin/env python3
"""Step 6 runner: 4-build Williams C8 benchmark + post-optimization 9-stage profile."""

from __future__ import annotations

import hashlib
import json
import os
import shutil
import subprocess
from pathlib import Path


ROOT = Path("/home/cosmosapjw/vigilode")
WT = Path("/home/cosmosapjw/worktrees/vigilode-rc-mass-cost-20261213")
NEW_H = Path("/home/cosmosapjw/vigilode-preserved/20261213-rc-mass-cost")
WORK = NEW_H / "work"
PACKET = WT / "research/vigilode_release/20261213_rc_mass_cost"
RC_EXT = WT / "research/vigilode_release/20261213_rc_extent"

ARMS = [
    ("guard", "928f9952aba9da27ef0e41bc6ecc7fecc5fb10a8", ["--cfg", "guard_baseline"], False),
    ("safe_mass", "da25e5cd1074b33acbf15836cc41cfa9618d7412", [], False),
    ("rc_extent", "bcc65791b599f34635eb5f2356292f3ae06c9e79", [], False),
    ("final", "bcc65791b599f34635eb5f2356292f3ae06c9e79", [], True),
]

SOURCES = [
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


def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def build_arm(builds_dir: Path, name: str, commit: str, extra_rustc: list[str], overlay_final: bool) -> dict:
    arm_dir = builds_dir / name
    if arm_dir.exists():
        shutil.rmtree(arm_dir)
    arm_dir.mkdir(parents=True)

    proc = subprocess.run(
        ["git", "-C", str(ROOT), "archive", commit, "--", *SOURCES],
        capture_output=True,
        check=True,
    )
    subprocess.run(["tar", "-x", "-C", str(arm_dir)], input=proc.stdout, check=True)
    for p in arm_dir.rglob("*"):
        if "holdout" in p.name.lower() or "confirmatory" in p.name.lower():
            raise RuntimeError(f"OQ-6 violation in C8 arm {name}: {p}")

    if overlay_final:
        rel = "crates/rodas5p-integrators/src/stage_clients/mass_dense.rs"
        shutil.copy2(WT / rel, arm_dir / rel)

    target_dir = arm_dir / "target"
    env = dict(os.environ)
    env.pop("PYTHONOPTIMIZE", None)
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

    meta_path = arm_dir / "build.jsonl"
    log_path = arm_dir / "build.log"
    with meta_path.open("w") as mf, log_path.open("w") as lf:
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
                "--message-format=json",
            ],
            cwd=arm_dir,
            env=env,
            stdout=mf,
            stderr=lf,
            timeout=600,
            check=True,
        )

    dep = target_dir / "measurement/deps"
    flags = ["-C", "opt-level=3", "-C", "panic=abort", "-L", f"dependency={dep}"]
    rlib_hashes = {}
    for lib in ["vigilode", "serde_json", "rodas5p_integrators", "rodas5p_core"]:
        matches = sorted(dep.glob(f"lib{lib}-*.rlib"))
        assert len(matches) == 1, f"arm {name}: expected 1 rlib for {lib}, got {matches}"
        flags.extend(["--extern", f"{lib}={matches[0]}"])
        rlib_hashes[lib] = sha256_file(matches[0])

    cost_src = RC_EXT / "cost.rs"
    bin_path = arm_dir / "cost-measurement"
    subprocess.run(
        ["rustc", "--edition", "2024", *flags, str(cost_src), "-o", str(bin_path), *extra_rustc],
        env=env,
        timeout=150,
        check=True,
    )
    info = {
        "arm": name,
        "base_commit": commit,
        "overlay_final_mass_dense": overlay_final,
        "mass_dense_sha256": sha256_file(arm_dir / "crates/rodas5p-integrators/src/stage_clients/mass_dense.rs"),
        "cost_rs_sha256": sha256_file(cost_src),
        "binary_sha256": sha256_file(bin_path),
        "rlib_sha256": rlib_hashes,
    }
    print(f"built C8 arm {name}: bin={info['binary_sha256'][:12]}", flush=True)
    return info


def main() -> None:
    if not __debug__:
        raise SystemExit("enable assertions (unset PYTHONOPTIMIZE)")

    builds_dir = WORK / "c8_builds"
    builds_dir.mkdir(parents=True, exist_ok=True)
    build_manifest = {}
    for name, commit, extra_rustc, overlay_final in ARMS:
        build_manifest[name] = build_arm(builds_dir, name, commit, extra_rustc, overlay_final)
    (PACKET / "C8_BUILD_MANIFEST.json").write_text(json.dumps(build_manifest, indent=2, sort_keys=True) + "\n")

    # Run 4-build Williams 12-block timing panel (432 runs on 1 CPU)
    subprocess.run(
        ["python3", "-B", str(PACKET / "timing_4arm.py"), str(builds_dir), str(PACKET)],
        check=True,
        timeout=1800,
    )

    # Run separate instrumented 9-stage profile on final
    subprocess.run(
        [
            "python3",
            "-B",
            str(PACKET / "run_profile_9stage.py"),
            str(WT),
            str(WORK / "prof_lab_final"),
            "final",
            str(PACKET / "raw/profile-9stage-final.jsonl.gz"),
            str(PACKET / "PROFILE_9STAGE_FINAL.json"),
        ],
        check=True,
        timeout=900,
    )

    # Merge baseline & final 9-stage profiles into PROFILE_9STAGE.json
    base = json.loads((PACKET / "PROFILE_9STAGE_BASELINE.json").read_text())
    fin = json.loads((PACKET / "PROFILE_9STAGE_FINAL.json").read_text())
    comparison = {}
    for n in ["64", "65", "180"]:
        b_sd = base["per_dim"][n]["safe_default"]
        f_sd = fin["per_dim"][n]["safe_default"]
        b_ex = base["per_dim"][n]["excess_safe_over_legacy"]
        f_ex = fin["per_dim"][n]["excess_safe_over_legacy"]
        comparison[n] = {
            "baseline_residual_ns": b_sd["stages"]["residual"]["ns_median"],
            "final_residual_ns": f_sd["stages"]["residual"]["ns_median"],
            "residual_speedup_x": (
                b_sd["stages"]["residual"]["ns_median"] / f_sd["stages"]["residual"]["ns_median"]
                if f_sd["stages"]["residual"]["ns_median"] > 0
                else None
            ),
            "residual_saved_ns": b_sd["stages"]["residual"]["ns_median"] - f_sd["stages"]["residual"]["ns_median"],
            "baseline_total_excess_ns": b_ex["total_excess_ns"],
            "final_total_excess_ns": f_ex["total_excess_ns"],
            "baseline_h0_ns": b_ex["H0_w_copy_plus_span_norm_ns"],
            "final_h0_ns": f_ex["H0_w_copy_plus_span_norm_ns"],
            "direct_factorizations": f_sd["direct_factorizations"],
            "direct_solve_calls": f_sd["direct_solve_calls"],
            "solves_ne_8x_factors": f_sd["solves_ne_8x_factors"],
        }
    merged = {
        "instrumented_only_not_for_c8": True,
        "selection_rule": base["selection_rule"],
        "before_after_comparison": comparison,
        "baseline_rc_extent": base,
        "after_h1_final": fin,
    }
    (PACKET / "PROFILE_9STAGE.json").write_text(json.dumps(merged, indent=2, sort_keys=True) + "\n")
    print("Step 6 COMPLETE: C8_SUMMARY.json + PROFILE_9STAGE.json written", flush=True)


if __name__ == "__main__":
    main()
