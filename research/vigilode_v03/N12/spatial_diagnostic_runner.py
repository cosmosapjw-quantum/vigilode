"""N12 independent static diagnostics, no time integration or source edits."""
import numpy as np, scipy, scipy.fft as fft, mpmath as mp
import json, math, sys, pathlib, hashlib, platform, time
from fractions import Fraction
from functools import reduce
N=pathlib.Path(__file__).resolve().parent
src=N/'ORIGINAL_FAILURES.json'
original=json.loads(src.read_text())['original_raw_records']
out={};checks=[]
def check(x,label):
 assert bool(x),label
 checks.append(label)
def order(e):return [math.log2(a/b) for a,b in zip(e,e[1:])]
def mx(a):return np.max(np.abs(a))
def f64(a):return float(a)
def close(a,b,label,atol=3e-10,rtol=3e-8):
 check(abs(a-b)<=atol+rtol*abs(b),label+f' {a:.16g} vs {b:.16g}')
def orders_check(e,o,label):
 for a,b in zip(order(e),o):close(a,b,label,atol=3e-13,rtol=3e-13)
def broadcast(v,i,d):
 sh=[1]*d;sh[i]=len(v);return v.reshape(sh)
def make_factors(n,L,bc,dtype,phase=0):
 dt=dtype;pi=dt('3.1415926535897932384626433832795028841971693993751');L=dt(L)
 x=(np.arange(n,dtype=dt)+dt('.5'))*L/n
 k=(2 if bc=='P' else 1)*pi/L
 s=np.sin(k*x+dt(phase));c=np.cos(k*x+dt(phase))
 if bc=='P':g=np.exp(s);g2=k*k*(c*c-s)*g
 elif bc=='N':g=np.exp(c);g2=k*k*(s*s-c)*g
 else:
  e=np.exp(x/L);g=s*e;g2=e*(-k*k*s+2*k*c/L+s/(L*L))
 return g,g2
def tensor_field(cells,lengths,bc,D,dtype,phase=0):
 d=len(cells);parts=[make_factors(n,L,b,dtype,phase) for n,L,b in zip(cells,lengths,bc)]
 g=[broadcast(p[0],i,d) for i,p in enumerate(parts)]
 u=reduce(np.multiply,g)
 lap=np.zeros(cells,dtype=dtype)
 for i,(_,g2) in enumerate(parts):
  term=broadcast(g2,i,d)*dtype(D[i])
  for j in range(d):
   if j!=i:term=term*g[j]
  lap+=term
 return u,lap
def lap_grid(u,lengths,bc,D):
 dt=u.dtype.type;r=np.zeros_like(u)
 for i,(n,L,b,a) in enumerate(zip(u.shape,lengths,bc,D)):
  prev=np.roll(u,1,axis=i);nxt=np.roll(u,-1,axis=i)
  if b!='P':
   sl=[slice(None)]*u.ndim;sl[i]=0;sl=tuple(sl)
   prev[sl]=u[sl] if b=='N' else -u[sl]
   sl=list(sl);sl[i]=-1;sl=tuple(sl)
   nxt[sl]=u[sl] if b=='N' else -u[sl]
  h=dt(L)/n;r+=dt(a)/h/h*((prev-u)+(nxt-u))
 return r
# Separable transform: periodic DFT; Neumann DCT-II; Dirichlet DST-II
# (orthonormal inverse). Eigenvalues exact trigonometric formula; no CG used.
def spectral_solve(f,lengths,bc,D):
 dt=f.dtype.type;pi=dt('3.1415926535897932384626433832795028841971693993751')
 denom=np.ones(f.shape,dtype=dt);z=f.copy()
 for i,(n,L,b,a) in enumerate(zip(f.shape,lengths,bc,D)):
  k=np.arange(n,dtype=dt)
  if b=='P':lam=-4*dt(a)*(n/dt(L))**2*np.sin(pi*k/n)**2;z=fft.fft(z,axis=i,norm='ortho',workers=1)
  elif b=='N':lam=-4*dt(a)*(n/dt(L))**2*np.sin(pi*k/(2*n))**2;z=fft.dct(z,type=2,axis=i,norm='ortho',workers=1)
  else:lam=-4*dt(a)*(n/dt(L))**2*np.sin(pi*(k+1)/(2*n))**2;z=fft.dst(z,type=2,axis=i,norm='ortho',workers=1)
  denom-=broadcast(lam,i,f.ndim)
 z=z/denom
 for i,b in reversed(list(enumerate(bc))):
  if b=='P':z=fft.ifft(z,axis=i,norm='ortho',workers=1)
  elif b=='N':z=fft.idct(z,type=2,axis=i,norm='ortho',workers=1)
  else:z=fft.idst(z,type=2,axis=i,norm='ortho',workers=1)
 imag=mx(z.imag) if np.iscomplexobj(z) else 0.
 return z.real,imag
