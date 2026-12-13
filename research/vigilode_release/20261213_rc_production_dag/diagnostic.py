"""Post-search diagnostic. Same small problems, no learning, claim or holdout."""
from generate import *
import subprocess,os,statistics
from mathharness_vigilode.evidence import match_curves
p=Path(sys.argv[1])
run=p/'run'
def read(name):
    with (run/(name+'.jsonl')).open() as f:
        for line in f:yield json.loads(line)
def chosen():
    obs=read('physical')
    pairs=[]
    for j in read('physical_queue'):
        pair=[next(obs) for _ in range(2)]
        require([o['s'] for o in pair]==[0,16] and all(o['id']==j['id'] for o in pair),'pair')
        if j['group']=='FrgCurrentW' and all(o['out']['ok'] and o['out']['peak']<=1e-6 for o in pair):
            pairs.append((tuple(o['out']['jvp'] for o in pair),j['id'],j))
    lo=tuple(min(a[i] for a,_,_ in pairs) for i in range(2))
    wins=sorted((id,j) for a,id,j in pairs if a==lo)
    require(wins,'no joint min')
    w=wins[0][1]
    ref=[next(j for j in read('physical_queue') if j['group']==grp and j['restart']==w['restart']
              and j['exact_exit']==w['exact_exit']) for grp in ('reuse','default')]
    return [dict(kind='current',id='reuse'),*ref,w],len(wins)
jobs,ties=chosen()
keys=['unpreconditioned','diagonal','frg_default','frg_selected']
order=[[0,1,3,2],[1,2,0,3],[2,3,1,0],[3,0,2,1]]
def design():
    for b in range(12):
        for pos,j in enumerate(order[b%4]):
            for rep in range(3):
                yield b,pos,j,rep
def time():
    s=(p/'physical.rs').read_text()
    def edit(a,b):
        nonlocal s
        require(s.count(a)==1,a)
        s=s.replace(a,b)
    edit('let ode = OdeProblem::new(', 'let start=std::time::Instant::now(); let ode = OdeProblem::new(')
    edit('w.set_stage_preconditioner(', 'if job["id"]!="reuse" { w.set_stage_preconditioner(')
    edit('restart_cap:None}))?;', 'restart_cap:None}))?; }')
    edit('let obs = &r.observed;', 'let elapsed=start.elapsed().as_nanos(); let obs = &r.observed;')
    edit('"physical":w.physical_krylov_statistics()', '"elapsed":elapsed,"physical":w.physical_krylov_statistics()')
    (p/'diag.rs').write_text(s)
    dep=p/'target/measurement/deps'
    flags=[]
    for lib in ['serde','serde_json','rodas5p_core','rodas5p_integrators','rodas5p_krylov']:
        f,=dep.glob('lib'+lib+'-*.rlib')
        flags+=['--extern',lib+'='+str(f)]
    subprocess.run(['rustc','--edition=2024','-C','opt-level=3','-C','panic=abort','-L','dependency='+str(dep),*flags,str(p/'diag.rs'),'-o',str(p/'diag')],check=True)
    cpus=sorted(os.sched_getaffinity(0));cpu=8 if 8 in cpus else cpus[0]
    os.sched_setaffinity(0,{cpu})
    queue=jobs*3+[jobs[j] for b,pos,j,rep in design()]
    rows=subprocess.check_output([str(p/'diag')],input=b''.join(canonical(q)+b'\n' for q in queue),timeout=150).splitlines()
    require(len(rows)==312,'warmup+timing')
    with (run/'diag.jsonl').open('xb') as f:
        for l in rows[24:]:
            r=json.loads(l)
            f.write(canonical(dict(r,cpu=cpu))+b'\n')
    (p/'diag.sha256').write_text(sha_file(p/'diag')+'  diag\n'+sha_file(p/'diag.rs')+'  diag.rs\n')
def summarize():
    raw=read('diag')
    refs={(r['id'],r['s']):r['out'] for r in read('physical') if r['id'] in {j['id'] for j in jobs}}
    for r in read('native'):
        if r['id']=='reuse': refs['reuse',r['s']]=r['out']
    cells={}; cpus=set()
    for b,pos,j,rep in design():
        for s in [0,16]:
            r=next(raw);cpus.add(r['cpu'])
            require((r['id'],r['s'])==(jobs[j]['id'],s),'wrong order')
            v=r['out'];ns=v.pop('elapsed')
            if j==0: v.pop('physical')
            require(canonical(v)==canonical(refs[r['id'],s]) and v['ok'] and type(ns)==int and ns>0,'witness/work mismatch')
            cells[b,j,s,rep]=ns
    require(len(cpus)==1 and next(raw,None) is None,'timing extras')
    d=dict(jobs=jobs,ties=ties,cpu=list(cpus),blocks=12,rows=len(cells),scope='development diagnostic only',cases={})
    med=statistics.median
    for s in (0,16):
        vals=[[med(cells[b,j,s,i] for i in range(3)) for b in range(12)] for j in range(4)]
        a={}
        for j,k in enumerate(keys):
            v=refs[jobs[j]['id'],s]
            ratio=[x/y for x,y in zip(vals[3],vals[j])]
            def pt(i):
                return [dict(id=i,status='success',error=refs[jobs[i]['id'],s]['peak'],proxy=1e-14)]
            match=match_curves(pt(3),pt(j),1e-6)
            a[k]=dict(ns=med(vals[j]),peak=v['peak'],pair_gate=match['status'],jvp=v['jvp'],
                      pc=v.get('physical',{}).get('pc_applications',0),poly=v['stats']['poly_steps'],
                      selected_over_arm=med(ratio),selected_faster=sum(z<1 for z in ratio),worst=max(ratio))
        d['cases'][s]=a
    print(json.dumps(d,indent=2,sort_keys=True))
if __name__=='__main__':
    if '--time' in sys.argv:time()
    summarize()
