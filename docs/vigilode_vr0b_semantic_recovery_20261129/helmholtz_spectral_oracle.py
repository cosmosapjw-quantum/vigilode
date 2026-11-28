"""Independent finite-grid Helmholtz oracle: tensor product of exact discrete eigenmodes.
No Rust stencil/CG code imported. Reproduce original coarse-ladder failure and extend one level.
Requires numpy and scipy. The historic >=1.9 gate is not altered.
"""
import json, pathlib, sys
import numpy as np
from scipy import fft
from scipy import __version__ as scipy_version

def factor(bc,x,L):
    if bc=="P":
        k=2*np.pi/L;s=np.sin(k*x);c=np.cos(k*x);g=np.exp(s)
        return g,k*k*(c*c-s)*g
    if bc=="N":
        k=np.pi/L;s=np.sin(k*x);c=np.cos(k*x);g=np.exp(c)
        return g,k*k*(s*s-c)*g
    k=np.pi/L;s=np.sin(k*x);c=np.cos(k*x);e=np.exp(x/L)
    return s*e,e*(-k*k*s+2*k*c/L+s/L**2)

def run(shape,lengths,D,bcs):
    # NumPy axis order differs from Rust x-fastest layout, but max norm is invariant.
    dims=len(shape)
    u=np.ones(shape); lam=np.zeros(shape)
    f_parts=[]
    for a,(n,L,k,bc) in enumerate(zip(shape,lengths,D,bcs)):
        x=(np.arange(n)+.5)*L/n
        g,gg=factor(bc,x,L)
        sh=[1]*dims;sh[a]=n
        u*=g.reshape(sh)
        f_parts.append((gg/g).reshape(sh)*k)
        q=np.arange(n)+(bc=="D")
        angle=np.pi*q/n if bc=="P" else np.pi*q/(2*n)
        lam-=4*k/(L/n)**2*np.sin(angle).reshape(sh)**2
    f=u*(1-sum(f_parts))
    transformed=f.astype(complex)
    for a,bc in enumerate(bcs):
        if bc=="P":transformed=fft.fft(transformed,axis=a,norm="ortho")
        elif bc=="N":transformed=fft.dct(transformed,axis=a,type=2,norm="ortho")
        else:transformed=fft.dst(transformed,axis=a,type=2,norm="ortho")
    sol=transformed/(1-lam)
    for a,bc in reversed(list(enumerate(bcs))):
        if bc=="P":sol=fft.ifft(sol,axis=a,norm="ortho")
        elif bc=="N":sol=fft.idct(sol,axis=a,type=2,norm="ortho")
        else:sol=fft.idst(sol,axis=a,type=2,norm="ortho")
    assert np.max(abs(sol.imag))<1e-10
    return float(np.max(abs(sol.real-u))/np.max(abs(u)))

here=pathlib.Path(__file__).parent
original=[]
for line in (here/"mol_initial.log").read_text().splitlines():
    if "V11_QUAL " in line:
        r=json.loads(line.split("V11_QUAL ",1)[1])
        if r["test"]=="c1_cartesian_helmholtz_convergence": original=r["data"]["rows"];break
assert original
rows=[]
for name,bcs,L,D,shape in [
    ("3D",["P","P","P"],[1.,1.,1.],[1.,1.,1.],lambda m:[m,m,m]),
    ("3D-anisotropic-box",["P","N","D"],[1.,2.,.5],[1.,.5,.1],lambda m:[m,m,m//2]),
]:
    old=next(r for r in original if r["case"]==name and r["boundaries"]==bcs)
    errors=[run(shape(m),L,D,bcs) for m in [8,16,32,64]]
    order=np.log2(np.array(errors[:-1])/np.array(errors[1:])).tolist()
    diff=max(abs(x-y) for x,y in zip(errors,old["errors"]))
    assert diff<1e-9,(name,diff)
    assert order[0]<1.9 and order[1]>=1.9 and order[2]>=1.9,(name,order)
    rows.append({"case":name,"boundary":bcs,"m":[8,16,32,64],"oracle_error":errors,"historic_cg_error":old["errors"],"max_cg_oracle_error_difference":diff,"orders":order,"original_gate":"FAIL","fine_grid_order":"CHECKED"})
out={"numpy":np.__version__,"scipy":scipy_version,"source":"mol_initial.log","rows":rows}
(here/"HELMHOLTZ_SPECTRAL_ORACLE.json").write_text(json.dumps(out,indent=2)+"\n")
print(json.dumps(out,indent=2))
