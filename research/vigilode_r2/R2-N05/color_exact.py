import json,hashlib,sys,zipfile,random
from pathlib import Path
from fractions import Fraction as F
N=Path(__file__).resolve().parent
checks=0
# Exact periodic sequence; exhaust all relevant edge-pair possibilities
# and a finite independent population (not the proof of all even widths).
for a,b in [(1,1),(1,3),(3,1)]:
 assert len({0,2,4,(-a)%6,b%6})==5;checks+=1
assert len({0,2,4,3,3})<5;checks+=1
records=[]
for np in range(4,258,2):
 k=(-np//2)%3
 inc=[3 if j in [2*i for i in range(k)] else 1 for j in range(np)]
 assert sum(inc)%6==0 and all(not(inc[j]==inc[(j+1)%np]==3)for j in range(np));checks+=2
 a=[0]
 for z in inc:a.append((a[-1]+z)%6)
 assert a[-1]==0;checks+=1
 for r in range(3):
  for x in range(np):
   v=[(a[x]+2*r)%6,(a[(x-1)%np]+2*r)%6,(a[(x+1)%np]+2*r)%6,(a[x]+2*(r-1))%6,(a[x]+2*(r+1))%6]
   assert len(set(v))==5;checks+=1
 if np in (32,64):records.append({'np':np,'special_edges':[2*i for i in range(k)],'cycle_increment':sum(inc),'colors':a[:-1]})
# Authenticate actual MathHarness and enumerate the two structural mechanisms.
lock=json.loads((N.parent/'R2-N01/INPUT_LOCK.json').read_text());H=Path(lock['mathharness_source']);Z=Path(lock['mathharness_archive'])
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
assert sha(Z)==lock['mathharness_sha256'];checks+=1
with zipfile.ZipFile(Z)as z:
 m=json.loads(z.read('mathharness-general-3.1.0/SHA256SUMS.json'))
 for p,h in m['files'].items():assert (H/p).resolve().is_relative_to(H.resolve()) and sha(H/p)==h;checks+=1
sys.path.insert(0,str(H))
from mathharness_general.search.primitives import UCT
reg=['sparse_validated_6colour','p2_separable_true_residual'];tree=UCT(lambda p:reg if not p else [])
rng=random.Random(20261201);seen=set();trace=[]
for _ in range(2):
 key=tuple(tree.propose(rng));assert len(key)==1 and key[0] in reg
 reward=int(key[0] not in seen);seen.add(key[0]);tree.backup(key,float(reward));trace.append({'key':key,'coverage_reward':reward})
assert seen==set(reg)
(N/'COLOR_EXACT.json').write_text(json.dumps({'status':'PASS_SCOPED_EXACT','checks':checks,'finite_widths':127,'row_classes':3,'training_sequences':records,'proof':'At every interior row the color offsets are 0, +/-2, -previous longitude increment, next longitude increment. Odd increments 1/3 differ from even offsets and not both 3; periodic sum is multiple of six. Pole rows are subsets. No claim minimum chromatic number or odd-width coverage.','uct':{'calls':2,'registry':reg,'trace':trace,'unique':len(seen),'archive_sha256':sha(Z),'manifest_files':len(m['files']),'reward_scope':'coverage only'}},indent=2)+'\n')
print('exact checks',checks,'training cycles',[(x['np'],x['special_edges'])for x in records])
