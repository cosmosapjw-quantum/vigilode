"""Recreate the exact source subset from authenticated Git objects."""
import sys,json,pathlib,subprocess,hashlib
p=pathlib.Path(__file__).resolve().parent
m=json.loads((p/'PACKAGE_MANIFEST.json').read_text())
out=pathlib.Path(sys.argv[1]).resolve()
assert not out.exists(),out
subprocess.run(['git','archive','--format=tar.gz','--prefix=vigilode-scoped/','-o',str(out),m['source_commit'],'--',*sorted(m['members'])],check=True)
assert hashlib.sha256(out.read_bytes()).hexdigest()==m['sha256']
print('source archive SHA256 identical',m['sha256'])
