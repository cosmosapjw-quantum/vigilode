"""Reconcile all three executions without treating timings as deterministic."""
import hashlib, json, re, sys, gzip
from pathlib import Path

D = Path(__file__).resolve().parent
def normalize(arm, b):
    s = b.decode()
    if arm == "defaults":
        return re.sub(r"secs=[^ ]+", "", s)
    if arm == "survey":
        return [{k:v for k,v in json.loads(x).items() if k not in ("secs","plain_secs")}
                for x in s.splitlines()]
    return s

def compare(root, tags):
    result={}
    for arm, f in [("survey","mass_after.jsonl"),("defaults","mass_defaults.txt"),("probe","mass_probe.txt.gz")]:
        data = (D/f).read_bytes()
        original = gzip.decompress(data) if f.endswith(".gz") else data
        row = {"trial3":hashlib.sha256(original).hexdigest()}
        for tag in tags:
            path = root/tag/("audit_mass_"+arm+".txt")
            bb = path.read_bytes()
            if normalize(arm, original) != normalize(arm,bb):
                raise ValueError((arm,tag,"results differ"))
            row[tag]={"raw":hashlib.sha256(bb).hexdigest(),"binary":path.with_suffix(".sha256").read_text().strip(),
                      "same_excluding_time": True,"byte_equal":original==bb}
        result[arm]=row
    return result

if __name__=="__main__":
    print(json.dumps(compare(Path(sys.argv[1]),sys.argv[2:] or ["final","measure"]),indent=2))
