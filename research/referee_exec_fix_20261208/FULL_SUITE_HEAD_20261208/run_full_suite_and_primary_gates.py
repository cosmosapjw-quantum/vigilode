#!/usr/bin/env python3
"""HEAD Full Unit-Discipline Test Suite & Primary Release Gates Orchestrator.

Runs sequentially as the single Cargo owner inside the active VigilODE worktree
under strict unit discipline:
  CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=1 RAYON_NUM_THREADS=1
  OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1

Stages:
  1. Primary Production & Release Gates (14 checks) -> PRIMARY_GATES_HEAD_RECEIPT.json
  2. Full 5-Crate + Feature-Gated Labeled Suite (--locked --release --no-fail-fast)
     -> FULL_LABELED_SUITE_HEAD_RECEIPT.json (checkpointed after each crate)
  3. OD-3 Profiled Sharded spatial_adjoint_contracts (58 selectors, --profile measurement)
     -> SPATIAL_58_HEAD_RECEIPT.json
  4. Post-gate Worktree Hygiene & Consolidated Summary/Report
     -> HEAD_QUALIFICATION_SUMMARY.json, HEAD_QUALIFICATION_REPORT_KO.md

Read-only historical paths are never modified. Raw verbose stdout logs are written
under /tmp/vigilode-head-suite-20261208/ with SHA-256 digests recorded in JSON.
"""
from __future__ import annotations

import datetime
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

sys.dont_write_bytecode = True

OUT_DIR = Path(__file__).resolve().parent
ROOT = OUT_DIR.parents[2]
TMP_DIR = Path("/tmp/vigilode-head-suite-20261208")
LOG_DIR = TMP_DIR / "logs"
SPATIAL_LOG_DIR = TMP_DIR / "spatial_58_logs"
BASE_COMMIT = "af020d3eff7fa82bec8a1bbcf1e7403a71171d83"
MIN_FREE_DISK_BYTES = 10 * 1024 * 1024 * 1024  # 10 GiB safety floor

GOVERNANCE = {
    "official_release": "HOLD",
    "original_G0_achieved": False,
    "production_default_changed": False,
    "no_wave07": True,
    "timing_authority": "diagnostic_only",
    "external_wins_substitute_for_G0": False,
}

EXPECTED_RED_RULES = [
    {
        "crate": "rodas5p-integrators",
        "binary": "ppsw1_6b_contracts",
        "test_regex": r"^g3_protected_sources_are_byte_identical$",
        "label": "HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206",
    },
    {
        "crate": "rodas5p-integrators",
        "binary": "ptsw2b_contracts",
        "test_regex": r"^h2_protected_sources_are_byte_identical$",
        "label": "HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206",
    },
    {
        "crate": "rodas5p-integrators",
        "binary": "mol_cartesian_contracts",
        "test_regex": r"^c1_",
        "label": "MOL_R1_OPEN",
        "mol_r1_closed_by_epoch_v2": False,
    },
    {
        "crate": "rodas5p-integrators",
        "binary": "mol_reaction_contracts",
        "test_regex": r"^c7_",
        "label": "MOL_R1_OPEN",
        "mol_r1_closed_by_epoch_v2": False,
    },
    {
        "crate": "rodas5p-integrators",
        "binary": "mol_sphere_contracts",
        "test_regex": r"^c2_",
        "label": "MOL_R1_OPEN",
        "mol_r1_closed_by_epoch_v2": False,
    },
]

RUNNING_RE = re.compile(r"^\s*Running\s+(.+?)\s+\((.+?)\)\s*$")
DOCTEST_RE = re.compile(r"^\s*Doc-tests\s+(\S+)\s*$")
FAILED_LINE_RE = re.compile(r"^test\s+(\S+)\s+\.\.\.\s+FAILED\s*$")
RESULT_RE = re.compile(
    r"^test result:\s+(\w+)\.\s+(\d+)\s+passed;\s+(\d+)\s+failed;\s+(\d+)\s+ignored;"
)


def utc_now() -> str:
    return datetime.datetime.now(datetime.timezone.utc).isoformat()


def read_loadavg() -> str:
    try:
        return Path("/proc/loadavg").read_text(encoding="utf-8").strip()
    except OSError as exc:
        return f"unavailable:{exc}"


def disk_snapshot() -> dict[str, Any]:
    usage = shutil.disk_usage(ROOT)
    return {
        "total_bytes": usage.total,
        "used_bytes": usage.used,
        "free_bytes": usage.free,
        "free_gib": round(usage.free / (1024**3), 3),
    }


def check_disk_floor(stage_label: str) -> dict[str, Any]:
    snap = disk_snapshot()
    if snap["free_bytes"] < MIN_FREE_DISK_BYTES:
        raise RuntimeError(
            f"Disk safety floor breached before/after {stage_label}: "
            f"{snap['free_gib']} GiB free < 10.0 GiB"
        )
    return snap


def unit_env(extra: dict[str, str] | None = None) -> dict[str, str]:
    env = os.environ.copy()
    env.update(
        {
            "CARGO_BUILD_JOBS": "2",
            "RUST_TEST_THREADS": "1",
            "RAYON_NUM_THREADS": "1",
            "OMP_NUM_THREADS": "1",
            "OPENBLAS_NUM_THREADS": "1",
            "MKL_NUM_THREADS": "1",
            "PYTHONDONTWRITEBYTECODE": "1",
        }
    )
    if extra:
        env.update(extra)
    return env


