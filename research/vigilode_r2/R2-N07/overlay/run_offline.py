from pathlib import Path
import argparse,hashlib,json,os,subprocess as S,sys,time,re,signal,platform
p=argparse.ArgumentParser();p.add_argument('root',type=Path);p.add_argument('--expected-manifest-sha256',required=True);p.add_argument('--output',type=Path,required=True);p.add_argument('--target',type=Path,required=True)
a=p.parse_args();root=a.root.resolve();out=a.output.resolve();target=a.target.resolve();src=root/'source'
assert not out.exists() and not target.exists() and not out.is_relative_to(root) and not target.is_relative_to(root)
out.mkdir(parents=True)
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def snapshot():return {str(p.relative_to(root)):sha(p)for p in root.rglob('*')if p.is_file()}
env={k:v for k,v in os.environ.items()if not k.startswith(('CARGO_PROFILE_','CARGO_BUILD_')) and k not in ('CARGO_HOME','RUSTFLAGS','CARGO_ENCODED_RUSTFLAGS','RUSTC_WRAPPER','RUSTC_WORKSPACE_WRAPPER','RUSTDOCFLAGS')}
env.update(CARGO_TARGET_DIR=str(target),CARGO_INCREMENTAL='0',RAYON_NUM_THREADS='1',OPENBLAS_NUM_THREADS='1',OMP_NUM_THREADS='1',MKL_NUM_THREADS='1',PYTHONDONTWRITEBYTECODE='1',CARGO_NET_OFFLINE='true')
begin=time.monotonic();deadline=begin+1800
record={'status':'RUNNING','profile':'release','root':str(root),'source':str(src),'target':str(target),'target_absent_before':True,'rustc':S.check_output(['rustc','-vV'],cwd=src,text=True),'platform':platform.platform(),'commands':[],'tests':[],'examples':[]}
def save():(out/'EXECUTION.json').write_text(json.dumps(record,indent=2,ensure_ascii=False)+'\n')
def run(label,args,limit,cwd=src,affinity=False):
 so=out/(label+'.stdout');se=out/(label+'.stderr');assert not so.exists()and not se.exists()
 t=time.monotonic();lim=min(limit,max(0,deadline-t))
 row={'label':label,'argv':list(map(str,args)),'cwd':str(cwd),'timeout_s':lim}
 record['commands'].append(row);save()
 if lim<=0:row.update(exit=None,status='CAP_NOT_RUN');save();return row,[]
 def restrict():
  if affinity:os.sched_setaffinity(0,{min(os.sched_getaffinity(0))})
 with so.open('xb')as f,se.open('xb')as e:
  q=S.Popen(args,cwd=cwd,env=env,stdout=f,stderr=e,start_new_session=True,preexec_fn=restrict if affinity else None)
  try:rc=q.wait(timeout=lim)
  except S.TimeoutExpired:os.killpg(q.pid,signal.SIGKILL);q.wait();rc=124
 row.update(exit=rc,status='RETURNED'if rc==0 else 'TIMEOUT'if rc==124 else 'FAILED',seconds=time.monotonic()-t,stdout_sha256=sha(so),stderr_sha256=sha(se))
 save();print(label,row['status'],round(row['seconds'],2),flush=True)
 arts=[]
 for l in so.read_text(errors='replace').splitlines():
  if l.startswith('{'):
   try:arts.append(json.loads(l))
   except json.JSONDecodeError:pass
 return row,arts