def c1_level(cells,L,bc,D,old):
 results=[]
 for dt in [np.float64,np.longdouble]:
  u,lap=tensor_field(cells,L,bc,D,dt);f=u-lap
  x,imag=spectral_solve(f,L,bc,D)
  residual=f-x+lap_grid(x,L,bc,D)
  e=mx(x-u)/mx(u)
  normf=np.sqrt(np.sum(f*f,dtype=dt))
  results.append((e,mx(residual)/mx(u),normf/mx(u),imag,x))
 a,b=results
 e=f64(b[0]);diff=f64(mx(a[-1].astype(np.longdouble)-b[-1]))
 rec={'cells':cells,'spectral_error':e,'double_error':f64(a[0]),'longdouble_residual_over_umax':f64(b[1]),'double_residual_over_umax':f64(a[1]),'precision_solution_difference_absolute':diff,'imaginary_leakage':f64(b[3]),'normf2_over_umax':f64(b[2]),'static_error_source':'spectral solve, longdouble; residual diagnostic, no rigorous floating enclosure'}
 check(abs(a[0]-b[0])<1e-10,'C1 precision agreement '+str(cells)+str(bc))
 if old:
  close(e,old['error'],'C1 historical error '+str(cells)+str(bc))
  bound=old['cg_true_relative_residual']*f64(b[2])
  rec.update(historical_error=old['error'],historical_cg_iters=old['cg_iterations'],historical_cg_relres=old['cg_true_relative_residual'],cg_residual_based_relative_error_scale=bound,cg_scale_over_spatial_error=bound/e,observed_error_difference=abs(e-old['error']))
  rec['strict_diagnostic_ratio_lt_1e_minus_5']=bound<1e-5*e
  check(math.isfinite(bound) and bound>=0,'C1 residual scale finite '+str(cells)+str(bc))
 return rec
c1=[]
for r in original['c1_cartesian_helmholtz_convergence']['rows']:
 orders_check(r['errors'],r['orders'],'C1 old order')
 L=r['lengths'];bc=r['boundaries'];D=r['diffusivity']
 levels=[c1_level(v['cells'],L,bc,D,v) for v in r['levels']]
 ext=None
 if r['case']=='3D' and bc==['P']*3:ext=c1_level([64]*3,L,bc,D,None)
 es=[v['spectral_error'] for v in levels]
 c1.append({'case':r['case'],'boundaries':bc,'lengths':L,'diffusivity':D,'levels':levels,'orders':order(es),'historical_orders':r['orders'],'original_pass':r['pass'],'one_finer_diagnostic':None if ext is None else {**ext,'adjacent_order':order([es[-1],ext['spectral_error']])[0]}})
