"""Deterministically assemble immutable RC2 + final review + lock-bound vendor."""
import pathlib, sys, json, hashlib, gzip, tarfile, io, subprocess, tomllib
D=pathlib.Path(__file__).resolve().parent
R=D.parents[1]
B=pathlib.Path(sys.argv[1]).resolve()
O=pathlib.Path(sys.argv[2]).resolve()
prev=B.parent/'20261129-vr6b-final-scoped-review'
vendor=B.parent/'20261129-vr6a-scoped-release/vendor'
review=R/'docs/vigilode_vr6b_final_scoped_review_20261129'
vr6a=R/'docs/vigilode_vr6a_scoped_release_20261129'
authority='21552ae2fc7af8af24a66b524e7862ebebdeb3f6'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
m=json.loads((review/'PACKAGE_MANIFEST.json').read_text())
s=prev/m['archive']
assert sha(s)==m['sha256']=='3ec7c76ac91db5198d79ce676242542e9151f2da571984339c67db2292f96a4c'
items={'INSTALL.md':D/'INSTALL.md','verify_delivery.py':D/'verify_delivery.py','source/'+s.name:s}
for n in ['RELEASE_REVIEW.md','USER_CONTRACT.md','RELEASE_NOTES.md','QUALIFICATION_RESULTS.json','PACKAGE_MANIFEST.json','REPORT_KO.md']:
    p=review/n
    assert p.read_bytes()==subprocess.check_output(['git','show',authority+':'+str(p.relative_to(R))])
    items['docs/'+n]=p
v=vr6a/'VENDOR_CHECKSUMS.json'
assert v.read_bytes()==subprocess.check_output(['git','show',authority+':'+str(v.relative_to(R))])
items['docs/VENDOR_CHECKSUMS.json']=v
e=json.loads(v.read_text())
seen={};count=0
for p in sorted(vendor.iterdir()):
    assert p.is_dir() and not p.is_symlink()
    c=json.loads((p/'.cargo-checksum.json').read_text())
    t=tomllib.loads((p/'Cargo.toml').read_text())['package']
    k=t['name']+'@'+t['version']
    assert k not in seen and e['package_hashes'][k]==c['package']
    seen[k]=c['package']
    items['vendor/'+p.name+'/.cargo-checksum.json']=p/'.cargo-checksum.json'
    for name,h in c['files'].items():
        q=p/name
        assert q.is_file() and not q.is_symlink() and q.resolve().is_relative_to(p.resolve()) and sha(q)==h,name
        rel='vendor/'+p.name+'/'+name
        assert rel not in items
        items[rel]=q;count+=1
assert seen==e['package_hashes'] and count==4574 and len(seen)==125
manifest={'schema':1,'publication_status':'OWNER_APPROVAL_PENDING','source_commit':m['source_commit'],'review_commit':authority,'files':{n:sha(p)for n,p in sorted(items.items())}}
assert not O.exists(),O
def add(t,n,data):
    # fixed metadata, sorted names, no host names, absolute paths or timestamps
    info=tarfile.TarInfo('vigilode-scoped-rc2-offline/'+n)
    info.size=len(data);info.mode=0o644;info.uid=info.gid=0;info.mtime=0
    t.addfile(info,io.BytesIO(data))
with O.open('xb') as raw,gzip.GzipFile(filename='',mode='wb',fileobj=raw,mtime=0,compresslevel=6) as gz,tarfile.open(fileobj=gz,mode='w|') as t:
    for n,p in sorted(items.items()):
        data=p.read_bytes()
        assert hashlib.sha256(data).hexdigest()==manifest['files'][n],n
        add(t,n,data)
    add(t,'BUNDLE_MANIFEST.json',(json.dumps(manifest,indent=2,sort_keys=True)+'\n').encode())
print(json.dumps({'archive':O.name,'bytes':O.stat().st_size,'sha256':sha(O),'files':len(items)+1,'source_sha256':m['sha256'],'vendor_packages':len(seen),'vendor_payload_files':count},sort_keys=True))
