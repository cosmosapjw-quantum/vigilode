"""Authenticate and import a user-owned local MathHarness General archive."""
import hashlib,json,sys,zipfile
from pathlib import Path,PurePosixPath

VERSION="3.1.0"
ROOT="mathharness-general-"+VERSION
ARCHIVE_SHA="937ddfd13e860162e6bf454d0b3178c64d34a59de5c0d1df98dc513020f678ee"
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()

def activate(archive,source):
    archive=Path(archive).resolve();source=Path(source).resolve()
    if sha(archive)!=ARCHIVE_SHA:raise ValueError("wrong upstream archive bytes")
    with zipfile.ZipFile(archive) as z:
        m=json.loads(z.read(ROOT+"/SHA256SUMS.json"))["files"]
        if len(m)!=154:raise ValueError("unexpected upstream manifest")
        for name,digest in m.items():
            f=PurePosixPath(name);q=source/name
            if f.is_absolute() or ".." in f.parts or q.is_symlink() or not q.resolve().is_relative_to(source):raise ValueError("unsafe source path")
            if hashlib.sha256(z.read(ROOT+"/"+name)).hexdigest()!=digest or sha(q)!=digest:raise ValueError("upstream source mismatch: "+name)
    pkg=source/"mathharness_general"
    if any(q.is_symlink() or str(q.relative_to(source)) not in m for q in pkg.rglob("*.py")):
        raise ValueError("unexpected upstream Python file")
    if "mathharness_general" in sys.modules:
        raise ValueError("use a fresh process for authenticated upstream")
    sys.path.insert(0,str(source))
    import mathharness_general
    if not Path(mathharness_general.__file__).resolve().is_relative_to(pkg):raise ValueError("wrong imported upstream")
    return {"version":VERSION,"archive_sha256":ARCHIVE_SHA,"verified_files":len(m),"source":str(source)}
