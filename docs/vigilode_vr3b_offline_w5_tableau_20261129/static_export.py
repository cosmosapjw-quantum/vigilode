from pathlib import Path
import json,struct,hashlib
P=Path(__file__).resolve().parent
p=P/'TABLE_F64.json';r=json.loads(p.read_text());q=json.loads((P/'TABLE_EXACT.json').read_text())
def lit(x):return 'f64::from_bits(0x%016x)'%struct.unpack('<Q',struct.pack('<d',float(x)))[0]
n=q['stages']
s=['// Offline-generated constants; do not regenerate in runtime.','pub const N:usize='+str(n)+';','pub const GAMMA:f64='+lit(r['gamma'])+';','pub const TABLE_SHA:&str="'+hashlib.sha256(p.read_bytes()).hexdigest()+'";']
for k in ['alpha','Gamma','raw_A','raw_C']:
 s.append('pub static '+k.upper()+':[[f64;N];N]=[')
 s.extend('['+','.join(map(lit,row))+'],' for row in r[k]);s.append('];')
for k in ['b','bhat','raw_b','raw_bhat']:
 s.append('pub static '+k.upper()+':[f64;N]=['+','.join(map(lit,r[k]))+'];')
s.append('pub static LEVELS:[usize;N]=['+','.join(str(i) for i,v in enumerate(r['widths']) for _ in range(v))+'];')
(P/'TABLE_STATIC.rs').write_text('\n'.join(s)+'\n')
print('static bits',n,'source',hashlib.sha256(p.read_bytes()).hexdigest())
