"""Independent identity and finite error-matching audit of the frozen campaign."""
from pathlib import Path
import json,hashlib,subprocess as S,collections,re,math,os
from fractions import Fraction as F
N=Path(__file__).resolve().parent;R=N.parents[2];O=N/'campaign01'
def rd(p):return json.loads(Path(p).read_text())
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def put(p,x):Path(p).write_text(json.dumps(x,indent=2,ensure_ascii=False,allow_nan=False)+'\n')
c=collections.Counter()
def ck(x,k):
 assert x,k;c[k]+=1
p=rd(N/'PROTOCOL.json');f=rd(N/'FROZEN_SCOPE.json');lock=rd(N/'INPUT_LOCK.json');e=rd(O/'RESULTS.json')
ck(e['status']=='CAMPAIGN_FINISHED','actual campaign returned')
ck(sha(N/'PROTOCOL.json')==f['protocol_sha256']==lock['protocol_sha256'],'protocol frozen')
ck(sha(N/'FROZEN_SCOPE.json')==lock['scope_sha256'],'scope frozen')
ck(f['validation_lock_sha256']==sha(R/'docs/ssot/vigilode-r2-20261201/VALIDATION_LOCK.json'),'original lock')
ck(len(f['rows'])==91 and sum(x['cohort']!='general_fine_diagnostic'for x in f['rows'])==70,'full denominator')
ck(sum(x['status']=='PENDING_SELECTED_SCOPE'for x in f['rows'])==4,'predeclared cohort')
for row in lock['files']:
 b=S.check_output(['git','show',lock['base']+':'+row['path']],cwd=R)
 ck(hashlib.sha256(b).hexdigest()==row['sha256'],'historical input identity')
# Verify the exact fixture and native runner sources before worktree cleanup.
A=N/'ARM_SOURCES';A.mkdir(exist_ok=False)
builds={}
tests=collections.Counter()
for role in ('rc2','current'):
 d=N/('build_'+role);b=rd(d/'EXECUTION.json')
 ck(b['status']=='PASS_EXECUTION' and b['inputs_unchanged'],'fresh build completion')
 ck(sha(b['exe'])==b['binary_sha256'],'actual executable')
 for k,h in b['outputs'].items():ck(sha(d/k)==h,'build log identity')
 for k,h in b['input_hashes'].items():ck(sha(Path(b['worktree'])/k)==h,'build source identity')
 for name in ('tests_build','example_build'):
  arts=[json.loads(x)for x in (d/(name+'.stdout')).read_text().splitlines()if x.startswith('{')]
  ns=[x for x in arts if x.get('reason')=='compiler-artifact' and x['target']['name'] in ('rodas5p_core','rodas5p_krylov','rodas5p_integrators','vigilode')]
  ck(len(ns)==4 and all(not x['fresh'] and x['manifest_path'].startswith(b['worktree']+'/')for x in ns),'all four native artifacts fresh in both builds')
 for t in b['tests']:
  ck(t['exit']==0,'actual test exit')
  s=(d/(t['label']+'.stdout')).read_text();m=re.search(r'test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored;',s)
  ck(m is not None and int(m[2])==int(m[3])==0,'actual test result')
  tests[role]+=int(m[1])
 src='crates/vigilode/examples/r2_n06_sphere.rs';fixture='crates/vigilode/tests/uc_sphere_problems/mod.rs'
 for path,name in [(src,role+'_sphere_runner.rs.txt'),(fixture,role+'_uc_sphere_problems.rs.txt')]:
  v=(Path(b['worktree'])/path).read_bytes();(A/name).write_bytes(v);ck(sha(A/name)==b['input_hashes'][path],'archived exact arm source')
 builds[role]={'commit':b['commit'],'tree':b['tree'],'binary_sha256':b['binary_sha256'],'inputs':len(b['input_hashes']),'source_sha256':sha(A/(role+'_sphere_runner.rs.txt')),'fixture_sha256':sha(A/(role+'_uc_sphere_problems.rs.txt'))}
ck(tests=={'rc2':5,'current':71},'76 tests')
ck(builds['rc2']['fixture_sha256']==builds['current']['fixture_sha256'],'identical model source bytes')
ck(builds['rc2']['binary_sha256']!=builds['current']['binary_sha256'],'distinct arm executables')
for x in rd(N/'RC2_ARCHIVE_CHECK.json')['checked_files']:ck(x['status']=='EQUAL','RC2 package source byte equality')
# Each actual solver invocation has raw output identity, and no duplicate
# or unregistered calibration/timing row.
rec={r['label']:r for r in e['records']};ck(len(rec)==len(e['records'])==e['total_invocations'],'unique process ledger')
for r in rec.values():
 if r['status']=='NODE_CAP_NOT_RUN':continue
 ck(sha(O/r['stdout'])==r['stdout_sha256'] and sha(O/r['stderr'])==r['stderr_sha256'],'raw process log identity')
 if r['status']=='TIMEOUT':ck(r['exit']==124 and r['wall_seconds']<=121,'actual bounded timeout')
 if r['status']=='RETURNED':ck(r['exit']==0,'returned process exit')
 if 'binary_sha256'in r['meta']:
  role='rc2'if r['meta']['arm']=='RC2'else'current';ck(r['meta']['binary_sha256']==builds[role]['binary_sha256'],'run binary identity')
