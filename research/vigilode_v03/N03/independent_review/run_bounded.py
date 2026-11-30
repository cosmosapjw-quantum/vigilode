#!/usr/bin/env python3
import hashlib,json,os,platform,resource,subprocess,sys,time
from datetime import datetime,timezone
from pathlib import Path
root=Path(__file__).resolve().parents[4]
here=Path(__file__).resolve().parent
def digest(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()
def limits():
    resource.setrlimit(resource.RLIMIT_CPU,(30,30))
    resource.setrlimit(resource.RLIMIT_AS,(512*1024*1024,512*1024*1024))
env=os.environ.copy()
env.update({k:"1" for k in ["OMP_NUM_THREADS","OPENBLAS_NUM_THREADS","MKL_NUM_THREADS","NUMEXPR_NUM_THREADS"]})
command=[sys.executable,str(here/"exact_independent.py")]
start=datetime.now(timezone.utc).isoformat(); tick=time.monotonic()
run={"command":command,"cwd":str(root),"started_utc":start,
     "python":sys.version,"platform":platform.platform(),
     "source_sha256":digest(here/"exact_independent.py"),
     "contract_sha256":digest(here/"CONTRACT.json"),
     "input_sha256":{},"resource_limits":{"cpu_seconds":30,"memory_mib":512,"wall_seconds":30,"threads":1}}
for rel in ["docs/ssot/vigilode-v0.3-frg-20261130/inputs/FRG_HANDOFF/work/global_defects_exact.py","docs/ssot/vigilode-v0.3-frg-20261130/inputs/FRG_HANDOFF/work/global_defects.md"]:
    run["input_sha256"][rel]=digest(root/rel)
try:
    done=subprocess.run(command,cwd=root,env=env,capture_output=True,text=True,timeout=30,preexec_fn=limits)
    out,err,code=done.stdout,done.stderr,done.returncode
    run["status"]="completed" if code==0 else "failed"
except subprocess.TimeoutExpired as exc:
    out=exc.stdout or ""; err=exc.stderr or ""
    if isinstance(out,bytes): out=out.decode(errors="replace")
    if isinstance(err,bytes): err=err.decode(errors="replace")
    code=124;run["status"]="timeout"
(here/"stdout.log").write_text(out);(here/"stderr.log").write_text(err)
run.update(exit_code=code,finished_utc=datetime.now(timezone.utc).isoformat(),wall_seconds=time.monotonic()-tick)
if (here/"RESULT.json").exists(): run["result_sha256"]=digest(here/"RESULT.json")
(here/"RUN.json").write_text(json.dumps(run,indent=2)+"\n")
print(out,end="");print(err,end="",file=sys.stderr)
print(json.dumps({"status":run["status"],"exit_code":code,"wall_seconds":run["wall_seconds"]}))
sys.exit(code)
