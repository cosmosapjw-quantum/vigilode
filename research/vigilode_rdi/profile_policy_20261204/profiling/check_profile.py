#!/usr/bin/env python3
"""Focused semantics/instrumentation checks; no performance ranking or repeated campaign."""
from pathlib import Path
import hashlib,json,math,os,resource,signal,struct,subprocess,sys,time
ROOT=Path(__file__).resolve().parents[4]
P=Path(__file__).resolve().parent
ENV=dict(os.environ,OMP_NUM_THREADS='1',OPENBLAS_NUM_THREADS='1',MKL_NUM_THREADS='1',RAYON_NUM_THREADS='1')
BIN=ROOT/'target/measurement/examples/rdi_profile'
ALLOC=ROOT/'target/measurement/examples/rdi_profile_alloc'
REF=json.loads((ROOT/'research/vigilode_rdi/V2/REFERENCES.json').read_text())['cases']
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def dump(p,x):p.write_text(json.dumps(x,indent=2,allow_nan=False)+'\n')
def limits():
 resource.setrlimit(resource.RLIMIT_AS,(8*1024**3,8*1024**3));resource.setrlimit(resource.RLIMIT_CPU,(119,120));resource.setrlimit(resource.RLIMIT_FSIZE,(32*1024**2,32*1024**2))
def bits(rows):return b''.join(struct.pack('<d',x) for row in rows for x in row)
def timebits(v):return b''.join(struct.pack('<d',x) for x in v)
def numeric_tree(v):
 if isinstance(v,float):return ('f64',struct.pack('<d',v).hex())
 if isinstance(v,list):return [numeric_tree(x) for x in v]
 if isinstance(v,dict):return {k:numeric_tree(x) for k,x in v.items()}
 return v

