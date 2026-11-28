"""Use actual archived MathHarness for bounded proposal generation; no performance claims."""
from pathlib import Path
import hashlib,json,sys,zipfile,itertools,random
P=Path(__file__).resolve().parent
H=Path.home()/'vigilode-preserved/20261125-final-preflight/harness/mathharness-general-3.1.0'
Z=Path.home()/'Dropbox/mathharness-general-3.1.0.zip'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
assert sha(Z)=='937ddfd13e860162e6bf454d0b3178c64d34a59de5c0d1df98dc513020f678ee'
with zipfile.ZipFile(Z) as z:
 m=json.loads(z.read('mathharness-general-3.1.0/SHA256SUMS.json'))
 for n,d in m['files'].items():
  f=(H/n).resolve()
  assert H in f.parents and sha(f)==d,n
sys.path.insert(0,str(H))
from mathharness_general.exploration import explore
from mathharness_general.search.primitives import UCT
statement='Design a bounded achieved-error work-precision baseline for VigilODE protected RODAS5P on periodic and mixed-boundary Cartesian diffusion, spherical diffusion and nonlinear reaction diffusion. Preserve tableau and independent semidiscrete reference. In later candidate construction distinguish structured Fourier, line-preconditioned Krylov, shift reuse and polynomial action; count complete attempts, setup, rejected work and allocation. Avoid substituting asymptotic spatial order for time-integration accuracy.'
routes=explore(statement,domain='numerical_analysis',max_routes=32)
# Finite *design* cells, no measurements or scores for performance; UCT covers design space
# constrained by existing source semantics. No hidden adaptation of validation tests.
families=['cartesian-periodic','cartesian-mixed','sphere','reaction-diffusion']
methods=['protected-jvp','structured-fourier','line-pc','shift-reuse']
variants=['original','residual-check','refresh-perturbation']
keys=[]
for a,b,c in itertools.product(families,methods,variants):
 if b=='structured-fourier' and a not in ['cartesian-periodic','sphere']:continue
 if b=='protected-jvp' and c!='original':continue
 if b=='structured-fourier' and c=='refresh-perturbation':continue
 keys.append((a,b,c))
tree=UCT(lambda p:sorted({k[len(p)] for k in keys if k[:len(p)]==tuple(p)}) if len(p)<3 else [])
rng=random.Random(1729); seen=set(); proposals=[]
for _ in range(4096):
 k=tuple(tree.propose(rng));assert k in keys
 fresh=k not in seen
 if fresh:seen.add(k);proposals.append(k)
 tree.backup(k,float(fresh))
 if len(seen)==len(keys):break
assert seen==set(keys)
out={'harness_archive_sha256':sha(Z),'verified_manifest_files':len(m['files']),'routes':routes,'design_coverage':len(seen),'designs':[{'family':a,'method':b,'variant':c,'status':'BASELINE_PENDING' if b=='protected-jvp' else 'PROPOSAL_ONLY_NOT_IMPLEMENTED_OR_MEASURED_IN_THIS_NODE'} for a,b,c in proposals],'selection_rule':'coverage reward only; no synthetic performance ranking. Run protected JVP first, then source-matched existing structured paths, then future mutated methods after VR1. Refuse unsupported operators instead of relabeling them.'}
(P/'MATHHARNESS_NEXT.json').write_text(json.dumps(out,indent=2)+'\n')
print('verified manifest files',len(m['files']),'routes',routes['route_count'],'unique design cells',len(seen))
