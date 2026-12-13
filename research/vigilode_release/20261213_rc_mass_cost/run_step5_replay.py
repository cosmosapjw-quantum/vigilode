#!/usr/bin/env python3
"""Step 5 runner: full accuracy replay (measurement & dev byte-identical) + C7 Cargo suites."""

from __future__ import annotations

import gzip
import hashlib
import json
import os
import re
import subprocess
import sys
from pathlib import Path


WT = Path("/home/cosmosapjw/worktrees/vigilode-rc-mass-cost-20261213")
NEW_H = Path("/home/cosmosapjw/vigilode-preserved/20261213-rc-mass-cost")
WORK = NEW_H / "work"
PACKET = WT / "research/vigilode_release/20261213_rc_mass_cost"
RC_EXT = WT / "research/vigilode_release/20261213_rc_extent"
RC_SAFE = WT / "research/vigilode_release/20261213_rc_safe_mass"
TARGET = WORK / "target_final"


def sha256_bytes(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def sha256_file(p: Path) -> str:
    return sha256_bytes(p.read_bytes())


def write_gz(path: Path, data: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("wb") as raw_f:
        with gzip.GzipFile(filename="", mode="wb", fileobj=raw_f, mtime=0) as gz:
            gz.write(data)


def extract_rlibs(meta_jsonl: Path) -> dict[str, str]:
    deps: dict[str, str] = {}
    for line in meta_jsonl.read_text().splitlines():
        if not line.strip():
            continue
        x = json.loads(line)
        if x.get("reason") == "compiler-artifact" and x["target"]["name"] in (
            "vigilode",
            "serde_json",
            "rodas5p_core",
            "rodas5p_integrators",
        ):
            for f in x["filenames"]:
                if f.endswith(".rlib"):
                    deps[x["target"]["name"]] = f
    assert len(deps) == 4, f"expected 4 rlibs, got {deps}"
    return deps


def main() -> None:
    if not __debug__:
        raise SystemExit("enable assertions (unset PYTHONOPTIMIZE)")

    env = dict(os.environ)
    env.pop("PYTHONOPTIMIZE", None)
    env.update(
        {
            "CARGO_TARGET_DIR": str(TARGET),
            "CARGO_NET_OFFLINE": "true",
            "CARGO_BUILD_JOBS": "4",
            "RUST_TEST_THREADS": "1",
            "RAYON_NUM_THREADS": "1",
            "OPENBLAS_NUM_THREADS": "1",
            "MKL_NUM_THREADS": "1",
            "OMP_NUM_THREADS": "1",
        }
    )

    out_dir = WORK / "step5"
    out_dir.mkdir(parents=True, exist_ok=True)

    # 1. Build measurement & dev rlibs
    for prof_name, extra_args in [
        ("measurement", ["--profile", "measurement"]),
        ("debug", []),
    ]:
        meta_path = out_dir / f"{prof_name}_meta.jsonl"
        log_path = out_dir / f"{prof_name}_build.log"
        with meta_path.open("w") as mf, log_path.open("w") as lf:
            subprocess.run(
                [
                    "cargo",
                    "build",
                    "--locked",
                    "--offline",
                    *extra_args,
                    "-p",
                    "vigilode",
                    "--example",
                    "rc_repair_scaled_dae",
                    "--message-format=json",
                ],
                cwd=WT,
                env=env,
                stdout=mf,
                stderr=lf,
                timeout=600,
                check=True,
            )

    meas_deps = extract_rlibs(out_dir / "measurement_meta.jsonl")
    dev_deps = extract_rlibs(out_dir / "debug_meta.jsonl")

    probes = [
        ("matrix", RC_SAFE / "run_matrix.rs", 765, RC_EXT / "raw/final-matrix.jsonl.gz"),
        ("adv", RC_SAFE / "run_adversarial.rs", 201, RC_EXT / "raw/final-adv.jsonl.gz"),
        ("mask", RC_EXT / "mask.rs", 108, RC_EXT / "raw/final-mask.jsonl.gz"),
        ("producer", RC_EXT / "producer.rs", 108, RC_EXT / "raw/final-producer.jsonl.gz"),
        ("boundary", RC_EXT / "boundary.rs", 2, RC_EXT / "raw/final-boundary.jsonl.gz"),
        ("oracle", PACKET / "oracle_probe.rs", None, None),
    ]

    # 2. Link & run measurement probes
    meas_cmd_base = [
        "rustc",
        "--edition",
        "2024",
        "-C",
        "opt-level=3",
        "-C",
        "panic=abort",
        "-L",
        f"dependency={TARGET / 'measurement/deps'}",
    ]
    for name, f in sorted(meas_deps.items()):
        meas_cmd_base.extend(["--extern", f"{name}={f}"])

    dev_cmd_base = [
        "rustc",
        "--edition",
        "2024",
        "-L",
        f"dependency={TARGET / 'debug/deps'}",
    ]
    for name, f in sorted(dev_deps.items()):
        dev_cmd_base.extend(["--extern", f"{name}={f}"])

    profiles_summary: dict[str, dict] = {}
    for key, src, expected_rows, frozen_ref in probes:
        # Measurement run
        mbin = out_dir / f"{key}-measurement"
        subprocess.run([*meas_cmd_base, str(src), "-o", str(mbin)], env=env, timeout=150, check=True)
        m_out = subprocess.check_output([str(mbin)], env=env, timeout=150)
        (out_dir / f"{key}-measurement.jsonl").write_bytes(m_out)

        # Dev run (6-way split for producer to stay well within 150s per binary)
        if key == "producer":
            tasks = [(1023, None, None), (1022, None, None), (0, 64, None)] + [
                (0, 65, v) for v in ("explicit_ft", "diff_ft", "fd_jacobian_diff_ft")
            ]
            d_chunks = []
            for power, n, variant in tasks:
                stem = f"{key}-debug-{power}" + (f"-{n}" if n else "") + (f"-{variant}" if variant else "")
                part = out_dir / f"{stem}.rs"
                txt = src.read_text()
                p1 = "for power in [1023, 1022, 0] {"
                assert txt.count(p1) == 1
                txt = txt.replace(p1, f"for power in [{power}] {{")
                if n is not None:
                    p2 = "for n in [64usize, 65] {"
                    assert txt.count(p2) == 1
                    txt = txt.replace(p2, f"for n in [{n}usize] {{")
                if variant is not None:
                    p3 = 'for variant in ["explicit_ft", "diff_ft", "fd_jacobian_diff_ft"] {'
                    assert txt.count(p3) == 1
                    txt = txt.replace(p3, f'for variant in ["{variant}"] {{')
                part.write_text(txt)
                dbin = out_dir / stem
                subprocess.run([*dev_cmd_base, str(part), "-o", str(dbin)], env=env, timeout=150, check=True)
                d_chunks.append(subprocess.check_output([str(dbin)], env=env, timeout=150))
            d_out = b"".join(d_chunks)
        else:
            dbin = out_dir / f"{key}-debug"
            subprocess.run([*dev_cmd_base, str(src), "-o", str(dbin)], env=env, timeout=150, check=True)
            d_out = subprocess.check_output([str(dbin)], env=env, timeout=150)
        (out_dir / f"{key}-debug.jsonl").write_bytes(d_out)

        # Assert exact byte equality dev == measurement
        assert m_out == d_out, f"dev != measurement mismatch on {key}"
        lines = m_out.splitlines()
        if expected_rows is not None:
            assert len(lines) == expected_rows, f"{key}: expected {expected_rows} rows, got {len(lines)}"
        ref_match = None
        if frozen_ref is not None:
            ref_bytes = gzip.decompress(frozen_ref.read_bytes())
            assert m_out == ref_bytes, f"{key} differs from frozen RC-EXTENT reference!"
            ref_match = True

        write_gz(PACKET / "raw" / f"final-{key}.jsonl.gz", m_out)
        profiles_summary[key] = {
            "rows": len(lines),
            "dev_and_measurement_sha256": sha256_bytes(m_out),
            "matches_frozen_rc_extent": ref_match,
        }
        print(f"probe {key}: rows={len(lines)} dev==meas PASS ref_match={ref_match}", flush=True)

    # 3. Run C7 Cargo regression suites
    c7_dir = WORK / "c7_logs"
    c7_dir.mkdir(parents=True, exist_ok=True)
    suites = [
        (
            "apis",
            [
                "cargo",
                "test",
                "--no-fail-fast",
                "--offline",
                "--locked",
                "-p",
                "vigilode",
                "--test",
                "epoch_v3_mass_default_witness",
                "--test",
                "mass_fast_contracts",
                "--test",
                "mass_range_regression",
                "--test",
                "mass_residual_extent",
                "--test",
                "mass_safe_regression",
                "--test",
                "mass_cost_contracts",
                "--",
                "--test-threads=1",
            ],
        ),
        (
            "core",
            [
                "cargo",
                "test",
                "--no-fail-fast",
                "--offline",
                "--locked",
                "-p",
                "rodas5p-integrators",
                "--test",
                "mass_dense_alloc_contracts",
                "--test",
                "mass_banded_sparse_client_contracts",
                "--",
                "--test-threads=1",
            ],
        ),
        (
            "libtest_vigilode",
            [
                "cargo",
                "test",
                "--locked",
                "--offline",
                "-p",
                "vigilode",
                "--lib",
                "mass_scaling",
                "--",
                "--test-threads=1",
            ],
        ),
        (
            "libtest_mass_dense",
            [
                "cargo",
                "test",
                "--locked",
                "--offline",
                "-p",
                "rodas5p-integrators",
                "--lib",
                "stage_clients::mass_dense::tests",
                "--",
                "--test-threads=1",
            ],
        ),
        (
            "golden",
            [
                "cargo",
                "test",
                "--locked",
                "--offline",
                "-p",
                "vigilode",
                "--test",
                "default_path_golden",
                "--",
                "--test-threads=1",
            ],
        ),
        (
            "ast",
            [
                "cargo",
                "test",
                "--locked",
                "--offline",
                "-p",
                "rodas5p-integrators",
                "--test",
                "epoch_v3_source_baseline_contracts",
                "--",
                "epoch_v3_lib_rs_ast_symbol_export_manifest_remains_identical_to_epoch_v2",
                "--exact",
            ],
        ),
        ("fmt", ["cargo", "fmt", "--all", "--", "--check"]),
        ("clippy", ["cargo", "clippy", "--locked", "--offline", "-p", "vigilode", "-p", "rodas5p-integrators", "--lib"]),
    ]

    checks: dict[str, dict] = {}
    total_passed = 0
    for tag, cmd in suites:
        proc = subprocess.run(cmd, cwd=WT, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=600)
        log_file = c7_dir / f"{tag}.log"
        log_file.write_text(proc.stdout)
        (c7_dir / f"{tag}.rc").write_text(f"{proc.returncode}\n")
        assert proc.returncode == 0, f"C7 suite {tag} failed (rc={proc.returncode}): see {log_file}"
        entry: dict = {"rc": proc.returncode, "sha256": sha256_file(log_file)}
        if tag == "clippy":
            assert "mass_dense.rs:" not in proc.stdout and "mass_scaling.rs:" not in proc.stdout, (
                f"Clippy warning in touched mass files! See {log_file}"
            )
            m = re.search(r"generated (\d+) warnings", proc.stdout)
            entry["lib_warnings_baseline_untouched"] = int(m.group(1)) if m else 0
            entry["touched_file_warnings"] = 0
        elif tag != "fmt":
            runs = re.findall(
                r"test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out",
                proc.stdout,
            )
            assert runs, f"No test summary found in {log_file}"
            for k_name, vals in zip(("passed", "failed", "ignored", "measured", "filtered_out"), zip(*runs)):
                entry[k_name] = sum(map(int, vals))
            assert entry["failed"] == 0
            total_passed += entry["passed"]
        checks[tag] = entry
        print(f"C7 {tag}: PASS {entry}", flush=True)

    # 4. Run pins.py (OQ-6 metadata-only for holdout)
    pins_raw = subprocess.check_output(
        ["python3", "-B", str(PACKET / "pins.py")], cwd=WT, env=env, text=True, timeout=60
    )
    (PACKET / "PINS.json").write_text(pins_raw)
    pins_obj = json.loads(pins_raw)

    contract_sha = sha256_file(PACKET / "CONTRACT.md")
    sealed_sha = (NEW_H / "CONTRACT.sha256").read_text().split()[0]
    assert contract_sha == sealed_sha, f"CONTRACT.md changed after sealing! {contract_sha} != {sealed_sha}"

    val = {
        "development_only": True,
        "final_test_passed": total_passed,
        "tests": checks,
        "rustc": subprocess.check_output(["rustc", "-Vv"], text=True).splitlines(),
        "dev_measurement": profiles_summary,
        "dev_producer_strategy": "six partitions within 150s per binary, complete byte comparison",
        "contract_sha256": contract_sha,
        "pins": pins_obj,
        "release": "HOLD",
        "full_workspace_coverage": False,
        "holdout_opened": False,
    }
    (PACKET / "VALIDATION.json").write_text(json.dumps(val, indent=2, sort_keys=True) + "\n")
    print(f"Step 5 COMPLETE: total_passed={total_passed}, all 6 probes dev==meas PASS", flush=True)


if __name__ == "__main__":
    main()
