#!/usr/bin/env python3
"""Preserve this coevolution release without copying the entire target directory.

Before the parent commit:
  python3 .../preserve_release.py --check
  python3 .../preserve_release.py --manifest
Commit EXECUTION_INPUTS.json and all authorized changes on the exact branch.
Only after that clean commit:
  python3 .../preserve_release.py --archive

--check is read-only. --manifest exclusively creates the single input manifest.
--archive exclusively writes a PAX/gzip1 archive, incremental Git bundle, manifest,
receipt and restoration guide outside the worktree. It never commits, pushes,
extracts, deletes a worktree, or overwrites an existing output.

Limits: build input maps are recorded source sets, not a compiler dependency proof.
Compiler/sysroot/Cargo registry/native runtime dependencies are not vendored.
Final receipt hashes bind executed binaries; a cost-test binary lacking a hash in
its execution receipt is labelled a current snapshot, not historical byte proof.
Earlier overwritten development binaries survive only as their recorded hashes
and source/log snapshots. The old parity binary is stored separately in the
archive, and the full old ignored-data backup remains a separate artifact.
"""
from pathlib import Path, PurePosixPath
import argparse
import datetime
import gzip
import hashlib
import json
import os
import re
import stat
import subprocess
import tarfile
import time

ROOT = Path(__file__).resolve().parents[4]
UNIT = ROOT / 'research/vigilode_evolution/20261204'
OLD = ROOT.parent / 'vigilode-profile-policy-20261204'
DEST = Path('/home/cosmosapjw/vigilode-preserved/20261204-coevolution')
BASE = 'a890b8c9f7f68765897f9856f6bcdceb74cb943e'
BRANCH = 'research/vigilode-coevolution-20261204'
SCHEMA = 'vigilode-coevolution-execution-inputs-v1'
ENV = dict(os.environ, GIT_OPTIONAL_LOCKS='0')
LAST = 0.0


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def git(*args):
    return subprocess.check_output(['git', *args], cwd=ROOT, env=ENV, timeout=120)


def textgit(*args):
    return git(*args).decode().strip()


def names(*args):
    return [x.decode() for x in git(*args).split(b'\0') if x]


def digest(path):
    h = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            h.update(block)
    return h.hexdigest()


def now():
    return datetime.datetime.now(datetime.timezone.utc).isoformat()


def pulse(phase, **details):
    global LAST
    if time.monotonic() - LAST >= 8:
        print(json.dumps({'utc': now(), 'phase': phase, **details}), flush=True)
        LAST = time.monotonic()


def exclusive(path, data):
    if not isinstance(data, bytes):
        data = data.encode()
    with path.open('xb') as stream:
        stream.write(data)
        stream.flush()
        os.fsync(stream.fileno())


def dump(path, data):
    exclusive(path, json.dumps(data, indent=2, ensure_ascii=False) + '\n')


def local(name):
    p = PurePosixPath(name)
    require(not p.is_absolute() and '..' not in p.parts and name not in ('', '.'), f'unsafe path: {name}')
    path = ROOT / name
    require(path.parent.resolve().is_relative_to(ROOT), f'parent escapes root: {name}')
    return path


def identity():
    require(textgit('rev-parse', '--show-toplevel') == str(ROOT), 'wrong repository root')
    require(textgit('branch', '--show-current') == BRANCH, 'wrong branch')
    head = textgit('rev-parse', 'HEAD')
    subprocess.run(['git', 'merge-base', '--is-ancestor', BASE, head], cwd=ROOT, env=ENV, check=True, timeout=30)
    return {'head': head, 'tree': textgit('rev-parse', 'HEAD^{tree}'), 'branch': BRANCH}


