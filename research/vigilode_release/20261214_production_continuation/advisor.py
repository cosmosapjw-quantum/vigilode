"""Read-only extension advisory. Never signs, dispatches, edits or approves."""
import argparse
from collections import Counter
from graphlib import TopologicalSorter
import json
from pathlib import Path
from catalog import HERE
from track import N, PLAN, State, parse, encode, check, hexid, sha

EXT = parse((HERE/'EXTENSION.json').read_bytes())
REV = sha(encode(EXT))


def graph(ext):
    check(ext['original_plan'] == PLAN and ext['authority'] == 'NONE', 'wrong authority')
    table = {k: list(v['deps']) for k,v in N.items()}
    for v in ext['extra']:
        k = v['id']
        check(k not in table and v['mode'] == 'supplement' and v['gate'] and v['work']
              and v['attempt_cap'] == 3, 'invalid extension')
        table[k] = list(v['deps'])
    for k, deps in ext['additional_dependencies'].items():
        check(k in N, 'original nodes only')
        table[k].extend(deps)
    order = list(TopologicalSorter(table).static_order())
    check(set(order) == set(table) and len(table) == 59, 'dangling node or count')
    anc = {}
    for k in order:
        anc[k] = set(table[k]).union(*(anc[d] for d in table[k]))
    check(anc['R30'] | {'R30'} == set(order), 'orphan')
    for k, needed in [('H20',{'H21','H22','H23','B02'}), ('J00',{'M46','P21','H31'}),
                      ('J10',{'J01'}), ('OQ6',{'J31','J40'}), ('R10',{'R00','V21','OQ6'})]:
        check(needed <= anc[k], 'unsafe bypass')
    return order, table, anc


ORDER, DEPS, ANC = graph(EXT)
EXTRA = {n['id']:n for n in EXT['extra']}


def evidence(directory, refs):
    check(len(refs)==len(set(refs)) and all(hexid(v) for v in refs), 'digest format')
    for h in refs:
        f = directory/(h+'.blob')
        check(not f.is_symlink() and f.is_file() and f.stat().st_size and
              sha(f.read_bytes()) == h, 'missing evidence '+h)


def files(d):
    check(d.is_dir() and not d.is_symlink(), 'ledger directory')
    for i, f in enumerate(sorted(d.glob('*.json'))):
        check(f.name == f'{i:05d}.json' and not f.is_symlink(), 'record gap')
        yield parse(f.read_bytes())


def native(row):
    check(row['final_status']=='NATIVE_TESTED' and isinstance(row['consumer'],str)
          and row['consumer'].strip() and row['consumer'] not in ('UNBOUND','NONE'),
          'unbound native')
    check(type(row['active_calls']) is int and row['active_calls'] > 0, 'inactive')
    check(row['outcome'] in ('SUCCESS','NUMERICAL_FAILURE','EXECUTION_FAILURE'), 'outcome')
    check(hexid(row['job']) and hexid(row['source'],40) and
          row['source']==row['build_source'], 'wrong build')
    return [row[k] for k in ('binary','raw','ablation','counters')]


