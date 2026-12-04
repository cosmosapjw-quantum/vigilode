#!/usr/bin/env python3
"""Preserve committed repair003 execution inputs/evidence and an incremental bundle.

This does not delete worktrees or push. Run only after the implementation/evidence
commit, with no remaining tracked/untracked work. Existing outputs are not replaced.
"""
from pathlib import Path
import gzip
import hashlib
import json
import os
import subprocess
import tarfile
import time

P = Path(__file__).resolve().parents[1]
ROOT = P.parents[2]
DEST = Path('/home/cosmosapjw/vigilode-preserved/20261204-profile-policy')
BASE = '7479a6bad6d955fb45771c63af064d355b43da1d'
BRANCH = 'research/vigilode-profile-policy-20261204'


def git(*args):
    return subprocess.check_output(['git', *args], cwd=ROOT, text=True).strip()


def digest(path):
    h = hashlib.sha256()
    with path.open('rb') as f:
        for b in iter(lambda: f.read(1024*1024), b''):
            h.update(b)
    return h.hexdigest()


def main():
    assert git('branch', '--show-current') == BRANCH
    assert not git('status', '--porcelain'), 'commit all authorized implementation/evidence before preserving'
    head = git('rev-parse', 'HEAD')
    subprocess.run(['git', 'merge-base', '--is-ancestor', BASE, head], cwd=ROOT, check=True)
    DEST.mkdir(parents=True, exist_ok=True)
    bundle = DEST / 'PROFILE_POLICY_INCREMENTAL.bundle'
    archive = DEST / 'IMPLEMENTATION_AND_EVIDENCE_20261204.tar.gz'
    manifest_path = DEST / 'IMPLEMENTATION_AND_EVIDENCE_MANIFEST.json'
    receipt_path = DEST / 'POST_REPAIR_BACKUP.json'
    for f in (bundle, archive, manifest_path, receipt_path):
        assert not f.exists(), f'already exists: {f}'
    inputs = json.loads((P / 'EXECUTION_INPUTS.json').read_text())['artifact_sha256']
    for name, expected in inputs.items():
        assert digest(ROOT / name) == expected, f'executed input changed: {name}'
    files = set(inputs)
    files.update(git('ls-files', '--', str(P.relative_to(ROOT))).splitlines())
    files.update(['AGENTS.md', 'RDI_SSOT.md', 'RDI_SSOT.json',
                  'docs/ssot/vigilode-rdi-20261203/VALIDATION.md'])
    entries = []
    for name in sorted(files):
        f = ROOT / name
        assert f.is_file() and not f.is_symlink(), name
        entries.append({'path': name, 'bytes': f.stat().st_size, 'sha256': digest(f)})
    subprocess.run(['git', 'bundle', 'create', str(bundle), BRANCH, '^'+BASE], cwd=ROOT, check=True)
    check = subprocess.run(['git', 'bundle', 'verify', str(bundle)], cwd=ROOT, capture_output=True, text=True)
    assert check.returncode == 0, check.stdout + check.stderr
    heads = git('bundle', 'list-heads', str(bundle))
    assert head in heads and 'refs/heads/' + BRANCH in heads
    with archive.open('xb') as stream, gzip.GzipFile(filename='', mode='wb', fileobj=stream, compresslevel=1, mtime=0) as gz:
        with tarfile.open(fileobj=gz, mode='w|', format=tarfile.PAX_FORMAT) as tar:
            for entry in entries:
                tar.add(ROOT / entry['path'], arcname=entry['path'], recursive=False)
    expected_by_path = {x['path']: x for x in entries}
    observed = set()
    with tarfile.open(archive, 'r|gz') as tar:
        for m in tar:
            assert m.name in expected_by_path and m.name not in observed, m.name
            e = expected_by_path[m.name]
            stream = tar.extractfile(m)
            assert stream is not None
            h = hashlib.sha256(); size = 0
            for b in iter(lambda: stream.read(1024*1024), b''):
                h.update(b); size += len(b)
            assert size == e['bytes'] and h.hexdigest() == e['sha256'], m.name
            observed.add(m.name)
    assert observed == set(expected_by_path)
    assert all(digest(ROOT / e['path']) == e['sha256'] for e in entries), 'live content changed during backup'
    manifest = {'head': head, 'tree': git('rev-parse', 'HEAD^{tree}'), 'base_prerequisite': BASE,
                'files': entries, 'file_count': len(entries), 'uncompressed_bytes': sum(e['bytes'] for e in entries),
                'coverage': 'Exact executed source/data/binaries plus all committed repair003 evidence/docs; external compiler/runtime dependencies are version recorded, not vendored.'}
    manifest_path.write_text(json.dumps(manifest, indent=2)+'\n')
    receipt = {'status': 'verified', 'created_utc': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()),
               'head': head, 'tree': manifest['tree'], 'branch': BRANCH, 'base_prerequisite': BASE,
               'archive': {'path': str(archive), 'bytes': archive.stat().st_size, 'sha256': digest(archive),
                           'members': len(entries), 'member_content_verified': True, 'live_before_after_content_identical': True},
               'manifest': {'path': str(manifest_path), 'sha256': digest(manifest_path)},
               'incremental_bundle': {'path': str(bundle), 'bytes': bundle.stat().st_size, 'sha256': digest(bundle),
                                      'verify_stdout': check.stdout, 'verify_stderr': check.stderr, 'heads': heads,
                                      'restore_requires_base_commit': BASE},
               'restore': ['Obtain the base commit and its reachable objects from the already published repository/baseline backup.',
                           'From that repository run git bundle verify on PROFILE_POLICY_INCREMENTAL.bundle.',
                           'Fetch the recorded branch from the incremental bundle, then checkout the recorded head.',
                           'Extract the verified implementation/evidence archive into that project to restore the exact native binaries and declared inputs.',
                           'Verify member SHA256 against IMPLEMENTATION_AND_EVIDENCE_MANIFEST.json and validate the Mathbox manifest with --root.',
                           'OLD_DENSE_TARGET.tar.gz separately preserves all ignored build data of the superseded worktree.'],
               'limits': ['Incremental bundle alone does not contain prerequisite history.', 'Backup content verification is not a claim that the entire historical repository was restored in an empty environment.']}
    receipt_path.write_text(json.dumps(receipt, indent=2)+'\n')
    print(json.dumps({k: receipt[k] for k in ('status', 'head', 'archive', 'incremental_bundle')}), flush=True)


if __name__ == '__main__':
    main()