def collect(extra):
    """Read observed receipts, verify exact current bytes; do not write."""
    ident = identity()
    files, origins, external, receipts, notes = {}, {}, [], {}, []

    def receipt(rel):
        name = str((UNIT / rel).relative_to(ROOT))
        receipts[name] = digest(local(name))
        return json.loads(local(name).read_text())

    def add(name, expected, origin):
        path = local(name)
        require(path.is_file() and not path.is_symlink(), f'executed input is not a regular file: {name}')
        require(re.fullmatch(r'[0-9a-f]{64}', expected) is not None, f'invalid SHA256: {name}')
        require(name not in files or files[name] == expected, f'conflicting input hashes: {name}')
        files[name] = expected
        origins.setdefault(name, []).append(origin)

    def native(source, expected, origin):
        path = Path(source)
        if path.is_relative_to(ROOT):
            add(str(path.relative_to(ROOT)), expected, origin)
        else:
            require(path.is_relative_to(OLD) and path.is_file() and not path.is_symlink(), f'unsupported external input: {source}')
            external.append({'source': str(path), 'archive_path': '_preserved_external/old-profile/' + str(path.relative_to(OLD)),
                             'sha256': expected, 'origin': origin})

    for name, expected in receipt('cost/BUILD_INPUTS_FINAL.json').items():
        add(name, expected, 'cost/BUILD_INPUTS_FINAL.json: recorded build source set')
    build = receipt('cost/build_003.json')
    require(build['exit_code'] == 0 and not build['changed_inputs'], 'cost final build is not stable/successful')
    for name, expected in build['binary_sha256'].items():
        add('target/measurement/examples/' + name, expected, 'cost/build_003.json: final executed example')

    for item in receipt('accuracy/FINAL_SOURCE_MAP.json')['files']:
        add(item['path'], item['sha256'], 'accuracy/FINAL_SOURCE_MAP.json')
    parity = receipt('accuracy/off_parity_final/RUN.json')
    require(parity['build']['exit_code'] == 0 and not parity['source_changed'], 'final Off run inputs changed')
    for name, expected in parity['source_after'].items():
        add(name, expected, 'accuracy/off_parity_final/RUN.json: source')
    for run in parity['native']:
        require(run['exit_code'] == 0, 'final Off native failed')
        native(run['argv'][0], run['binary_sha256'], 'accuracy/off_parity_final/RUN.json: ' + run['label'])

    # The prepared test binary in GREEN_003 was superseded by the corrected C9 run.
    for run in receipt('accuracy/GREEN_003/RESULT.json')['records']:
        if run['kind'] == 'native' and run['target'] != 'prepared_sparse_interior_contracts':
            require(run['exit_code'] == 0, 'selected accuracy native failed')
            native(run['argv'][0], run['binary_sha256'], 'accuracy/GREEN_003/RESULT.json: ' + run['target'])
    run = receipt('accuracy/C9_GREEN_001/RESULT.json')
    require(run['native_exit'] == 0 and run['passed_13'], 'final prepared native failed')
    native(run['native_command'][0], run['binary_sha256'], 'accuracy/C9_GREEN_001/RESULT.json')

    # Preserve the current cost-test artifact, explicitly without a retroactive execution hash claim.
    receipt('cost/test_green001.json')
    log = UNIT / 'cost/test_green001.log'
    receipts[str(log.relative_to(ROOT))] = digest(log)
    match = re.search(r'Running\s+tests/checked_periodic_imex_contracts\.rs\s+\(([^)]+)\)', log.read_text())
    require(match is not None, 'cost test binary path missing from observed Cargo log')
    source = Path(match.group(1))
    if not source.is_absolute():
        source = ROOT / source
    native(source, digest(source), 'cost/test_green001.log: current artifact snapshot; execution-time SHA was not recorded')
    notes.append('Cost test native bytes are a current path snapshot; the historical test receipt has no binary SHA256.')
    for declaration in extra:
        name, expected = declaration.rsplit('=', 1)
        add(name, expected, 'parent-declared additional execution input')

    for name, expected in files.items():
        require(digest(local(name)) == expected, f'executed input changed: {name}')
        pulse('checking_inputs', checked_path=name)
    for entry in external:
        require(digest(Path(entry['source'])) == entry['sha256'], f'external input changed: {entry["source"]}')
    return {'schema': SCHEMA, 'created_utc': now(), 'root': str(ROOT), 'branch': BRANCH,
            'base_prerequisite': BASE, 'captured_git': ident, 'generator_sha256': digest(Path(__file__)),
            'artifact_sha256': dict(sorted(files.items())), 'origins': origins,
            'external_artifacts': external, 'receipt_sha256': receipts, 'notes': notes,
            'limits': ['Recorded source sets are broader than the proven compiler dependency closure.',
                       'Compiler/sysroot/Cargo registry and external runtime dependencies are version recorded, not vendored.',
                       'Overwritten intermediate binaries are not reconstructed from their historical hash.',
                       'Old external parity binary is restored under _preserved_external/old-profile; no full new target backup.']}