def replay(directory, head, trust, side, saved, candidate=None):
    s = State(trust)
    checkpoints = {}
    for e in files(directory):
        s.take(e)
        evidence(directory,list(e['evidence'].values()))
        if s.n == EXT['records']:
            check(s.prev == EXT['checkpoint'], 'wrong historical ledger')
        if s.n >= EXT['records']:
            checkpoints[s.prev]=(s.n,dict(s.done),s.frozen())
    check(s.n >= EXT['records'] and s.prev == head, 'base rollback or incomplete')
    check(directory.resolve()!=side.resolve(), 'separate directories')
    prev = REV
    pos = EXT['records']
    accepted = {}
    attempts = Counter()
    stop = s.stopped
    invalid = set()
    count = 0
    def stream():
        yield from files(side)
        if candidate is not None:
            check(prev == saved and not stop and candidate['base_head']==head, 'stale or halted')
            yield candidate
    for ev in stream():
        count += 1
        check(ev['previous']==prev and ev['extension']==REV, 'side chain')
        check(ev['base_head'] in checkpoints, 'unknown base')
        n, past, frozen = checkpoints[ev['base_head']]
        check(n>=pos, 'base out of order')
        pos=n
        k = ev['node']
        check(k in EXTRA and hexid(ev['commit'],40) and ev['actor'].strip()
              and ev['reviewer'].strip() and ev['actor'].strip()!=ev['reviewer'].strip(),
              'identity')
        if frozen:
            check(frozen==ev['commit'], 'RC drift')
        check(ev['decision'] in ('PASS','REPAIR','HALT','REOPEN'), 'decision')
        check(ev['severity'] in ('NONE','MINOR','MAJOR','BLOCKER'), 'severity')
        check(ev['decision']!='PASS' or ev['severity']=='NONE', 'failed gate')
        check(set(ev['evidence'])=={EXTRA[k]['artifact'],'review','validation','raw_manifest'},
              'evidence roles')
        evidence(side,list(ev['evidence'].values()))
        if ev['decision']=='REOPEN':
            check(k in accepted,'cannot reopen')
            for z in list(accepted):
                if z==k or k in ANC[z]:
                    del accepted[z]
            invalid.update(z for z in past if k in ANC[z])
            if 'OQ6' in past or attempts[k]>=3:
                stop='NEW_REVISION_REQUIRED'
        else:
            check(k not in accepted and set(DEPS[k])<=past.keys()|accepted.keys(), 'dependencies')
            attempts[k]+=1
            check(attempts[k]<=3,'retry limit')
            if ev['decision']=='PASS':
                accepted[k]=(n, {z:past[z]['digest'] for z in ANC[k] if z in N})
        if ev['severity'] in ('MAJOR','BLOCKER') or ev['decision']=='HALT' or (
                ev['decision']=='REPAIR' and attempts[k]>=3):
            stop='INDEPENDENT_REVIEW_REQUIRED'
        prev=sha(encode(ev))
    check(candidate is not None or prev==saved, 'side rollback or stale head')
    for k,(n,pins) in accepted.items():
        if any(s.done.get(z,{}).get('digest')!=h for z,h in pins.items()):
            invalid.add(k)
    done=set(accepted)|set(s.done)
    # A passed original node that bypassed a supplement must be revalidated.
    for k,extra in EXT['additional_dependencies'].items():
        if k in s.done:
            first=next(i for i,seen,_ in checkpoints.values()
                       if seen.get(k,{}).get('digest')==s.done[k]['digest'])
            if any(z not in accepted or accepted[z][0]>=first for z in extra):
                invalid.add(k)
    if invalid:
        stop='RECONCILE_EVIDENCE_BEFORE_PROMOTION'
    ready=[k for k in ORDER if k not in done and set(DEPS[k])<=done] if not stop else []
    return dict(base=s.prev, extension=REV, side_head=prev, side_count=count, original_count=s.n,
                ready_research=[k for k in ready if k in EXTRA or N[k]['mode']=='dev'],
                other_actions=[k for k in ready if k in N and N[k]['mode']!='dev'],
                invalid=sorted(invalid), stopped=stop, release_authority='NONE')


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--ledger',type=Path)
    p.add_argument('--head')
    p.add_argument('--trust',action='append',default=[])
    p.add_argument('--side',type=Path)
    p.add_argument('--side-head')
    p.add_argument('--native',type=Path)
    p.add_argument('--form',choices=EXTRA)
    p.add_argument('--preview',type=Path,help='validate proposed supplement JSON without appending')
    a=p.parse_args()
    check(not (a.form and a.preview) and (not (a.form or a.preview) or (a.ledger and not a.native)), 'form or preview requires ledger')
    if a.native:
        seen=set()
        with a.native.open('rb') as f:
            for line in f:
                r=parse(line)
                evidence(a.native.parent,native(r))
                check(r['job'] not in seen,'duplicate job')
                seen.add(r['job'])
        check(seen,'empty')
        out=dict(native_records=len(seen), release_authority='NONE')
    elif a.ledger:
        check(a.side and a.head and a.side_head,'explicit ledger pins required')
        out=replay(a.ledger,a.head,a.trust,a.side,a.side_head)
        if a.form:
            check(a.form in out['ready_research'], 'not ready')
            out=dict(previous=a.side_head,extension=REV,base_head=a.head,node=a.form,
                     commit='',actor='',reviewer='',decision='UNREVIEWED',severity='UNREVIEWED',
                     evidence={k:'' for k in [EXTRA[a.form]['artifact'],'review','validation','raw_manifest']})
        if a.preview:
            ev=parse(a.preview.read_bytes())
            out=replay(a.ledger,a.head,a.trust,a.side,a.side_head,ev)
            out['preview_only']=True
    else:
        check(not (a.head or a.side or a.side_head or a.trust),'missing ledger')
        out=dict(extension=REV, original=PLAN, nodes=len(ORDER), release_authority='NONE')
    print(json.dumps(out,sort_keys=True,indent=2))


if __name__=='__main__':
    main()
