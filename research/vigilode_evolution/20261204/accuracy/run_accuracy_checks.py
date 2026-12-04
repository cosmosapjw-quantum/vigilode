#!/usr/bin/env python3
"""Compile focused tests, then execute actual binaries with finite native limits."""
import argparse,datetime,gzip,hashlib,json,os,pathlib,resource,subprocess,time
parser=argparse.ArgumentParser();parser.add_argument("--run-name",required=True);args=parser.parse_args()
root=pathlib.Path(__file__).resolve().parents[4];base=pathlib.Path(__file__).resolve().parent
assert root.joinpath("Cargo.toml").exists(),root
out=base/args.run_name
out.mkdir(exist_ok=False)
files=sorted(set(x["path"] for x in json.loads((base/"PATCH_RECEIPT.json").read_text())))+[
 "crates/vigilode/tests/prepared_sparse_interior_contracts.rs","crates/rodas5p-integrators/tests/prepared_client_interior_contracts.rs"]
before={f:hashlib.sha256((root/f).read_bytes()).hexdigest() for f in files}
(out/"SOURCE.json.gz").write_bytes(gzip.compress(json.dumps({f:(root/f).read_text() for f in files}).encode(),mtime=0))
env=os.environ.copy();env.update({x:"1" for x in ["OMP_NUM_THREADS","OPENBLAS_NUM_THREADS","MKL_NUM_THREADS","RAYON_NUM_THREADS"]});env["CARGO_TARGET_DIR"]=str(root/"target")
groups=[("vigilode",["prepared_sparse_interior_contracts","api_policy_contracts","a2_backend_and_probe_contracts"]),
        ("rodas5p-integrators",["prepared_client_interior_contracts","fast_dense_contracts"])]
records=[]
def limits():resource.setrlimit(resource.RLIMIT_AS,(8*1024**3,8*1024**3))
for package,targets in groups:
    cmd=["cargo","test","--profile","measurement","-p",package,"--offline","--locked","-j","2","--no-run","--message-format=json"]
    for target in targets:cmd+=["--test",target]
    start=time.monotonic()
    try:
        compiled=subprocess.run(cmd,cwd=root,env=env,capture_output=True,text=True,timeout=600)
        code=compiled.returncode
    except subprocess.TimeoutExpired as e:
        code=124;compiled=subprocess.CompletedProcess(cmd,code,e.stdout or "",e.stderr or "")
    stdout=compiled.stdout if isinstance(compiled.stdout,str) else compiled.stdout.decode()
    stderr=compiled.stderr if isinstance(compiled.stderr,str) else compiled.stderr.decode()
    (out/f"{package}-build.stdout").write_text(stdout);(out/f"{package}-build.stderr").write_text(stderr)
    records.append({"kind":"build","argv":cmd,"exit_code":code,"wall_s":time.monotonic()-start})
    print(json.dumps(records[-1]),flush=True)
    if code:break
    binaries={}
    for line in stdout.splitlines():
        try:item=json.loads(line)
        except json.JSONDecodeError:continue
        if item.get("reason")=="compiler-artifact" and item.get("executable") and item.get("target",{}).get("name") in targets:
            binaries[item["target"]["name"]]=item["executable"]
    assert set(binaries)==set(targets),(binaries,targets)
    for target in targets:
        binary=pathlib.Path(binaries[target]);cmd=[str(binary),"--nocapture","--test-threads=1"]
        start=time.monotonic()
        try:
            run=subprocess.run(cmd,cwd=root,env=env,capture_output=True,text=True,timeout=120,preexec_fn=limits)
            code=run.returncode
        except subprocess.TimeoutExpired as e:
            code=124;run=subprocess.CompletedProcess(cmd,code,e.stdout or "",e.stderr or "")
        text=(run.stdout if isinstance(run.stdout,str) else run.stdout.decode())+(run.stderr if isinstance(run.stderr,str) else run.stderr.decode())
        logfile=out/f"{target}.log";logfile.write_text(text)
        record={"kind":"native","target":target,"argv":cmd,"exit_code":code,"wall_s":time.monotonic()-start,
                "binary_sha256":hashlib.sha256(binary.read_bytes()).hexdigest(),"log_sha256":hashlib.sha256(logfile.read_bytes()).hexdigest(),
                "wall_cap_s":120,"address_space_cap_bytes":8*1024**3}
        records.append(record);print(json.dumps(record),flush=True);print(text[-15000:],flush=True)
after={f:hashlib.sha256((root/f).read_bytes()).hexdigest() for f in files}
result={"utc":datetime.datetime.now(datetime.timezone.utc).isoformat(),"records":records,"inputs_before":before,"inputs_after":after,
        "inputs_changed":[f for f in before if before[f]!=after[f]],"all_passed":all(r["exit_code"]==0 for r in records) and before==after}
(out/"RESULT.json").write_text(json.dumps(result,indent=2)+"\n")
print(json.dumps({"all_passed":result["all_passed"],"inputs_changed":result["inputs_changed"]}),flush=True)
raise SystemExit(0 if result["all_passed"] else 1)
