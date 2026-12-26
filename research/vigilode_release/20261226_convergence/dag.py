"""Static verification only. Cannot issue a release or grant access."""
import json
from copy import deepcopy
from pathlib import Path

def require(ok, detail):
    if not ok:
        raise ValueError(detail)

def validate(doc):
    require(doc['OQ6']=='LOCKED' and doc['release']=='HOLD' and doc['P21']=='HALT_MAJOR'
            and doc['original_G0_achieved'] is False and doc['development_attempt_cap']==3, 'status')
    nodes=doc['nodes']
    known={}
    artifacts=set()
    for n in nodes:
        name=n['id']
        require(name not in known and n['artifact'] not in artifacts,'duplicate')
        require(all(n[k].strip() for k in ('work','gate','title','artifact')), 'empty')
        deps=n['deps']
        require(len(set(deps))==len(deps) and all(d in known for d in deps),'cycle or missing prerequisite')
        require(bool(deps)==(name!='S00'),'root')
        known[name]=set(deps).union(*(known[d] for d in deps))
        artifacts.add(n['artifact'])
    modes={n['id']:n['mode'] for n in nodes}
    require(len(nodes)==43 and len(known['R30'])==42,'unreachable node')
    for role, ids in [('owner','P12 J20 OQ6 R00'), ('manual','R10 R30'),
                      ('confirm','V10 V11 V12 V13 V14 V15'), ('review','J10 J40 V20 R20')]:
        require({k for k,v in modes.items() if v==role}==set(ids.split()),role)
    require(set(modes.values())=={'dev','review','owner','manual','confirm'},'unrecognized')
    for name,need in [('J00','H14 M20 P20 Q12 Q13'), ('J20','J10 P12'),('OQ6','J20 J30 J40'),
                      ('V20','V10 V11 V12 V13 V14 V15'),('R00','V20'),('R10','R00'),('R20','R10')]:
        require(set(need.split())<=known[name],name)
    for k,v in modes.items():
        if v=='confirm':
            require('OQ6' in known[k],k)
        if v=='dev':
            require('OQ6' not in known[k],k)
    return len(nodes)

if __name__=='__main__':
    d=json.loads(Path(__file__).with_name('DAG.json').read_text())
    count=validate(d)
    for k,f,x in [('V12','deps',['J40']),('R10','deps',['V20']),('P12','mode','dev'),
                  ('S00','deps',['R30']),('H10','deps',['missing']),('V11','id','V10')]:
        bad=deepcopy(d)
        next(n for n in bad['nodes'] if n['id']==k)[f]=x
        try:
            validate(bad)
        except (ValueError,KeyError):
            continue
        raise RuntimeError(k)
    print(count,'nodes, all connected, 6 invalid graphs rejected. Static only.')
