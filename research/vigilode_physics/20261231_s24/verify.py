"""Independent checks in a fresh output directory. No network."""
import sys,csv,json
from pathlib import Path
from math import factorial,prod,sqrt
from fractions import Fraction
import numpy as np
from scipy.linalg import expm
from jones import oracle4

def read(path):
    with path.open() as f:return list(csv.DictReader(f))

def check(ok,why):
    if not ok:raise ValueError(why)

def save(path,rows):
    with path.open("w",newline="") as f:
        w=csv.DictWriter(f,fieldnames=list(rows[0]))
        w.writeheader()
        w.writerows(rows)

def projected(l,nu,t,q,polarized=True):
    modes=[(s,j) for j in range(l+1) for s in (0,2) if j>=s and (s==0 or polarized)]
    mat=-float(nu)*np.eye(len(modes))
    v=np.zeros(len(modes))
    for k,(s,j) in enumerate(modes):
        if j>s:
            m=modes.index((s,j-1))
            mat[k,m]=np.sqrt((j-s)*(j+s)/(4*j*j-1))
            mat[m,k]=-mat[k,m]
        if j==2:v[k]=1. if s==0 else -np.sqrt(6.)
    mat[0,0]=0.
    mat+=nu/10*np.outer(v,v)
    y=np.zeros(len(modes)); y[0]=1.;y[2]=-q/np.sqrt(5.)
    z=expm(t*mat)@y
    return np.array([z[0],z[1],-z[2],-z[3] if polarized else 0.])

def bound_sq(l,nu,t):
    r=l-1
    b=prod(Fraction((k+1)**2,(2*k+1)*(2*k+3)) for k in range(2,l+1))
    a=Fraction(t**(2*r),factorial(2*r))
    if nu*t>1:a=min(a,Fraction(t,nu**(2*r-1)))
    return Fraction(21,20)*(b*a)**2

def transport(root):
    rows=read(root/'thomson.csv')
    expect={(t,n,q,e,p) for t in (2,8,16) for n in (0,1,10,100) for q in (-.5,.5)
            for e,p in ((0,10),(1e-4,10),(1e-4,12),(1e-7,10),(1e-7,12))}
    results=[]; vals={}
    for r in rows:
        t,nu,q,e,p,l=[f(r[k]) for f,k in zip((int,int,float,float,int,int),('t','nu','q','budget','p','L'))]
        key=(t,nu,q,e,p)
        expect.remove(key)
        x=np.array([float(r[k]) for k in ('E','phase_dipole','I2','Q2')])
        check(np.isfinite(x).all(),'nonfinite')
        vals[key]=x
        j=np.array(oracle4(t,nu,q,120))
        fine=projected(l,nu,t,q)
        defect=np.linalg.norm(j-oracle4(t,nu,q,80))
        time=np.linalg.norm(x-fine)
        closure=np.linalg.norm(fine-j)
        total=np.linalg.norm(x-j)
        a=abs(projected(48,nu,t,q,False)[0]-j[0])
        check(time<1e-8 and defect<1e-10,('integrator or Jones mismatch',key,time,defect))
        bound=None
        if e:
            sq=bound_sq(l,nu,t)
            bound=sqrt(sq)
            exact_budget=Fraction(str(e))**2
            check(sq<=exact_budget and all(bound_sq(k,nu,t)>exact_budget for k in range(2,l)),'order')
            check(abs(bound-float(r['bound']))<1e-12*bound,'bound value')
            check(closure<=bound+1e-10 and total<=bound+1e-8,('closure failure',key,closure,total,bound))
        else: check(l==2,'control')
        results.append(dict(t=t,nu=nu,q=q,budget=e,p=p,L=l,E_ref=j[0],dip_ref=j[1],I2_ref=j[2],
          Q2_ref=j[3],ref_gap=defect,temporal=time,closure=closure,total=total,
          E_error=abs(x[0]-j[0]),Q2_error=abs(x[3]-j[3]),scalar_only_E_error=a,bound=bound))
    check(not expect,'missing cases')
    save(root/'low_block.csv',results)
    both=max(np.linalg.norm(x-vals[(t,n,q,e,10)]) for (t,n,q,e,p),x in vals.items() if p==12)
    check(both<1e-8,'temporal refinement')
    stats=dict(rows=len(rows),refinement=both)
    for name in ['ref_gap','temporal','scalar_only_E_error']:
        stats[name]=max(x[name] for x in results)
    for eps in [0.,1e-4,1e-7]:
        sub=[x for x in results if x['budget']==eps and x['p']==10]
        stats[str(eps)]={k:max(x[k] for x in sub) for k in ('total','closure','E_error','Q2_error','L')}
        stats[str(eps)]['orders']=[[x['L'] for x in sub if x['nu']==nu and x['q']>0] for nu in [0,1,10,100]]
    return stats

