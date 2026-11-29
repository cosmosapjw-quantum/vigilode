"""Reduce actual qualification logs. Preserve failing finite-ladder tests."""
import json, pathlib, sys, re, collections, struct, hashlib, tarfile, subprocess, tomllib
b=pathlib.Path(sys.argv[1]);out=pathlib.Path(sys.argv[2])
root=pathlib.Path(__file__).resolve().parents[2]
old=b.parent/'20261129-vr5b-structured-endpoint'
prev=root/'docs/vigilode_vr5b_structured_endpoint_20261129/RUN_MANIFEST.json'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
assert sha(old/'math.log')==json.loads(prev.read_text())['raw_evidence']['math.log']['sha256']
def read(p):
 a=collections.defaultdict(list)
 for l in p.read_text().splitlines():
  if l.startswith('VR5B_'):
   tag,v=l.split(' ',1);a[tag].append(json.loads(v))
 return a
def bits(a,b):
 if type(a)!=type(b):return False
 if isinstance(a,float):return struct.pack('<d',a)==struct.pack('<d',b)
 if isinstance(a,list):return len(a)==len(b) and all(bits(x,y)for x,y in zip(a,b))
 if isinstance(a,dict):return a.keys()==b.keys() and all(bits(a[k],b[k])for k in a)
 return a==b
a=read(old/'math.log');z=read(b/'parity.log');assert a.keys()==z.keys()
parity={}
for k in sorted(a):
 if k in ['VR5B_COLOR','VR5B_LAWSON']:
  key=lambda x:tuple((i,x[i])for i in sorted(x)if i not in ('ns','result','parity'))
  zz={key(x):x for x in z[k]};assert len(zz)==len(a[k])==len(z[k])
  v=[bits(x['result'],zz[key(x)]['result'])for x in a[k]]
 else:
  assert len(a[k])==len(z[k]);v=[bits(x,y)for x,y in zip(a[k],z[k])]
 parity[k]={'records':len(v),'bit_equal':sum(v)}
 assert all(v)
assert parity['VR5B_COLOR']['records']==72 and parity['VR5B_LAWSON']['records']==162
def count(p):
 v=[tuple(map(int,x))for x in re.findall(r'test result: (?:ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored',p.read_text())]
 return {'binaries':len(v),'passed':sum(x[0]for x in v),'failed':sum(x[1]for x in v),'ignored':sum(x[2]for x in v)}
tests={f.stem.removeprefix('test_'):count(f)for f in sorted(b.glob('test_*.log'))}
total={k:sum(v[k]for v in tests.values())for k in ['binaries','passed','failed','ignored']}
assert total=={'binaries':61,'passed':315,'failed':3,'ignored':4}
pkg=count(b/'package_tests.log');assert pkg=={'binaries':6,'passed':19,'failed':0,'ignored':0}
fail={}
for l in (b/'test_rodas5p-integrators.log').read_text().splitlines():
 if l.startswith('V11_QUAL '):
  j=json.loads(l.split(' ',1)[1]);rows=j['data'].get('rows',[])
  if j['test'] in ['c1_cartesian_helmholtz_convergence','c7_reaction_truncation','c2_sphere_convergence']:
   if j['test']=='c2_sphere_convergence':
    p=[x for x in rows if not x['band_pass']];r=[q for x in rows for q in x['band_orders']]
   else:
    p=[x for x in rows if not x['pass']];r=[q for x in rows for q in x['orders']]
   fail[j['test']]={'min_order':min(r),'threshold':1.9,'failed_rows':p,'original_contract_status':'FAIL'}
assert len(fail)==3
time={k:json.loads(v)for k,v in re.findall(r'TIME_AWARE a=(\d+) errors=(\[.*?\])',(b/'package_tests.log').read_text())}
assert len(time)==3 and all(v[-1]<1e-7 for v in time.values())
m=json.loads((b/'PACKAGE_MANIFEST.json').read_text())
assert sha(b/m['archive'])==m['sha256']
with tarfile.open(b/m['archive']) as t:
 files={f.name.removeprefix('vigilode-scoped/'):hashlib.sha256(t.extractfile(f).read()).hexdigest()for f in t.getmembers() if f.isfile()}
assert files==m['members']
assert all(sha(b/'package_check/vigilode-scoped'/f)==h for f,h in files.items())
assert (b/'package_quickstart.log').read_text().strip()=='SCOPED_ENDPOINT_QUICKSTART_OK'
out.write_text(json.dumps({'regression':tests,'total':total,'historical_spatial_failures':fail,'parity':parity,'exact_time_aware_errors':time,'package_tests':pkg,'package':{k:v for k,v in m.items()if k!='members'},'package_members':len(files),'production':'HOLD','original_G0':'NOT_REQUALIFIED','scoped_source_rc':'BUILD_AND_SELECTED_CONTRACTS_VERIFIED_OWNER_SCOPE_ACCEPTANCE_REQUIRED'},indent=2,allow_nan=False)+'\n')
print('REGRESSION',total,'package',pkg,'parity',parity)
print('PRESERVED',[(k,v['min_order'])for k,v in fail.items()])
