#!/usr/bin/env python3
import pathlib, subprocess, json, os, hashlib, tomllib
ROOT=pathlib.Path(__file__).resolve().parents[4]
os.chdir(ROOT)
runner=ROOT/"research/vigilode_release/20261206_frg/native/run_command.py"
runs=[]
commands=[
 ("ENGINEERING_FMT",300,[],["cargo","fmt","--check","-p","vigilode"]),
 ("ENGINEERING_LIBRARY_CLIPPY",1200,[],["cargo","clippy","-p","vigilode","-p","rodas5p-core","--lib","--locked","--no-deps","--","-D","warnings"]),
 ("ENGINEERING_RUSTDOC",1200,["RUSTDOCFLAGS=-D warnings"],["cargo","doc","-p","vigilode","-p","vigilode-coupled","--no-deps","--locked"]),
 ("POLYNOMIAL_EVENTS_CONSUMER",1200,[],["cargo","check","-p","rodas5p-integrators","--features","polynomial-events","--locked"]),
 ("BENCH_LOCK_RESOLVE",300,[],["cargo","metadata","--manifest-path","crates/vigilode-bench/Cargo.toml","--offline","--format-version","1"]),
 ("BENCH_LOCKED_METADATA",300,[],["cargo","metadata","--manifest-path","crates/vigilode-bench/Cargo.toml","--offline","--locked","--format-version","1"]),
 ("BENCH_PINNED_TEST",1200,[],["cargo","test","--manifest-path","crates/vigilode-bench/Cargo.toml","--locked","--","--test-threads=1"])
]
for label,budget,extra,cmd in commands:
 argv=["python3",str(runner),"--budget",str(budget)]
 for value in extra: argv+=["--extra-env",value]
 argv +=[label,"--",*cmd]
 r=subprocess.run(argv,cwd=ROOT);runs.append(dict(label=label,exit_code=r.returncode))
 if label=="BENCH_LOCK_RESOLVE":
  folder=ROOT/"research/vigilode_release/20261206_frg/engineering"
  before=tomllib.loads((folder/"BENCH_LOCK_BEFORE_RESOLVE.toml").read_text())["package"]
  after=tomllib.loads((ROOT/"crates/vigilode-bench/Cargo.lock").read_text())["package"]
  def registry(rows):return {(x["name"],x["version"],x.get("source"),x.get("checksum")) for x in rows if "source" in x}
  a,b=registry(before),registry(after)
  report=dict(removed_external_packages=sorted(a-b),added_external_packages=sorted(b-a),old_external_records_preserved=a<=b,new_path_packages=[x for x in after if "source" not in x])
  (folder/"BENCH_LOCK_RESOLUTION.json").write_text(json.dumps(report,indent=2)+"\n")
(ROOT/"research/vigilode_release/20261206_frg/native/ENGINEERING_PHASE.json").write_text(json.dumps(runs,indent=2)+"\n")
print("ENGINEERING_PHASE_COMPLETE",json.dumps(runs),flush=True)
