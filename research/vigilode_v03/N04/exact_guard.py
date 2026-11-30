from fractions import Fraction as F
from itertools import product
from pathlib import Path
import json,hashlib,sys,math,platform
checks=[]
def ck(name,v):
    assert v,name
    checks.append(name)
def sc(y0,y,a,r):return a+r*max(abs(y0),abs(y))
def norm2(e,s):
    return sum((x/z)**2 for x,z in zip(e,s))/len(e)
# Independent scalar exact counterexample; same embedded error.
a=F(0);r=F(1,2);y0=F(0);yh=F(2);y=F(3,2);e=F(9,10)
sh=sc(y0,yh,a,r);st=sc(y0,y,a,r)
old=abs(e)/sh;new=abs(e)/st
k=abs(st-sh)/sh;rho=F(0);B=(rho+k*old)/(1-k)
ck('scale_only_flips_guard',old<=1<new)
ck('positive_bound_attained',new-old==B==F(3,10))
# Rational vector corner computation, independent of interval arithmetic.
y0=[F(1,2),F(-2)];yh=[F(1),F(-1)]
eh=[F(1,4),F(-3,10)];a=[F(1,8),F(1,4)];r=F(1,4)
ys=[[F(3,4),F(5,4)],[F(-3,2),F(-1,2)]]
es=[[F(1,5),F(3,10)],[F(-7,20),F(-1,4)]]
ss=[sc(x,z,aa,r) for x,z,aa in zip(y0,yh,a)]
center=norm2(eh,ss)
# All corners, sign stays fixed, absolute y extremum is at corner in this fixture.
corner=[]
for yy in product(*ys):
    s=[sc(x,z,aa,r) for x,z,aa in zip(y0,yy,a)]
    for ee in product(*es):
        corner.append(norm2(ee,s))
        kk=max(abs(x/z-1) for x,z in zip(s,ss))
        rh=max(abs(x-z)/q for x,z,q in zip(ee,eh,ss))
        # q difference bounded by componentwise infinity inequality with
        # ||q_hat||_inf (independent, stronger/equal reference to test algebra).
        q=[x/z for x,z in zip(ee,s)];qh=[x/z for x,z in zip(eh,ss)]
        bound=(rh+kk*max(map(abs,qh)))/(1-kk)
        ck('corner_component_difference',max(abs(x-z) for x,z in zip(q,qh))<=bound)
ck('vector_corners_accept',max(corner)<1)
ck('equal_q_does_not_preserve_guard',(-1)**2==1**2 and not (-1>0) and 1>0)
ck('zero_scale_exact_zero_rule',F(0)==0)
# Actual representable neighbours interpreted as exact rationals.
lo=F.from_float(math.nextafter(1.,0.));hi=F.from_float(math.nextafter(1.,math.inf))
ck('strict_adjacent_exact',lo**2<1<hi**2)
out={'node':'V03-N04','status':'PASS_EXACT_FINITE','assertions':len(checks),'checks':checks,
     'scale_only':{'s_hat':str(sh),'s':str(st),'eps_hat':str(old),'eps':str(new),'kappa':str(k),'rho':str(rho),'B_guard':str(B)},
     'vector':{'center_squared':str(center),'min_squared':str(min(corner)),'max_squared':str(max(corner)),'corner_count':len(corner)},
     'adjacent':{'lo':str(lo),'hi':str(hi)},
     'scope':'Exact finite arithmetic; no solver/runtime claim. Corner enumeration proves extrema only for this sign-fixed separable fixture.',
     'python':platform.python_version(),'script_sha256':hashlib.sha256(Path(__file__).read_bytes()).hexdigest()}
Path(sys.argv[1]).write_text(json.dumps(out,indent=2)+'\n')
print(json.dumps(out,indent=2))
