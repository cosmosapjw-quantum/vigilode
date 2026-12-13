"""Reconstruct numeric conclusions from stored native bit patterns, never from a success count."""
from generate import *
from decimal import Decimal as D, localcontext
from fractions import Fraction as F
from math import isfinite,log2
from collections import defaultdict
import struct,gzip,functools
from mathharness_vigilode import exact

CASES=('noncommuting','nonlinear','nonnormal','stiff')
def unpack(b):
    require(type(b)==int and 0<=b<2**64,'bits')
    x=struct.unpack('<d',struct.pack('<Q',b))[0]
    require(isfinite(x),'finite')
    return x

def reference(kind,prec,terms,grid=96):
    # At the finest common time grid. Taylor expansion of the ODE for the nonlinear case.
    with localcontext() as ctx:
        ctx.prec=prec
        x,y=D(1),D(2)
        step=D(1)/(2*grid)
        result=[]
        for i in range(1,grid+1):
            t=D(i)/(2*grid)
            if kind=='nonlinear':
                u,v=[x],[y]
                for k in range(terms):
                    uv=sum(a*b for a,b in zip(u,reversed(v)))
                    uu=sum(a*b for a,b in zip(u,reversed(u)))
                    u.append(step*(-2*u[k]+uv/8)/(k+1))
                    v.append(step*(2*u[k]-3*v[k]-uu/16)/(k+1))
                x,y=sum(u),sum(v)
            elif kind=='noncommuting':
                x=(-2*t).exp()
                y=2*x
            else:
                a,b,s=(-2,-3,24) if kind=='nonnormal' else (-80,-1,1)
                x=(a*t).exp()+2*s*((a*t).exp()-(b*t).exp())/(a-b)
                y=2*(b*t).exp()
            result.append((x,y))
        return result

def frontier(rows,axes):
    return [v for v in rows if not any(all(other[k]<=v[k] for k in axes)
            and any(other[k]<v[k] for k in axes) for other in rows)]

