from pathlib import Path
from fractions import Fraction as F
from math import comb,factorial
import hashlib,json,collections,struct,sympy as S
N=Path(__file__).resolve().parent;R=N.parents[2]
def rd(p):return json.loads(Path(p).read_text())
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
c=collections.Counter()
def ck(v,k):assert v,k;c[k]+=1
ex=rd(N/'exact01/EXECUTION.json');ck(ex['status']=='PASS_EXECUTION' and ex['inputs_unchanged'],'execution')
for p,h in ex['inputs_after'].items():ck(sha(R/p)==h,'input hash')
for p,h in ex['outputs'].items():ck(sha(R/p)==h,'output hash')
g,x,z=S.symbols('g x z');Q=S.Rational
p=lambda k,a:sum(S.binomial(6,j)*(-a)**j/S.factorial(k-j)for j in range(k+1))
m=lambda k,a:sum(S.binomial(k,j)*(-a)**(k-j)/S.factorial(j+1)for j in range(k+1))
a=Q(4,5)*g;num=S.expand(p(6,a)*m(5,g)-p(6,g)*m(5,a));den=S.expand(a**6*m(5,g));L=S.cancel((num-den)/g);U=S.cancel((num+den)/g)
P=sum(p(k,g)*z**k for k in range(6));df=S.expand((1+g*g*x*x)**6-P.subs(z,S.I*x)*P.subs(z,-S.I*x))
H1=S.cancel(g**10*df.subs(x,1/(2*g)));H2=S.cancel(g**10*df.subs(x,1/g))
r=rd(N/'STURM_CERTIFICATE.json');ck(S.Poly(S.gcd(p(6,g),m(5,g)),g).degree()==0,'gcd')
for name,pol in [('p6',p(6,g)),('m5',m(5,g)),('N',num),('D',den),('L',L),('U',U),('H_half',H1),('H_one',H2)]:
 stored=sum(Q(v)*g**i for i,v in enumerate(r['polynomials_low_to_high'][name]));ck(S.expand(pol-stored)==0,'independent symbolic coefficients')
ck(S.expand(df).coeff(x,6)==S.expand(-2*p(6,g)),'leading defect')
ck(all(S.expand(df).coeff(x,k)==0 for k in range(6)),'low coefficients')
pp=S.Poly(p(6,g),g)
ck(pp.count_roots(0,S.oo)==6,'root count all')
for ab in r['p6_root_intervals']:ck(pp.count_roots(*map(Q,ab))==1,'isolation interval')
for cert,pol in zip(r['certificates'],[L,U,H1,H2]):
 ck(S.Poly(pol,g).count_roots(*map(Q,cert['interval']))==0,'independent sturm counts')
 ck(pol.subs(g,Q(cert['sample']))==Q(cert['sample_exact']),'exact sign sample')
# Verify exported raw bits and check original order/stability evidence.
t=rd(N/'TABLE_RESULTS.json');ck(t['count']==8 and t['new_mutations']==7 and len(t['rows'])==8,'finite table population')
ck(set(v['gamma']for v in t['rows'])==set(rd(N/'PROTOCOL.json')['full_table_registry']),'registry')
for row in t['rows']:
 path=R/row['artifact'];ck(sha(path)==row['sha256'],'table identity');v=rd(path);a=v['raw_f64'];words=[a['gamma']]+[y for k in ['A','C']for r0 in a[k]for y in r0]+a['b']+a['error'];ck(len(words)==545 and hashlib.sha256(b''.join(struct.pack('<d',y)for y in words)).hexdigest()==v['raw_bits_sha256'],'raw bit hash')
 ck(v['exact_main_tree_checks']==58 and v['exact_embedded_tree_checks']==21 and v['exact_original_scalar_pair_checks']==18,'table evidence counts')
 ck(v['depths']==[1]+[i for i in range(2,7)for _ in range(3)],'depth')
 gamma=F(v['gamma']);p6=F(p(6,Q(str(gamma))));m5=F(m(5,Q(str(gamma))))
 ck(F(v['beta'])==-p6/m5,'beta')
 ck(F(v['kappa'])==F(1,2)*gamma*F(m(4,Q(str(gamma))))/m5,'kappa')
 ck(v['ideal']['main']['stiff_limit']=='0' and v['ideal']['embedded']['stiff_limit']=='0','L condition')
 stale=F(v['ideal']['main']['theta_4_5_stiff_limit'])
 # Explicit reject in each constructed table, either negative leading exact
 # imaginary defect or stale-limit magnitude>1.
 ck(abs(stale)>1 or p6>0,'candidate rejection discriminator')
 ck(row['decision']=='REJECTED','decision')
ck(sum(v['control_exact_identity']for v in (rd(R/r['artifact'])for r in t['rows']))==1,'one historical control')
ck(rd(N/'WOLFRAM_EXACT.json')['returned']=='{1/720, 0, 0, 0, {1, 1}, 0, -1, 0, -1, 6}','CAS record')
out={'status':'PASS_SCOPED','assertions':sum(c.values()),'checks':dict(c),'sympy':S.__version__,'scope':'independent symbolic polynomial coefficient and root-count cross-check, exact output identities and table discriminator; not runtime certification','table_main_tree_checks':t['exact_W5_checks'],'table_embedded_tree_checks':t['exact_W4_checks'],'table_scalar_pair_checks':t['exact_scalar_pair_checks']}
(N/'AUDIT_RESULTS.json').write_text(json.dumps(out,indent=2)+'\n');print(out)
