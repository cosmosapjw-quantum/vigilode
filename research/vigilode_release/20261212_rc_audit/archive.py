"""Archive the development unit and the native filesystem identity check, not a distribution."""
import hashlib,json,subprocess,sys,tarfile
from pathlib import Path
if not __debug__:raise RuntimeError("assertions required")
def git(*args):return subprocess.check_output(["git",*args]).decode().strip()
head=git("rev-parse","HEAD")
tree=git("rev-parse","HEAD^{tree}")
assert git("rev-parse","HEAD:crates")=="12d8be1a4effd4e1d1156aceeb86cab38c7a6a82"
out=Path(sys.argv[1]).resolve()
out.mkdir(exist_ok=False)
r="research/vigilode_release/20261212_rc_audit/"
e="research/epoch_v3_mass_fast_20261209/"
paths=set(git("ls-tree","-r","--name-only",head,"--",r).splitlines())
paths.update(["AGENTS.md","Cargo.toml","Cargo.lock","rust-toolchain.toml","RELEASE_SSOT.md","RELEASE_SSOT.json","fixtures/rodas5p_coefficients_snapshot.json",
    e+"SELECTED_EPOCH_V3_BASELINE.json",e+"OWNER_DECISION_G_E3_1.json",e+"verify_epoch_v3_gates.py",
    "research/vigilode_release/20261206_owner_decisions/source_pins/LIB_RS_SYMBOL_EXPORT_MANIFEST.json",
    "crates/rodas5p-integrators/tests/epoch_v3_source_baseline_contracts.rs"])
for p in git("ls-tree","-r","--name-only",head,"--","crates").splitlines():
    if "/src/" in p or p.endswith(("/Cargo.toml","/build.rs")):paths.add(p)
spec=json.loads(git("show",head+":"+e+"SELECTED_EPOCH_V3_BASELINE.json"))
for row in spec["epoch_v1_lineage_files"]+spec["crates_delta_since_472004029"]:
    if not row.get("deleted"):paths.add(row["path"])
paths.update("research/vigilode_release/20261206_frg/source_pins/original_tests/"+f+".rs" for f in ["ppsw1_6b_contracts","ptsw2b_contracts"])
arc=out/("RC-AUDIT-"+head+".tar.gz")
subprocess.run(["git","archive","--format=tar.gz","-o",str(arc),head,"--",*sorted(paths)],check=True)
restore=out/"restored"
with tarfile.open(arc) as a:
    assert {i.name for i in a if i.isfile()}==paths
    assert all(i.isdir() or i.isfile() for i in a)
    a.extractall(restore,filter="data")
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
blobs={p:oid for line in git("ls-tree","-r",head,"--","crates","research/vigilode_release/20261212_rc_audit","research/vigilode_release/20261206_frg/source_pins/original_tests","research/vigilode_release/20261206_owner_decisions/source_pins/LIB_RS_SYMBOL_EXPORT_MANIFEST.json",e,"fixtures","AGENTS.md","Cargo.toml","Cargo.lock","rust-toolchain.toml","RELEASE_SSOT.md","RELEASE_SSOT.json").splitlines() for oid,p in [line.split(' ',2)[2].split('\t',1)]}
for p in paths:
    b=(restore/p).read_bytes()
    assert hashlib.sha1(b'blob '+str(len(b)).encode()+b'\0'+b).hexdigest()==blobs[p],p
manifest=out/'FILES.sha256'
manifest.write_text(''.join(sha(restore/p)+'  '+p+'\n' for p in sorted(paths)))
doc=dict(commit=head,tree=tree,file_count=len(paths),archive=arc.name,sha256=sha(arc),files_sha256=sha(manifest),scope="audit outputs + Rust source + source-identity inputs, not release media, not full Git history")
(out/"ARCHIVE.json").write_text(json.dumps(doc,indent=2)+"\n")
print(json.dumps(doc))
