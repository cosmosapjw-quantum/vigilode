"""Verify the RC2 delivery envelope after trusted outer archive hash verification."""
import argparse, hashlib, json, pathlib, tarfile, tomllib

def sha(p):
    with p.open('rb') as f:
        return hashlib.file_digest(f,'sha256').hexdigest()

def need(ok,message):
    if not ok: raise ValueError(message)

def regular(root, rel):
    p=root/rel
    need(not pathlib.PurePosixPath(rel).is_absolute() and '..' not in pathlib.PurePosixPath(rel).parts, f'unsafe relative path: {rel}')
    need(p.is_file() and not p.is_symlink() and p.resolve().is_relative_to(root.resolve()),f'nonregular or external path: {rel}')
    return p

def verify(root):
    root=root.resolve()
    m=json.loads(regular(root,'BUNDLE_MANIFEST.json').read_text())
    need(m['publication_status']=='OWNER_APPROVAL_PENDING','unexpected publication status')
    expected=m['files']
    # Verify only the distribution, before creating local build input.
    actual={p.relative_to(root).as_posix() for p in root.rglob('*') if p.is_file() or p.is_symlink()}
    need(actual==set(expected)|{'BUNDLE_MANIFEST.json'},'unexpected or missing envelope files')
    for rel,h in expected.items():need(sha(regular(root,rel))==h,f'envelope mismatch: {rel}')
    s=json.loads(regular(root,'docs/PACKAGE_MANIFEST.json').read_text())
    need(s['source_commit']=='2f29808fcdf22b73e3fc14911d71008ee677812e','unexpected source commit')
    source=regular(root,'source/'+s['archive'])
    need(sha(source)==s['sha256'],'RC2 byte identity failed')
    src={}
    with tarfile.open(source,'r:gz') as t:
        for member in t:
            pp=pathlib.PurePosixPath(member.name)
            need(not pp.is_absolute() and '..' not in pp.parts and pp.parts[0]=='vigilode-scoped','unexpected archive path')
            if member.isdir():continue
            need(member.isfile(),'nonregular source member')
            name=pp.relative_to('vigilode-scoped').as_posix()
            need(name not in src,'duplicate source member')
            f=t.extractfile(member);data=f.read()
            src[name]=hashlib.sha256(data).hexdigest()
            if name=='Cargo.lock':lock=tomllib.loads(data.decode())
    need(src==s['members'] and len(src)==375,'source member manifest mismatch')
    v=json.loads(regular(root,'docs/VENDOR_CHECKSUMS.json').read_text())
    need(src['Cargo.lock']==v['lock_sha256'],'lock identity mismatch')
    locked={(p['name'],p['version']):p['checksum'] for p in lock['package'] if 'checksum' in p}
    need({n+'@'+w:h for (n,w),h in locked.items()}==v['package_hashes'],'locked package list mismatch')
    seen={};count=0;vfiles=set()
    for p in sorted((root/'vendor').iterdir()):
        need(p.is_dir() and not p.is_symlink(),'unexpected vendor item')
        base=p.relative_to(root).as_posix()
        c=json.loads(regular(root,base+'/.cargo-checksum.json').read_text())
        pkg=tomllib.loads(regular(root,base+'/Cargo.toml').read_text())['package']
        k=(pkg['name'],pkg['version'])
        need(k not in seen and locked.get(k)==c['package'],'vendor package mismatch')
        seen[k]=c['package'];vfiles.add(base+'/.cargo-checksum.json')
        for name,h in c['files'].items():
            rel=base+'/'+name
            f=regular(root,rel)
            need(f.resolve().is_relative_to(p.resolve()) and sha(f)==h,'vendor file mismatch: '+rel)
            count+=1;vfiles.add(rel)
    need(seen==locked and len(seen)==125 and count==4574,'vendor coverage mismatch')
    need(vfiles=={f for f in expected if f.startswith('vendor/')},'unexpected vendor file coverage')
    q=json.loads(regular(root,'docs/QUALIFICATION_RESULTS.json').read_text())
    need(q['total']=={'binaries':61,'passed':315,'failed':3,'ignored':4},'review qualification mismatch')
    need(q['package_tests']=={'binaries':6,'passed':19,'failed':0,'ignored':0},'package contract mismatch')
    need(all(x['min_order']<x['threshold'] for x in q['historical_spatial_failures'].values()) and len(q['historical_spatial_failures'])==3,'historical failure mismatch')
    return source,dict(envelope_files=len(expected),source_files=len(src),vendor_packages=len(seen),vendor_payload_files=count,source_sha256=s['sha256'],publication_status=m['publication_status'])

def main():
    p=argparse.ArgumentParser()
    p.add_argument('--extract-source',type=pathlib.Path)
    a=p.parse_args()
    root=pathlib.Path(__file__).resolve().parent
    s,r=verify(root)
    if a.extract_source is not None:
        target=a.extract_source.resolve()
        need(not target.exists(),'extract target already exists')
        target.mkdir(parents=True)
        with tarfile.open(s,'r:gz') as t:t.extractall(target,filter='data')
        m=json.loads((root/'docs/PACKAGE_MANIFEST.json').read_text())
        need(all(sha(regular(target/'vigilode-scoped',name))==h for name,h in m['members'].items()),'extracted source mismatch')
        r['source_extracted']=True
    print(json.dumps(r,sort_keys=True))
if __name__=='__main__':main()