def pulse(g,n):
    if g==1:
        h=np.pi/n
        w=2*np.sin(np.pi/(2*n))*np.sin(h*(np.arange(n)+.5))*h
        edge=.5*np.sin(h*np.arange(1,n))
        diff=np.diff(np.eye(n),axis=0)
        mer=-(diff.T*edge)@diff/w[:,None]
        s=np.sin(h*(np.arange(n)+.5))
        t=.02*h*h
        def column(m):
            z=(np.cos(m*h)-1)/(s*w)
            return expm(t*(mer+np.diag(z)))[:,n//2]
        y=np.fft.irfft(np.stack([column(m) for m in range(n+1)],1),n=2*n,axis=1).ravel()
        return y,w.repeat(2*n)/w[n//2]
    v=np.fft.ifft(np.exp(-.04*np.sin(np.pi*np.arange(n)/n)**2)).real
    u=v
    for i in range(1,g):u=np.kron(u,v)
    return u,np.ones_like(u)

def density(root):
    checks=[]
    for g in (1,2,3):
        for n in (8,16,32):
            a=np.fromfile(root/f'positive_{g}_{n}.bin',dtype='<f8')
            ref,w=pulse(g,n)
            check(a.shape==ref.shape and np.isfinite(a).all() and a.min()>=0,'state or sign')
            diff=max(abs(a-ref))
            mass=abs(w@a-1.)
            check(diff<1e-9 and mass<1e-10,'semigroup accuracy')
            checks.append(dict(g=g,n=n,minimum=a.min(),oracle_gap=diff,relative_mass_drift=mass))
    save(root/'pulse_check.csv',checks)
    rr=read(root/'positive.csv')
    check(len(rr)==21 and all(float(r['minimum'])>=0 and float(r['relative_mass'])<=1e-10 and float(r['truncation'])<=1e-13 for r in rr),'density')
    return dict(count=len(checks),min=min(x['minimum'] for x in checks),gap=max(x['oracle_gap'] for x in checks),drift=max(float(x['relative_mass']) for x in rr))

def audit(root):
    rows=read(root/'polar.csv')
    check(len(rows)==9 and all(0<=float(x['relative_rms'])<1e-10 for x in rows),'angular')
    summary=dict(polar_max=max(float(x['relative_rms']) for x in rows),density=density(root),periodic=periodic(root),transport=transport(root))
    result=json.dumps(summary,indent=2,allow_nan=False)
    print(result)
    (root/'metrics.json').write_text(result+'\n')


def periodic(root):
    # Construct probability weights by solving the moment equations independently.
    records=[]
    for name in ['periodic','periodic8']:
        rows=read(root/(name+'.csv'))
        expected={(d,n,k) for d in (2,3) for n in (8,16,32,64) for k in (0,1,2)}
        for row in rows:
            d,n,k,m=(int(row[j]) for j in ['d','n','k','steps'])
            expected.remove((d,n,k))
            r=float(row['r'])
            check(m>=1 and 0.199999<=r<=.400001 and abs(r*m-.4*n**2/(d*4*np.pi**2))<1.e-12,'time span')
            check(float(row['minimum'])>=0 and float(row['mass_error'])<1e-10,'sign / mass')
            z=np.linalg.solve(np.array([[1.,2,2,2]]+[[0]+[2.*j**i for j in range(1,4)] for i in [2,4,6]]),[1.,2*r,12*r*r,120*r**3])
            check(min(z)>0.,'kernel weights')
            if k:
                x=2*np.pi*k/n
                amp=(z[0]+2*z[1:]@np.cos(x*np.arange(1,4)))**(m*d)
                a=float(row['amplitude'])
                check(abs(amp-a)<1e-11 and abs(float(row['relative_rms'])-abs(amp-np.exp(-.4*k*k)))<1e-11,'symbol')
                records.append(dict(kernel=name,d=d,n=n,k=k,amp=amp,gap=abs(amp-a),error=float(row['relative_rms'])))
        check(not expected,'missing rows')
    save(root/'periodic_check.csv',records)
    return {name:max(row['error'] for row in records if row['kernel']==name and row['n']==32 and row['k']==1) for name in ('periodic','periodic8')}

if __name__=='__main__':audit(Path(sys.argv[1]))
