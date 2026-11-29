"""Certify nearest binary64 rounding by rational isolating intervals and emit literal bits."""
from pathlib import Path
from fractions import Fraction as F
import json,math,struct,hashlib
P=Path(__file__).resolve().parent
def mul(a,b):
 v=[x*y for x in a for y in b];return min(v),max(v)
def div(a,b):
 assert b[0]>0;return mul(a,(1/b[1],1/b[0]))
def add(a,b):return (a[0]+b[0],a[1]+b[1])
def sha(b):return hashlib.sha256(b).hexdigest()
def bits(x):return struct.unpack('<Q',struct.pack('<d',float(x)))[0]
def lit(x):return f'f64::from_bits(0x{bits(x):016x})'
def audit(name):
 ep=P/f'{name}_EXACT.json';fp=P/f'{name}_F64.json'
 e=json.loads(ep.read_text());r=json.loads(fp.read_text());D=e['field_D'];n=e['stages'];scale=10**100
 k=math.isqrt(D*scale**2);S=(F(k,scale),F(k+1,scale))
 G=tuple(map(F,e['gamma']['isolating_interval']))
 def val(p):return add((F(p[0]),)*2,mul((F(p[1]),)*2,S))
 def rounding(box,v):
  v=float(v);f=F.from_float(v)
  lo=(f+F.from_float(math.nextafter(v,-math.inf)))/2
  hi=(f+F.from_float(math.nextafter(v,math.inf)))/2
  assert lo<box[0]<=box[1]<hi,(name,box,v)
  return 1
 words=[r['gamma']];checks=rounding(G,r['gamma'])
 for key,source,op in [('alpha',e['alpha'],val),('Gamma',e['L'],lambda p:mul(G,val(p))),('raw_A',e['raw_scaled']['A'],lambda p:div(val(p),G)),('raw_C',e['raw_scaled']['C'],lambda p:div(val(p),G))]:
  for a,b in zip(source,r[key]):
   for p,v in zip(a,b):checks+=rounding(op(p),v);words.append(v)
 for key,source,op in [('b',e['b'],val),('bhat',e['bhat'],val),('raw_b',e['raw_scaled']['b'],lambda p:div(val(p),G)),('raw_bhat',e['raw_scaled']['bhat'],lambda p:div(val(p),G))]:
  for p,v in zip(source,r[key]):checks+=rounding(op(p),v);words.append(v)
 assert checks==len(words)==729
 digest=sha(b''.join(struct.pack('<Q',bits(x)) for x in words))
 lines=['// Offline exact-algebraic table, nearest binary64 bits certified.','pub const N: usize = 13;','pub const SHIFT: f64 = '+lit(r['gamma'])+';','pub const F64_SHA: &str = "'+sha(fp.read_bytes())+'";','pub const EXACT_SHA: &str = "'+sha(ep.read_bytes())+'";','pub const BITS_SHA: &str = "'+digest+'";']
 for key in ['alpha','Gamma','raw_A','raw_C']:
  lines.append('pub static '+key.upper()+': [[f64; N]; N] = [')
  lines.extend('['+','.join(map(lit,row))+'],'for row in r[key]);lines.append('];')
 for key in ['b','bhat','raw_b','raw_bhat']:
  lines.append('pub static '+key.upper()+': [f64; N] = ['+','.join(map(lit,r[key]))+'];')
 (P/f'{name}_STATIC.rs').write_text('\n'.join(lines)+'\n')
 return {'words':checks,'bits_sha256':digest,'exact_sha256':sha(ep.read_bytes()),'f64_sha256':sha(fp.read_bytes()),'strict_nearest_rounding_cell':True}
out={a:audit(a)for a in ['GAUSS','RADAU']}
(P/'ROUNDING.json').write_text(json.dumps(out,indent=2)+'\n');print(out)
