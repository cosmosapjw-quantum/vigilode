"""Finite proposal stream. Raw IDs are the existing MathHarness canonical IDs."""
import json,sys,itertools,hashlib
from pathlib import Path
from collections import Counter
from copy import deepcopy
HOME=Path(__file__).resolve().parent
ROOT=HOME.parents[2]
H=ROOT/'tools/mathharness_vigilode'
sys.path.insert(0,str(H))
from mathharness_vigilode import search
from mathharness_vigilode.evidence import identity,canonical,sha_file
def require(v,why):
    if not v: raise ValueError(str(why))
def grammars():
    gs=json.loads((H/'MUTATION_GRAMMARS.json').read_bytes())
    seen=set()
    for group,g in gs.items():
        if not isinstance(g,dict) or 'axes' not in g: continue
        keys=sorted(g['axes'])
        for values in itertools.product(*(g['axes'][k] for k in keys)):
            recipe=deepcopy(g['seed'])
            recipe['parameters'].update(zip(keys,values))
            rid=search.recipe_id(recipe)
            require(rid not in seen,rid)
            seen.add(rid)
            projected=deepcopy(recipe)
            p=projected['parameters']
            if group=='FrgCurrentW':
                if not p['transpose_adaptive_tol']: del p['stage_safety']
                if p['poly_degree']==1: del p['contraction_gate']
            yield dict(group=group,recipe=recipe,recipe_id=rid,conditional_key=identity(projected),
                       binding='native_probe' if group=='FrgCurrentW' else 'proposal_only')
def agenda():
    # Prior schedules exploration. No derived performance labels.
    jobs=[]
    for path in itertools.product(('DOPRI5','RODAS5P','ARK43'),repeat=3):
        r=dict(family='serial_equal_thirds',parameters=dict(path=path))
        jobs.append(dict(recipe_id=identity(r),recipe=r,legality='exploratory',
            implementation=sha_file(ROOT/'crates/vigilode/examples/rdi_h1/algebra.rs'),
            baseline_implementation='three_equal_homogeneous_steps',
            prior=dict(log_gain=0,uncertainty=len(set(path))/3,basis='diversity only')))
    plan=search.select(jobs,[],[dict(scope='dev',case=k) for k in ['noncommuting','nonlinear','nonnormal']],6)
    require(plan['actual_budgeted_choice'] and len(plan['selected'])==6,'budget')
    return plan
def inventory():
    paths=sorted((ROOT/'crates').glob('*/src/**/*.rs'))
    require(len(paths)==398,'source count changed, renew candidate registry')
    for path in paths:
        require(not path.is_symlink() and not any(x in str(path.relative_to(ROOT)).lower() for x in ('holdout','confirmatory')),'scope')
        data=path.read_bytes()
        yield dict(path=str(path.relative_to(ROOT)),sha256=hashlib.sha256(data).hexdigest(),
                   git_blob=hashlib.sha1(b'blob '+str(len(data)).encode()+b'\0'+data).hexdigest())
def cross():
    # Project only G1.restart. Do not relabel a partial projection as G1.
    gs=list(grammars())
    restarts=sorted({r['recipe']['parameters']['restart'] for r in gs if r['group']=='G1'})
    for restart in restarts:
        for v in gs:
            group=v['group']
            p=v['recipe']['parameters']
            if not (group=='FrgCurrentW' or (group=='G3' and p['refresh']=='current_W' and
                    p['recycle']=='within_attempt' and p['combine']=='none')): continue
            args=dict(kind='current',group=group,base=v['recipe_id'],restart=restart,params=p)
            yield dict(id=identity(args),**args)
        for group in ['reuse','default']:
            args=dict(kind='current',group=group,restart=restart)
            yield dict(id=identity(args),**args)

def materialize(d):
    d.mkdir(parents=True,exist_ok=True)
    plan=agenda()
    (d/'selection.json').write_bytes(canonical(plan)+b'\n')
    for name,items in [('grammar',grammars()),('sources',inventory())]:
        (d/(name+'.jsonl')).write_bytes(b''.join(canonical(row)+b'\n' for row in items))
    with (d/'queue.jsonl').open('wb') as f:
        for v in plan['selected']+plan['not_selected']:
            f.write(canonical(dict(kind='serial',id=v['recipe_id'],path=v['recipe']['parameters']['path']))+b'\n')
        for id in ['reuse','default']:
            f.write(canonical(dict(kind='current',id=id))+b'\n')
        for v in grammars():
            if v['group']=='FrgCurrentW':
                f.write(canonical(dict(kind='current',id=v['recipe_id'],params=v['recipe']['parameters']))+b'\n')
    with (d/'cross.jsonl').open('wb') as f:
        for v in cross(): f.write(canonical(v)+b'\n')
if __name__=='__main__': materialize(Path(sys.argv[1]))
