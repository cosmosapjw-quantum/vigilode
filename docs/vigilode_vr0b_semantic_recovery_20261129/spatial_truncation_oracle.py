"""Independent NumPy stencils, compare V11 observed truncation errors.
No Rust imports, no fit, no changed historical thresholds."""
import json, pathlib, numpy as np
here=pathlib.Path(__file__).resolve().parent
records={}
for line in (here/'mol_green.log').read_text().splitlines():
    if 'V11_QUAL ' in line:
        row=json.loads(line.split('V11_QUAL ',1)[1])
        records[row['test']]=row['data']
def order(e):
    return np.log2(np.asarray(e[:-1])/e[1:]).tolist()
def fields(n,d,phase):
    L=[1.,2.,.5][:d]
    coords=np.ogrid[tuple(slice(0,n) for _ in range(d))]
    x=[2*np.pi*(i+.5)/n+phase for i in coords]
    g=np.exp(sum(np.sin(a) for a in x))
    exact=g*sum((2*np.pi/l)**2*(np.cos(a)**2-np.sin(a)) for a,l in zip(x,L))
    disc=sum((np.roll(g,1,j)-2*g+np.roll(g,-1,j))/(l/n)**2 for j,l in enumerate(L))
    return g,exact,disc
def reaction(n,d,model):
    a,la,da=fields(n,d,0.)
    b,lb,db=fields(n,d,1.)
    u,v=.3*a,.2*b
    if model=='GrayScott':
        f=lambda x,y:(.002*x-u*v*v+.04*(1-u),.001*y+u*v*v-.1*v)
    elif model=='Brusselator':
        f=lambda x,y:(1+u*u*v-4.4*u+.002*x,3.4*u-u*u*v+.004*y)
    elif model=='SineGordon':
        f=lambda x,y:(v,.5*x-np.sin(u))
    elif model=='AllenCahn':
        u=.5*a-.6
        f=lambda x,y:(.01*x+u-u**3,)
        la,da=.5*la,.5*da
        return max(np.max(np.abs(x-y)) for x,y in zip(f(la,lb),f(da,db)))/max(np.max(np.abs(x)) for x in f(la,lb))
    ref=f(.3*la,.2*lb); num=f(.3*da,.2*db)
    return float(max(np.max(np.abs(x-y)) for x,y in zip(ref,num))/max(np.max(np.abs(x)) for x in ref))
def sphere(nt):
    R,D=2.,.5
    dt=np.pi/nt; dp=dt; np_=2*nt
    faces=np.arange(nt+1)*dt
    t=(faces[:-1]+dt/2)[:,None]
    p=((np.arange(np_)+.5)*dp)[None,:]
    area=(R*R*dp*(np.cos(faces[:-1])-np.cos(faces[1:])))[:,None]
    mer=np.sin(faces)*dp/dt
    mer[[0,-1]]=0.
    band=((t[:,0]>=np.pi/6)&(t[:,0]<=5*np.pi/6))
    data={}
    for name,l,y in [('Y10',1,np.cos(t)+0*p),('Y20',2,1.5*np.cos(t)**2-.5+0*p),('Y11',1,np.sin(t)*np.cos(p)),('Y21',2,np.sin(t)*np.cos(t)*np.cos(p)),('Y22',2,np.sin(t)**2*np.cos(2*p))]:
        flux=mer[1:-1,None]*(y[1:]-y[:-1])
        acc=np.zeros_like(y)
        acc[:-1]+=flux;acc[1:]-=flux
        acc+=dt/(np.sin(t)*dp)*(np.roll(y,1,1)-2*y+np.roll(y,-1,1))
        err=D*acc/area+D*l*(l+1)/R**2*y
        scale=D*l*(l+1)/R**2*np.max(np.abs(y))
        e=np.abs(err)/scale
        data[name]={'band':float(np.max(e[band])),'pole':float(np.max(e[[0,-1]]))}
    return data
out={'reaction':[],'sphere':[]}
maxdiff=0.
for r in records['c7_reaction_truncation']['rows']:
    ns=r['ladder']+[2*r['ladder'][-1]]
    e=[reaction(n,r['dims'],r['model']) for n in ns]
    diff=max(abs(a-b) for a,b in zip(e,r['errors']))
    maxdiff=max(maxdiff,diff)
    out['reaction'].append({'model':r['model'],'dims':r['dims'],'ladder':ns,'errors':e,'orders':order(e),'legacy_abs_diff':diff})
ns=[16,32,64,128,256,512]
s=[sphere(n) for n in ns]
for r in records['c2_sphere_convergence']['rows']:
    name=r['mode']
    b=[x[name]['band'] for x in s];p=[x[name]['pole'] for x in s]
    diff=max(max(abs(a-z) for a,z in zip(b,r['band_errors'])),max(abs(a-z) for a,z in zip(p,r['pole_ring_errors'])))
    maxdiff=max(maxdiff,diff)
    out['sphere'].append({'mode':name,'ladder':ns,'band_errors':b,'band_orders':order(b),'pole_orders':order(p),'legacy_abs_diff':diff})
out['max_absolute_reproduction_difference']=maxdiff
assert maxdiff<1e-9, maxdiff
(here/'SPATIAL_TRUNCATION_ORACLE.json').write_text(json.dumps(out,indent=2)+'\n')
for r in out['reaction']: print(r['model'],r['dims'],r['orders'],r['legacy_abs_diff'])
for r in out['sphere']: print(r['mode'],r['band_orders'],r['pole_orders'],r['legacy_abs_diff'])
print('maxdiff',maxdiff)
