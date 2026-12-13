"""Audit the frozen development data and recompute the paired measurements."""
from pathlib import Path
from statistics import median
from collections import Counter
import json
import gzip
import hashlib
import math
import sys

if not __debug__:
    raise SystemExit('assertions must be enabled')
root=Path(__file__).resolve().parent
old=root.parent/'20261213_rc_safe_mass/raw'
raw=root/'raw'


def keyed(pairs):
    d=dict(pairs)
    if len(d)!=len(pairs):
        raise ValueError("duplicate JSON key")
    return d


def records(path):
    data=gzip.decompress(path.read_bytes())
    return [json.loads(line,object_pairs_hook=keyed) for line in data.splitlines()]


def rows(name):
    return records(raw/(name+'.jsonl.gz'))


def index(rs):
    result={}
    for v in rs:
        key=tuple(v.get(i) for i in ('family','case','subcase','n','mode','arm'))
        if key in result:
            raise ValueError('duplicate observation')
        result[key]=json.dumps(v,sort_keys=True,allow_nan=False)
    return result


def compare(current, reference):
    if not current or index(current)!=index(reference):
        raise ValueError('replay differs from pinned reference')


def count(rs):
    return {arm:dict(Counter(r['classification'] for r in rs if r['arm']==arm))
            for arm in sorted({v['arm'] for v in rs})}


prior={}
for name,other,num in [('matrix','matrix',1020),('adv','adversarial',249)]:
    ref=records(old/(other+'-measurement.jsonl.gz'))
    assert len(ref)==num
    for variant in ['base','span','strict','final']:
        actual=rows(variant+'-'+name)+rows('guard-'+name)
        compare(actual,ref)
    prior[name]=count(ref)
    if name=='adv':
        for field,value in [('success',False),('api_bit_equal',False),('end_err',1.0),
                            ('last_t',0.0),('n',True),('duplicate',None),('drop',None)]:
            r=[v.copy() for v in ref]
            loc=[i for i,v in enumerate(r) if v.get('family')=='ADV-09' and v['arm']=='candidate_b']
            assert len(loc)==12
            if field=='duplicate':
                r[loc[0]]=r[loc[1]].copy()
            elif field=='drop':
                r.pop(loc[0])
            else:
                r[loc[0]][field]=value
            try:
                compare(r,ref)
            except ValueError:
                continue
            raise AssertionError('accepted mutated '+field)
        prior['adv03']=count([r for r in ref if r.get('family')=='ADV-03'])
        prior['adv09']=count([r for r in ref if r.get('family')=='ADV-09'])

mask={}
for arm in ['base','span','strict','final']:
    data=rows(arm+'-mask')
    split=[r for r in data if r['case']=='split']
    lu=[r for r in data if r['case']=='lu']
    keys={(r['arm'],r['n'],r['r'],r['mode']) for r in split}
    assert len(data)==108 and len(split)==len(keys)==96
    assert keys=={(a,n,k,m) for a in ('A','B') for n in (3,64,65,180)
                  for k in (0,51,52,100) for m in ('end','off','wf')}
    original=arm in ('base','span')
    for v in split:
        if v['arm']=='B':
            state='accurate'
        else:
            state='wrong' if original and v['r']>=52 and v['mode']!='wf' else 'stopped'
        assert v['state']==state
        if state=='stopped':
            assert v['peak'] is None and 0<=v['t']<2**-16
        else:
            assert v['t']==2**-16 and math.isfinite(v['y2']) and math.isfinite(v['peak'])
            assert (v['peak']<=1e-12)==(state=='accurate')
            if state=='wrong':
                assert abs(v['y2']*2**16-1.032394463206264)<1e-13
    assert len(lu)==8 and {(r['n'],r['p']) for r in lu}=={(n,k) for n in (3,64,65,180) for k in (0,100)}
    for v in lu:
        assert v['ok'] is v['reuse'] is (original and v['p']==100)
    assert [r['ok'] for r in data if r['case']=='cache']==[False,True,original,True]
    mask[arm]=dict(Counter(v['arm']+'_'+v['state'] for v in split))

edge={k:rows(k+'-boundary') for k in ['base','strict','final']}
assert edge['base']==edge['final'] and len(edge['base'])==2
assert all(r['ok'] and r['last']==0.5 for r in edge['final'])
assert len(edge['strict'])==2 and all(not r['ok'] and r['last']==0 for r in edge['strict'])
prod=rows('final-producer')
assert len(prod)==len(index(prod))==108
for v in prod:
    assert v['api_bit_equal'] is True
    ok=v['arm']=='candidate_b' and v['family']!='ADV-03-1023'
    assert v['success'] is ok
    if ok:
        assert v['last_t']==0.25 and v['end_err']<=1e-10 and v['peak_err']<=1e-9
    else:
        assert v['last_t']<0.25
producer={f:count([v for v in prod if v['family']==f]) for f in sorted({r['family'] for r in prod})}


def panel(name):
    rs=rows(name+'-timing')
    arms=['guard','base','span',name]
    index4={(v['n'],v['block'],v['arm'],v['rep']):v for v in rs}
    assert len(rs)==len(index4)==432
    result={}
    for n in (64,65,180):
        group=[v for v in rs if v['n']==n]
        witness=gzip.decompress((raw/f'witness-{n}.bits.gz').read_bytes())
        assert {v['witness'] for v in group}=={hashlib.sha256(witness).hexdigest()}
        assert all(v['counters']==group[0]['counters'] and v['attempts']==group[0]['attempts'] for v in group)
        for v in group:
            assert v['sampled_intervals']>0
            assert all(type(v[k]) is int and v[k]==0 for k in
                       ('direct_alloc_requests','direct_alloc_bytes','steady_max_alloc_requests','steady_max_alloc_bytes'))
            assert type(v['total_solve_ns']) is int and v['total_solve_ns']>0
        def values(arm,key):
            return [median(index4[n,b,arm,j][key] for j in range(3)) for b in range(12)]
        def ratios(arm,den):
            return [a/b for a,b in zip(values(arm,'total_solve_ns'),values(den,'total_solve_ns'))]
        record={}
        for arm in arms:
            record[arm]={k:median(values(arm,k)) for k in ('total_solve_ns','solve_ns_per_8stages','factor_ns_per_call',
                                                            'full_alloc_requests','full_alloc_bytes')}
            for den in ('guard','base'):
                rr=ratios(arm,den)
                record[arm]['over_'+den]=dict(median=median(rr),min=min(rr),max=max(rr),below_one=sum(x<1 for x in rr))
        result[n]=record
    return result

d=panel('final')
result=dict(study='VIGILODE-RC-EXTENT-20261213',parent='da25e5cd1074b33acbf15836cc41cfa9618d7412',
            release='HOLD', G0=False, holdout=False, raw_replay=prior, mask=mask,
            hint_cache='fixed',producer=producer,boundary_full_bits_match=True,
            speed_target=all(rec['final']['over_guard']['median']<1.2 for rec in d.values()),
            full_pair_panel=d,strict_diagnostic=panel('strict'))
print(json.dumps(result,sort_keys=True,indent=2))
