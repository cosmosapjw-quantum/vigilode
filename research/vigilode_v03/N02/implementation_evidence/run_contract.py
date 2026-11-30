import os, pathlib, json, subprocess, hashlib, time, resource, datetime
root=pathlib.Path("/home/cosmosapjw/worktrees/vigilode-v03-n02-20261130")
out=root/"research/vigilode_v03/N02/implementation_evidence/attempt02"
out.mkdir(parents=True,exist_ok=False)
files=["crates/rodas5p-integrators/src/frg_attempt.rs","crates/rodas5p-integrators/src/sequential.rs","crates/rodas5p-integrators/src/lib.rs","crates/rodas5p-integrators/tests/frg_attempt_contract.rs","research/vigilode_v03/N02/EXACT_RESULTS.json","Cargo.lock"]
def hashes():return {f:hashlib.sha256((root/f).read_bytes()).hexdigest() for f in files}
env=dict(os.environ,CARGO_TARGET_DIR="/home/cosmosapjw/.cargo-targets/vigilode-stage-lattice-20261124/kschain")
rec={"node":"V03-N02","cwd":str(root),"base_commit":subprocess.check_output(["git","rev-parse","HEAD"],cwd=root,text=True).strip(),
"rustc":subprocess.check_output(["rustc","--version"],cwd=root,text=True).strip(),"cargo":subprocess.check_output(["cargo","--version"],cwd=root,text=True).strip(),
"input_sha256_before":hashes(),"started_at_utc":datetime.datetime.now(datetime.timezone.utc).isoformat(),
"runtime_limits":{"threads":1,"max_dimension":8,"max_fixture_families":16,"registered_rust_test_functions":14,"canonical_numerical_operators":["target_2x2","used_2x2","singular_2x2","native_shifted_scalar"],"max_operator_contexts":4,"cpu_seconds":300,"address_space_mib":512,"suite_timeout_seconds":30},
"build_limits":{"timeout_seconds":600,"jobs":2,"excluded_from_numerical_pilot":True}}
(root/"research/vigilode_v03/N02/implementation_evidence/RUN_CONTRACT.json").write_text(json.dumps(rec,indent=2)+"\n")
argv=["bash","tools/cargo-offline.sh","--vendor-dir","/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor","test","--frozen","-p","rodas5p-integrators","--profile","measurement","-j","2","--test","frg_attempt_contract","--no-run","--message-format=json"]
start=time.monotonic()
p=subprocess.run(argv,cwd=root,env=env,capture_output=True,text=True,timeout=600)
(out/"build.stdout").write_text(p.stdout);(out/"build.stderr").write_text(p.stderr)
rec["build"]={"argv":argv,"exit_code":p.returncode,"seconds":time.monotonic()-start,"stdout":"build.stdout","stderr":"build.stderr"}
if p.returncode==0:
    exe=None
    for line in p.stdout.splitlines():
        try: j=json.loads(line)
        except json.JSONDecodeError: continue
        if j.get("reason")=="compiler-artifact" and j.get("target",{}).get("name")=="frg_attempt_contract" and j.get("executable"):exe=j["executable"]
    if not exe: raise RuntimeError("test executable absent")
    def limits():
        resource.setrlimit(resource.RLIMIT_AS,(512*1024*1024,512*1024*1024))
        resource.setrlimit(resource.RLIMIT_CPU,(300,300))
    start=time.monotonic()
    p=subprocess.run([exe,"--test-threads=1","--nocapture"],cwd=root,env=env,capture_output=True,text=True,timeout=30,preexec_fn=limits)
    (out/"test.stdout").write_text(p.stdout);(out/"test.stderr").write_text(p.stderr)
    rec["test"]={"argv":[exe,"--test-threads=1","--nocapture"],"exit_code":p.returncode,"seconds":time.monotonic()-start,"stdout":"test.stdout","stderr":"test.stderr","executable_sha256":hashlib.sha256(pathlib.Path(exe).read_bytes()).hexdigest()}
rec["input_sha256_after"]=hashes()
rec["inputs_unchanged"]=rec["input_sha256_before"]==rec["input_sha256_after"]
rec["finished_at_utc"]=datetime.datetime.now(datetime.timezone.utc).isoformat()
rec["status"]="PASS" if rec.get("test",{}).get("exit_code")==0 and rec["inputs_unchanged"] else "FAIL"
(out/"EXECUTION.json").write_text(json.dumps(rec,indent=2)+"\n")
print(json.dumps({"record":str(out/"EXECUTION.json"),"status":rec["status"],"build":rec["build"],"test":rec.get("test")},indent=2))
print(p.stdout[-5000:]);print(p.stderr[-5000:])
