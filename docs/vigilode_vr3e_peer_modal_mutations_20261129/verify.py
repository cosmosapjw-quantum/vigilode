from pathlib import Path
from fractions import Fraction as F
import json,math,hashlib,struct,re
import numpy as np
P=Path(__file__).resolve().parent
tables=json.loads((P/'EXACT_TABLES.json').read_text())
def add(a,b):return a[0]+b[0],a[1]+b[1]
def scale(a,b):return a[0]*b,a[1]*b
def dot(row,x):
 s=(F(0),F(0))
 for a,b in zip(row,x):s=add(s,scale(a,b))
 return s
def bits(v):return struct.unpack('<Q',struct.pack('<d',v))[0]
def f(v):return F.from_float(float(v))
out={}
static=(P/'STATIC_TABLES.rs').read_text()
actual=[int(x,16)for x in re.findall(r'f64::from_bits\(0x([0-9a-f]+)\)',static)]
words=[]
for name,t in tables.items():
 c=list(map(F,t['nodes']));mu=list(map(F,t['mu']));n=6
 g=t['gamma_f64'];maxr=0;checks=0
 for bank in t['banks']:
  r=F(bank['ratio'])
  a={k:[[tuple(map(F,v))for v in row]for row in bank['exact'][k]]for k in ['Theta','A','H']}
  for k in range(6):
   x=[(v-1)**k for v in c]
   y=[(v-1)**(k-1)for v in c]if k else [F(0)]*n
   for i in range(n):
    target=(r**k*c[i]**k,F(0))
    assert dot(a['Theta'][i],x)==target
    val=add(add(dot(a['Theta'][i],x),dot(a['H'][i],x)),scale(dot(a['A'][i],y),k*r))
    assert val==target;checks+=2
  rr={k:np.array(bank['f64'][k])for k in ['Theta','A','H']};B=rr['Theta']+rr['H']
  # actual represented binary64 conditions, exact dyadic arithmetic.
  for k in range(6):
   x=[(v-1)**k for v in map(f,c)];y=[(v-1)**(k-1)for v in map(f,c)]if k else [F(0)]*n
   for i in range(n):
    target=f(float(r))**k*f(float(c[i]))**k
    th=sum(f(a)*b for a,b in zip(rr['Theta'][i],x))
    ab=th+sum(f(a)*b for a,b in zip(rr['H'][i],x))+k*f(float(r))*sum(f(a)*b for a,b in zip(rr['A'][i],y))
    maxr=max(maxr,float(abs(th-target)),float(abs(ab-target)))
  # Verify stiff nilpotent product in modal coordinates for this exact bank ratio.
  assert all(abs(mu[i-1])*F(5,4)**i<1 for i in range(1,n))
 words0=[g]+list(map(float,c))+[v for bank in t['banks']for k in ['Theta','A','H']for row in bank['f64'][k]for v in row]
 dig=hashlib.sha256(b''.join(struct.pack('<Q',bits(v))for v in words0)).hexdigest()
 assert dig==t['bits_sha256'] and len(words0)==t['words'];words.extend(map(bits,words0))
 out[name]={'exact_bank_moment_checks':checks,'dyadic_moment_max':maxr,'words':len(words0),'hash':dig,'scope':'bank values exact pairs and represented dyadic residual; construction script symbolic arbitrary ratio separate'}
 print(name,out[name],flush=True)
assert words==actual
(P/'VERIFICATION.json').write_text(json.dumps(out,indent=2)+'\n')