out['C1']=c1
print('C1 all original rows independently reproduced; additional PPP64',flush=True)
# C2 separable exact-real trigonometric ring formula; mp precision, no array stencil.
mp.mp.dps=65
names=[('Y10',1,0,lambda t:mp.cos(t)),('Y20',2,0,lambda t:(3*mp.cos(t)**2-1)/2),('Y11',1,1,lambda t:mp.sin(t)),('Y21',2,1,lambda t:mp.sin(t)*mp.cos(t)),('Y22',2,2,lambda t:mp.sin(t)**2)]
def c2_level(n,l,m,F):
 h=mp.pi/n;theta=[(i+mp.mpf('.5'))*h for i in range(n)]
 f=[F(t) for t in theta]; C=mp.mpf(1)/8;lam=-C*l*(l+1);s=mp.sin(h/2)
 P=[mp.cos(m*(j+mp.mpf('.5'))*h) for j in range(2*n)]
 pm=max(map(abs,P));norm=max(map(abs,f))*pm*abs(lam)
 ring=[]
 for i,t in enumerate(theta):
  st=mp.sin(t);north=0 if i==0 else mp.sin(i*h)*(f[i-1]-f[i]);south=0 if i==n-1 else mp.sin((i+1)*h)*(f[i+1]-f[i])
  v=C*(north+south)/(2*h*s*st)+C*(2*mp.cos(m*h)-2)*f[i]/(2*h*s*st**2)
  ring.append(v-lam*f[i])
 ids=[i for i in range(n) if Fraction(1,6)<=Fraction(2*i+1,2*n)<=Fraction(5,6)]
 band=max(ids,key=lambda i:abs(ring[i]))
 num=abs(ring[band])*pm; pole=max(abs(ring[0]),abs(ring[-1]))*pm
 weighted=mp.sqrt(sum(mp.sin(t)*v*v for t,v in zip(theta,ring))/sum(mp.sin(t)*(lam*v)**2 for t,v in zip(theta,f)))
 res={'n':n,'band_cells':len(ids)*2*n,'first_band_theta_over_pi':str(Fraction(2*ids[0]+1,2*n)),'max_ring_theta_over_pi':str(Fraction(2*band+1,2*n)),'band_error':float(num/norm),'pole_error':float(pole/norm),'weighted_l2':float(weighted),'sample_norm':float(norm)}
 if m==0:
  if l==1:
   def err(x):return 2*C*(1-mp.sin(h)/h)*x
   fixed=abs(err(mp.sqrt(3)/2))/(2*C)
   for t,r in zip(theta,ring):check(abs(r-err(mp.cos(t)))<mp.mpf('1e-58'),'C2 Y10 identity')
  else:
   def err(x):return C*(-3*mp.sin(h)/h*((1+2*mp.cos(h))*x*x-(1+mp.cos(h))/2)+3*(3*x*x-1))
   fixed=max(abs(err(mp.sqrt(3)/2)),abs(err(0)))/(6*C)
   for t,r in zip(theta,ring):check(abs(r-err(mp.cos(t)))<mp.mpf('1e-58'),'C2 Y20 identity')
  res['fixed_continuous_band_sup_normalized']=float(fixed)
  res['sampling_factor']=float((num/norm)/fixed)
 return res
c2=[]
for (name,l,m,F),r in zip(names,original['c2_sphere_convergence']['rows']):
 check(name==r['mode'],'C2 mode order');orders_check(r['band_errors'],r['band_orders'],'C2 old order')
 ls=[c2_level(n,l,m,F) for n in (16,32,64,128,256)]
 for i,v in enumerate(ls[:4]):
  for k,q in [('band_error','band_errors'),('pole_error','pole_ring_errors'),('weighted_l2','weighted_l2_errors')]:close(v[k],r[q][i],f'C2 {name} {k} {v["n"]}',atol=5e-10)
  check(v['band_cells']==original['c2_sphere_convergence']['levels'][i]['band_cells'],'C2 band mask count')
 rec={'mode':name,'levels':ls,'original_orders':r['band_orders'],'independent_band_orders':order([v['band_error'] for v in ls[:4]]),'original_pass':r['band_pass'],'finer_band_order':order([v['band_error'] for v in ls])[-1],'pole_orders':order([v['pole_error'] for v in ls])}
 if m==0:
  rec['fixed_band_orders']=order([v['fixed_continuous_band_sup_normalized'] for v in ls])
  rec['sampling_order_correction']=order([v['sampling_factor'] for v in ls])
  for a,b,c in zip(order([v['band_error'] for v in ls]),rec['fixed_band_orders'],rec['sampling_order_correction']):close(a,b+c,'C2 order split',atol=3e-13)
 c2.append(rec)
