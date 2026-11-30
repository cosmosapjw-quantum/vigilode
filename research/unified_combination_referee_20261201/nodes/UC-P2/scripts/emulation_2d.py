import numpy as np, scipy.sparse as sp, scipy.sparse.linalg as sl
def coef(x,y,z): return 1+0.5*np.sin(3*x+2*y*y+z)*np.cos(1+x*y-z)
def build(m,D=0.3):
    h=1/(m+1); g=(np.arange(m)+1)*h
    X,Y=np.meshgrid(g,g); a=coef(X,Y,0*X)  # a[j,i]
    n=m*m; idx=np.arange(n).reshape(m,m); s=D/h/h
    rows=[];cols=[];vals=[];diag=np.zeros((m,m))
    for (A,B,ia,ib) in [(a[:,:-1],a[:,1:],idx[:,:-1],idx[:,1:]),(a[:-1],a[1:],idx[:-1],idx[1:])]:
        f=s*0.5*(A+B)
        rows+=[ia.ravel(),ib.ravel()];cols+=[ib.ravel(),ia.ravel()];vals+=[f.ravel()]*2
        np.add.at(diag.ravel(),ia.ravel(),f.ravel()) if False else None
        d=diag.ravel(); d[ia.ravel()]+=f.ravel(); d[ib.ravel()]+=f.ravel(); diag=d.reshape(m,m)
    diag[:,0]+=s*a[:,0];diag[:,-1]+=s*a[:,-1];diag[0]+=s*a[0];diag[-1]+=s*a[-1]
    L=sp.csr_matrix((np.concatenate(vals),(np.concatenate(rows),np.concatenate(cols))),(n,n))-sp.diags(diag.ravel())
    return L,a,s,X,Y
def gm(op,b,tol=1e-10,maxit=200):
    n=len(b);Q=[b/np.linalg.norm(b)];H=np.zeros((maxit+1,maxit));beta=np.linalg.norm(b)
    for k in range(maxit):
        w=op(Q[k])
        for _ in range(2):
            for i,q in enumerate(Q):
                c=q@w;H[i,k]+=c;w=w-c*q
        H[k+1,k]=np.linalg.norm(w);Q.append(w/H[k+1,k])
        e=np.zeros(k+2);e[0]=beta
        y,*_=np.linalg.lstsq(H[:k+2,:k+1],e,rcond=None)
        if np.linalg.norm(e-H[:k+2,:k+1]@y)<=tol*beta:return k+1
    return maxit
from scipy.fft import dstn,idstn,fft2,ifft2
for m in (24,48,96):
    L,a,s,X,Y=build(m); ab=a.mean()
    k=np.arange(1,m+1);lam=4*np.sin(np.pi*k/2/(m+1))**2; lp=4*np.sin(np.pi*np.arange(m)/m)**2
    u=0.1+np.sin(np.pi*X)*np.sin(np.pi*Y); rho=4
    Jd=rho*(1-2*u).ravel(); J=L+sp.diags(Jd); c=rho*(1-2*u.mean())
    b=(L@u.ravel()+rho*(u*(1-u)).ravel())
    for h in (1e-3,1e-2,0.05):
        z=1/(h*0.21193756319429014)
        A=z*sp.eye(m*m)-J
        pd=z-c+s*ab*(lam[:,None]+lam[None]); pp=z-c+s*ab*(lp[:,None]+lp[None])
        Pd=lambda v:idstn(dstn(v.reshape(m,m),1)/pd,1).ravel()
        Pp=lambda v:ifft2(fft2(v.reshape(m,m))/pp).real.ravel()
        print(m,h,'none',gm(lambda v:A@v,b),'dirichlet',gm(lambda v:A@Pd(v),b),'periodic',gm(lambda v:A@Pp(v),b),flush=True)
