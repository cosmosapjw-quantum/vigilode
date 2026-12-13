"""Paired WF workload with a four-period Williams design; input/output under one external directory."""
import os, sys, json, hashlib, subprocess
from pathlib import Path
from statistics import median

p=Path(sys.argv[1]).resolve()
last=sys.argv[2]
bins=[p/'guard/cost-measurement',p/'base/cost-measurement',p/'span-cost-measurement',p/(last+'-cost-measurement')]
names=['guard','base','span',last]
witness=p/'timing.bits'
order=[[0,1,3,2],[1,2,0,3],[2,3,1,0],[3,0,2,1]]
# The subprocess inherits this process's single logical CPU. No global affinity change.
affinity=sorted(os.sched_getaffinity(0))
cpu=affinity[len(affinity)//3]
os.sched_setaffinity(0,{cpu})
fingerprints={}
with (p/(last+'-timing.jsonl')).open('x') as out:
    for block in range(12):
        sizes=[64,65,180]
        for n in sizes[block%3:]+sizes[:block%3]:
            for pos,j in enumerate(order[block%4]):
                name=names[j]
                for rep in range(3):
                    witness.unlink(missing_ok=True)
                    data=subprocess.check_output([str(bins[j]),name,str(n),str(block)],env={**os.environ,'WITNESS':str(witness)},timeout=150)
                    r=json.loads(data)
                    raw=witness.read_bytes()
                    assert len(raw)>=129*n*8 and (len(raw)//8-129*n)%(n+1)==0
                    digest=hashlib.sha256(raw).hexdigest()
                    ref=fingerprints.setdefault(n,(digest,r['counters'],r['attempts']))
                    assert ref==(digest,r['counters'],r['attempts']), (n,name,rep,ref[0],digest)
                    assert all(r[k]==0 for k in ('direct_alloc_requests','direct_alloc_bytes','steady_max_alloc_requests','steady_max_alloc_bytes'))
                    assert r['sampled_intervals']>0
                    r.update(witness=digest,position=pos,rep=rep,cpu=cpu,load1=os.getloadavg()[0])
                    out.write(json.dumps(r,sort_keys=True)+'\n')
                    out.flush()
                    if block==rep==pos==0:
                        (p/f'witness-{n}.bits').write_bytes(raw)
        print('block',block,flush=True)