def main():
 out=Path(sys.argv[1]) if len(sys.argv)>1 else P/'checks_001'
 out.mkdir(parents=True,exist_ok=False);raw=out/'raw';raw.mkdir()
 binary_before={str(p):sha(p) for p in [BIN,ALLOC]}
 rows={};checks=[];calls=[];start=time.monotonic()
 def check(name,ok,details=None):checks.append({'check':name,'pass':bool(ok),'details':details})
 def invoke(command,key):
  a=raw/(key+'.json');b=raw/(key+'.stderr.txt');t=time.monotonic()
  with a.open('wb') as stdout,b.open('wb') as stderr:
   p=subprocess.Popen(command,cwd=ROOT,env=ENV,stdout=stdout,stderr=stderr,preexec_fn=limits,start_new_session=True)
   try:rc=p.wait(timeout=120)
   except subprocess.TimeoutExpired:os.killpg(p.pid,signal.SIGKILL);p.wait();rc=124
  calls.append({'key':key,'command':command,'exit_code':rc,'process_wall_seconds':time.monotonic()-t,'stdout_sha256':sha(a),'stderr_sha256':sha(b)})
  try:return json.loads(a.read_text())
  except Exception as e:return {'status':'invalid_json','message':str(e)}
 def run(case,arm,q=12,mode='plain',life='fresh',tol='1e-8'):
  key='__'.join([case,arm,str(q),mode,life,tol]);k=(case,arm,q,mode,life,tol)
  if k in rows:return rows[k]
  x=invoke([str(ALLOC if mode=='allocation' else BIN),'run',case,arm,tol,str(q),mode,life],key);rows[k]=x
  check(key+':success',x.get('status')=='success',x.get('message'))
  if x.get('status')!='success':return x
  reference=REF[case];ids=[0,len(reference['times'])-1] if q==2 else list(range(len(reference['times'])))
  expected=[reference['times'][i] for i in ids]
  valid=(x.get('validation',{}).get('valid') is True and timebits(x['actual_output_times'])==timebits(expected)
    and len(x['states'])==q and all(len(y)==x['n'] and all(math.isfinite(z) for z in y) for y in x['states'])
    and bits([x['states'][0]])==bits([reference['states'][0]]) and x['native_final_t']==x['T'])
  check(key+':independent_grid_state_validation',valid)
  errors=[math.hypot(*(a-b for a,b in zip(y,reference['states'][i])))/max(math.hypot(*reference['states'][i]),1e-30) for y,i in zip(x['states'],ids)]
  x['_independent_error']={'E':max(errors),'endpoint':errors[-1],'reference_proxy':reference['reference_proxy'],'scope':'endpoints' if q==2 else 'frozen12'}
  phases=x['phases'];cost=phases['integration_api']['seconds']+phases['post_output']['seconds']+(phases['caller_setup']['seconds'] if life=='fresh' else 0)
  check(key+':phase_sum',math.isclose(cost,x['solver_call_seconds'],rel_tol=1e-13,abs_tol=1e-15))
  if mode=='plain':check(key+':no_detailed_instrumentation',x['callback_profile'] is None and x['allocation_profile'] is None)
  elif mode=='callbacks':
   c=x['callback_profile'];check(key+':exclusive_callback_accounting',c['exclusive_accounting_valid'] and c['driver_and_observer_residual_seconds']>=0)
   if arm.startswith(('ark43','k1','reset')):
    check(key+':rhs_timer_reset_and_work',c['callbacks']['explicit_rhs']['calls']==x['work']['rhs_calls'])
    check(key+':linear_solve_wrapper_work',c['callbacks']['solve_shifted']['calls']==x['work']['linear_solves'])
  else:
   a=x['allocation_profile'];check(key+':allocator_scope',a['foreign_allocation_calls'] is None and a['peak_live_bytes'] is None and a['integration_api']['allocation_failures']==0)
   check(key+':real_allocator_nonzero',sum(a['integration_api'][f] for f in ['alloc_calls','alloc_zeroed_calls','realloc_calls'])>0)
  if life=='reuse':
   re=x['reuse_receipt'];p=re['prime'];check(key+':same_backend_prime',re['cache']['same_workspace_and_backend'] and re['prime_state_bits_equal'] and bits(p['states'])==bits(x['states']) and timebits(p['actual_output_times'])==timebits(x['actual_output_times']))
   check(key+':prime_order',0<=re['prime_started_seconds']<=re['prime_finished_seconds']<=re['measured_started_seconds']<=re['measured_finished_seconds'])
  return x
 def parity(a,b,name,work=True):
  ok=a.get('status')==b.get('status')=='success'
  if ok:ok=timebits(a['actual_output_times'])==timebits(b['actual_output_times']) and bits(a['states'])==bits(b['states'])
  if ok and work:ok=a['work']==b['work'] and all(a[k]==b[k] for k in ['attempts','accepted','rejected'])
  check(name,ok)
 # Exact frozen IVP identity, including float bit patterns.
 for case in ['H01','H04','H08','IMEX-1']:
  f=invoke([str(BIN),'fixture',case],'fixture_'+case)
  old=json.loads((ROOT/'research/vigilode_rdi/dense_repair_20261204/fixture_identity'/f'{case}.json').read_text())
  check('fixture_'+case,numeric_tree(f)==numeric_tree(old))
 for q in [2,12]:
  arms=['ark43-full','ark43-sampled']+(['ark43-endpoints'] if q==2 else [])
  for arm in arms:
   plain=run('H01',arm,q)
   for mode in ['callbacks','allocation']:parity(plain,run('H01',arm,q,mode),f'instrumentation_parity:{arm}:q{q}:{mode}')
  full=run('H01','ark43-full',q)
  for arm in arms[1:]:parity(full,run('H01',arm,q),f'storage_policy_parity:{arm}:q{q}')
 for arm in ['ark43-full','ark43-sampled','ark43-endpoints']:
  q=2 if arm=='ark43-endpoints' else 12
  warm=run('H01',arm,q,life='reuse');parity(run('H01',arm,q),warm,'reuse_values:'+arm,work=False)
  for mode in ['callbacks','allocation']:parity(warm,run('H01',arm,q,mode,life='reuse'),'reuse_instrumentation:'+arm+':'+mode)
 for arm in ['k1-sampled','reset-sampled']:
  plain=run('H04',arm,tol='1e-6')
  for mode in ['callbacks','allocation']:parity(plain,run('H04',arm,mode=mode,tol='1e-6'),'krylov_instrumentation:'+arm+':'+mode)
 for life in ['fresh','reuse']:
  plain=run('IMEX-1','ark43-sampled',life=life)
  parity(plain,run('IMEX-1','ark43-sampled',mode='allocation',life=life),'foreign_backend_rust_allocator_scope:'+life)
 for arm in ['dopri-clipped','dopri-sampled']:
  plain=run('H01',arm);parity(plain,run('H01',arm,mode='callbacks'),'dopri_callback_parity:'+arm)
 for arm in ['rodas-sequential-full','rodas-sequential-sampled','rodas-fast-full','rodas-prepared-full']:
  plain=run('H01',arm)
  parity(plain,run('H01',arm,mode='callbacks'),'rodas_callback_parity:'+arm)
 parity(run('H01','rodas-sequential-full'),run('H01','rodas-sequential-sampled'),'sequential_retention_parity')
 p=run('H01','rodas-prepared-full',life='reuse');parity(run('H01','rodas-prepared-full'),p,'prepared_reuse_state_parity',work=False)
 parity(p,run('H01','rodas-prepared-full',life='reuse',mode='allocation'),'prepared_reuse_allocator_parity')
 # Unsupported scope is a negative record, not silently reconstructed reuse.
 bad=invoke([str(BIN),'run','H04','k1-sampled','1e-6','12','plain','reuse'],'refuse_krylov_reuse')
 check('unsupported_krylov_reuse_is_recorded',bad.get('status')=='typed_failure' and 'reuse is scoped' in bad.get('message',''))
 plain_entry=(ROOT/'crates/vigilode/examples/rdi_profile.rs').read_text();alloc_entry=(ROOT/'crates/vigilode/examples/rdi_profile_alloc.rs').read_text()
 check('separate_allocator_entry','#'+'[global_allocator]' not in plain_entry and '#'+'[global_allocator]' in alloc_entry)
 check('binary_inputs_unchanged',all(sha(Path(p))==h for p,h in binary_before.items()))
 summary={'schema':'api-profile-focused-checks-v1','checks':checks,'passed':sum(c['pass'] for c in checks),'failed':sum(not c['pass'] for c in checks),'native_invocations':len(calls),'binary_sha256':binary_before,'processes':calls,'wall_seconds':time.monotonic()-start,
  'scope':'semantic, instrumentation, reuse, fixture and allocation checks only; timings diagnostic and not a speed ranking',
  'rows':[{k:v for k,v in x.items() if k not in ['states','reuse_receipt']} for x in rows.values()]}
 dump(out/'RESULT.json',summary)
 print(json.dumps({k:summary[k] for k in ['passed','failed','native_invocations','wall_seconds']}))
 for c in checks:
  if not c['pass']:print(json.dumps(c))
 return 0 if not summary['failed'] else 1
if __name__=='__main__':sys.exit(main())
