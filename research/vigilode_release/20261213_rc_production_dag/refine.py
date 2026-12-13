"""One feedback step. Force frozen controls to stay visible in an exploratory budget."""
from analyze import *
import subprocess,os
p=Path(sys.argv[1])
d=p/'run'
first=json.loads((d/'selection.json').read_bytes())
pool=first['selected']+first['not_selected']
def name(r):
    return ''.join({'DOPRI5':'D','ARK43':'A','RODAS5P':'R'}[m] for m in r['recipe']['parameters']['path'])
def jobs(controls):
    return [dict(recipe_id=r['recipe_id'],recipe=r['recipe'],legality='exploratory',
                 implementation=r['implementation'],baseline_implementation=r['baseline_implementation'],
                 prior=dict(log_gain=0,uncertainty=1,basis='one representative per observed mixed optimum, then diversity'))
            for r in pool if name(r) in controls]
obs=json.loads((p/'analysis/RESEARCH.json').read_bytes())
# Only the first three development cases inform this follow-up.
winners={obs['serial']['cases'][k]['best_mixed']['path'] for k in CASES[:3]}
anchors=['DDD','RRR','AAA']
requested=anchors+sorted(winners)
for r in first['selected']:
    if len(requested)>=6: break
    if name(r) not in requested: requested.append(name(r))
require(len(requested)==6,'reselection rule needs review')
selected=jobs(requested)
require(len(selected)==6,'membership')
payload=b''.join(canonical(dict(kind='serial',id=r['recipe_id'],path=r['recipe']['parameters']['path']))+b'\n' for r in selected)
if '--run' in sys.argv:
    s=(HOME/'native.rs').read_text()
    token='for n in [1, 2, 4, 8, 16]'
    require(s.count(token)==1,'driver')
    src=p/'refined.rs'
    src.write_text(s.replace(token,'for n in [16, 32, 64]').replace('../../../crates/',str(ROOT/'crates')+'/'))
    dep=p/'target/measurement/deps';flags=[]
    for lib in ('serde','serde_json','rodas5p_core','rodas5p_integrators','rodas5p_krylov'):
        f,=dep.glob('lib'+lib+'-*.rlib')
        flags+=['--extern',lib+'='+str(f)]
    subprocess.run(['rustc','--edition=2024','-C','opt-level=3','-C','panic=abort','-L','dependency='+str(dep),*flags,str(src),'-o',str(p/'refined')],check=True)
    with (d/'refined.jsonl').open('xb') as out:
        subprocess.run([str(p/'refined')],input=payload,stdout=out,check=True,timeout=150)
    (p/'refined.sha256').write_text(sha_file(p/'refined')+'  refined\n'+sha_file(src)+'  refined.rs\n')
ref={k:reference(k,72,32,384) for k in CASES}
old={(v['id'],v['case']):v for v in map(json.loads,open(d/'native.jsonl')) if v.get('n')==16}
rows=[]
raw=map(json.loads,open(d/'refined.jsonl'))
for r in selected:
    for k in CASES:
        for n in (16,32,64):
            v=next(raw)
            require((v['id'],v['case'],v['n'])==(r['recipe_id'],k,n),'order')
            if n==16:require(v==old[r['recipe_id'],k],'common anchor')
            t=ref[k][64//n-1::64//n]
            require(len(v['trace'])==6*n,'shape')
            err=[float(max(abs(D.from_float(unpack(b))-z) for b,z in zip(pair,target,strict=True)))
                for pair,target in zip(v['trace'],t,strict=True)]
            rows.append(dict(path=name(r),case=k,n=n,end=err[-1],peak=max(err),pass_peak=max(err)<=1e-7,depth=v['depth']))
require(next(raw,None) is None,'extra')
print(json.dumps(dict(selected=requested,rows=rows,overlap_checked=24,scope='post-selection development, not independent confirmation'),indent=2,sort_keys=True))
