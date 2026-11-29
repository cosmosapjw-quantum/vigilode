"""Exact dyadic raw-U RHS residual transfer; offline Bernstein envelope."""
from pathlib import Path
from fractions import Fraction as F
import math,json
P=Path(__file__).resolve().parent;root=P.parent.parent
def frac(v):return F.from_float(float(v))
def pmat(rows):return [[frac(v)for v in r]for r in rows]
def evaluate(name,a,c,b,depth):
 n=len(b);z=F(0);row=[[x]+[z]*(depth-1)for x in b];acc=[[z]*depth for _ in b]
 for k in range(depth):
  for i in range(n):
   for l in range(depth):acc[i][l]+=row[i][l]
  nex=[[z]*depth for _ in b]
  for i in range(n):
   for j in range(i):
    if not a[i][j] and not c[i][j]:continue
    for l in range(depth):
     r=row[i][l]
     if r:
      nex[j][l]+=c[i][j]*r
      if l+1<depth:nex[j][l+1]-=(a[i][j]+c[i][j])*r
      else:assert not (a[i][j]+c[i][j])*r
  row=nex
 assert not any(v for row0 in row for v in row0)
 # W^-1=(1-t)
 power=[[p[k] if k<depth else z for k in range(depth+1)]for p in acc]
 for i,p in enumerate(acc):
  for k,v in enumerate(p):power[i][k+1]-=v
 bern=[[sum(F(math.comb(i,k),math.comb(depth,k))*p[k]for k in range(i+1))for i in range(depth+1)]for p in power]
 def split(a):
  l=[a[0]];r=[a[-1]];v=a
  while len(v)>1:
   v=[(x+y)/2 for x,y in zip(v,v[1:])];l.append(v[0]);r.append(v[-1])
  return l,r[::-1]
 nodes=[bern]
 for _ in range(8):
  nxt=[]
  for q in nodes:
   sp=[split(p)for p in q];nxt.extend([[v[0]for v in sp],[v[1]for v in sp]])
  nodes=nxt
 low=max(sum(abs(p[k])for p in q)for q in nodes for k in [0,-1]);high=max(sum(max(map(abs,p))for p in q)for q in nodes)
 assert low<=high
 return {'name':name,'coordinate':'scaled raw-U RHS residual r, W=I-h gamma J','lower':float(low),'upper':float(high),'lower_exact':str(low),'upper_exact':str(high),'depth':depth,'subdivisions':len(nodes),'scope':'scalar exact-J z<=0, exact arithmetic on represented table, not global nonlinear error'}
r=json.loads((root/'fixtures/rodas5p_coefficients_snapshot.json').read_text());g=frac(r['gamma'])
# Cscaled = gamma C in exact arithmetic on represented input.
out=[evaluate('RODAS5P',pmat(r['A']),[[g*frac(v)for v in row]for row in r['C']],[frac(v)for v in r['b_code']],8)]
for name in ['RADAU','GAUSS','D6','D6LL']:
 t=json.loads((P/(name+'_TABLE.json')).read_text());a=pmat(t['raw_A']);c=pmat(t['Cscaled']);b=[frac(v)for v in t['raw_b']];e=[frac(v)for v in t['raw_e']]
 out.append(evaluate(name,a,c,b,len(t['widths'])));out.append(evaluate(name+'_embedded_difference',a,c,e,len(t['widths'])))
(P/'RAW_TRANSFER.json').write_text(json.dumps(out,indent=2)+'\n')
for r in out:print(r['name'],r['lower'],r['upper'],flush=True)
