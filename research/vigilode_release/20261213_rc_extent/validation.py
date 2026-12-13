"""Summarize the original, staged development execution. Keep failed runs separate."""
import re, os, json, hashlib, subprocess
from pathlib import Path

if not __debug__:
    raise SystemExit('enable assertions')
p=Path(os.environ['P'])
d=p/'final'
r=Path(os.environ['R'])
def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

checks={}
for tag in ('apis','core','libtest','golden','ast','fmt','clippy'):
    log=d/(tag+'.log')
    code=int((d/(tag+'.rc')).read_text())
    assert code==0
    body=log.read_text()
    runs=re.findall(r'test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out',body)
    checks[tag]={'rc':code,'sha256':digest(log)}
    if tag=='clippy':
        assert 'generated 84 warnings' in body
        assert 'mass_dense.rs:' not in body and 'mass_scaling.rs:' not in body
        checks[tag]['lib_warnings']=84
    elif tag!='fmt':
        assert runs
        for key,values in zip(('passed','failed','ignored','measured','filtered_out'),zip(*runs)):
            checks[tag][key]=sum(map(int,values))
assert [checks[k]['passed'] for k in ('apis','core','libtest','golden','ast')]==[21,5,5,11,1]
assert sum(c.get('failed',0) for c in checks.values())==0
assert sum(c.get('ignored',0) for c in checks.values())==1
profiles={}
for key,count in [('mask',108),('matrix',765),('adv',201),('boundary',2),('producer',108)]:
    source=d/(key+'.jsonl')
    dev=d/(key+('-split' if key=='producer' else '-debug')+'.jsonl')
    assert digest(dev)==digest(source)
    assert len(source.read_bytes().splitlines())==count
    profiles[key]={'rows':count,'dev_and_measurement_sha256':digest(source)}
assert int((d/'split.rc').read_text())==0
timeouts=[]
for attempt,stem in [('debug-first','producer-incomplete'),('shard','producer-debug')]:
    path=d/(attempt+'.log')
    assert 'TimeoutExpired' in path.read_text()
    assert int((d/(attempt+'.rc')).read_text())==1
    raw=d/(stem+'.jsonl')
    assert (d/'producer.jsonl').read_bytes().startswith(raw.read_bytes())
    timeouts.append({'run':attempt,'log_sha256':digest(path),'partial_rows':len(raw.read_bytes().splitlines()),'partial_sha256':digest(raw),'per_binary_s':150})
for x in ('guard','base','span','strict','final'):
    assert not list((p/x).glob('*.failure'))
assert digest(r/'CONTRACT.md')==(p/'prereg.sha').read_text().split()[0]
print(json.dumps(dict(development_only=True,final_test_passed=43,tests=checks,
    rustc=subprocess.check_output(['rustc','-Vv'],text=True).splitlines(),
    dev_measurement=profiles,dev_producer_failed_attempts=timeouts,
    dev_producer_recovery='six partitions with 150s per binary, complete byte comparison',
    contract_sha256=digest(r/'CONTRACT.md'),pins=json.loads((r/'PINS.json').read_bytes()),
    staged_execution=True,monolithic_rerun_executed=False,release='HOLD',
    full_workspace_coverage=False,holdout_opened=False),sort_keys=True,indent=2))
