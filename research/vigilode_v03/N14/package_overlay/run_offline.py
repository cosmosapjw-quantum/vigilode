#!/usr/bin/env python3
"""One bounded source-bound offline package verification episode, not a benchmark."""
import argparse
import datetime
import hashlib
import json
import os
import pathlib
import platform
import re
import signal
import subprocess
import sys
import time

def need(ok, message):
    if not ok:
        raise ValueError(message)

def sha(path):
    with pathlib.Path(path).open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()

def put(path, value):
    path.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n")

def files(root):
    return {p.relative_to(root).as_posix(): sha(p)
            for p in sorted(root.rglob("*")) if p.is_file()}

def main():
    p = argparse.ArgumentParser()
    p.add_argument("envelope", type=pathlib.Path)
    p.add_argument("--expected-manifest-sha256", required=True)
    p.add_argument("--output", type=pathlib.Path, required=True)
    p.add_argument("--target", type=pathlib.Path, required=True)
    a = p.parse_args()
    root, out, target = a.envelope.resolve(), a.output.resolve(), a.target.resolve()
    source = root / "source"
    need(root.is_dir() and source.is_dir(), "missing extracted envelope/source")
    need(not out.exists(), "output must be absent; preserve earlier evidence")
    need(not target.exists(), "target must be absent; no cross-source cache reuse")
    need(not out.is_relative_to(root) and not target.is_relative_to(root),
         "outputs/target must be outside immutable envelope")
    need(not target.is_relative_to(out), "target must be distinct from evidence directory")
    out.mkdir(parents=True)
    raw = out / "raw"
    raw.mkdir()
    tmp = out / "cargo_tmp"
    tmp.mkdir()
    started = time.monotonic()
    env = os.environ.copy()
    removed = []
    for key in list(env):
        if key in {"CARGO_HOME", "RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "RUSTC_WRAPPER",
                   "RUSTC_WORKSPACE_WRAPPER", "CARGO_BUILD_RUSTC_WRAPPER",
                   "CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER", "RUSTDOCFLAGS",
                   "CARGO_BUILD_RUSTFLAGS", "CARGO_ENCODED_RUSTDOCFLAGS"} or key.startswith("CARGO_PROFILE_"):
            removed.append(key)
            env.pop(key)
    env.update(CARGO_TARGET_DIR=str(target), CARGO_INCREMENTAL="0",
               CARGO_NET_OFFLINE="true", CARGO_BUILD_JOBS="2",
               TMPDIR=str(tmp), LC_ALL="C", PYTHONDONTWRITEBYTECODE="1")
    records = []
    report = {
        "schema": "vigilode-n14-offline-execution-v1",
        "node": "V03-N14", "status": "running",
        "started_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "envelope": str(root), "source": str(source), "target": str(target),
        "target_absent_before": True,
        "expected_manifest_sha256": a.expected_manifest_sha256,
        "removed_environment_variable_names": sorted(removed),
        "finite_limits": {"fresh_target_episodes": 1, "jobs": 2,
                          "compile_seconds_per_command": 1200, "test_seconds_per_binary": 120,
                          "inventory_binaries": 18, "declared_tests": 108},
        "commands": records,
        "performance_claim": "NONE: timings include build/test diagnostics and are not paired same-error benchmarks",
        "full_workspace_suite": "NOT_RUN; original spatial failures preserved",
    }
    def save():
        put(out / "EXECUTION.json", report)
    def run(label, argv, timeout, cwd=source):
        so, se = raw / (label + ".stdout"), raw / (label + ".stderr")
        need(not so.exists() and not se.exists(), "raw log exists")
        t0 = time.monotonic()
        rec = {"label": label, "argv": list(map(str, argv)), "cwd": str(cwd),
               "timeout_seconds": timeout,
               "cargo_tmp_empty_before": not list(tmp.iterdir())}
        records.append(rec)
        save()
        try:
            with so.open("wb") as f, se.open("wb") as e:
                proc = subprocess.Popen(argv, cwd=cwd, env=env, stdout=f, stderr=e,
                                        start_new_session=True)
                try:
                    code = proc.wait(timeout=timeout)
                except subprocess.TimeoutExpired:
                    # Kill the entire session's process group, including cargo/rustc.
                    try:
                        os.killpg(proc.pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                    proc.wait(timeout=30)
                    raise
            rec["exit_code"] = code
            rec["execution_status"] = "completed" if code == 0 else "failed"
        except subprocess.TimeoutExpired:
            rec["exit_code"] = None
            rec["execution_status"] = "timeout"
            rec["timeout_action"] = "SIGKILL entire dedicated process group; waited for leader"
        rec.update(elapsed_seconds=time.monotonic() - t0,
                   stdout={"path": str(so.relative_to(out)), "sha256": sha(so), "bytes": so.stat().st_size},
                   stderr={"path": str(se.relative_to(out)), "sha256": sha(se), "bytes": se.stat().st_size},
                   cargo_tmp_empty_after=not list(tmp.iterdir()))
        trace = se.read_text(errors="replace")
        homes = re.findall(r"^\+ TMP_CARGO_HOME=(.+)$", trace, re.M)
        if homes:
            rec["cargo_home_from_actual_shell_trace"] = homes
            rec["cargo_home_creation"] = "mktemp -d in checked cargo-offline.sh; only generated config before cargo"
            rec["cargo_home_removed_after"] = all(not pathlib.Path(h).exists() for h in homes)
        save()
        print(json.dumps({"label": label, "exit_code": rec["exit_code"],
                          "seconds": rec["elapsed_seconds"]}), flush=True)
        return rec, so.read_text(errors="replace")
    try:
        verify = [sys.executable, str(root / "verify_candidate.py"), str(root),
                  "--expected-manifest-sha256", a.expected_manifest_sha256]
        rec, txt = run("verify_before", verify, 120, root)
        need(rec["exit_code"] == 0, "candidate verification failed")
        before = files(root)
        put(out / "INPUT_HASHES_BEFORE.json", before)
        versions = {}
        for label, argv in [("rustc", ["rustc", "-vV"]), ("cargo", ["cargo", "-V"]),
                            ("python", [sys.executable, "-V"]), ("linker", ["cc", "--version"])]:
            r = subprocess.run(argv, cwd=source, env=env, capture_output=True, text=True, timeout=30)
            need(r.returncode == 0, label + " unavailable")
            versions[label] = r.stdout.strip()
        report["software"] = versions
        report["platform"] = {"system": platform.system(), "machine": platform.machine(),
                              "release": platform.release(), "python": platform.python_version()}
        need(versions["rustc"].startswith("rustc 1.94.1 "), "unqualified toolchain")
        inventory = json.loads((root / "TEST_INVENTORY.json").read_text())
        specs = inventory["binaries"]
        need(len(specs) == 18 and sum(s["declared_tests"] for s in specs) == 108, "inventory mismatch")
        compiler = []
        base_argv = ["bash", "-x", "tools/cargo-offline.sh", "--vendor-dir", str(root / "vendor")]
        def compile_one(label, args, expected, kind):
            rec, text = run(label, base_argv + args, 1200)
            need(rec["exit_code"] == 0, "compile failed: " + label)
            need(rec.get("cargo_home_removed_after") and rec["cargo_tmp_empty_before"] and
                 rec["cargo_tmp_empty_after"], "Cargo home freshness/cleanup not observed")
            artifacts = []
            for line in text.splitlines():
                try:
                    row = json.loads(line)
                except json.JSONDecodeError:
                    continue
                if row.get("reason") == "compiler-artifact":
                    compiler.append({"phase": label, **row})
                    t = row["target"]
                    if t["name"] in expected and kind in t["kind"] and row.get("executable"):
                        need(pathlib.Path(t["src_path"]).resolve().is_relative_to(source),
                             "artifact source outside extracted source")
                        need(pathlib.Path(row["executable"]).resolve().is_relative_to(target),
                             "artifact executable outside unique target")
                        need(row["fresh"] is False, "new declared target unexpectedly reused")
                        artifacts.append(row)
            need({v["target"]["name"] for v in artifacts} == set(expected), "missing/duplicate target")
            need(len(artifacts) == len(expected), "ambiguous target")
            put(out / "COMPILER_ARTIFACTS.json", compiler)
            return artifacts
        quick = compile_one("compile_quickstart",
                            ["build", "--frozen", "--profile", "measurement", "-j", "2",
                             "-p", "vigilode", "--example", "scoped_endpoint_quickstart",
                             "--message-format=json"],
                            ["scoped_endpoint_quickstart"], "example")[0]
        first_native = [v for v in compiler if v["target"]["name"] in
                        {"rodas5p_core", "rodas5p_krylov", "rodas5p_integrators", "vigilode"} and
                        "lib" in v["target"]["kind"]]
        need(len(first_native) == 4 and all(v["fresh"] is False for v in first_native),
             "initial four source libraries must be freshly compiled")
        qrec, qtxt = run("quickstart", [quick["executable"]], 120)
        report["quickstart"] = {"exit_code": qrec["exit_code"],
                                "success_marker": "SCOPED_ENDPOINT_QUICKSTART_OK" in qtxt,
                                "binary_sha256": sha(quick["executable"])}
        need(qrec["exit_code"] == 0 and report["quickstart"]["success_marker"], "quickstart failed")
        tests = []
        report["tests"] = tests
        for crate in ["vigilode", "rodas5p-core", "rodas5p-integrators"]:
            subset = [s for s in specs if s["crate"] == crate]
            args = ["test", "--frozen", "--profile", "measurement", "-j", "2", "-p", crate]
            for s in subset:
                args += ["--test", s["target"]]
            args += ["--no-run", "--message-format=json"]
            artifacts = compile_one("compile_" + crate, args, [s["target"] for s in subset], "test")
            by_name = {r["target"]["name"]: r for r in artifacts}
            for spec in subset:
                name = spec["target"]
                art = by_name[name]
                rec, text = run("test_" + name,
                                [art["executable"], "--test-threads=1", "--nocapture"], 120)
                matches = re.findall(
                    r"test result: (\w+)\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out",
                    text)
                need(len(matches) == 1, "test summary missing or ambiguous: " + name)
                result, passed, failed, ignored, measured, filtered = matches[0]
                row = {**spec, "exit_code": rec["exit_code"], "result": result,
                       "passed": int(passed), "failed": int(failed), "ignored": int(ignored),
                       "measured": int(measured), "filtered_out": int(filtered),
                       "binary_sha256": sha(art["executable"]),
                       "source_path": art["target"]["src_path"], "log": rec["stdout"]}
                row["assertion_passed"] = (rec["exit_code"] == 0 and result == "ok" and
                    int(passed) == spec["declared_tests"] and int(failed) == 0 and
                    int(ignored) == 0 and int(filtered) == 0)
                tests.append(row)
                if name == "frg_inner_budget":
                    pilots = [json.loads(l.split("N11_PILOT ", 1)[1])
                              for l in text.splitlines() if "N11_PILOT " in l]
                    expected_cases = {(i, t, policy) for i in range(1, 13)
                                      for t in [1e-4, 1e-6, 1e-8] for policy in range(3)}
                    observed = {(x["id"], x["tol"], x["policy"]) for x in pilots}
                    completed = [x for x in pilots if x["outcome"] == "completed" and
                                 x["t"] == 1.0 and x["failure"] is None and
                                 x["attempts"] == x["committed"] + x["rejected"] and
                                 x["attempts"] <= 100000]
                    put(out / "PILOT_ROWS.json", pilots)
                    report["pilot_checks"] = {
                        "rows": len(pilots), "unique_registered_cases": len(observed),
                        "coverage_exact": observed == expected_cases,
                        "completed_at_final_time": len(completed),
                        "passed": len(pilots) == 108 and observed == expected_cases and len(completed) == 108,
                        "semantic_scope": "existing bounded adaptive pilot only; no new speedup, G0, or all-state certificate"}
                save()
        after = files(root)
        put(out / "INPUT_HASHES_AFTER.json", after)
        report["inputs_unchanged"] = before == after
        rec, txt = run("verify_after", verify, 120, root)
        report["final_envelope_verification_exit_code"] = rec["exit_code"]
        report["totals"] = {k: sum(r[k] for r in tests)
                            for k in ["passed", "failed", "ignored", "measured", "filtered_out"]}
        report["totals"]["binaries"] = len(tests)
        need(len(tests) == 18 and all(t["assertion_passed"] for t in tests), "declared package test failure")
        need(report.get("pilot_checks", {}).get("passed"), "registered pilot coverage/completion failure")
        need(before == after and rec["exit_code"] == 0, "inputs changed")
        report["status"] = "completed"
        report["finite_assertion"] = "Declared eighteen binaries and quickstart passed from this source/vendor in one fresh-target episode; 108 pilot rows completed; no solver promotion"
    except Exception as e:
        report["status"] = "failed"
        report["error_type"] = type(e).__name__
        report["error"] = str(e)
        raise
    finally:
        report["elapsed_seconds"] = time.monotonic() - started
        report["finished_utc"] = datetime.datetime.now(datetime.timezone.utc).isoformat()
        save()
    print(json.dumps({"status": report["status"], "totals": report["totals"],
                      "pilot_checks": report["pilot_checks"],
                      "elapsed_seconds": report["elapsed_seconds"]}, sort_keys=True))

if __name__ == "__main__":
    main()