keys={(r['meta']['nt'],r['meta']['np'],r['meta']['rtol'],r['meta']['arm'])for r in rec.values()if r['kind']=='calibration'}
ck(len(keys)==12 and keys=={(nt,np,t,a)for nt,np in [(64,128),(96,192)]for t in (1e-4,1e-6)for a in ('candidate','RC2','P1')},'complete nominal calibration population')
def data(label):
 r=rec[label];return rd(O/r['stdout'])if r['status']=='RETURNED'else None
def rat(x):return F.from_float(float(x))
def exact_error(y,ref):
 return max(abs(rat(a)-rat(b))/(rat(.001)+abs(rat(b)))for a,b in zip(y,ref))
refs={}
for nt in (64,96):
 s=data('source_candidate_'+str(nt));b=data('source_RC2_'+str(nt))
 ck(s==b and len(s['y0'])==nt*int(s['np']),'actual source probes equal')
 rr=[data(f'ref_{nt}_{i}')for i in range(3)]
 if all(x is not None for x in rr):
  y=rr[1]['endpoint'];d=max(exact_error(x['endpoint'],y)for x in rr)
  ck(all(x['actual_source_parity'] and x['t']==[.2]for x in rr),'independent reference success')
  ck(abs(float(d)-e['reference_summary'][str(nt)]['proxy'])<1e-14,'exact represented empirical reference disagreement')
  refs[nt]=(y,d)
rows=[];qual=0;negative_factor=[]
for r in e['rows']:
 nt,np,t=r['nt'],r['np'],r['target'];key=(nt,np,t)
 rr={}
 for arm in ('candidate','RC2','P1'):
  q=r['arms'][arm];z=data(q['calibration'])
  if z is not None and z['result'].get('success'):
   v=z['result'];ck(v['t'][-1]==.2 and len(v['endpoint'])==nt*np,'complete endpoint')
   ck(v['attempts']==v['accepted']+v['rejected'],'attempt ledger')
   ck(v['callback_rhs']==v['counters']['rhs_calls'] and v['callback_jvp']==v['counters']['jvp_calls'],'callback counters')
   if arm=='candidate':
    ck(v['counters']['direct_factorizations']==v['attempts'] and v['counters']['direct_solve_calls']==8*v['attempts'],'actual factor/solve per attempt')
   if nt in refs:
    y,d=refs[nt];val=exact_error(v['endpoint'],y);rr[arm]=(max(F(0),val-d),val+d)
    ck(abs(float(val)-q['error'])<1e-14,'exact represented achieved error')
  if arm=='candidate':
   a=data(r['allocation_call'])
   ck(a is not None and z is not None and a['result']==z['result'],'allocation run matches calibration')
   ck(a['allocation']['alloc']+a['allocation']['realloc']>0,'complete call nonzero alloc')
 for arm,q in r['comparisons'].items():
  if 'candidate'in rr and arm in rr:
   x,y=rr['candidate'];a,b=rr[arm];d=refs[nt][1]
   yes=a>0 and x/b>=F(4,5) and y/a<=F(5,4) and max(y,b)<=rat(t) and d<=rat(t)/100
   ck(yes==q['matched'],'independent exact empirical matching classification')
  else:ck(not q['matched'],'missing endpoints/reference not matched')
  if q.get('timing_status')=='COMPLETE':
   ck(len(q['timing_warmups'])==3 and len(q['timing_blocks'])==30,'actual complete paired repetitions')
   ck(all(min(x.values())>0 for x in q['timing_blocks']),'positive paired time')
 rows.append({'nt':nt,'np':np,'target':t,'exact_empirical_bands':{a:[str(x),str(y)]for a,(x,y)in rr.items()},'comparisons':r['comparisons']})
for nt in (64,96):
 r=data('factor_candidate_'+str(nt));ck(r is not None and len(r['records'])==3,'warm factor diagnostic complete')
 for v in r['records']:
  a=v['allocation'];ck(v['finite'] and v['counters']['direct_factorizations']==1,'actual factor success')
  ck(a['alloc']>0 and a['requested_bytes']>0,'warm factor allocation counterexample')
  negative_factor.append({'nt':nt,'np':r['np'],'h':v['h'],'allocation':a})
ck(len(negative_factor)==6,'both grids all shift probes')
# Independently confirm old spatial authority.
orig=rd(R/'research/vigilode_v03/N12/ORIGINAL_FAILURES.json')
for x in orig['identities']:ck(sha(R/x['path'])==x['sha256'],'unchanged original spatial source')
status=collections.Counter(r['status']for r in rec.values())
put(N/'INDEPENDENT_AUDIT.json',{'status':'PASS_SCOPED_AUDIT','assertions':sum(c.values()),'checks':dict(c),'native_tests':dict(tests),'builds':builds,'calibration_cases':len(keys),'process_statuses':dict(status),'independent_exact_empirical_match':rows,'warm_factor_counterexamples':negative_factor,'scope':'Audit of represented endpoint arithmetic, raw identity and actual execution; not a rigorous global reference certificate or all-worker allocation PASS.'})
print('audit',sum(c.values()),'tests',tests,'calibration',len(keys),'statuses',status,flush=True)