verify=[sys.executable,str(root/'verify_candidate.py'),str(root),'--expected-manifest-sha256',a.expected_manifest_sha256]
b,_=run('verify_before',verify,120,root);assert b['exit']==0
before=snapshot();record['input_count']=len(before);record['inputs_sha256']=hashlib.sha256(json.dumps(before,sort_keys=True).encode()).hexdigest();save()
assert record['rustc'].startswith('rustc 1.94.1 ')
spec=json.loads((root/'TEST_INVENTORY.json').read_text())['binaries']
cmd=['bash','tools/cargo-offline.sh','--vendor-dir',str(root/'vendor')]
def compile(label,flags,names,kind):
 r,arts=run(label,cmd+flags+['--frozen','--release','-j','2','--message-format=json'],1200)
 native=[x for x in arts if x.get('reason')=='compiler-artifact' and x['target']['name'] in ('rodas5p_core','rodas5p_krylov','rodas5p_integrators','vigilode') and 'lib'in x['target']['kind']]
 r['native_artifacts']=[{'name':x['target']['name'],'fresh':x['fresh'],'manifest_path':x['manifest_path'],'src_path':x['target']['src_path']}for x in native]
 got={}
 for x in arts:
  if x.get('reason')=='compiler-artifact'and x['target']['name']in names and kind in x['target']['kind'] and x.get('executable'):
   assert Path(x['executable']).resolve().is_relative_to(target) and Path(x['target']['src_path']).resolve().is_relative_to(src)
   assert x['target']['name']not in got and not x['fresh']
   got[x['target']['name']]=x
 r['built_targets']=sorted(got);save();return r,got
try:
 examples=['r2_preview_quickstart','scoped_endpoint_quickstart']
 flags=['build','-p','vigilode']
 for n in examples:flags+=['--example',n]
 r,got=compile('build_examples',flags,examples,'example')
 if r['exit']==0:
  assert len(r['native_artifacts'])==4 and all(not x['fresh']for x in r['native_artifacts'])
  assert set(got)==set(examples)
  for n in examples:
   x=got[n];h=sha(x['executable']);z,_=run(n,[x['executable']],180,affinity=True)
   marker='R2_PREVIEW_QUICKSTART_OK'if n=='r2_preview_quickstart'else'SCOPED_ENDPOINT_QUICKSTART_OK'
   record['examples'].append({'name':n,'exit':z['exit'],'binary_sha256':h,'success_marker':marker in (out/(n+'.stdout')).read_text()});assert sha(x['executable'])==h;save()
 # Keep original test files as distinct binaries; never use copied test bodies.
 for crate in ['vigilode','rodas5p-core','rodas5p-integrators']:
  ss=[x for x in spec if x['crate']==crate];names=[x['target']for x in ss]
  flags=['test','-p',crate,'--no-run']
  for n in names:flags+=['--test',n]
  r,got=compile('build_'+crate,flags,names,'test')
  for s0 in ss:
   n=s0['target']
   if n not in got:record['tests'].append({**s0,'status':'NOT_BUILT','exit':None});save();continue
   x=got[n];h=sha(x['executable']);z,_=run('test_'+n,[x['executable'],'--test-threads=1','--nocapture'],180,affinity=True)
   m=re.findall(r'test result: (\w+)\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out', (out/('test_'+n+'.stdout')).read_text()) if z['exit'] is not None else []
   row={**s0,'status':'PASS'if z['exit']==0 and len(m)==1 and m[0][0]=='ok'and int(m[0][2])==int(m[0][5])==0 and ('declared_tests'not in s0 or int(m[0][1])==s0['declared_tests'])else'INCOMPLETE_OR_FAIL','exit':z['exit'],'binary_sha256':h,'summary':m[0]if len(m)==1 else None}
   assert sha(x['executable'])==h;record['tests'].append(row);save()
finally:
 record['inputs_unchanged']=before==snapshot()
 z,_=run('verify_after',verify,120,root)
 record['verify_after_exit']=z['exit']
 record['totals']={k:sum(int(t['summary'][i])for t in record['tests']if t.get('summary'))for i,k in [(1,'passed'),(2,'failed'),(3,'ignored')]}
 record['test_binaries_completed']=sum(x['status']=='PASS'for x in record['tests'])
 record['status']='PASS_SCOPED'if record['inputs_unchanged']and z['exit']==0 and len(record['examples'])==2 and all(x['exit']==0 and x['success_marker']for x in record['examples'])and len(record['tests'])==len(spec)and record['test_binaries_completed']==len(spec) else 'INCOMPLETE_OR_FAIL'
 record['elapsed_seconds']=time.monotonic()-begin;save();print(json.dumps({'status':record['status'],'totals':record['totals'],'test_binaries_completed':record['test_binaries_completed'],'examples':record['examples']},indent=2),flush=True)
