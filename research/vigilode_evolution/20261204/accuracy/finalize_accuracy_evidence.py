from pathlib import Path
import datetime,hashlib,json,re
root=Path('/home/cosmosapjw/worktrees/vigilode-coevolution-20261204')
base=root/'research/vigilode_evolution/20261204/accuracy'
def read(p):return json.loads((base/p).read_text())
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
# Repair Markdown math delimiters lost by the transport string, without changing content.
p=base/'REPORT_KO.md';s=p.read_text()
s=s.replace('\n[\n','\n$$\n').replace('\n]\n','\n$$\n')
pairs=[
('transformed stage 좌표 (U=','transformed stage 좌표 $U='),
('Gamma K), dense 행 (d_r=','Gamma K$, dense 행 $d_r='),
('U_j)에 대해','U_j$에 대해'),
('endpoint 항등식은 (p(0)=y_n), (p(1)=y_{n+1})이고,','endpoint 항등식은 $p(0)=y_n$, $p(1)=y_{n+1}$이고,'),
]
# Only display blocks are required for the equations; retain readable inline text if unmatched.
for a,b in pairs:s=s.replace(a,b)
p.write_text(s)
final_run=read('off_parity_final/RUN.json');green=read('GREEN_003/RESULT.json')
files=green['inputs_after'].keys()
actual={f:sha(root/f) for f in files}
assert all(h==final_run['source_after'][f] for f,h in actual.items())
source_map={'base_commit':read('SOURCE_MAP.json')['base_commit'],'status':'frozen after final C9 guard and final Off parity','files':[{'path':f,'sha256':actual[f]} for f in sorted(actual)],'authority_unchanged':[]}
for record in read('SOURCE_MAP.json')['files']:
    if record['path'] in ['RDI_SSOT.json','docs/ssot/vigilode-rdi-20261203/VALIDATION.md']:
        h=sha(root/record['path']);source_map['authority_unchanged'].append({'path':record['path'],'base_sha256':record['sha256'],'final_sha256':h,'unchanged':h==record['sha256']})
assert all(x['unchanged'] for x in source_map['authority_unchanged'])
source_map['map_content_sha256']=hashlib.sha256(json.dumps(actual,sort_keys=True,separators=(',',':')).encode()).hexdigest()
(base/'FINAL_SOURCE_MAP.json').write_text(json.dumps(source_map,indent=2)+'\n')
logs=(base/'C9_GREEN_001/native.log').read_text()
pr=[];nonlinear=None;quintic=None
for line in logs.splitlines():
    for key in ['C8_PR_SWEEP','C8_NONLINEAR_REJECTION','C8_QUINTIC_LOCAL']:
        marker=key+' '
        if marker in line:
            payload=json.loads(line.split(marker,1)[1])
            if key=='C8_PR_SWEEP':pr.extend(payload)
            elif key=='C8_NONLINEAR_REJECTION':nonlinear=payload
            else:quintic=payload
assert len(pr)==6 and nonlinear and quintic
selected=[]
counts={'api_policy_contracts':11,'a2_backend_and_probe_contracts':7,'prepared_client_interior_contracts':2,'fast_dense_contracts':8}
for rec in green['records']:
    if rec['kind']=='native' and rec['target'] in counts:
        assert rec['exit_code']==0
        selected.append({'suite':rec['target'],'passed_cases':counts[rec['target']],'receipt':'GREEN_003/RESULT.json','binary_sha256':rec['binary_sha256'],'log_sha256':rec['log_sha256']})
