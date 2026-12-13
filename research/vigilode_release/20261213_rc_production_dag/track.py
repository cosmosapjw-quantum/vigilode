"""Offline evidence ledger and next-node advisor. Never executes commands or grants authority."""
from pathlib import Path
import argparse,collections,hashlib,json,os,sys,re,fcntl
BASE=Path(__file__).resolve().parent
def check(ok,reason):
    if not ok:raise ValueError(reason)
def sha(data):return hashlib.sha256(data).hexdigest()
def obj(pairs):
    d=dict(pairs);check(len(d)==len(pairs),'duplicate key');return d
def parse(b):
    return json.loads(b,object_pairs_hook=obj,parse_constant=lambda k:check(False,'nonfinite'))
def encode(x):return json.dumps(x,ensure_ascii=False,sort_keys=True,allow_nan=False,separators=(',',':')).encode()
def hexid(s,n=64):
    return type(s)==str and bool(re.fullmatch('[a-f0-9]{%d}'%n,s)) and len(set(s))>1
def graph(doc):
    check(doc['release']=='HOLD' and doc['schema']=='vigilode-production-plan-v1','plan')
    nodes={};anc={}
    for r in doc['nodes']:
        k=r['id']; ds=r['deps']
        check(k not in nodes and set(ds)<=nodes.keys() and len(ds)==len(set(ds)),'cycle, duplicate or order')
        check(r['mode'] in ('dev','owner','review','manual','confirm') and r['work'] and r['gate'] and r['artifact'],'contract')
        check((not ds)==(k=='S00') and r['attempt_cap']==(3 if r['mode']=='dev' else 1),'root/bounds')
        anc[k]=set(ds).union(*(anc[p] for p in ds));nodes[k]=r
    check(anc['R30']|{'R30'}==nodes.keys(),'orphan')
    for k in ['H00','J20','OQ6','R00']:check(nodes[k]['mode']=='owner','owner lock')
    for k in ['V10','V11','V12','V13','V14','V15']:
        check('OQ6' in anc[k] and nodes[k]['mode']=='confirm' and k in anc['V20'],'confirmation')
    check('H00' in anc['H10'] and 'H30' in anc['J00'] and 'M40' in anc['J00'],'cost/G0')
    check('V20' in anc['R00'] and 'R00' in anc['R10'] and 'R10' in anc['R20'],'release')
    return nodes,anc