out['C2']=c2
print('C2 all five harmonic rows, exact zonal formulas and fixed band',flush=True)
# C7 same source, continuous reaction cancels algebraically in RHS difference.
def c7_level(model,d,m,old):
 cells=[m]*d;L=[1.,2.,.5][:d];bc=['P']*d
 rows=[]
 for dt in [np.float64,np.longdouble]:
  # direct full RHS versus independently isolated diffusion truncation
  a,la=tensor_field(cells,L,bc,[1.]*d,dt,0);b,lb=tensor_field(cells,L,bc,[1.]*d,dt,1)
  u=dt(.3)*a;v=dt(.2)*b;lu=dt(.3)*la;lv=dt(.2)*lb
  if model=='GrayScott':
   R=[-u*v*v+dt(.04)*(1-u),u*v*v-(dt(.04)+dt(.06))*v];Ds=[dt(.002),dt(.001)];y=[u,v];lap=[lu,lv]
  elif model=='Brusselator':
   R=[1+u*u*v-(dt(3.4)+1)*u,dt(3.4)*u-u*u*v];Ds=[dt(.002),dt(.004)];y=[u,v];lap=[lu,lv]
  elif model=='AllenCahn':
   u=dt(.5)*a-dt(.6);R=[u-u*u*u];Ds=[dt(.01)];y=[u];lap=[dt(.5)*la]
  else:R=[v,-np.sin(u)];Ds=[dt(0),dt(.5)];y=[v,u];lap=[lv,lu]
  f=[r+D*ell for r,D,ell in zip(R,Ds,lap)]
  # native uses scaled neighbor differences; diagnostic uses separate derivative and reaction
  fd=[r+lap_grid(yy,L,bc,[D]*d) for r,D,yy in zip(R,Ds,y)]
  err=[D*(lap_grid(yy,L,bc,[1.]*d)-ell) for D,yy,ell in zip(Ds,y,lap)]
  num=max(mx(vv) for vv in err);den=max(mx(vv) for vv in f)
  full=max(mx(x-y) for x,y in zip(fd,f));split=max(mx(x-y-z) for x,y,z in zip(fd,f,err))
  rows.append((num,den,full,split))
 a,b=rows;num,den,full,split=b;e=num/den
 check(abs(a[0]/a[1]-e)<1e-10,'C7 precision agreement')
 check(split<1e-11*max(1,den),'C7 diffusion/reaction cancellation')
 if old is not None:close(float(e),old,f'C7 historical {model}/{d}/{m}')
 return {'m':m,'numerator':float(num),'denominator':float(den),'relative_error':float(e),'full_rhs_relative_error':float(full/den),'reaction_cancellation_roundoff':float(split),'double_vs_longdouble_error_difference':float(abs(a[0]/a[1]-e)),'historical_error':old}
c7=[]
for r in original['c7_reaction_truncation']['rows']:
 m=r['model'];d=r['dims'];orders_check(r['errors'],r['orders'],'C7 old order')
 levels=[c7_level(m,d,n,e) for n,e in zip(r['ladder'],r['errors'])]
 if m=='GrayScott' and d==3:levels.append(c7_level(m,d,64,None))
 den=levels[len(r['ladder'])-1]['denominator']
 for x in levels:x['fixed_denominator_error']=x['numerator']/den
 es=[v['relative_error'] for v in levels];nu=order([v['numerator'] for v in levels]);de=order([v['denominator'] for v in levels])
 for a,b,c in zip(order(es),nu,de):close(a,b-c,'C7 order decomposition',atol=3e-13)
 c7.append({'model':m,'dims':d,'levels':levels,'original_orders':r['orders'],'orders':order(es),'numerator_orders':nu,'denominator_orders':de,'original_pass':r['pass']})
out['C7']=c7
print('C7 all original rows reproduced; 3D GrayScott64 extra',flush=True)
out.update(status='PASS_DIAGNOSTIC_NOT_ORIGINAL_QUALIFICATION',assertions=len(checks),checks_by_family={k:sum(s.startswith(k) for s in checks) for k in ('C1','C2','C7')},scope='independent static numerical diagnostics; no production edits or temporal integration; not formal outward roundoff certification',versions={'python':sys.version,'numpy':np.__version__,'scipy':scipy.__version__,'mpmath':mp.__version__,'longdouble_mantissa':np.finfo(np.longdouble).nmant+1})
pathlib.Path(sys.argv[1]).write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print('ASSERTIONS',len(checks),flush=True)
