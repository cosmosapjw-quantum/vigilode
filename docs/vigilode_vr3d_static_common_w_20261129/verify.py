from pathlib import Path
import json,math,sys
from fractions import Fraction as F
P=Path(__file__).resolve().parent;prior=P.parent/'vigilode_vr3b_offline_w5_tableau_20261129';old=P.parent/'vigilode_vr3c_exact_collocation_w5_20261129';sys.path.insert(0,str(prior))
from verify_exact import trees,count,colors,tf,audit,matrix,vec
# Load only definitions of previous independent evaluator.
env={'__file__':str(old/'verify_independent.py')}
exec((old/'verify_independent.py').read_text().split('def verify(name):')[0],env)
Quad=env['Quad'];q=env['q'];dot=env['dot'];mv=env['mv']
out={}
for name,file in [('RADAU',old/'RADAU_EXACT.json'),('GAUSS',old/'GAUSS_EXACT.json'),('D6',P/'D6_EXACT.json')]:
 e=json.loads(file.read_text());r=json.loads((P/(name+'_TABLE.json')).read_text());Quad.D=e['field_D'];n=e['stages']
 A=[[q(v)for v in row]for row in e['alpha']];L=[[q(v)for v in row]for row in e['L']];b=[q(v)for v in e['b']];bh=[q(v)for v in e['bhat']]
 V={}
 for t in trees:
  if t[0]:v=mv(L,V[t[1][0]])
  else:
   v=[Quad(1)]*n
   for c in t[1]:v=[x*y for x,y in zip(v,mv(A,V[c]))]
  V[t]=v;target=Quad(0) if colors(t) else Quad(F(1,tf(t)))
  assert dot(b,v)==target
  if count(t)<=4:assert dot(bh,v)==target
 # Verify exact scaled raw transform.
 raw=e['raw_scaled'];ar=[[q(v)for v in row]for row in raw['A']];cr=[[q(v)for v in row]for row in raw['C']];br=[q(v)for v in raw['b']];bhr=[q(v)for v in raw['bhat']];cols=list(zip(*L))
 for i in range(n):
  assert [dot(ar[i],c)for c in cols]==A[i]
  assert [dot(cr[i],c)for c in cols]==[L[i][j]-Quad(i==j)for j in range(n)]
 assert [dot(br,c)for c in cols]==b and [dot(bhr,c)for c in cols]==bh
 er=[x-y for x,y in zip(br,bhr)];assert [dot(er,c)for c in cols]==[x-y for x,y in zip(b,bh)]
 if 'error'in raw:assert er==[q(v)for v in raw['error']]
 dy=audit(matrix(r['alpha'],F.from_float),matrix(r['Gamma'],F.from_float),vec(r['b'],F.from_float),vec(r['bhat'],F.from_float))
 out[name]={'exact_W5':58,'exact_W4':21,'raw_transform_exact':True,'error_weights_exact':True,'dyadic_main_max':dy['main_max'],'dyadic_embedded_max':dy['embedded_le4_max']}
 print(name,out[name],flush=True)
(P/'INDEPENDENT.json').write_text(json.dumps(out,indent=2)+'\n')
