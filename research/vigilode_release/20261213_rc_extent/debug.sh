#!/usr/bin/env bash
set -euo pipefail
unset PYTHONOPTIMIZE
d=$P/final
timeout 600 cargo build --locked --offline -p vigilode --example rc_repair_scaled_dae --message-format=json >"$d/devmeta.jsonl" 2>"$d/dev-build.log"
python3 - "$P" <<'PY'
from pathlib import Path
import json, sys, subprocess, os
p=Path(sys.argv[1])
d=p/'final'
r=Path(os.environ['R'])
o=Path(os.environ['O'])
deps={}
for x in map(json.loads,open(d/'devmeta.jsonl')):
    if x.get('reason')=='compiler-artifact' and x['target']['name'] in ('vigilode','serde_json','rodas5p_core','rodas5p_integrators'):
        for f in x['filenames']:
            if f.endswith('.rlib'):
                deps[x['target']['name']]=f
assert len(deps)==4
for key,src in [('mask',r/'mask.rs'),('matrix',o/'run_matrix.rs'),('adv',o/'run_adversarial.rs'),('boundary',r/'boundary.rs'),('producer',r/'producer.rs')]:
    cmd=['rustc','--edition','2024','-L','dependency='+str(p/'target/debug/deps')]
    for name,f in sorted(deps.items()):
        cmd+=['--extern',name+'='+f]
    # Preserve the 150 s per-binary budget. Split the extra dev-only producer
    # check by exponent, dimension and derivative variant. All 108 records must equal the unsplit run.
    record=d/(key+'-debug.jsonl')
    variants=['explicit_ft','diff_ft','fd_jacobian_diff_ft']
    tasks=[(1023,None,None),(1022,None,None),(0,64,None)]
    tasks.extend((0,65,v) for v in variants)
    if key!='producer':
        tasks=[(None,None,None)]
    with record.open('w') as out:
        for power,n,variant in tasks:
            stem=key+'-debug'
            part=src
            if power is not None:
                stem+='-'+str(power)
                if n: stem+='-'+str(n)
                if variant: stem+='-'+variant
                part=d/(stem+'.rs')
                original=src.read_text()
                pattern='for power in [1023, 1022, 0] {'
                assert original.count(pattern)==1
                original=original.replace(pattern, 'for power in ['+str(power)+'] {')
                if n:
                    pattern='for n in [64usize, 65] {'
                    assert original.count(pattern)==1
                    original=original.replace(pattern,'for n in ['+str(n)+'usize] {')
                if variant:
                    pattern='for variant in ["explicit_ft", "diff_ft", "fd_jacobian_diff_ft"] {'
                    assert original.count(pattern)==1
                    original=original.replace(pattern,'for variant in ["'+variant+'"] {')
                part.write_text(original)
            binary=d/stem
            subprocess.run(cmd+[str(part),'-o',str(binary)],check=True)
            with (d/(stem+'.sha')).open('w') as f:
                subprocess.run(['sha256sum',part,binary,*deps.values()],stdout=f,check=True)
            subprocess.run([binary],stdout=out,timeout=150,check=True)
    assert record.read_bytes()==(d/(key+'.jsonl')).read_bytes(),key
    print(key,'dev vs measurement equal',flush=True)
PY