c9=read('C9_GREEN_001/RESULT.json')
assert c9['native_exit']==0 and c9['passed_13']
selected.append({'suite':'prepared_sparse_interior_contracts','passed_cases':13,'receipt':'C9_GREEN_001/RESULT.json','binary_sha256':c9['binary_sha256'],'log_sha256':c9['log_sha256']})
assert sum(x['passed_cases'] for x in selected)==41
stages=[
('C1','Baseline source contract frozen;3/3 meaningful existing-API RED failures','SOURCE_MAP.json;RED.json;RED.log'),
('C2','Actual caller/ownership map read; explicit-control opt-in and recovering helper selected','THEORY_ACCURACY.md R9;C9_REVIEW.md'),
('C3','Units/sign/W transport and unchanged max controller formula derived','THEORY_ACCURACY.md R3-R8;MATH_CHECK.json'),
('C4','Offline -j2 builds; native120s/8GiB and numeric threads1; cost timing serialized','GREEN_002/RESULT.json;C9_GREEN_001/RESULT.json;off_parity_final/RUN.json'),
('C5','Native auxiliary solve/control, truthful stats, safe cache restoration, wrapper admission implemented','FINAL_SOURCE_MAP.json'),
('C6','41 unique focused contract cases passed across final-production-source runs','C9_GREEN_001/RESULT.json;GREEN_003/RESULT.json'),
('C7','Exact sin, exact zero/exp, failure partial prefix and general-dense reference checked','C9_GREEN_001/native.log;crates/vigilode/tests/prepared_sparse_interior_contracts.rs'),
('C8','3tol PR endpoint/dense/work sweep, nonlinear2 rejection witness, local h^5 witness executed','C9_GREEN_001/native.log'),
('C9','Independent parent review plus actual separable finding repair; corrected meaningful RED/GREEN and historical Off parity','C9_REVIEW.md;C9_RED_002/RESULT.json;off_parity_final/COMPARISON.json'),
('C10','Failure/success/raw/binary/source evidence preserved; integration handoff to root','REPORT_KO.md;RESULT.json;FINAL_SOURCE_MAP.json')
]
result={'unit':'VigilODE accuracy lane / prepared sparse interior semantics and recovery','base_commit':source_map['base_commit'],'evidence_status':'implementation-verified for bounded contract; no default/G0/promotion claim','completed_kst':datetime.datetime.now(datetime.timezone(datetime.timedelta(hours=9))).isoformat(),
'theory':{'stages':'R1-R10','record':'THEORY_ACCURACY.md','finite_math':'MATH_CHECK.json','independent_symbolic':'../SYMBOLIC_CHECK.json','primary_reference':'https://doi.org/10.1007/s10543-023-00967-x'},
'coding_stages':[{'stage':a,'actual_work':b,'evidence':c} for a,b,c in stages],
'tests':{'unique_passed_cases':41,'basis':'13 final focused cases plus28 other cases on identical final production source; not one retroactive monolithic41-test result','suites':selected},
'red':{'prepared':'RED.json','prepared_failure_count':3,'separable':'C9_RED_002/RESULT.json','separable_semantic_red':read('C9_RED_002/RESULT.json')['semantic_red']},
'preserved_nonsemantic_failures':[{'artifact':'GREEN_001.json','class':'test compile error:Option.is_err, repaired to is_none'},{'artifact':'C9_RED.json;GREEN_003/RESULT.json','class':'fixture setup error:periodic_box requires2D/3D, corrected2D; not semantic RED'},{'artifact':'off_parity/COMPARISON.json','class':'comparison field selection included3 timers; corrected comparator retains numerical/work scope'}],
'numerical_checks':{'pr_sweep':pr,'nonlinear_rejection':nonlinear,'quintic_local':quintic,'dense_reference_max_difference_threshold':2e-11},
'off_parity':{'receipt':'off_parity_final/RUN.json','comparison':read('off_parity_final/COMPARISON.json'),'binaries':[{k:r[k] for k in ['label','binary_sha256','stdout_sha256']} for r in final_run['native']]},
'final_source_map':'FINAL_SOURCE_MAP.json','source_map_content_sha256':source_map['map_content_sha256'],
'remaining_limits':['sampled midpoint indicator is not a uniform/global error bound','Unsupported PreparedSparse Enforce and separable non-Off are typed refusals','caller owns semantic sparse-pattern identity','cache preservation covers ordinary Result returns, not panic/abort/termination','public by-value legacy signature still consumes client on Err; cache uses recovering helper','identity-mass sparse-JVP scope; no arbitrary client opt-in or DAE extension','accuracy costs more work; no matched-error speed claim or originalG0/default promotion'],
'publication':'child has not committed/pushed; parent owns integration, backup, push and remote verification'}
(base/'RESULT.json').write_text(json.dumps(result,indent=2,ensure_ascii=False)+'\n')
manifest={'root':'research/vigilode_evolution/20261204/accuracy','files':[]}
for p in sorted(base.rglob('*')):
    if p.is_file() and p.name!='ARTIFACTS.json':
        manifest['files'].append({'path':str(p.relative_to(base)),'sha256':sha(p),'bytes':p.stat().st_size})
(base/'ARTIFACTS.json').write_text(json.dumps(manifest,indent=2)+'\n')
print(json.dumps({'unique_passed':41,'source_map_sha256':source_map['map_content_sha256'],'artifact_count':len(manifest['files']),'authority_unchanged':all(x['unchanged'] for x in source_map['authority_unchanged'])}))
