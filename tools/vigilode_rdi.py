"""Fixed RDI coordinator; reports ready nodes, never launches science."""
from pathlib import Path,PurePosixPath
import argparse,json,hashlib,subprocess,copy,os,tempfile
ROOT=Path(__file__).resolve().parents[1]
def read(p):return json.loads((ROOT/p).read_text())
def sha(b):return hashlib.sha256(b).hexdigest()
def git(*a):return subprocess.check_output(['git','-C',str(ROOT),*a])
def blob(c,p):return git('show',c+':'+p)
def require(x,msg):
    if not x:raise ValueError(msg)
def safe(p):
    q=PurePosixPath(p);require(not q.is_absolute() and '..' not in q.parts and str(q)==p,'unsafe path');return ROOT/p
def inputs():
    s=read('RDI_SSOT.json');return s,read(s['dag']),read(s['state'])
def derive(st,d):
    st=copy.deepcopy(st)
    for n in d['nodes']:
        x=st['nodes'][n['id']]
        if x['state']!='TERMINAL':x['state']='READY' if all(st['nodes'][a]['state']=='TERMINAL'for a in n['depends_on']) else 'PENDING'
    st['ready']=[n['id']for n in d['nodes']if st['nodes'][n['id']]['state']=='READY']
    st['status']='CLOSED'if all(x['state']=='TERMINAL'for x in st['nodes'].values())else 'READY'
    return st
def validate(s,d,st,check_sources=False):
    for p,h in s['frozen_sha256'].items():require(sha(safe(p).read_bytes())==h,'changed frozen plan '+p)
    expected={'H0':[],'H1':['H0'],'T1':['H1'],'T2':['T1'],'P1':['H1'],'P2':['P1'],'K1':['H1'],'K2':['K1'],'H2':['T2','P2','K2'],'V1':['H2'],'V2':['H2'],'Z1':['V1','V2']}
    require(d['id']==st['dag']==s['id']=='VIGILODE-RDI-v1.0' and d['frozen'] and not d['allow_new_nodes'],'graph authority')
    require(len(d['nodes'])==d['node_count']==12 and {n['id']:n['depends_on']for n in d['nodes']}==expected,'node lock')
    require(len(d['edges'])==d['edge_count']==14 and {(e['source'],e['target'])for e in d['edges']}=={(a,k)for k,v in expected.items()for a in v},'edge lock')
    require(d['stage_count']=={'R':120,'C':120},'stage count')
    seen=set()
    for n in d['nodes']:
        i=n['id'];require(set(n['depends_on'])<=seen,'cycle');seen.add(i)
        z=read(s['plan_root']+'/nodes/'+i+'.json')
        require({k:v for k,v in z.items()if k!='stages'}==n,'node mismatch')
        for k in 'RC':require([v['id']for v in z['stages'][k]]==[f'{k}{j}'for j in range(1,11)] and all(v['contract']for v in z['stages'][k]),'stage mismatch')
        x=st['nodes'][i]
        if x['state']=='TERMINAL':
            require(x['outcome'] in ('COMPLETED_POSITIVE_SCOPED','COMPLETED_NEGATIVE_SCOPED','COMPLETED_INCONCLUSIVE','BLOCKED_EXTERNAL') and len(x['evidence_commit'])==40,'terminal result')
            require(all(st['nodes'][a]['state']=='TERMINAL'for a in n['depends_on']),'premature terminal')
        else:require(x['state']in ('READY','PENDING') and x['outcome'] is None and x['evidence_commit'] is None,'nonterminal')
    require(set(st['nodes'])==set(expected) and derive(st,d)==st,'state mismatch')
    count=0
    if check_sources:
        for r in read(s['plan_root']+'/SOURCE_LOCK.json')['sources']:
            require(sha(blob(r['commit'],r['path']))==r['sha256'] and git('rev-parse',r['commit']+':'+r['path']).decode().strip()==r['git_blob'],'source mismatch')
            count+=1
    return {'status':'PASS_STRUCTURE_ONLY','nodes':12,'edges':14,'stage_contracts':240,'sources':count,'ready':st['ready']}
def apply(s,d,st,node,commit,r,read_blob=blob):
    require(node in st['ready'],'not ready')
    n=next(x for x in d['nodes']if x['id']==node)
    require(r['node']==node and r['outcome'] in ('COMPLETED_POSITIVE_SCOPED','COMPLETED_NEGATIVE_SCOPED','COMPLETED_INCONCLUSIVE','BLOCKED_EXTERNAL'),'result identity')
    require(r['consumed_nodes']=={a:st['nodes'][a]['evidence_commit']for a in n['depends_on']},'predecessor mismatch')
    require(set(r['stages'])=={f'{k}{j}'for k in 'RC'for j in range(1,11)},'stages')
    require(all(v['status']in ('DONE','REUSED','PARTIAL','NOT_RUN','NOT_APPLICABLE','FAILED','BLOCKED') and v['evidence']for v in r['stages'].values()),'stage evidence')
    require(set(r['ports'])==set(n['output_ports']),'ports')
    for v in r['ports'].values():
        if v['availability']=='available':
            p=v['path'];safe(p);require(p.startswith('research/vigilode_rdi/'+node+'/') and sha(read_blob(commit,p))==v['sha256'],'port identity')
        else:require(v['availability']=='unavailable' and v['reason'],'unavailable reason')
    t=copy.deepcopy(st);t['nodes'][node]={'state':'TERMINAL','outcome':r['outcome'],'evidence_commit':commit}
    return derive(t,d)
def record(node,commit):
    s,d,st=inputs();validate(s,d,st)
    require(git('branch','--show-current').decode().strip()==s['branch'] and not git('status','--porcelain').strip(),'clean coordinator required')
    ref='refs/heads/'+(s['branch'] if node=='H0' else 'research/vigilode-rdi-'+node.lower()+'-20261203')
    require(git('ls-remote','origin',ref).decode().split()==[commit,ref],'remote ref mismatch')
    require(blob(commit,'RDI_SSOT.json')==(ROOT/'RDI_SSOT.json').read_bytes(),'different plan')
    r=json.loads(blob(commit,'research/vigilode_rdi/'+node+'/RESULT.json'))
    t=apply(s,d,st,node,commit,r);validate(s,d,t)
    dst=safe(s['state']);fd,tmp=tempfile.mkstemp(dir=dst.parent,prefix='.rdi-')
    with os.fdopen(fd,'w')as f:json.dump(t,f,indent=2);f.write('\n');f.flush();os.fsync(f.fileno())
    os.replace(tmp,dst)
    return {'recorded':node,'outcome':r['outcome'],'next_ready':t['ready'],'automatic_execution':False}
def main():
    p=argparse.ArgumentParser();sub=p.add_subparsers(dest='cmd',required=True)
    sub.add_parser('status');v=sub.add_parser('validate');v.add_argument('--check-sources',action='store_true')
    r=sub.add_parser('record');r.add_argument('node');r.add_argument('--commit',required=True)
    a=p.parse_args();s,d,st=inputs()
    if a.cmd=='record':x=record(a.node,a.commit)
    elif a.cmd=='validate':x=validate(s,d,st,a.check_sources)
    else:validate(s,d,st);x=st
    print(json.dumps(x,indent=2))
if __name__=='__main__':main()
