import pathlib as P,subprocess as S,hashlib,json,time,resource,os,sys
n=P.Path(__file__).resolve().parent;root=n.parents[2];os.chdir(root)
files=[n/'spatial_diagnostic_runner.py',n/'run_diagnostic.py',n/'ORIGINAL_FAILURES.json',n/'IMPACT_MAP.json',n/'CHECKPOINT.json']
files += [root/x['path'] for x in json.loads((n/'ORIGINAL_FAILURES.json').read_text())['identities']]
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def snap():return {str(p.relative_to(root)):sha(p) for p in files}
before=snap();a=n/sys.argv[1];a.mkdir(exist_ok=False);o=a/'SPATIAL_DIAGNOSTICS.json'
def lim():
 resource.setrlimit(resource.RLIMIT_AS,(2048*1024**2,)*2)
 resource.setrlimit(resource.RLIMIT_CPU,(180,180))
args=['python3',str(n/'spatial_diagnostic_runner.py'),str(o)];env=os.environ.copy();env.update(OPENBLAS_NUM_THREADS='1',OMP_NUM_THREADS='1',MKL_NUM_THREADS='1',NUMEXPR_NUM_THREADS='1')
t=time.monotonic()
try:r=S.run(args,capture_output=True,text=True,timeout=180,preexec_fn=lim,env=env);rc=r.returncode;stdout=r.stdout;stderr=r.stderr
except S.TimeoutExpired as e:rc=124;stdout=(e.stdout or b'').decode();stderr=(e.stderr or b'').decode()
(a/'stdout.txt').write_text(stdout);(a/'stderr.txt').write_text(stderr)
after=snap()
(a/'EXECUTION.json').write_text(json.dumps({'argv':args,'cwd':str(root),'exit':rc,'seconds':time.monotonic()-t,'python':sys.version,'limits':{'threads':1,'address_space_mib':2048,'cpu_seconds':180,'timeout_seconds':180},'inputs_before':before,'inputs_after':after,'unchanged':before==after,'outputs':{p.name:sha(p) for p in [a/'stdout.txt',a/'stderr.txt',o] if p.exists()}},indent=2)+'\n')
print(stdout,stderr,flush=True);assert rc==0 and before==after and o.exists()