def state(path):
    s = path.lstat()
    typ = 'symlink' if stat.S_ISLNK(s.st_mode) else 'regular' if stat.S_ISREG(s.st_mode) else None
    require(typ is not None, f'unsupported artifact type: {path}')
    data = {'type': typ, 'mode': stat.S_IMODE(s.st_mode), 'bytes': s.st_size, 'uid': s.st_uid, 'gid': s.st_gid,
            'mtime_ns': s.st_mtime_ns, 'ctime_ns': s.st_ctime_ns, 'dev': s.st_dev, 'inode': s.st_ino, 'nlink': s.st_nlink}
    if typ == 'symlink':
        data['link_target'] = os.readlink(path)
        data['sha256'] = hashlib.sha256(os.fsencode(data['link_target'])).hexdigest()
    else:
        data['sha256'] = digest(path)
    return data


def archive_release(input_path):
    started = time.monotonic()
    ident = identity()
    require(ident['head'] != BASE, 'archive requires the parent implementation/evidence commit')
    require(not textgit('status', '--porcelain=v1', '--untracked-files=all'), 'commit all authorized changes first')
    relmanifest = str(input_path.relative_to(ROOT))
    git('ls-files', '--error-unmatch', relmanifest)
    inputs = json.loads(input_path.read_text())
    require(inputs['schema'] == SCHEMA and inputs['branch'] == BRANCH and inputs['base_prerequisite'] == BASE, 'wrong input manifest')
    require(inputs['generator_sha256'] == digest(Path(__file__)), 'generator changed since manifest capture')
    for name, expected in {**inputs['artifact_sha256'], **inputs['receipt_sha256']}.items():
        require(digest(local(name)) == expected, f'captured input/receipt changed: {name}')
    selected = set(inputs['artifact_sha256']) | set(inputs['receipt_sha256'])
    selected.update(names('diff', '--no-renames', '--name-only', '-z', '--diff-filter=ACMRTUXB', BASE, ident['head']))
    selected.update(names('ls-files', '-z', '--', str(UNIT.relative_to(ROOT)), 'tools/vigilode_evolution'))
    selected.update(['AGENTS.md', 'RDI_SSOT.md', 'RDI_SSOT.json', 'docs/ssot/vigilode-rdi-20261203/VALIDATION.md', relmanifest])
    deleted = names('diff', '--no-renames', '--name-only', '-z', '--diff-filter=D', BASE, ident['head'])
    sources = {name: local(name) for name in sorted(selected)}
    for entry in inputs['external_artifacts']:
        name = entry['archive_path']
        require(name.startswith('_preserved_external/old-profile/') and '..' not in PurePosixPath(name).parts, 'unsafe external archive name')
        source = Path(entry['source'])
        require(source.is_relative_to(OLD) and source.is_file() and not source.is_symlink(), 'external source outside exact prior worktree')
        require(name not in sources and digest(source) == entry['sha256'], 'external input collision/drift')
        sources[name] = source
    records = []
    for name, source in sorted(sources.items()):
        records.append({'path': name, 'source': str(source), **state(source)})
        pulse('snapshotting', members=len(records))
    before = {e['path']: {k: v for k, v in e.items() if k not in ('path', 'source')} for e in records}
    seen = {}
    for e in records:
        if e['type'] == 'regular':
            key = (e['dev'], e['inode'])
            if key in seen:
                e['hardlink_to'] = seen[key]
            else:
                seen[key] = e['path']

    DEST.mkdir(parents=True, exist_ok=True)
    out = {k: DEST / v for k, v in {
        'bundle': 'COEVOLUTION_INCREMENTAL.bundle', 'archive': 'IMPLEMENTATION_AND_EVIDENCE_20261204.tar.gz',
        'manifest': 'IMPLEMENTATION_AND_EVIDENCE_MANIFEST.json', 'receipt': 'POST_COEVOLUTION_BACKUP.json',
        'restore': 'RESTORE_RELEASE.md', 'lock': 'RELEASE_PRESERVATION.lock'}.items()}
    require(not any(p.exists() for p in out.values()), 'refusing to overwrite preservation output')
    exclusive(out['lock'], json.dumps({'pid': os.getpid(), 'started_utc': now(), **ident}) + '\n')
    with out['bundle'].open('xb') as stream:
        subprocess.run(['git', 'bundle', 'create', '-', BRANCH, '^' + BASE], cwd=ROOT, env=ENV,
                       stdout=stream, check=True, timeout=600)
        stream.flush()
        os.fsync(stream.fileno())
    verify = subprocess.run(['git', 'bundle', 'verify', str(out['bundle'])], cwd=ROOT, env=ENV,
                            capture_output=True, text=True, timeout=120)
    require(verify.returncode == 0, verify.stdout + verify.stderr)
    heads = textgit('bundle', 'list-heads', str(out['bundle']))
    require(heads.split() == [ident['head'], 'refs/heads/' + BRANCH], 'bundle ref identity differs')
    prerequisites = []
    with out['bundle'].open('rb') as stream:
        for line in stream:
            if line in (b'\n', b'\r\n'):
                break
            if line.startswith(b'-'):
                prerequisites.append(line[1:].split()[0].decode())
    require(BASE in prerequisites, 'bundle lacks the declared base prerequisite')

    with out['archive'].open('xb') as raw:
        with gzip.GzipFile(filename='', mode='wb', fileobj=raw, compresslevel=1, mtime=0) as gz:
            with tarfile.open(fileobj=gz, mode='w|', format=tarfile.PAX_FORMAT) as tar:
                for i, e in enumerate(records):
                    source = Path(e['source'])
                    require(state(source) == before[e['path']], f'live input changed before archive: {e["path"]}')
                    m = tarfile.TarInfo(e['path'])
                    m.mode, m.uid, m.gid = e['mode'], e['uid'], e['gid']
                    seconds, nanos = divmod(e['mtime_ns'], 10**9)
                    m.mtime = seconds
                    m.pax_headers = {'mtime': f'{seconds}.{nanos:09d}'}
                    if e['type'] == 'symlink':
                        m.type, m.linkname = tarfile.SYMTYPE, e['link_target']
                        tar.addfile(m)
                    elif 'hardlink_to' in e:
                        m.type, m.linkname = tarfile.LNKTYPE, e['hardlink_to']
                        tar.addfile(m)
                    else:
                        m.size = e['bytes']
                        with source.open('rb') as stream:
                            tar.addfile(m, stream)
                    pulse('archiving', members=i + 1)
        raw.flush()
        os.fsync(raw.fileno())

    expected, observed = {e['path']: e for e in records}, set()
    with tarfile.open(out['archive'], 'r:gz') as tar:
        for m in tar:
            require(m.name in expected and m.name not in observed, 'unexpected/duplicate archive member')
            e = expected[m.name]
            sec, ns = divmod(e['mtime_ns'], 10**9)
            require((m.mode, m.uid, m.gid, m.pax_headers.get('mtime')) == (e['mode'], e['uid'], e['gid'], f'{sec}.{ns:09d}'), 'archive metadata differs')
            if e['type'] == 'symlink':
                require(m.issym() and m.linkname == e['link_target'], 'symlink differs')
            else:
                require((m.islnk() and m.linkname == e['hardlink_to']) if 'hardlink_to' in e else m.isfile(), 'member type differs')
                h, size = hashlib.sha256(), 0
                with tar.extractfile(m) as stream:
                    for block in iter(lambda: stream.read(1024 * 1024), b''):
                        h.update(block)
                        size += len(block)
                require(size == e['bytes'] and h.hexdigest() == e['sha256'], f'archive content differs: {m.name}')
            observed.add(m.name)
            pulse('verifying_archive', members=len(observed))
    require(observed == set(expected), 'archive member set differs')
    for e in records:
        require(state(Path(e['source'])) == before[e['path']], f'live bytes/metadata changed: {e["path"]}')
        pulse('verifying_live', path=e['path'])
    require(identity() == ident and not textgit('status', '--porcelain=v1', '--untracked-files=all'), 'Git state changed during preservation')
    manifest = {'schema': 'vigilode-coevolution-release-archive-v1', **ident, 'base_prerequisite': BASE,
                'execution_manifest_sha256': digest(input_path), 'files': records, 'deleted_tracked_paths': deleted,
                'file_count': len(records), 'logical_bytes': sum(e['bytes'] for e in records),
                'coverage': 'All tracked additions/modifications versus base, all committed unit/tools evidence, declared executed inputs and selected native binaries. Deleted paths/history are preserved by the incremental bundle.',
                'limits': inputs['limits'] + inputs['notes']}
    dump(out['manifest'], manifest)
    restore = f"""# Restore this release

Obtain prerequisite commit {BASE} and its reachable objects from the published repository or baseline backup. The incremental bundle alone is not a complete repository.

1. Check archive/bundle/manifest SHA256 against POST_COEVOLUTION_BACKUP.json.
2. In the repository containing the prerequisite, run git bundle verify on COEVOLUTION_INCREMENTAL.bundle, then fetch refs/heads/{BRANCH} from it and check out exact commit {ident['head']} into a new empty restore worktree.
3. Inspect the archive. Project paths restore under that worktree; _preserved_external/old-profile contains the historical parity binary separately. Do not overwrite an existing populated worktree.
4. Extract the PAX archive with GNU tar --same-permissions --delay-directory-restore into the new worktree.
5. Verify every regular member SHA256 and every symlink target, mode, PAX mtime and hardlink group against IMPLEMENTATION_AND_EVIDENCE_MANIFEST.json. Git supplies the tracked tree and deleted-path history.
6. The separate OLD_PROFILE_IGNORED.tar.gz preserves the previous worktree's full ignored data; this release archive intentionally selects only required current native binaries.

External compiler/sysroot/Cargo registry/native runtime dependencies are not vendored. Recorded source sets do not prove a complete compiler dependency closure. Current cost-test artifact bytes lack a historical execution hash and are labelled accordingly. Byte verification is not an empty-environment reproduction or numerical-validation claim.
"""
    exclusive(out['restore'], restore)
    receipt = {'status': 'VERIFIED', 'created_utc': now(), **ident, 'base_prerequisite': BASE,
               'archive': {'path': str(out['archive']), 'bytes': out['archive'].stat().st_size, 'sha256': digest(out['archive']),
                           'members': len(records), 'all_member_bytes_verified': True, 'live_bytes_and_metadata_unchanged_atime_excluded': True},
               'incremental_bundle': {'path': str(out['bundle']), 'bytes': out['bundle'].stat().st_size, 'sha256': digest(out['bundle']),
                                      'prerequisites': prerequisites, 'heads': heads, 'verify_stdout': verify.stdout, 'verify_stderr': verify.stderr},
               'manifest': {'path': str(out['manifest']), 'sha256': digest(out['manifest'])},
               'restore': {'path': str(out['restore']), 'sha256': digest(out['restore'])},
               'execution_manifest': {'path': relmanifest, 'sha256': digest(input_path)},
               'elapsed_s': time.monotonic() - started, 'commit_push_cleanup_performed': False}
    dump(out['receipt'], receipt)
    print(json.dumps(receipt, indent=2), flush=True)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    mode = p.add_mutually_exclusive_group(required=True)
    mode.add_argument('--check', action='store_true', help='read-only input/hash validation')
    mode.add_argument('--manifest', action='store_true', help='exclusively create pre-commit EXECUTION_INPUTS.json')
    mode.add_argument('--archive', action='store_true', help='preserve only after exact-branch clean parent commit')
    p.add_argument('--input-manifest', type=Path, default=UNIT / 'EXECUTION_INPUTS.json')
    p.add_argument('--extra-file', action='append', default=[], metavar='RELATIVE_PATH=SHA256')
    a = p.parse_args()
    require(not a.archive or not a.extra_file, 'extra inputs must be frozen in --manifest before commit')
    path = a.input_manifest.resolve(strict=False)
    require(path.is_relative_to(UNIT), 'execution manifest must be inside this unit')
    if a.archive:
        archive_release(path)
    else:
        data = collect(a.extra_file)
        if a.manifest:
            dump(path, data)
        print(json.dumps({'mode': 'manifest' if a.manifest else 'check', 'files': len(data['artifact_sha256']),
                          'external_files': len(data['external_artifacts']), 'receipt_count': len(data['receipt_sha256']),
                          'manifest_path': str(path) if a.manifest else None, 'notes': data['notes']}), flush=True)


if __name__ == '__main__':
    main()
