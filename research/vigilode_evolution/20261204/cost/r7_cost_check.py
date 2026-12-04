"""R7 finite Fourier/true-residual checks and exact f64 expansion vs Fraction."""
import cmath, hashlib, itertools, json, math, pathlib, platform, random, resource, time
from fractions import Fraction
ROOT=pathlib.Path(__file__).resolve().parents[4]
OUT=pathlib.Path(__file__).with_name("R7_CHECK.json")
resource.setrlimit(resource.RLIMIT_AS,(512*1024**2,512*1024**2))
resource.setrlimit(resource.RLIMIT_CPU,(20,20))
started=time.time()
def expansion(xs):
    parts=[]
    for x in xs:
        q=x;out=[]
        for a in parts:
            s=q+a;bv=s-q;av=s-bv;tail=(q-av)+(a-bv)
            if not all(math.isfinite(v) for v in (s,bv,av,tail)):return None
            if tail:out.append(tail)
            q=s
        if q:out.append(q)
        parts=out
    return parts
def coords(i,cells):
    x=[]
    for n in cells:x.append(i%n);i//=n
    return x
def index(x,cells):
    i=0;s=1
    for a,n in zip(x,cells):i+=a*s;s*=n
    return i
def matrix(cells,rates):
    a=[{} for _ in range(math.prod(cells))]
    for j,row in enumerate(a):
        d=0.;x=coords(j,cells)
        for axis,(m,r) in enumerate(zip(cells,rates)):
            for step in [-1,1]:
                y=x[:];y[axis]=(y[axis]+step)%m;i=index(y,cells)
                row[i]=row.get(i,0.)+r;d-=r
        row[j]=d
    return a
def apply(a,v):return [sum(w*v[k] for k,w in row.items()) for row in a]
def norm(v):return math.sqrt(sum(abs(z)**2 for z in v))
cases=[([2],[.125]),([5],[.1]),([2,3],[.125,.25]),([5,3],[.125,.5]),([4,3,2],[.125,.25,.5]),([36,28],[32.4,19.6])]
rows=[];checks=0
for cells,rates in cases:
    n=math.prod(cells);a=matrix(cells,rates);diag=a[0][0]
    frac=Fraction(diag)+sum((2*Fraction(r) for r in rates),Fraction())
    assert frac==0 and expansion([diag]+[r for r in rates for _ in range(2)])==[]
    modes=list(itertools.product(*(range(m) for m in cells))) if n<=24 else [(0,0),(1,0),(0,1),(18,14),(7,9),(35,27)]
    worst=0.;data=[]
    for k in modes:
        v=[math.prod(cmath.exp(2j*math.pi*((ka*xa)%m)/m) for ka,xa,m in zip(k,coords(i,cells),cells)) for i in range(n)]
        lam=-4*sum(r*math.sin(math.pi*ka/m)**2 for r,ka,m in zip(rates,k,cells))
        defect=max(abs(x-lam*y) for x,y in zip(apply(a,v),v))/max(1.,abs(lam))
        assert defect<2e-12,(cells,k,defect)
        worst=max(worst,defect);checks+=1
        if n<=24:data.append((lam,v))
    res=[]
    if n<=24:
        b=[math.sin(.7*(i+1))+.2*math.cos(.31*i) for i in range(n)]
        for shift in [0.,1e-4,.2,10.]:
            coef=[sum(z.conjugate()*r for z,r in zip(v,b))/n/(1-shift*lam) for lam,v in data]
            x=[sum(z*v[i] for z,(_,v) in zip(coef,data)) for i in range(n)]
            rr=[bi-(xi-shift*li) for bi,xi,li in zip(b,x,apply(a,x))]
            e=norm(rr)/norm(b);assert e<2e-12,(cells,shift,e)
            res.append({"shift":shift,"true_relative_residual":e});checks+=1
    rows.append({"cells":cells,"rates":rates,"n":n,"exact_diagonal_balance":str(frac),"modes_checked":len(modes),"max_eigen_defect":worst,"resolvent":res})
rng=random.Random(20261204);rejected=0
for i in range(2048):
    rates=[math.ldexp(rng.random(),rng.randint(-800,800)) for _ in range(1+i%3)]
    d=0.
    for r in rates:d-=r;d-=r
    xs=[d]+[r for r in rates for _ in range(2)]
    q=sum((Fraction(x) for x in xs),Fraction());exp=expansion(xs)
    assert exp is not None
    assert sum((Fraction(x) for x in exp),Fraction())==q
    assert (not exp)==(q==0);rejected+=bool(exp)
negative=[-.6000000000000001,.1,.1,.2,.2]
assert sum((Fraction(x) for x in negative),Fraction())==Fraction(-1,18014398509481984)
assert expansion(negative)
paths=["crates/vigilode/src/imex_spatial.rs","crates/vigilode/src/spatial.rs","crates/vigilode/src/spatial/separable.rs","crates/vigilode/src/spatial/adjoint.rs","crates/rodas5p-integrators/src/imex_rosenbrock.rs","crates/rodas5p-core/src/sparse_direct.rs","crates/vigilode/examples/rdi_profile/models.rs","Cargo.lock"]
sources={p:hashlib.sha256((ROOT/p).read_bytes()).hexdigest() for p in paths}
faer=pathlib.Path("/home/cosmosapjw/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/faer-0.24.4/src/sparse/linalg/lu.rs")
sources[str(faer)]=hashlib.sha256(faer.read_bytes()).hexdigest()
record={"assertion_tested":"Exact expansion matches rational arithmetic on 2048 finite seeded examples; independent stencil Fourier eigen/resolvent checks on six shapes. Not a proof of all native FFT executions.","status":"completed","python":platform.python_version(),"seed":20261204,"wall_seconds":time.time()-started,"caps":{"cpu_seconds":20,"address_space_bytes":512*1024**2},"cases":rows,"mode_and_resolvent_checks":checks,"expansion_fraction_cases":2048,"nonzero_diagonal_cases":rejected,"diagonal_counterexample":{"values":negative,"exact_residual":"-1/18014398509481984"},"inputs_sha256":sources,"script_sha256":hashlib.sha256(pathlib.Path(__file__).read_bytes()).hexdigest()}
OUT.write_text(json.dumps(record,indent=2)+"\n")
print(json.dumps({"status":record["status"],"mode_and_resolvent_checks":checks,"exact_cases":2048,"wall_seconds":record["wall_seconds"],"output":str(OUT)}))
