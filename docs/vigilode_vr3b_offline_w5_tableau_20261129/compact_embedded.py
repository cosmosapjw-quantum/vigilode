from pathlib import Path
import json,mpmath as mp,numpy as np,hashlib
from construct import T,IX,size,black,density,CHAIN
from scipy.linalg import qr
P=Path(__file__).resolve().parent
q=json.loads((P/'COMPACT_REFINED.json').read_text());mp.mp.dps=80
n=len(q['b']);A=mp.matrix([[mp.mpf(v) for v in row] for row in q['alpha']]);L=mp.matrix([[mp.mpf(v) for v in row] for row in q['L']]);b=mp.matrix([mp.mpf(v) for v in q['b']]);g=mp.mpf(q['gamma'])
V=[]
for t in T:
 if t[0]:v=L*V[IX[t[1][0]]]
 else:
  v=mp.matrix([1]*n)
  for c in t[1]:
   u=A*V[IX[c]];v=mp.matrix([x*y for x,y in zip(v,u)])
 V.append(v)
# 9 independent low-order rows + one normalized chain moment.
low=[i for i,t in enumerate(T) if size(t)<=4]
M=np.array([list(V[i]) for i in low],float)
_,r,p=qr(M.T,pivoting=True,mode='economic')
assert abs(r[8,8])>1e-6 and abs(r[9,9])<1e-10
selected=[low[i] for i in p[:9]]
Q=mp.matrix([list(V[i]) for i in selected+[IX[CHAIN]]])
# Normalize difference to +1/1000 on pure f-chain; no claim other grade5 terms unchanged.
rhs=mp.matrix([0]*9+[mp.mpf('0.001')]);d=mp.lu_solve(Q,rhs);bh=b+d
main=max(abs((b.T*v)[0]-(0 if black(t) else mp.mpf(1)/density(t))) for t,v in zip(T,V))
emb=max(abs((bh.T*V[i])[0]-(0 if black(T[i]) else mp.mpf(1)/density(T[i]))) for i in low)
stiff=abs(1-(b.T*mp.lu_solve(A+g*L,mp.matrix([1]*n)))[0])
def fmt(x):return mp.nstr(x,60)
z={'status':'NUMERICAL_W5_4_LEAD_NOT_EXACT_ROOT_CERTIFIED','schema':'vigilode-offline-W5-4-f64-v1','method':'W5-D6-10','widths':q['widths'],'gamma':float(g),'alpha':[[float(A[i,j]) for j in range(n)] for i in range(n)],'Gamma':[[float(g*L[i,j]) for j in range(n)] for i in range(n)],'b':[float(v) for v in b],'bhat':[float(v) for v in bh],'runtime_rebuild':False,'source_sha256':hashlib.sha256((P/'COMPACT_REFINED.json').read_bytes()).hexdigest(),'main_residual_hp':fmt(main),'embedded_order4_residual_hp':fmt(emb),'stiff_limit_residual_hp':fmt(stiff),'embedded_chain5_delta':fmt((d.T*V[IX[CHAIN]])[0]),'bhat_decimal':[fmt(v) for v in bh],'warning':'No exact existence, embedded scalar A-stability or performance certification.'}
(P/'COMPACT_F64.json').write_text(json.dumps(z,indent=2)+'\n')
print('COMPACT EMBEDDED',z['main_residual_hp'],z['embedded_order4_residual_hp'],z['stiff_limit_residual_hp'],z['embedded_chain5_delta'])
