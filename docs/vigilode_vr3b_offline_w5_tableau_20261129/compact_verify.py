import json,math
from pathlib import Path
from fractions import Fraction as F
import numpy as np
from verify_exact import audit,matrix,vec,numerator,trees,tw,target,count,colors,dot
P=Path(__file__).resolve().parent
q=json.loads((P/'COMPACT_REFINED.json').read_text());r=json.loads((P/'COMPACT_F64.json').read_text());n=10
assert len(q['b'])==n and len(r['widths'])==6
A=matrix(q['alpha']);L=matrix(q['L']);b=vec(q['b']);bh=vec(r['bhat_decimal'])
de=audit(A,L,b,bh)
af=matrix(r['alpha'],F.from_float);gf=matrix(r['Gamma'],F.from_float);bf=vec(r['b'],F.from_float);bhf=vec(r['bhat'],F.from_float);g=F.from_float(r['gamma'])
bi=audit(af,gf,bf,bhf)
num=numerator(af,gf,bf,g,6);nh=numerator(af,gf,bhf,g,6)
def check(p):
 # finite scan only; rounded values can violate exact A-stability arbitrarily close to zero
 y=np.logspace(-4,5,1001);v=np.polyval(np.array(list(map(float,p)))[::-1],1j*y)/(1-float(g)*1j*y)**6
 return {'numerator':[str(x) for x in p],'infinity':float(p[-1]/(-g)**6),'max_modulus':float(max(abs(v))),'max_at':float(y[np.argmax(abs(v))]),'grid_excess':float(max(abs(v))-1)}
out={'status':'numerically_checked_no_exact_root_certificate','decimal_W_normalized':de,'dyadic_W_actual':bi,'main_scalar':check(num),'embedded_scalar':check(nh)}
(P/'COMPACT_VERIFICATION.json').write_text(json.dumps(out,indent=2)+'\n')
print('COMPACT VERIFIED finite',de['main_max'],de['embedded_le4_max'],bi['main_max'],bi['embedded_le4_max'],out['main_scalar']['infinity'],out['embedded_scalar']['infinity'],out['main_scalar']['grid_excess'],out['embedded_scalar']['grid_excess'])
