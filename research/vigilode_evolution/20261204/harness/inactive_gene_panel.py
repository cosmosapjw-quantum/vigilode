#!/usr/bin/env python3
"""Execute two preserved mutation implementations on identical fixed inputs."""
import hashlib, importlib.util, json, pathlib, subprocess, sys

ROOT=pathlib.Path(__file__).resolve().parents[4]
sys.path.insert(0,str(ROOT/'tools/mathharness_vigilode'))
HERE=ROOT/'research/vigilode_evolution/20261204/harness/inactive_gene_panel'
VERSIONS={
 'before':ROOT/'research/vigilode_evolution/20261204/harness/versions/evolution_v1_0.py',
 'after':ROOT/'tools/vigilode_evolution/evolution.py',
}
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def ref(p):return {'path':str(p.relative_to(ROOT)),'sha256':sha(p)}
def write(p,d):
 with p.open('x') as f:json.dump(d,f,ensure_ascii=False,indent=2,allow_nan=False);f.write('\n')
def main():
 HERE.mkdir(exist_ok=False)
 modules={}
 for side,p in VERSIONS.items():
  spec=importlib.util.spec_from_file_location('mutation_'+side,p)
  m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);modules[side]=m
 panel=[];refs=[ref(pathlib.Path(__file__)),*[ref(p) for p in VERSIONS.values()]]
 for case,sweeps,expected in [('inactive_zero_sweep',0,'REFUSE'),('active_one_sweep',1,'ACCEPT')]:
  cfg={'caps':{'waves':1,'proposals_per_wave':2},'seed':20261204,
       'waves':[{'grammars':['RESIDUAL_LIFT'],'purpose':'fixed semantic alias control'}],
       'grammars':[{'id':'RESIDUAL_LIFT','seed':{'family':'RESIDUAL_LIFT','parameters':{'sweeps':sweeps,'relaxation':'1'}},
        'axes':{'relaxation':['1/2','3/4']},'equations':['K <- K + omega deltaK, repeated sweeps times'],
        'module_ports':['crates/vigilode-coupled/src/residual_first.rs'],
        'obligations':['An inactive parameter is not a distinct algorithm.'],
        'inactive_parameters':[{'when':{'sweeps':0},'ignore':['relaxation']}]}]}
  inp=HERE/(case+'.input.json');write(inp,cfg);refs.append(ref(inp))
  row={'case':case,'expected':expected,'split':'diagnostic','input':ref(inp)}
  for side,m in modules.items():
   before=sha(VERSIONS[side]);result=m.proposals(cfg,1)
   assert before==sha(VERSIONS[side])
   out=HERE/(case+'.'+side+'.json')
   write(out,{'case':case,'input_sha256':sha(inp),'source_sha256':before,
              'outcome':'ACCEPT' if result['proposals'] else 'REFUSE',
              'meaning':'ACCEPT means counted as an executable-candidate proposal, not scientifically valid.',
              'actual_result':result})
   refs.append(ref(out));row[side+'_output']=ref(out)
  panel.append(row)
 event={'harness':'mutation','split':'diagnostic','before_version':'1.0.0','after_version':'1.1.0',
        'before_source':sha(VERSIONS['before']),'after_source':sha(VERSIONS['after']),
        'reason':'C9 found zero-sweep relaxation edits counted as different algorithms; implement declared conditional identities.',
        'evidence':refs,'paired_panel':panel,'native_trials':0,'performance_updates':0,
        'limits':'Two finite recipe controls, not generic semantic equivalence or solver performance.'}
 eventpath=HERE/'CHANGE.json';write(eventpath,event)
 witness={'kind':'implementation','case':'zero_sweep_relaxation','split':'diagnostic',
          'assertion':'A relaxation-only edit with zero residual sweeps changes no executed correction.',
          'observed':'Version1.0 counts two aliases;1.1 counts zero, while preserving both sweeps1 proposals.',
          'implication':'Remove these aliases from implementation budget and distinct-algorithm counts.',
          'source_identity':sha(VERSIONS['before']),'evidence':refs}
 witnesspath=HERE/'WITNESS.json';write(witnesspath,witness)
 for cmd,inp,ledger in [('change',eventpath,'harness_changes.jsonl'),('witness',witnesspath,'witnesses.jsonl')]:
  argv=[sys.executable,'-B',str(VERSIONS['after']),cmd,str(inp),'--ledger','research/vigilode_evolution/20261204/harness/'+ledger]
  r=subprocess.run(argv,cwd=ROOT,capture_output=True,timeout=20)
  (HERE/(cmd+'.stdout')).write_bytes(r.stdout);(HERE/(cmd+'.stderr')).write_bytes(r.stderr)
  write(HERE/(cmd+'.receipt.json'),{'argv':argv,'exit_code':r.returncode,'stdout_sha256':hashlib.sha256(r.stdout).hexdigest(),'stderr_sha256':hashlib.sha256(r.stderr).hexdigest()})
  if r.returncode:raise RuntimeError(r.stderr.decode())
  print(cmd,r.stdout.decode())
 print('actual panel complete; native_trials=0; performance_updates=0')
if __name__=='__main__':main()