def write_json(path: Path, payload: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(path.suffix + ".tmp")
    tmp.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
    tmp.replace(path)


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def run_capture(
    cmd: list[str],
    extra_env: dict[str, str] | None = None,
    cwd: Path = ROOT,
) -> tuple[int, str, str, float]:
    t0 = time.monotonic()
    proc = subprocess.run(
        cmd,
        cwd=str(cwd),
        env=unit_env(extra_env),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    return proc.returncode, proc.stdout, proc.stderr, round(time.monotonic() - t0, 3)


def parse_test_totals(text: str) -> tuple[int, int, int, int]:
    passed = failed = ignored = groups = 0
    for line in text.splitlines():
        m = RESULT_RE.match(line.strip())
        if m:
            groups += 1
            passed += int(m.group(2))
            failed += int(m.group(3))
            ignored += int(m.group(4))
    return passed, failed, ignored, groups


def binary_stem(header: str, path_part: str) -> str:
    if header.startswith("tests/"):
        return Path(header).stem
    if header.startswith("src/"):
        return "lib_unit"
    if header.startswith("doc-tests:"):
        return header
    base = Path(path_part).name
    return base.rsplit("-", 1)[0] if "-" in base else base


def log_step(msg: str) -> None:
    print(f"[{utc_now()}] {msg}", flush=True)


def run_stage1_primary_gates(head_sha: str, crates_tree_sha: str, rustc_ver: str) -> dict[str, Any]:
    log_step("=== STAGE 1: PRIMARY PRODUCTION & RELEASE GATES (14 CHECKS) ===")
    stage_t0 = time.monotonic()
    disk_before = check_disk_floor("stage1_start")
    load_before = read_loadavg()

    # Touched crate files since BASE_COMMIT
    rc_diff, out_diff, _, _ = run_capture(
        ["git", "diff", "--name-only", f"{BASE_COMMIT}..HEAD", "--", "crates/"]
    )
    touched_crate_files = sorted(
        line.strip() for line in out_diff.splitlines() if line.strip()
    ) if rc_diff == 0 else []
    touched_set = set(touched_crate_files)

    checks: list[dict[str, Any]] = []

    def record_simple(
        label: str,
        cmd: list[str],
        extra_env: dict[str, str] | None = None,
        expect_rc: int = 0,
        validator=None,
    ) -> dict[str, Any]:
        log_step(f"[stage1] {label}: {' '.join(cmd)}")
        rc, out, err, elapsed = run_capture(cmd, extra_env=extra_env)
        combined = out + ("\n" + err if err else "")
        log_path = LOG_DIR / f"stage1_{label}.log"
        log_bytes = combined.encode("utf-8", errors="replace")
        log_path.write_bytes(log_bytes)
        extra_info: dict[str, Any] = {}
        ok = (rc == expect_rc)
        if validator is not None:
            v_ok, extra_info = validator(rc, out, err, combined)
            ok = ok and v_ok
        rec = {
            "label": label,
            "argv": cmd,
            "extra_env": extra_env or {},
            "exit_code": rc,
            "expected_exit_code": expect_rc,
            "elapsed_s": elapsed,
            "passed": bool(ok),
            "log_path": str(log_path),
            "log_bytes": len(log_bytes),
            "log_sha256": sha256_bytes(log_bytes),
            **extra_info,
        }
        checks.append(rec)
        log_step(f"[stage1] {label}: {'PASS' if ok else 'FAIL'} (rc={rc}, {elapsed}s)")
        return rec

    # 1. FMT 5 crates
    record_simple(
        "PRIMARY_FMT_5_CRATES",
        [
            "cargo", "fmt", "--check",
            "-p", "vigilode",
            "-p", "rodas5p-core",
            "-p", "rodas5p-krylov",
            "-p", "rodas5p-integrators",
            "-p", "vigilode-coupled",
        ],
    )

    # 2. Clippy vigilode + rodas5p-core --all-targets -D warnings
    record_simple(
        "PRIMARY_CLIPPY_VIGILODE_CORE_ALL_TARGETS",
        [
            "cargo", "clippy",
            "-p", "vigilode",
            "-p", "rodas5p-core",
            "--all-targets", "--locked", "--no-deps",
            "--", "-D", "warnings",
        ],
    )

    # 3. Clippy rodas5p-krylov + vigilode-coupled --lib -D warnings
    record_simple(
        "PRIMARY_CLIPPY_KRYLOV_COUPLED_LIB",
        [
            "cargo", "clippy",
            "-p", "rodas5p-krylov",
            "-p", "vigilode-coupled",
            "--lib", "--locked", "--no-deps",
            "--", "-D", "warnings",
        ],
    )

    # 4. Clippy rodas5p-integrators --lib --message-format=json (0 in touched files; disclose baseline)
    def validate_integrators_clippy(rc: int, out: str, err: str, combined: str):
        total_msgs = 0
        unique_diags: set[tuple[str, int, str]] = set()
        touched_diags: list[dict[str, Any]] = []
        for line in out.splitlines():
            line_s = line.strip()
            if not line_s.startswith("{"):
                continue
            try:
                obj = json.loads(line_s)
            except json.JSONDecodeError:
                continue
            if obj.get("reason") != "compiler-message":
                continue
            msg = obj.get("message", {})
            level = msg.get("level")
            if level not in ("warning", "error"):
                continue
            code_obj = msg.get("code") or {}
            code_str = code_obj.get("code") or "no_code"
            spans = msg.get("spans") or []
            if not spans:
                continue
            primary = next((s for s in spans if s.get("is_primary")), spans[0])
            fname = primary.get("file_name", "")
            lno = int(primary.get("line_start", 0))
            if not fname.startswith("crates/rodas5p-integrators/"):
                continue
            total_msgs += 1
            unique_diags.add((fname, lno, code_str))
            if fname in touched_set:
                touched_diags.append(
                    {"file": fname, "line": lno, "code": code_str, "message": msg.get("message", "")}
                )
        return (
            len(touched_diags) == 0,
            {
                "integrators_lib_total_diagnostics": total_msgs,
                "integrators_lib_unique_diagnostics": len(unique_diags),
                "new_diagnostics_in_branch_touched_files": len(touched_diags),
                "touched_file_diagnostics": touched_diags,
            },
        )

    record_simple(
        "PRIMARY_CLIPPY_INTEGRATORS_AUDIT",
        [
            "cargo", "clippy",
            "-p", "rodas5p-integrators",
            "--lib", "--locked", "--no-deps",
            "--message-format=json",
        ],
        validator=validate_integrators_clippy,
    )

    # 5. Cargo check vigilode with polynomial-events,structured features
    record_simple(
        "PRIMARY_CHECK_VIGILODE_ALL_FEATURES",
        [
            "cargo", "check", "--locked",
            "-p", "vigilode",
            "--features", "polynomial-events,structured",
            "--lib", "--tests",
        ],
    )

    # 6. Rustdoc -D warnings
    record_simple(
        "PRIMARY_RUSTDOC_D_WARNINGS",
        [
            "cargo", "doc",
            "-p", "vigilode",
            "-p", "vigilode-coupled",
            "--no-deps", "--locked",
        ],
        extra_env={"RUSTDOCFLAGS": "-D warnings"},
    )

    # 7. Doctests
    def validate_doctests(rc: int, out: str, err: str, combined: str):
        p, f, i, g = parse_test_totals(combined)
        return (
            f == 0 and p >= 5,
            {"doctests_passed": p, "doctests_failed": f, "doctests_ignored": i, "groups": g},
        )

    record_simple(
        "PRIMARY_DOCTESTS",
        [
            "cargo", "test",
            "-p", "vigilode",
            "-p", "vigilode-coupled",
            "--doc", "--locked",
            "--", "--test-threads=1",
        ],
        validator=validate_doctests,
    )

    # 8. Examples build + run (robertson, dense_output, dae_mass, banded_fd + production_from_json)
    log_step("[stage1] PRIMARY_EXAMPLES_PRODUCTION_YML: building & running production.yml examples")
    ex_t0 = time.monotonic()
    ex_steps: list[dict[str, Any]] = []
    ex_all_ok = True

    def run_ex_sub(name: str, cmd: list[str]) -> tuple[bool, str]:
        nonlocal ex_all_ok
        rc, out, err, el = run_capture(cmd)
        ok = (rc == 0)
        if not ok:
            ex_all_ok = False
        ex_steps.append(
            {
                "substep": name,
                "argv": cmd,
                "exit_code": rc,
                "elapsed_s": el,
                "passed": ok,
                "stdout_bytes": len(out.encode("utf-8")),
                "stderr_bytes": len(err.encode("utf-8")),
            }
        )
        log_step(f"  [examples] {name}: {'PASS' if ok else 'FAIL'} (rc={rc}, {el}s)")
        return ok, out

    run_ex_sub("build_all_examples", ["cargo", "build", "-p", "vigilode", "--examples", "--locked"])
    for ex_name in ["robertson", "dense_output", "dae_mass", "banded_fd"]:
        run_ex_sub(f"run_{ex_name}", ["cargo", "run", "-p", "vigilode", "--example", ex_name, "--locked"])

    with tempfile.TemporaryDirectory(prefix="vigilode-head-json-") as tmpdir:
        tmp_path = Path(tmpdir)
        for mode in ["rhs-only", "selective-jvp"]:
            ok_tpl, out_tpl = run_ex_sub(
                f"template_{mode}",
                [
                    "cargo", "run", "-p", "vigilode",
                    "--example", "production_from_json", "--locked",
                    "--", "--template", mode,
                ],
            )
            tpl_file = tmp_path / f"{mode}.json"
            if ok_tpl:
                try:
                    json.loads(out_tpl)
                    tpl_file.write_text(out_tpl, encoding="utf-8")
                except json.JSONDecodeError as exc:
                    ex_all_ok = False
                    ex_steps[-1]["passed"] = False
                    ex_steps[-1]["json_error"] = str(exc)
            for rate in ["1", "1000"]:
                if tpl_file.is_file():
                    run_ex_sub(
                        f"run_production_from_json_{mode}_rate_{rate}",
                        [
                            "cargo", "run", "-p", "vigilode",
                            "--example", "production_from_json", "--locked",
                            "--", str(tpl_file), rate,
                        ],
                    )
                else:
                    ex_all_ok = False

    ex_elapsed = round(time.monotonic() - ex_t0, 3)
    checks.append(
        {
            "label": "PRIMARY_EXAMPLES_PRODUCTION_YML",
            "substep_count": len(ex_steps),
            "elapsed_s": ex_elapsed,
            "passed": ex_all_ok,
            "substeps": ex_steps,
        }
    )
    log_step(f"[stage1] PRIMARY_EXAMPLES_PRODUCTION_YML: {'PASS' if ex_all_ok else 'FAIL'} ({ex_elapsed}s)")

    # 9. vigilode-bench 58 tests
    def validate_bench_58(rc: int, out: str, err: str, combined: str):
        p, f, i, g = parse_test_totals(combined)
        return (
            f == 0 and p == 58,
            {"tests_passed": p, "tests_failed": f, "tests_ignored": i, "groups": g},
        )

    record_simple(
        "PRIMARY_VIGILODE_BENCH_58",
        [
            "cargo", "test",
            "--manifest-path", "crates/vigilode-bench/Cargo.toml",
            "--locked", "--", "--test-threads=1",
        ],
        validator=validate_bench_58,
    )

    # 10. Ignored test reachability
    record_simple(
        "PRIMARY_IGNORED_REACHABILITY",
        [sys.executable, "-B", "tools/check_ignored_tests_in_ci.py"],
    )

    # 11. Negative control 1: kill gate (expected non-zero 101 + signature)
    def validate_negctrl_kill(rc: int, out: str, err: str, combined: str):
        sig = "KILL GATE: 2.143x the Off accepted-step count > 1.3x"
        found = sig in combined
        return (
            rc != 0 and found,
            {"expected_signature": sig, "signature_found": found},
        )

    record_simple(
        "PRIMARY_NEGCTRL_KILL_GATE",
        [
            "cargo", "test", "--profile", "measurement", "--locked",
            "-p", "rodas5p-integrators",
            "--test", "dense_wfiltered_contracts",
            "--", "--ignored", "--exact",
            "prothero_robinson_wfiltered_enforce_kill_gate",
            "--test-threads=1",
        ],
        expect_rc=101,
        validator=validate_negctrl_kill,
    )

    # 12. Negative control 2: merged hook (expected non-zero 101 + signature)
    def validate_negctrl_hook(rc: int, out: str, err: str, combined: str):
        sig = "the merged hook accepted a stage solution with residual"
        found = sig in combined
        return (
            rc != 0 and found,
            {"expected_signature": sig, "signature_found": found},
        )

    record_simple(
        "PRIMARY_NEGCTRL_MERGED_HOOK",
        [
            "cargo", "test", "--profile", "measurement", "--locked",
            "-p", "rodas5p-integrators",
            "--test", "stage_clients_krylov_contracts",
            "--", "--ignored", "--exact",
            "merged_hook_solution_meets_the_protected_threshold",
            "--test-threads=1",
        ],
        expect_rc=101,
        validator=validate_negctrl_hook,
    )

    # 13. Immutable pins 60/60
    def validate_pins(rc: int, out: str, err: str, combined: str):
        try:
            obj = json.loads(out)
        except json.JSONDecodeError as exc:
            return False, {"json_error": str(exc)}
        checked = obj.get("total_checked_unique_files", obj.get("checked_unique_count"))
        ok = checked == 60 and obj.get("all_match") is True and obj.get("mismatch_count", 0) == 0
        return ok, {
            "total_checked_unique_files": checked,
            "all_match": obj.get("all_match"),
            "mismatch_count": obj.get("mismatch_count"),
        }

    record_simple(
        "PRIMARY_IMMUTABLE_PINS_60",
        [
            sys.executable, "-B",
            "research/vigilode_release/20261206_owner_decisions/scripts/verify_immutable_pins.py",
        ],
        validator=validate_pins,
    )

    # 14. epoch_v2_source_baseline_contracts 3/3
    def validate_epoch_v2(rc: int, out: str, err: str, combined: str):
        p, f, i, g = parse_test_totals(combined)
        return (
            f == 0 and p == 3,
            {"tests_passed": p, "tests_failed": f, "tests_ignored": i, "groups": g},
        )

    record_simple(
        "PRIMARY_EPOCH_V2_SOURCE_BASELINE_3",
        [
            "cargo", "test", "--locked",
            "-p", "rodas5p-integrators", "--release",
            "--test", "epoch_v2_source_baseline_contracts",
            "--", "--test-threads=1",
        ],
        validator=validate_epoch_v2,
    )

    passed_count = sum(1 for c in checks if c["passed"])
    all_passed = (passed_count == len(checks) and len(checks) == 14)
    disk_after = check_disk_floor("stage1_end")

    receipt = {
        "schema": "vigilode.head-qualification.primary-gates.v1",
        "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
        "timestamp_utc": utc_now(),
        "head_commit": head_sha,
        "crates_tree_sha": crates_tree_sha,
        "rustc_version": rustc_ver,
        "governance": GOVERNANCE,
        "loadavg_before": load_before,
        "loadavg_after": read_loadavg(),
        "disk_before": disk_before,
        "disk_after": disk_after,
        "total_wall_seconds": round(time.monotonic() - stage_t0, 3),
        "total_checks": len(checks),
        "passed_count": passed_count,
        "failed_count": len(checks) - passed_count,
        "all_passed": all_passed,
        "status": "PASS" if all_passed else "FAIL",
        "touched_crate_files_since_base": touched_crate_files,
        "checks": checks,
    }
    write_json(OUT_DIR / "PRIMARY_GATES_HEAD_RECEIPT.json", receipt)
    log_step(
        f"=== STAGE 1 COMPLETE: {receipt['status']} ({passed_count}/{len(checks)}, "
        f"{receipt['total_wall_seconds']}s, free={disk_after['free_gib']} GiB) ==="
    )
    return receipt


def classify_failures(all_failed: list[dict[str, Any]]) -> tuple[list[dict], list[dict], list[dict]]:
    matched_expected: list[dict[str, Any]] = []
    unexpected: list[dict[str, Any]] = []
    rule_hits = [0] * len(EXPECTED_RED_RULES)
    for item in all_failed:
        hit_idx = None
        for idx, rule in enumerate(EXPECTED_RED_RULES):
            if (
                item["crate"] == rule["crate"]
                and item["binary"] == rule["binary"]
                and re.search(rule["test_regex"], item["test"])
            ):
                hit_idx = idx
                break
        if hit_idx is not None:
            rule_hits[hit_idx] += 1
            rule = EXPECTED_RED_RULES[hit_idx]
            entry = {**item, "label": rule["label"]}
            if "mol_r1_closed_by_epoch_v2" in rule:
                entry["mol_r1_closed_by_epoch_v2"] = rule["mol_r1_closed_by_epoch_v2"]
            matched_expected.append(entry)
        else:
            unexpected.append(item)
    missing_expected = [
        EXPECTED_RED_RULES[i] for i, cnt in enumerate(rule_hits) if cnt == 0
    ]
    return matched_expected, unexpected, missing_expected


def discover_vigilode_feature_tests() -> list[str]:
    tests_dir = ROOT / "crates/vigilode/tests"
    stems: list[str] = []
    for path in sorted(tests_dir.glob("*.rs")):
        text = path.read_text(encoding="utf-8", errors="replace")
        if "feature" in text and "cfg(" in text:
            stems.append(path.stem)
    return stems


def run_suite_entry(
    entry_id: str,
    crate_label: str,
    cmd: list[str],
    extra_meta: dict[str, Any] | None = None,
) -> dict[str, Any]:
    log_step(f"[stage2] Starting {entry_id}: {' '.join(cmd)}")
    t0 = time.monotonic()
    log_path = LOG_DIR / f"stage2_{entry_id}.log"
    h = hashlib.sha256()
    total_bytes = 0

    current_bin = "unknown"
    failed_tests: list[dict[str, Any]] = []
    passed_groups = 0
    failed_groups = 0
    total_passed = 0
    total_failed = 0
    total_ignored = 0
    compile_errors: list[str] = []

    with log_path.open("wb") as fout:
        proc = subprocess.Popen(
            cmd,
            cwd=str(ROOT),
            env=unit_env(),
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
        )
        assert proc.stdout is not None
        for raw_line in proc.stdout:
            fout.write(raw_line)
            h.update(raw_line)
            total_bytes += len(raw_line)
            line = raw_line.decode("utf-8", errors="replace").rstrip("\r\n")

            m_run = RUNNING_RE.match(line)
            if m_run:
                current_bin = binary_stem(m_run.group(1), m_run.group(2))
                continue
            m_doc = DOCTEST_RE.match(line)
            if m_doc:
                current_bin = f"doc-tests:{m_doc.group(1)}"
                continue
            m_fail = FAILED_LINE_RE.match(line)
            if m_fail:
                failed_tests.append(
                    {"crate": crate_label, "binary": current_bin, "test": m_fail.group(1)}
                )
                log_step(f"  [{entry_id}] FAILED: {current_bin}::{m_fail.group(1)}")
                continue
            m_res = RESULT_RE.match(line)
            if m_res:
                status_word = m_res.group(1)
                p_cnt = int(m_res.group(2))
                f_cnt = int(m_res.group(3))
                i_cnt = int(m_res.group(4))
                total_passed += p_cnt
                total_failed += f_cnt
                total_ignored += i_cnt
                if status_word == "ok" and f_cnt == 0:
                    passed_groups += 1
                else:
                    failed_groups += 1
                if f_cnt > 0 or (passed_groups + failed_groups) % 25 == 0:
                    log_step(
                        f"  [{entry_id}] progress: {passed_groups + failed_groups} groups "
                        f"(last={current_bin}: {p_cnt} ok / {f_cnt} fail / {i_cnt} ign)"
                    )
                continue
            if line.startswith("error: could not compile") or line.startswith("error[E"):
                compile_errors.append(line)
                log_step(f"  [{entry_id}] COMPILE_ERROR: {line}")

        rc = proc.wait()

    elapsed = round(time.monotonic() - t0, 2)
    res = {
        "entry_id": entry_id,
        "crate": crate_label,
        "command": " ".join(cmd),
        "exit_code": rc,
        "elapsed_s": elapsed,
        "passed_groups": passed_groups,
        "failed_groups": failed_groups,
        "total_passed": total_passed,
        "total_failed": total_failed,
        "total_ignored": total_ignored,
        "failed_tests": failed_tests,
        "compile_errors": compile_errors,
        "raw_log_path": str(log_path),
        "raw_log_bytes": total_bytes,
        "raw_log_sha256": h.hexdigest(),
        "disk_after": check_disk_floor(f"stage2_{entry_id}"),
    }
    if extra_meta:
        res.update(extra_meta)
    log_step(
        f"[stage2] Finished {entry_id}: rc={rc} passed={total_passed} failed={total_failed} "
        f"ignored={total_ignored} groups={passed_groups}+{failed_groups} elapsed={elapsed}s "
        f"free={res['disk_after']['free_gib']} GiB"
    )
    return res


def run_stage2_full_labeled_suite(head_sha: str, crates_tree_sha: str, rustc_ver: str) -> dict[str, Any]:
    log_step("=== STAGE 2: FULL 5-CRATE + FEATURE-GATED UNIT-DISCIPLINE LABELED SUITE ===")
    stage_t0 = time.monotonic()
    disk_before = check_disk_floor("stage2_start")
    load_before = read_loadavg()

    feature_stems = discover_vigilode_feature_tests()
    if len(feature_stems) < 35:
        raise RuntimeError(
            f"Expected >= 35 feature-gated vigilode test files, found {len(feature_stems)}"
        )

    feature_cmd = [
        "cargo", "test", "--locked",
        "-p", "vigilode",
        "--features", "polynomial-events,structured",
        "--release", "--no-fail-fast",
        "--lib",
    ]
    for stem in feature_stems:
        feature_cmd.extend(["--test", stem])

    plan_entries = [
        (
            "rodas5p-core",
            "rodas5p-core",
            ["cargo", "test", "--locked", "-p", "rodas5p-core", "--release", "--no-fail-fast"],
            None,
        ),
        (
            "rodas5p-krylov",
            "rodas5p-krylov",
            ["cargo", "test", "--locked", "-p", "rodas5p-krylov", "--release", "--no-fail-fast"],
            None,
        ),
        (
            "vigilode-coupled",
            "vigilode-coupled",
            ["cargo", "test", "--locked", "-p", "vigilode-coupled", "--release", "--no-fail-fast"],
            None,
        ),
        (
            "vigilode",
            "vigilode",
            ["cargo", "test", "--locked", "-p", "vigilode", "--release", "--no-fail-fast"],
            None,
        ),
        (
            "vigilode_features_polynomial_events_structured",
            "vigilode",
            feature_cmd,
            {"features": ["polynomial-events", "structured"], "feature_test_stems": feature_stems},
        ),
        (
            "rodas5p-integrators",
            "rodas5p-integrators",
            ["cargo", "test", "--locked", "-p", "rodas5p-integrators", "--release", "--no-fail-fast"],
            None,
        ),
    ]

    results: list[dict[str, Any]] = []
    all_failed: list[dict[str, Any]] = []
    any_compile_err = False
    receipt_path = OUT_DIR / "FULL_LABELED_SUITE_HEAD_RECEIPT.json"

    for entry_id, crate_label, cmd, extra_meta in plan_entries:
        res = run_suite_entry(entry_id, crate_label, cmd, extra_meta=extra_meta)
        results.append(res)
        all_failed.extend(res["failed_tests"])
        if res["compile_errors"]:
            any_compile_err = True
        if entry_id != "rodas5p-integrators" and res["exit_code"] != 0:
            any_compile_err = any_compile_err or (len(res["failed_tests"]) == 0)
        if entry_id == "vigilode_features_polynomial_events_structured" and res["total_passed"] <= 0:
            any_compile_err = True

        # Checkpoint after every entry
        expected_reds, unexpected_reds, missing_expected = classify_failures(all_failed)
        checkpoint = {
            "schema": "vigilode.head-qualification.labeled-suite.v1",
            "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
            "timestamp_utc": utc_now(),
            "head_commit": head_sha,
            "crates_tree_sha": crates_tree_sha,
            "rustc_version": rustc_ver,
            "unit_discipline": {
                "CARGO_BUILD_JOBS": "2",
                "RUST_TEST_THREADS": "1",
                "RAYON_NUM_THREADS": "1",
                "OMP_NUM_THREADS": "1",
                "OPENBLAS_NUM_THREADS": "1",
                "MKL_NUM_THREADS": "1",
                "flags": "--locked --release --no-fail-fast",
            },
            "loadavg_before": load_before,
            "loadavg_after": read_loadavg(),
            "disk_before": disk_before,
            "disk_after": res["disk_after"],
            "governance": GOVERNANCE,
            "completed_entries": len(results),
            "planned_entries": len(plan_entries),
            "total_wall_seconds": round(time.monotonic() - stage_t0, 2),
            "crates": results,
            "expected_reds_official_labels": expected_reds,
            "unexpected_reds": unexpected_reds,
            "missing_expected_reds": missing_expected,
            "exact_expected_red_match": False,
            "status": "IN_PROGRESS",
        }
        write_json(receipt_path, checkpoint)

    expected_reds, unexpected_reds, missing_expected = classify_failures(all_failed)
    exact_match = (
        not any_compile_err
        and len(results) == len(plan_entries)
        and len(unexpected_reds) == 0
        and len(missing_expected) == 0
        and len(expected_reds) == 5
    )

    total_passed_all = sum(r["total_passed"] for r in results)
    total_failed_all = sum(r["total_failed"] for r in results)
    total_ignored_all = sum(r["total_ignored"] for r in results)
    total_groups_all = sum(r["passed_groups"] + r["failed_groups"] for r in results)

    final_receipt = {
        "schema": "vigilode.head-qualification.labeled-suite.v1",
        "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
        "timestamp_utc": utc_now(),
        "head_commit": head_sha,
        "crates_tree_sha": crates_tree_sha,
        "rustc_version": rustc_ver,
        "unit_discipline": {
            "CARGO_BUILD_JOBS": "2",
            "RUST_TEST_THREADS": "1",
            "RAYON_NUM_THREADS": "1",
            "OMP_NUM_THREADS": "1",
            "OPENBLAS_NUM_THREADS": "1",
            "MKL_NUM_THREADS": "1",
            "flags": "--locked --release --no-fail-fast",
        },
        "loadavg_before": load_before,
        "loadavg_after": read_loadavg(),
        "disk_before": disk_before,
        "disk_after": check_disk_floor("stage2_end"),
        "governance": GOVERNANCE,
        "completed_entries": len(results),
        "planned_entries": len(plan_entries),
        "total_wall_seconds": round(time.monotonic() - stage_t0, 2),
        "totals": {
            "total_groups": total_groups_all,
            "total_passed": total_passed_all,
            "total_failed": total_failed_all,
            "total_ignored": total_ignored_all,
            "expected_reds_count": len(expected_reds),
            "unexpected_reds_count": len(unexpected_reds),
            "missing_expected_reds_count": len(missing_expected),
            "any_compile_error": any_compile_err,
        },
        "crates": results,
        "expected_reds_official_labels": expected_reds,
        "unexpected_reds": unexpected_reds,
        "missing_expected_reds": missing_expected,
        "exact_expected_red_match": exact_match,
        "status": "PASS" if exact_match else "FAIL",
    }
    write_json(receipt_path, final_receipt)
    log_step(
        f"=== STAGE 2 COMPLETE: {final_receipt['status']} "
        f"(passed={total_passed_all}, failed={total_failed_all}, ignored={total_ignored_all}, "
        f"expected_reds={len(expected_reds)}/5, unexpected={len(unexpected_reds)}, "
        f"wall={final_receipt['total_wall_seconds']}s) ==="
    )
    return final_receipt


def run_stage3_spatial_58() -> dict[str, Any]:
    log_step("=== STAGE 3: OD-3 PROFILED SHARDED spatial_adjoint_contracts (58 SELECTORS) ===")
    check_disk_floor("stage3_start")
    build_cmd = [
        "cargo", "test", "--locked",
        "-p", "vigilode",
        "--profile", "measurement",
        "--test", "spatial_adjoint_contracts",
        "--no-run",
        "--message-format=json",
    ]
    log_step(f"[stage3] Building measurement binary: {' '.join(build_cmd)}")
    rc, out, err, build_s = run_capture(build_cmd)
    if rc != 0:
        raise RuntimeError(f"Stage 3 build failed (rc={rc}): {err[-1000:]}")

    executable = None
    for line in out.splitlines():
        line_s = line.strip()
        if not line_s.startswith("{"):
            continue
        try:
            obj = json.loads(line_s)
        except json.JSONDecodeError:
            continue
        if (
            obj.get("reason") == "compiler-artifact"
            and obj.get("target", {}).get("name") == "spatial_adjoint_contracts"
            and obj.get("executable")
        ):
            executable = obj["executable"]
    if not executable:
        raise RuntimeError("Stage 3 could not locate compiled spatial_adjoint_contracts executable")

    log_step(f"[stage3] Built {executable} in {build_s}s; launching 58-selector sharded runner")
    SPATIAL_LOG_DIR.mkdir(parents=True, exist_ok=True)
    spatial_out = OUT_DIR / "SPATIAL_58_HEAD_RECEIPT.json"
    sharded_cmd = [
        sys.executable, "-B",
        "research/vigilode_release/20261206_owner_decisions/coverage_sharded/run_spatial_58_sharded.py",
        "--binary", executable,
        "--manifest", "research/vigilode_release/20261206_owner_decisions/coverage_sharded/SPATIAL_58_MANIFEST.json",
        "--out", str(spatial_out),
        "--log-dir", str(SPATIAL_LOG_DIR),
    ]
    proc = subprocess.Popen(
        sharded_cmd,
        cwd=str(ROOT),
        env=unit_env(),
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
    )
    assert proc.stdout is not None
    for raw_line in proc.stdout:
        line = raw_line.decode("utf-8", errors="replace").rstrip("\r\n")
        print(f"  [spatial58] {line}", flush=True)
    sharded_rc = proc.wait()
    check_disk_floor("stage3_end")

    if not spatial_out.is_file():
        raise RuntimeError(f"Stage 3 output receipt missing: {spatial_out}")
    receipt = json.loads(spatial_out.read_text(encoding="utf-8"))
    ok = (
        sharded_rc == 0
        and receipt.get("status") == "PASS_58_OF_58_MEASUREMENT_SHARDED"
        and receipt.get("all_58_passed") is True
        and receipt.get("bijection_check", {}).get("bijection_ok") is True
    )
    log_step(
        f"=== STAGE 3 COMPLETE: {'PASS' if ok else 'FAIL'} "
        f"(status={receipt.get('status')}, passed={receipt.get('counts', {}).get('passed')}/58, "
        f"bijection={receipt.get('bijection_check', {}).get('bijection_ok')}, "
        f"wall={receipt.get('total_suite_wall_seconds')}s) ==="
    )
    if not ok:
        raise RuntimeError(f"Stage 3 failed: rc={sharded_rc}, status={receipt.get('status')}")
    return receipt


def check_worktree_hygiene() -> dict[str, Any]:
    log_step("=== STAGE 4: WORKTREE HYGIENE CHECK & CONSOLIDATED SUMMARY ===")
    # Check for transient Fortran fort.* files
    fort_files = sorted(str(p.relative_to(ROOT)) for p in ROOT.glob("fort.*") if p.is_file())
    for rel in fort_files:
        (ROOT / rel).unlink()

    rc, out, err, _ = run_capture(["git", "status", "--porcelain", "--untracked-files=normal"])
    if rc != 0:
        raise RuntimeError(f"git status failed: {err}")

    allowed_prefix = "research/referee_exec_fix_20261208/"
    dirty_outside: list[str] = []
    tracked_modified_outside: list[str] = []
    for line in out.splitlines():
        if not line.strip():
            continue
        status_code = line[:2]
        path_str = line[3:].strip()
        if " -> " in path_str:
            path_str = path_str.split(" -> ", 1)[1]
        if not path_str.startswith(allowed_prefix):
            dirty_outside.append(line)
            if status_code != "??":
                tracked_modified_outside.append(line)

    return {
        "transient_fort_files_removed": fort_files,
        "dirty_outside_unit_dir": dirty_outside,
        "tracked_modified_outside_unit_dir": tracked_modified_outside,
        "worktree_tracked_files_clean": len(dirty_outside) == 0,
    }


def write_report_ko(summary: dict[str, Any]) -> None:
    s1 = summary["stage1_primary_gates"]
    s2 = summary["stage2_full_labeled_suite"]
    s3 = summary["stage3_spatial_58_sharded"]
    s4 = summary["stage4_worktree_hygiene"]

    lines = [
        "# VigilODE HEAD 전체 스위트 및 Primary Release Gate 재검증 보고서 (2026-12-08)",
        "",
        f"- 검증 대상 커밋: `{summary['head_commit']}` (`crates/` 트리 `{summary['crates_tree_sha']}`)",
        f"- 툴체인: `{summary['rustc_version']}`",
        "- 단위 규율: `CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=1 RAYON_NUM_THREADS=1 OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1`, `--locked --release --no-fail-fast`",
        "- 거버넌스: `official_release=HOLD`, `original_G0_achieved=false`, `production_default_changed=false`, `no_wave07=true`, `timing_authority=diagnostic_only`, `external_wins_substitute_for_G0=false`",
        "",
        "## 1. 감사 블로커(B-P1 / B-P2) 처리 결과",
        "",
        "| 감사 항목 | 상태 | 근거 |",
        "| --- | --- | --- |",
        f"| **B-P1** (HEAD 전체 라벨 테스트 스위트) | **CLOSED (`PASS`)** | 5개 production crate + feature-gated (`polynomial-events,structured`) 6개 엔트리 실행 완료: `{s2['total_passed']}` passed, `{s2['total_failed']}` failed(공식 expected-red 5/5 정확 일치), `{s2['total_ignored']}` ignored, unexpected fail `0`, compile error `0` |",
        f"| **B-P2** (엔지니어링·Primary Release Gate·OD-3 커버리지) | **엔지니어링 게이트 HEAD 재검증 `PASS` (릴리스 `HOLD` 유지)** | Primary Gate `{s1['passed_count']}/{s1['total_checks']}` PASS, `vigilode-bench` 58/58 PASS, negative control 2/2 시그니처 일치, 불변 핀 60/60, Epoch v2 계약 3/3, `OD-3` sharded `spatial_adjoint_contracts` `{s3['passed']}/58` PASS(`bijection_ok=true`), 작업트리 오염 `0`건 (`B7` 위생 통과) |",
        "",
        "### B-P2 하에서 `official_release=HOLD`가 유지되는 이유 (비-주장 공개)",
        "1. `original_G0_achieved = false`: 원래 G0 과학적 목표는 미달 상태 그대로이며, 테스트·게이트 통과가 G0를 대체하지 않는다.",
        "2. `MOL_R1_OPEN`: 고정된 R1 MOL 2차 수렴 실패 3건(`mol_cartesian c1`, `mol_reaction c7`, `mol_sphere c2`)은 규칙상 보존되며, opt-in `r=2` SBP/FV4는 기본 경로가 아니다.",
        "3. `g3` / `h2`: `HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206`로만 보고하며 `PASS`로 전환하지 않는다.",
        "4. 미실행·비적용 항목: `-C instrument-coverage` + `debuginfo=2`(~110 GiB 디스크 요구) 계측 커버리지와 바쁜 호스트에서의 `c5_measured_crossover_paired_interleaved` 타이밍 캠페인(핀 보호 드라이버 60/60 바이트 동일), PR 전용 `cargo-semver-checks`는 실행하지 않았으며 통과로 주장하지 않는다.",
        "5. 타이밍/출판 블로커(`B-U1`, `B-P3`): 유휴 호스트 재측정 대기 상태 그대로이다.",
        "",
        "## 2. Stage 1 — Primary Production & Release Gates (`14/14`)",
        "",
        "| 검사 | 결과 | Exit | 소요(s) |",
        "| --- | --- | ---: | ---: |",
    ]
    for c in s1["checks_summary"]:
        lines.append(
            f"| `{c['label']}` | {'PASS' if c['passed'] else 'FAIL'} | {c.get('exit_code', '-')} | {c['elapsed_s']:.2f} |"
        )
    lines.extend(
        [
            "",
            f"- `rodas5p-integrators --lib` clippy 감사: 브랜치 수정 파일 신규 진단 `{s1['integrators_new_diagnostics_in_touched_files']}`건, 기존 부채 `{s1['integrators_lib_total_diagnostics']}`건(고유 `{s1['integrators_lib_unique_diagnostics']}`건, M-P2 공개 유지).",
            "",
            "## 3. Stage 2 — 전체 5-Crate + Feature-Gated 단위 규율 라벨 스위트",
            "",
            "| 엔트리 | Exit | Groups | Passed | Failed | Ignored | 소요(s) |",
            "| --- | ---: | ---: | ---: | ---: | ---: | ---: |",
        ]
    )
    for r in s2["crate_summaries"]:
        lines.append(
            f"| `{r['entry_id']}` | {r['exit_code']} | {r['passed_groups']}+{r['failed_groups']} | "
            f"{r['total_passed']} | {r['total_failed']} | {r['total_ignored']} | {r['elapsed_s']:.2f} |"
        )
    lines.extend(
        [
            "",
            f"- 합계: `{s2['total_passed']}` passed, `{s2['total_failed']}` failed, `{s2['total_ignored']}` ignored, 총 `{s2['total_wall_seconds']:.2f}s`.",
            "- 공식 expected-red 5/5 정확 일치:",
            "  - `rodas5p-integrators::ppsw1_6b_contracts::g3_protected_sources_are_byte_identical` (`HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206`)",
            "  - `rodas5p-integrators::ptsw2b_contracts::h2_protected_sources_are_byte_identical` (`HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206`)",
            "  - `rodas5p-integrators::mol_cartesian_contracts::c1_*` (`MOL_R1_OPEN`, `mol_r1_closed_by_epoch_v2=false`)",
            "  - `rodas5p-integrators::mol_reaction_contracts::c7_*` (`MOL_R1_OPEN`, `mol_r1_closed_by_epoch_v2=false`)",
            "  - `rodas5p-integrators::mol_sphere_contracts::c2_*` (`MOL_R1_OPEN`, `mol_r1_closed_by_epoch_v2=false`)",
            "",
            "## 4. Stage 3 — OD-3 Sharded `spatial_adjoint_contracts` (`--profile measurement`)",
            "",
            f"- 상태: `{s3['status']}` (`{s3['passed']}/58` PASS, `bijection_ok={s3['bijection_ok']}`, 소요 `{s3['total_suite_wall_seconds']:.2f}s`).",
            "",
            "## 5. Stage 4 — 작업트리 위생 (`B7`)",
            "",
            f"- `worktree_tracked_files_clean`: `{s4['worktree_tracked_files_clean']}` (단위 디렉터리 외부 추적 파일 변형 `0`건).",
            "",
        ]
    )
    (OUT_DIR / "HEAD_QUALIFICATION_REPORT_KO.md").write_text("\n".join(lines), encoding="utf-8")


def main() -> int:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    LOG_DIR.mkdir(parents=True, exist_ok=True)
    overall_t0 = time.monotonic()

    head_sha = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=str(ROOT), text=True).strip()
    crates_tree_sha = subprocess.check_output(
        ["git", "rev-parse", "HEAD:crates"], cwd=str(ROOT), text=True
    ).strip()
    rustc_ver = subprocess.check_output(["rustc", "--version"], cwd=str(ROOT), text=True).strip()

    log_step(
        f"Launching HEAD Full Suite & Primary Gates Orchestrator "
        f"(HEAD={head_sha[:12]}, crates_tree={crates_tree_sha[:12]}, {rustc_ver})"
    )

    stage1 = run_stage1_primary_gates(head_sha, crates_tree_sha, rustc_ver)
    if not stage1["all_passed"]:
        log_step("ABORTING after Stage 1 failure.")
        return 1

    # Reclaim target/debug (~28 GiB from building all debug examples in Stage 1)
    # before Stage 2 builds all release test binaries.
    debug_target = ROOT / "target/debug"
    if debug_target.is_dir():
        log_step("Reclaiming target/debug after Stage 1 PASS to preserve NVMe headroom for Stage 2...")
        shutil.rmtree(debug_target, ignore_errors=True)
        log_step(f"Post-reclaim free disk: {disk_snapshot()['free_gib']} GiB")

    stage2 = run_stage2_full_labeled_suite(head_sha, crates_tree_sha, rustc_ver)
    if stage2["status"] != "PASS":
        log_step("ABORTING after Stage 2 failure (unexpected red or compile error).")
        return 1

    stage3 = run_stage3_spatial_58()
    stage4 = check_worktree_hygiene()
    if not stage4["worktree_tracked_files_clean"]:
        log_step(f"ABORTING: worktree hygiene failed: {stage4['dirty_outside_unit_dir']}")
        return 1

    clippy_int = next(
        c for c in stage1["checks"] if c["label"] == "PRIMARY_CLIPPY_INTEGRATORS_AUDIT"
    )
    summary = {
        "schema": "vigilode.head-qualification.summary.v1",
        "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
        "timestamp_utc": utc_now(),
        "head_commit": head_sha,
        "crates_tree_sha": crates_tree_sha,
        "rustc_version": rustc_ver,
        "governance": GOVERNANCE,
        "total_wall_seconds": round(time.monotonic() - overall_t0, 2),
        "b_p1_closed": True,
        "primary_gates_head_reverified": True,
        "od3_spatial_58_head_reverified": True,
        "worktree_tracked_files_clean": stage4["worktree_tracked_files_clean"],
        "official_release_qualified": False,
        "release_hold_reasons": [
            "original_G0_achieved is false",
            "MOL_R1_OPEN (3 frozen R1 2nd-order convergence failures preserved by rule)",
            "instrumented -C instrument-coverage debuginfo=2 (~110 GiB disk) and idle-host c5_measured_crossover_paired_interleaved timing campaign not re-run",
            "B-U1 / B-P3 idle-host timing authority still Hold / OPEN_AWAITING_QUIET_HOST",
        ],
        "stage1_primary_gates": {
            "status": stage1["status"],
            "passed_count": stage1["passed_count"],
            "total_checks": stage1["total_checks"],
            "total_wall_seconds": stage1["total_wall_seconds"],
            "integrators_lib_total_diagnostics": clippy_int["integrators_lib_total_diagnostics"],
            "integrators_lib_unique_diagnostics": clippy_int["integrators_lib_unique_diagnostics"],
            "integrators_new_diagnostics_in_touched_files": clippy_int[
                "new_diagnostics_in_branch_touched_files"
            ],
            "checks_summary": [
                {
                    "label": c["label"],
                    "passed": c["passed"],
                    "exit_code": c.get("exit_code"),
                    "elapsed_s": c["elapsed_s"],
                }
                for c in stage1["checks"]
            ],
        },
        "stage2_full_labeled_suite": {
            "status": stage2["status"],
            "exact_expected_red_match": stage2["exact_expected_red_match"],
            "total_wall_seconds": stage2["total_wall_seconds"],
            **stage2["totals"],
            "crate_summaries": [
                {
                    "entry_id": r["entry_id"],
                    "crate": r["crate"],
                    "exit_code": r["exit_code"],
                    "passed_groups": r["passed_groups"],
                    "failed_groups": r["failed_groups"],
                    "total_passed": r["total_passed"],
                    "total_failed": r["total_failed"],
                    "total_ignored": r["total_ignored"],
                    "elapsed_s": r["elapsed_s"],
                }
                for r in stage2["crates"]
            ],
        },
        "stage3_spatial_58_sharded": {
            "status": stage3["status"],
            "all_58_passed": stage3["all_58_passed"],
            "bijection_ok": stage3["bijection_check"]["bijection_ok"],
            "passed": stage3["counts"]["passed"],
            "failed": stage3["counts"]["failed"],
            "timed_out": stage3["counts"]["timed_out"],
            "total_suite_wall_seconds": stage3["total_suite_wall_seconds"],
        },
        "stage4_worktree_hygiene": stage4,
        "status": "PASS",
    }
    write_json(OUT_DIR / "HEAD_QUALIFICATION_SUMMARY.json", summary)
    write_report_ko(summary)

    log_step(
        f"ALL 4 STAGES PASSED in {summary['total_wall_seconds']}s! "
        f"Receipts written to {OUT_DIR}"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