def serial(jobs,stream):
    refs={k:reference(k,76,40) for k in CASES}
    diff=max(abs(u-v) for k in CASES for a,b in zip(refs[k],reference(k,54,30))
             for u,v in zip(a,b))
    require(diff<D('1e-45'),diff)
    table=[]
    for i,job in enumerate(jobs[:27]):
        path=''.join({'DOPRI5':'D','RODAS5P':'R','ARK43':'A'}[m] for m in job['path'])
        for name in CASES:
            last=None
            for n in (1,2,4,8,16):
                r=next(stream)
                require((r['id'],r['case'],r['n'])==(job['id'],name,n),'ordered grid')
                tr=r['trace']
                require(len(tr)==6*n and all(len(v)==2 for v in tr),'shape')
                truth=refs[name][16//n-1::16//n]
                errors=[float(max(abs(D.from_float(unpack(b))-ref) for b,ref in zip(pair,target)))
                        for pair,target in zip(tr,truth,strict=True)]
                e=errors[-1]
                require(all(type(r[k])==int and r[k]>=0 for k in ('solves','stages','depth')),'stage work')
                table.append(dict(path=path,first6=i<6,case=name,n=n,end=e,peak=max(errors),
                    midpoint=max(errors[::2]),stage_end=max(errors[1::2]),
                    observed=log2(last/e) if e and last else None,
                    **{k:r[k] for k in ('solves','stages','depth','resid')}))
                last=e
    result={}
    for case in CASES:
        rows=[z for z in table if z['case']==case]
        eligible=[v for v in rows if v['peak']<=1e-7]
        homogeneous=[v for v in eligible if len(set(v['path']))==1]
        f=frontier(eligible,['depth','solves','peak'])
        bycost=lambda r:(r['depth'],r['solves'],r['peak'])
        def best(x):return min(x,key=bycost) if x else None
        result[case]=dict(grid_pass=len(eligible),paths_pass=len(set(z['path'] for z in eligible)),
            best=best(eligible),homogeneous=best(homogeneous),best_mixed=best([x for x in eligible if len(set(x['path']))>1]),
            first6_best=best([x for x in eligible if x['first6']]),
            frontier=[(x['path'],x['n']) for x in f],
            last_orders={x['path']:x['observed'] for x in rows if x['n']==16 and len(set(x['path']))==1})
    return dict(cases=result,rows=len(table),refinement_discrepancy=str(diff)),table

def independent_current(s):
    with localcontext() as ctx:
        ctx.prec=55
        return tuple((-D(d)*k/16).exp()*v for k in range(5) for d in range(1,13)
                     for v in [1+D(s)*k/16,D(1)])

def current(jobs,rows,keys):
    reference={s:independent_current(s) for s in [0,16]}
    stats=defaultdict(list)
    variants=defaultdict(set)
    metrics=[]
    for job in jobs:
        for s in [0,16]:
            row=next(rows)
            require((row['s'],row['id'])==(s,job['id']),'missing/reordered trial')
            out=row['out']
            group=job.get('group',job['id'] if job['id'] in ('reuse','default') else 'FrgCurrentW')
            key=(s,job.get('restart','base'),group)
            if 'exact_exit' in job:
                key=key+(job['exact_exit'],)
                require(out['physical']['trials']>0 and out['physical']['pc_applications']>0,'physical not consumed')
            require(out['ok'] is True and len(out['bits'])==120,('unexpected failure',job['id']))
            error=float(max(abs(D.from_float(unpack(b))-z) for b,z in zip(out['bits'],reference[s],strict=True)))
            require(abs(error-out['peak'])<1e-14,'reported error drift')
            require(all(type(out[k])==int and out[k]>=0 for k in ('jvp','rhs','jac','nonlinear_iterations','attempts','accepted','rejected')) and
                    out['accepted']+out['rejected']==out['attempts'],'work')
            state=identity(out['bits'])
            obs=dict(jvp=out['jvp'],rhs=out['rhs'],error=error,projection=out['stats']['projection_checks'],
                     poly=out['stats']['poly_steps'],pc=out.get('physical',{}).get('pc_applications',0),jac=out['jac'],nonlinear=out['nonlinear_iterations'],accepted=out['accepted'],
                     id=job['id'],state=state)
            stats[key].append(obs)
            if group=='FrgCurrentW':
                variants[key,keys[job.get('base',job['id'])]].add(identity(out))
            metrics.append(dict(s=s,group=group,restart=key[1],**obs))
    require(next(rows,None) is None,'extra native record')
    result={}
    for k,a in stats.items():
        eligible=[v for v in a if v['error']<=1e-6 and v['jac']==v['nonlinear']==0]
        m=min((v['jvp'] for v in eligible),default=None)
        lo=[v for v in eligible if v['jvp']==m]
        e=min((v['error'] for v in lo),default=None)
        result['/'.join(map(str,k))]=dict(count=len(a),admitted=len(eligible),states=len(set(v['state'] for v in a)),
              outputs=len(set((v['jvp'],v['rhs'],v['error'],v['projection'],v['poly']) for v in a)),
              max_error=max(v['error'] for v in a),min_jvp=m,max_jvp=max(v['jvp'] for v in a),min_jvp_ties=len(lo),
              min_error_at_min_jvp=e,pareto_ties_at_min_jvp=sum(x['error']==e for x in lo),
              max_poly=max(v['poly'] for v in a),min_projection=min(v['projection'] for v in a))
    return dict(rows=len(metrics),conditional_conflicts=sum(len(x)>1 for x in variants.values()),groups=result),metrics

def g2(payload):
    raw=payload['rodas5p_raw']
    cast=lambda x:str(F(x))
    a={k:[[cast(v) for v in row] for row in raw[k]] for k in ['A','C']}
    a.update(b_code=[cast(v) for v in raw['b_code']],gamma=cast(raw['gamma']))
    def defect(b,mode):
        d=exact.screen(b,5,mode)
        err=max((abs(F(x['coefficient'])) for x in d['defects']),default=F(0))
        return str(err)
    axes=[]
    for field in ['A','C','b_code','gamma']:
        cols=[(i,j) for i in range(8) for j in range(i)] if field in ('A','C') else (
            [(i,None) for i in range(8)] if field=='b_code' else [(None,None)])
        for i,j in cols:
            entry=a[field] if i is None else a[field][i] if j is None else a[field][i][j]
            base=F(entry)
            choices={base+F(1,1000),base-F(1,1000)}
            if j is not None: choices.add(F(0))
            for v in sorted(choices-{base}):
                b=deepcopy(a)
                if i is None:b[field]=str(v)
                elif j is None:b[field][i]=str(v)
                else:b[field][i][j]=str(v)
                axes.append(dict(id=identity(b),field=field,i=i,j=j,value=str(v),
                                 w=defect(b,'W'),exactJ=defect(b,'exact-J')))
    require(len({x['id'] for x in axes})==len(axes),'G2 duplicate')
    check=search.mutate_tableau(a,24)
    require({r['recipe_id'] for r in check} <= {r['id'] for r in axes},'existing generator')
    return dict(baseline_w=defect(a,'W'),baseline_exactJ=defect(a,'exact-J'),count=len(axes),
                exact_zero_w=sum(F(x['w'])==0 for x in axes),exact_zero_J=sum(F(x['exactJ'])==0 for x in axes),
                scope='binary64 as rationals, not a rejection of the designed real-valued baseline'),axes

def run(d,out):
    out.mkdir(parents=True,exist_ok=True)
    def lines(name):
        with (d/(name+'.jsonl')).open() as f:
            for l in f: yield json.loads(l)
    def write(name,rows):
        (out/(name+'.jsonl')).write_bytes(b''.join(canonical(x)+b'\n' for x in rows))
    result={'promotion':False,'G0':False,'training_rewards':0,'speedup_claim':False}
    g=list(lines('grammar'))
    result['axes']=Counter(v['group'] for v in g)
    keys={x['recipe_id']:x['conditional_key'] for x in g if x['group']=='FrgCurrentW'}
    require(len(g)==2823 and len(keys)==2592 and len(set(keys.values()))==1440,'grammar')
    result['conditional_keys']=len(set(keys.values()))
    jobs=list(lines('queue'))
    require(len(jobs)==2621,'jobs')
    stream=lines('native')
    result['serial'],series=serial(jobs,stream)
    write('comparison',series)
    result['frg'],frg=current(jobs[27:],stream,keys)
    crossjobs=list(lines('cross'))
    require(len(crossjobs)==len({j['id'] for j in crossjobs})==7818,'cross')
    result['interaction'],inter=current(crossjobs,lines('interaction'),keys)
    physjobs=list(lines('physical_queue'))
    require(len(physjobs)==len({j['id'] for j in physjobs})==15636 and all(identity({k:v for k,v in j.items() if k!='id'})==j['id'] for j in physjobs),'physical')
    result['physical'],phys=current(physjobs,lines('physical'),keys)
    write('work',frg+inter+phys)
    result['g2'],probes=g2(json.loads((d/'coefficients.json').read_bytes()))
    write('g2',probes)
    r=json.loads((d/'rdi.json').read_bytes())
    reports=r['native_directed_interval']['interval_reports']
    require(len(reports)==len(r['recipes'])==5 and all(x['status']=='finite_report' or
        (x['status']=='verifier_error' and x['exact_stiff_blowup_classified'] is True) for x in reports),'native')
    result['rdi']={k:r[k] for k in ['eliminated_by_full_probes','survivors_under_scalar_main']}
    result['rdi']['native_status']=Counter(i['status'] for i in reports)
    (out/'RESEARCH.json').write_text(json.dumps(result,indent=2,sort_keys=True,allow_nan=False)+'\n')
if __name__=='__main__': run(Path(sys.argv[1]),Path(sys.argv[2]))
