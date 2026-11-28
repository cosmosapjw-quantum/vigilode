"""Offline only. Exact W-tree linear solve over Q, gamma separated."""
from pathlib import Path
import itertools,functools,math,json,hashlib
import numpy as np,sympy as s
P=Path(__file__).resolve().parent
@functools.lru_cache(None)
def size(t):return 1+sum(map(size,t[1]))
@functools.lru_cache(None)
def black(t):return t[0]+sum(map(black,t[1]))
@functools.lru_cache(None)
def density(t):return size(t)*math.prod(map(density,t[1]))
@functools.lru_cache(None)
def trees(n):
 if n==1:return ((0,()),)
 pool=[t for k in range(1,n) for t in trees(k)]
 @functools.lru_cache(None)
 def forests(k,start):
  if k==0:return ((),)
  return tuple((t,)+r for i,t in enumerate(pool[start:],start) if size(t)<=k for r in forests(k-size(t),i))
 return tuple((0,f) for f in forests(n-1,0))+tuple((1,(t,)) for t in trees(n-1))
T=[t for k in range(1,6) for t in trees(k)]
IX={t:i for i,t in enumerate(T)}
CHAIN=(0,())
for _ in range(4):CHAIN=(0,(CHAIN,))
def matrix(A,L):
 v=np.empty((len(T),len(A)),dtype=object)
 for i,t in enumerate(T):
  if t[0]:v[i]=L@v[IX[t[1][0]]]
  else:
   u=np.ones(len(A),dtype=object)
   for c in t[1]:u*=A@v[IX[c]]
   v[i]=u
 return v
def want(t):return s.S.Zero if black(t) else s.Rational(1,density(t))
def main():
 widths=[1,3,8,16,30];lev=np.repeat(np.arange(5),widths);n=len(lev);rng=np.random.default_rng(11);mask=lev[:,None]>lev[None,:]
 A=rng.integers(-4,5,(n,n))*mask;L=rng.integers(-4,5,(n,n))*mask+np.eye(n,dtype=int)
 M=s.Matrix(matrix(A,L).tolist());v=s.Matrix(list(map(want,T)));de=s.zeros(len(T),1);de[IX[CHAIN]]=s.Rational(1,1000)
 # Exact domain-matrix inversion and exact certificate M*b=v.
 inv=M.inv(method='DM');b=inv*v;bh=b+inv*de
 assert M*b==v and M*bh==v+de and len(T)==n==58
 g=s.symbols('g');G=1-25*g+200*g*g-600*g**3+600*g**4-120*g**5
 roots=s.Poly(G,g).intervals(eps=s.Rational(1,10**80));iv=roots[2][0];assert iv[0]>s.Rational(27,100) and iv[1]<s.Rational(29,100)
 gf=float(s.N(sum(iv)/2,80))
 # Raw U transform: Gamma=g L, U=Gamma k; Araw=alpha L^-1/g, C=(I-L^-1)/g, braw= b^T L^-1/g.
 # L lower triangular integer unit diagonal, inverse integer. Compute exact scaled raw coefficients.
 lm=s.Matrix(L.tolist());linv=lm.inv(method='DM');ar=s.Matrix(A.tolist())*linv;cr=s.eye(n)-linv;br=b.T*linv;bhr=bh.T*linv
 assert lm*linv==s.eye(n) and ar*lm==s.Matrix(A.tolist()) and cr*lm==lm-s.eye(n) and br*lm==b.T
 table={'schema':'vigilode-offline-algebraic-W5-4-v1','status':'EXACT_REAL_ARITHMETIC_EXISTENCE_WITNESS_NOT_RUNTIME_ADMITTED','method':'W5-D5-58','convention':'scaled k increments, Gamma=gamma L, common W=I-h gamma T; raw U=gamma L k','widths':widths,'depth':5,'stages':n,'gamma':{'polynomial_low_to_high':[1,-25,200,-600,600,-120],'isolating_interval':[str(x) for x in iv],'f64':gf,'root_index_ascending':3},'alpha':A.tolist(),'L':L.tolist(),'b':[str(x) for x in b],'bhat':[str(x) for x in bh],'embedded_delta':'1/1000','raw_scaled':{'convention':'Araw=A_scaled/gamma, Craw=C_scaled/gamma, braw=b_scaled/gamma, bhatraw=bhat_scaled/gamma','A_scaled':[[int(x) for x in row] for row in ar.tolist()],'C_scaled':[[int(x) for x in row] for row in cr.tolist()],'b_scaled':[str(x) for x in br],'bhat_scaled':[str(x) for x in bhr]},'proof':{'tree_count_by_grade':[len(trees(n)) for n in range(1,6)],'matrix_determinant':str(M.det(method='domain-ge')),'exact_main_residual_zero':True,'exact_embedded_target_shift':True,'b_l1':float(sum(map(abs,b))),'bhat_l1':float(sum(map(abs,bh))),'alpha_max_row_l1':int(np.max(np.sum(abs(A),axis=1))),'L_max_row_l1':int(np.max(np.sum(abs(L),axis=1))),'max_abs_b':float(max(map(abs,b))),'max_abs_raw_A_scaled':max(abs(int(x)) for x in ar),'max_abs_raw_C_scaled':max(abs(int(x)) for x in cr),'max_abs_raw_b_scaled':float(max(map(abs,br)))},'trees':[{'tree':t,'order':size(t),'fat':black(t),'target':str(want(t)),'embedded_target':str(want(t)+de[i])} for i,t in enumerate(T)]}
 (P/'TABLE_EXACT.json').write_text(json.dumps(table,indent=2)+'\n')
 floats={'schema':'vigilode-offline-W5-4-f64-v1','source_sha256':hashlib.sha256((P/'TABLE_EXACT.json').read_bytes()).hexdigest(),'runtime_rebuild':False,'status':'RESEARCH_FROZEN_ROUNDING_NOT_RUNTIME_ADMITTED','gamma':gf,'widths':widths,'alpha':A.tolist(),'Gamma':[[float(s.N(gf*x)) for x in row] for row in L.tolist()],'b':[float(x) for x in b],'bhat':[float(x) for x in bh],'raw_A':[[float(s.N(x/gf)) for x in row] for row in ar.tolist()],'raw_C':[[float(s.N(x/gf)) for x in row] for row in cr.tolist()],'raw_b':[float(s.N(x/gf)) for x in br],'raw_bhat':[float(s.N(x/gf)) for x in bhr]}
 (P/'TABLE_F64.json').write_text(json.dumps(floats,separators=(',',':'),allow_nan=False)+'\n')
 print('EXACT',len(T),table['proof'],'gamma',gf,flush=True)
if __name__=='__main__':main()
