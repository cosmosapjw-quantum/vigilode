#!/usr/bin/env python3
"""Bounded, source-bound command runner for VIGILODE-REL-FRG-20261206."""
import argparse, datetime, hashlib, json, os, pathlib, signal, subprocess, sys, time
P = argparse.ArgumentParser()
P.add_argument("label")
P.add_argument("--budget", type=int, required=True)
P.add_argument("--extra-env", action="append", default=[])
P.add_argument("command", nargs=argparse.REMAINDER)
a = P.parse_args()
if a.command[:1] == ["--"]: a.command = a.command[1:]
if not a.command or not (1 <= a.budget <= 1200): P.error("command and finite 1..1200 second budget required")
root = pathlib.Path(__file__).resolve().parents[4]
os.chdir(root)
folder = pathlib.Path(__file__).resolve().parent / "logs"
folder.mkdir(exist_ok=True)
assert a.label.replace("_", "").replace("-", "").isalnum()
paths = {k: folder / (a.label + "." + k) for k in ["stdout.log", "stderr.log", "receipt.json"]}
assert not any(p.exists() for p in paths.values()), "run identity already exists"
base = pathlib.Path("/home/cosmosapjw/vigilode-preserved/20261206-frg-release")
fixed = dict(CARGO_BUILD_JOBS="2", RUST_TEST_THREADS="1", RAYON_NUM_THREADS="1", OMP_NUM_THREADS="1", OPENBLAS_NUM_THREADS="1", MKL_NUM_THREADS="1", CARGO_NET_OFFLINE="true", CARGO_TARGET_DIR=str(base/"target"), CARGO_PROFILE_DEV_DEBUG="0", CARGO_PROFILE_TEST_DEBUG="0")
old = pathlib.Path("/home/cosmosapjw/vigilode-preserved/20261205-full-release-gate")
for key, leaf in [("CARGO_HOME", "cargo_home"), ("RUSTUP_HOME", "rustup")]:
    if (old/leaf).is_dir(): fixed[key] = str(old/leaf)
for entry in a.extra_env:
    key, value = entry.split("=",1)
    assert key not in ["HOME", "CODEX_HOME"]
    fixed[key] = value
env = os.environ.copy()
env.update(fixed)
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
def source_identity():
    files = [root/"Cargo.toml", root/"Cargo.lock", root/"rust-toolchain.toml"]
    files += sorted((root/"crates").rglob("*.rs"))
    files += sorted((root/"crates").rglob("Cargo.toml"))
    files += sorted((root/"crates").rglob("Cargo.lock"))
    return {str(p.relative_to(root)): sha(p) for p in files if p.is_file() and not any(x in ["target",".git"] for x in p.relative_to(root).parts)}
before = source_identity()
raw = json.dumps(before, sort_keys=True, separators=(",",":")).encode()
sourcepath = folder/(a.label+".source.json")
sourcepath.write_bytes(raw+b"\n")
row = dict(schema="vigilode.bounded-native-command.v1", unit="VIGILODE-REL-FRG-20261206", label=a.label, argv=a.command, cwd=str(root), budget_seconds=a.budget, env=fixed, base_commit=subprocess.check_output(["git","rev-parse","HEAD"], text=True).strip(), source_manifest=str(sourcepath.relative_to(root)), source_manifest_sha256=sha(sourcepath), source_files=len(before), start_utc=datetime.datetime.now(datetime.timezone.utc).isoformat())
start = time.monotonic()
with paths["stdout.log"].open("xb") as out, paths["stderr.log"].open("xb") as err:
    proc = subprocess.Popen(a.command, cwd=root, env=env, stdout=out, stderr=err, start_new_session=True)
    row["pid"] = proc.pid
    try:
        code = proc.wait(timeout=a.budget)
        row["timed_out"] = False
    except subprocess.TimeoutExpired:
        row["timed_out"] = True
        os.killpg(proc.pid, signal.SIGTERM)
        try: code = proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            os.killpg(proc.pid, signal.SIGKILL)
            code = proc.wait(timeout=5)
row.update(exit_code=code, wall_seconds=time.monotonic()-start, end_utc=datetime.datetime.now(datetime.timezone.utc).isoformat())
after = source_identity()
row["source_changed_during_run"] = [p for p in sorted(set(before)|set(after)) if before.get(p)!=after.get(p)]
for key in ["stdout.log","stderr.log"]:
    row[key] = dict(path=str(paths[key].relative_to(root)),bytes=paths[key].stat().st_size,sha256=sha(paths[key]))
paths["receipt.json"].write_text(json.dumps(row,indent=2)+"\n")
print(json.dumps({k:row[k] for k in ["label","exit_code","timed_out","wall_seconds","source_changed_during_run"]}),flush=True)
sys.exit(124 if row["timed_out"] else code if code>=0 else 128-code)
