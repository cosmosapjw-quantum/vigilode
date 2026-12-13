"""Independent frozen C8/ORC audit; no protected data or solver runs."""
from generate import *
import importlib.util,struct,math,gzip
from fractions import Fraction as F
from statistics import median
src=HOME.parent/'20261213_rc_mass_cost'
spec=importlib.util.spec_from_file_location('old',src/'verify.py')
old=importlib.util.module_from_spec(spec)
spec.loader.exec_module(old)
sizes=(64,65,180)
arms=('guard','safe_mass','rc_extent','final')
order=[[0,1,3,2],[1,2,0,3],[2,3,1,0],[3,0,2,1]]
def digest(b):return hashlib.sha256(b).hexdigest()
def panel(rows,witness,pinned):
    require(len(rows)==432 and set(witness)==set(sizes),'grid')
    cells={}
    pos=0
    for b in range(12):
        for n in sizes[b%3:]+sizes[:b%3]:
            for slot,a in enumerate(order[b%4]):
                for rep in range(3):
                    v=rows[pos];pos+=1
                    key=[v[k] for k in ('n','block','position','arm','rep','cpu')]
                    require(canonical(key)==canonical([n,b,slot,arms[a],rep,8]),'order or cpu')
                    c=v['counters']
                    require(type(v['accepted_steps']) is int and c['accepted_steps']==v['accepted_steps']
                            and v['attempts']==v['accepted_steps']+v['rejected_steps'],'step count')
                    require(type(v['total_solve_ns']) is int and v['total_solve_ns']>0,'timing')
                    cells[n,b,arms[a],rep]=v['total_solve_ns']
    for n in sizes:
        raw=witness[n]
        g=[v for v in rows if v['n']==n]
        steps=g[0]['accepted_steps']
        require(len(raw)==8*((steps+1)*(n+1)+129*n),'state length')
        z=struct.unpack('<'+'d'*(len(raw)//8),raw)
        require(all(map(math.isfinite,z)),'nonfinite')
        clock=z[:(steps+1)*(n+1):n+1]
        require(clock[0]==0.0 and clock[-1]==0.25 and all(x<y for x,y in zip(clock,clock[1:])),'time policy')
        require(digest(raw)==pinned[n] and all(v['witness']==pinned[n] for v in g),'reference pin')
    old.validate_c8_panel(rows,witness)
    result={}
    for n in sizes:
        def val(b,a):return median(cells[n,b,a,i] for i in range(3))
        def ratios(den):return [val(b,'final')/val(b,den) for b in range(12)]
        result[n]=dict(over_guard=median(ratios('guard')),over_extent=median(ratios('rc_extent')),
            worst_over_extent=max(ratios('rc_extent')),wins=sum(v<1 for v in ratios('rc_extent')),
            median_ns=median(val(b,'final') for b in range(12)))
    return result
def oracle(rows,ref):
    require(len(rows)==18,'count')
    key=lambda r:(r['family'],r['case'],r.get('n'))
    got={key(v):canonical(v) for v in rows}
    require(len(got)==18 and got==ref,'oracle keys or values')
def audit():
    raw=src/'raw'
    rows=old.read_jsonl_gz(raw/'final-timing.jsonl.gz')
    witness={n:gzip.decompress((raw/f'witness-{n}.bits.gz').read_bytes()) for n in sizes}
    prev=src.parent/'20261213_rc_extent/raw'
    pinned={n:digest(gzip.decompress((prev/f'witness-{n}.bits.gz').read_bytes())) for n in sizes}
    result=panel(rows,witness,pinned)
    failures=[]
    def reject(k,fn):
        try:fn()
        except ValueError:failures.append(k);return
        raise AssertionError('undetected '+k)
    for name in ['negative_position','cpu','truncated_state','NaN','finite_rewrite','reorder']:
        r=deepcopy(rows); w=witness.copy()
        if name=='negative_position':
            for row in r: row['position']-=4
        elif name=='cpu':r[0]['cpu']=99
        elif name=='reorder': r[0],r[1]=r[1],r[0]
        else:
            z=w[64]
            if name=='truncated_state':
                cut=15*65*8
                w[64]=z[:cut-65*8]+z[cut:]
            else:w[64]=z[:8]+struct.pack('<d',math.nan if name=='NaN' else 27.)+z[16:]
            for v in r:
                if v['n']==64:v['witness']=digest(w[64])
        old.validate_c8_panel(r,w)
        reject(name,lambda:panel(r,w,pinned))
    data=old.read_jsonl_gz(raw/'final-oracle.jsonl.gz')
    ref={(v['family'],v['case'],v.get('n')):canonical(v) for v in data}
    oracle(data,ref)
    for name in ['duplicated_oracle','false_error']:
        x=deepcopy(data)
        if name=='duplicated_oracle':x[0]=x[1]
        else:x[0]['max_err']=10
        require(len(x)==18 and all(v['ok'] is True for v in x) and
            sorted({v['family'] for v in x})==[f'ORC-{i}' for i in range(2,9)],'parent oracle predicate')
        reject(name,lambda:oracle(x,ref))
    t=2.**51; u=math.nextafter(.5,0.); scale=2.**-1021; lhs=2.**-1022
    gap=F(lhs)-F(u)*F(scale)
    require(u*scale==lhs and gap==F(1,2**1075),'boundary')
    require(F(1+2.**-52)*F(1-2.**-52)==1-F(1,2**104),'real')
    return dict(parent_c8=result,accepted_by_old_predicate_rejected_here=failures,
          oracle_5=dict(prev_gap=t-math.nextafter(t,0.),next_gap=math.nextafter(t,math.inf)-t,
           exact_deficit='2^-1075',fast_floor='2^-1021',real_vs_rounded_gap='2^-104'),
          orc7_offdiag_original=data[-2]['offdiag_kind'],release='HOLD')
if __name__=='__main__':print(json.dumps(audit(),sort_keys=True,indent=2))