DOC=parse((BASE/'DAG.json').read_bytes())
PLAN=sha(encode(DOC))
N,A=graph(DOC)
class State:
    def __init__(self,trust):
        self.trust=set(trust);self.done={};self.tries=collections.Counter()
        self.prev=PLAN;self.stopped=None;self.findings={};self.n=0
    def ready(self):
        if self.stopped:return []
        return [k for k,v in N.items() if k not in self.done and set(v['deps'])<=self.done.keys()]
    def form(self,k):
        v=N[k]
        return dict(plan=PLAN,node=k,prev=self.prev,decision='PASS',commit=self.frozen() or '',
            actor='',evidence={key:'' for key in (v['artifact'],'review','raw_manifest','validation')},summary='',severity='NONE',dependencies={p:self.done[p]['digest'] for p in v['deps']})
    def frozen(self):
        return self.done.get('J30',{}).get('commit')
    def take(self,e):
        k=e['node'];check(k in N and not self.stopped,'unknown or stopped')
        v=N[k];mode=v['mode'];action=e['decision']
        check(action in ('PASS','REPAIR','REOPEN','HALT'),'decision')
        check(k in self.ready() if action!='REOPEN' else k in self.done and mode=='dev','dependency or replay')
        form=self.form(k)
        check(set(e)==set(form) and all(e[p]==form[p] for p in ('prev','plan','dependencies')),'stale ledger, plan or dependency')
        check(hexid(e['commit'],40) and isinstance(e['actor'],str) and e['actor'].strip() and isinstance(e['summary'],str) and e['summary'].strip(),'identity or summary')
        check(e['severity'] in ('NONE','MINOR','MAJOR','BLOCKER'),'severity')
        check(action!='PASS' or e['severity']=='NONE','unresolved')
        h=sha(encode(e))
        if mode in ('owner','manual'):
            check(h in self.trust,'owner/manual receipt must be independently pinned')
        if mode=='review':
            check(all(e['actor']!=self.done[p]['actor'] for p in A[k] if N[p]['mode'] in ('dev','confirm','manual')),'independent reviewer')
        if self.frozen() and action!='REOPEN':
            check(e['commit']==self.frozen(),'frozen RC drift')
        check(isinstance(e['evidence'],dict) and set(e['evidence'])=={v['artifact'],'review','raw_manifest','validation'}
              and all(hexid(z) for z in e['evidence'].values()) and len(set(e['evidence'].values()))==4,'missing or duplicate digests')
        if action=='REOPEN':
            for x in list(self.done):
                if x==k or k in A[x]:del self.done[x]
            self.findings[k]=e['summary']
            if e['severity'] in ('MAJOR','BLOCKER') or self.tries[k]>=v['attempt_cap']:self.stopped='OWNER_REVIEW_OR_NEW_REVISION'
            if 'OQ6' in self.tries:self.stopped='POST_OPEN_CHANGE_NEW_OWNER_REVIEW_AND_NEW_PLAN'
        else:
            self.tries[k]+=1
            if action=='PASS':
                self.done[k]=dict(digest=h,actor=e['actor'],commit=e['commit'])
                self.findings.pop(k,None)
            else:
                self.findings[k]=e['summary']
                if e['severity'] in ('MAJOR','BLOCKER') or action=='HALT' or mode!='dev' or self.tries[k]>=v['attempt_cap']:
                    self.stopped='OWNER_REVIEW_OR_NEW_REVISION'
        self.prev=h;self.n+=1
    def report(self):
        ready=self.ready()
        return dict(plan=PLAN,head=self.prev,records=self.n,complete=list(self.done),frozen=self.frozen(),
            ready_development=[k for k in ready if N[k]['mode']=='dev'],
            requires_action=[k for k in ready if N[k]['mode']!='dev'],findings=self.findings,
            stopped=self.stopped,closed='R30' in self.done,release_authority='NONE_FROM_THIS_TOOL')

def main():
    a=argparse.ArgumentParser(description=__doc__)
    a.add_argument('--ledger',type=Path)
    a.add_argument('--trust',action='append',default=[],help='verified canonical receipt SHA-256, repeat all prior pins')
    a.add_argument('--head',help='last externally preserved ledger head')
    a.add_argument('--form',choices=N)
    a.add_argument('--record',type=Path)
    a.add_argument('--digest',type=Path)
    a.add_argument('--list',action='store_true')
    args=a.parse_args()
    if args.digest: print(sha(encode(parse(args.digest.read_bytes()))));return
    if args.list:
        for k,v in N.items():print(k,v['mode'],v['deps'],v['title'],v['gate'])
        return
    if args.record:check(args.ledger and args.head and not args.form,'ledger and externally pinned head required')
    state=State(args.trust)
    def checked(event):
        state.take(event)
        for key in event['evidence'].values():
            path=args.ledger/(key+'.blob')
            check(not path.is_symlink() and path.is_file() and path.stat().st_size>0 and
                  sha(path.read_bytes())==key,'missing or changed evidence '+key)
    def work():
        if args.ledger:
            paths=sorted(args.ledger.glob('*.json'))
            for i,p in enumerate(paths):
                check(p.name==f'{i:05d}.json' and not p.is_symlink(),'ledger gap/alias')
                checked(parse(p.read_bytes()))
        if args.head:check(state.prev==args.head,'ledger rollback or concurrent edit')
        if args.record:
            event=parse(args.record.read_bytes())
            target=args.ledger/f'{state.n:05d}.json'
            checked(event)
            with target.open('xb') as f:
                f.write(encode(event)+b'\n');f.flush();os.fsync(f.fileno())
        if args.form:
            check(args.form in state.ready() or args.form in state.done,'not ready')
        print(json.dumps(state.form(args.form) if args.form else state.report(),indent=2,ensure_ascii=False))
    if args.ledger:
        check(args.ledger.is_dir(),'provide a separate existing ledger directory')
        fd=os.open(args.ledger,os.O_RDONLY)
        try:fcntl.flock(fd,fcntl.LOCK_EX);work()
        finally:os.close(fd)
    else:work()
if __name__=='__main__':main()
