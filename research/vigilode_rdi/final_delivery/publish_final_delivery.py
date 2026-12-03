#!/usr/bin/env python3
"""Publish the observed delivery packet and verify a separately restored copy."""
from pathlib import Path
from datetime import datetime, timezone
import hashlib
import json
import subprocess

BASE = Path('/home/cosmosapjw')
COORD = BASE / 'worktrees/vigilode-rdi-20261203'
WAVE = BASE / 'vigilode-preserved/20261203-rdi-finalwave'
RESTORE = WAVE / 'restore.git'
REF = 'refs/heads/research/vigilode-rdi-20261203'
REPOSITORY = 'cosmosapjw-quantum/vigilode'


def run(argv, cwd=COORD):
    result = subprocess.run([str(x) for x in argv], cwd=cwd, capture_output=True)
    with (WAVE / 'FINAL_PUBLICATION.log').open('ab') as f:
        f.write(('ARGV ' + repr([str(x) for x in argv]) + '\n').encode())
        f.write(result.stdout + result.stderr)
    if result.returncode:
        raise RuntimeError((argv, result.returncode, result.stderr.decode(errors='replace')[-3000:]))
    return result.stdout


def git(repo, *args):
    return run(['git', '-C', repo, *args])


def sha(data):
    return hashlib.sha256(data).hexdigest()


def dump(path, data):
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + '\n')


def main():
    packet = COORD / 'research/vigilode_rdi/final_delivery'
    receipt = json.loads((packet / 'DELIVERY_FINAL.json').read_text())
    before = receipt['coordinator_record_commit']
    z1 = receipt['source_Z1_commit']
    assert receipt['status'] == 'COMPLETE_PUBLISHED_RESTORED_PREPARED_AND_CLEANED'
    assert git(COORD, 'rev-parse', 'HEAD').decode().strip() == before
    assert git(COORD, 'ls-remote', 'origin', REF).decode().split() == [before, REF]
    changes = git(COORD, 'status', '--porcelain=v1', '-z', '--untracked-files=all')
    for row in changes.split(b'\0'):
        if row:
            assert row[3:].decode().startswith('research/vigilode_rdi/final_delivery/'), row
    manifest = json.loads((packet / 'ARTIFACT_MANIFEST.json').read_text())
    for path, entry in manifest['files'].items():
        data = (packet / path).read_bytes()
        assert len(data) == entry['bytes'] and sha(data) == entry['sha256'], path
    git(COORD, 'add', '--', 'research/vigilode_rdi/final_delivery')
    git(COORD, 'diff', '--cached', '--check')
    git(COORD, 'commit', '-m', 'research(rdi): close delivery with restore smoke and local agent preparation')
    commit = git(COORD, 'rev-parse', 'HEAD').decode().strip()
    tree = git(COORD, 'rev-parse', 'HEAD^{tree}').decode().strip()
    git(COORD, 'push', 'origin', 'HEAD:' + REF)
    assert git(COORD, 'ls-remote', 'origin', REF).decode().split() == [commit, REF]
    api = json.loads(run(['gh', 'api', f'repos/{REPOSITORY}/git/commits/{commit}']))
    assert api['sha'] == commit and api['tree']['sha'] == tree
    folder = 'research/vigilode_rdi/final_delivery'
    subtree = git(COORD, 'rev-parse', commit + ':' + folder).decode().strip()
    rt = json.loads(run(['gh', 'api', f'repos/{REPOSITORY}/git/trees/{subtree}?recursive=1']))
    assert not rt.get('truncated')
    rb = {x['path']: x['sha'] for x in rt['tree'] if x['type'] == 'blob'}
    lb = {}
    for item in git(COORD, 'ls-tree', '-r', '-z', commit + ':' + folder).split(b'\0'):
        if item:
            meta, name = item.split(b'\t', 1)
            lb[name.decode()] = meta.split()[2].decode()
    assert rb == lb
    keys = ['research/vigilode_rdi/EXECUTION_STATE.json', folder + '/DELIVERY_FINAL.json',
            folder + '/local_preparation/AGENT_INPUT.md',
            folder + '/local_preparation/results/preparation_smoke/RESULT.json']
    readback = []
    for path in keys:
        local = git(COORD, 'show', commit + ':' + path)
        remote = run(['gh', 'api', '-H', 'Accept: application/vnd.github.raw+json',
                      f'repos/{REPOSITORY}/contents/{path}?ref={commit}'])
        assert local == remote, path
        readback.append({'path': path, 'bytes': len(local), 'sha256': sha(local)})
    bundle = WAVE / 'final-delivery.incremental.bundle'
    assert not bundle.exists()
    git(COORD, 'bundle', 'create', str(bundle), REF, '^' + before)
    git(COORD, 'bundle', 'verify', str(bundle))
    git(RESTORE, 'bundle', 'verify', str(bundle))
    git(RESTORE, 'fetch', str(bundle), REF + ':' + REF)
    assert git(RESTORE, 'rev-parse', REF).decode().strip() == commit
    assert git(RESTORE, 'rev-parse', commit + '^{tree}').decode().strip() == tree
    files = git(COORD, 'ls-tree', '-r', '--name-only', commit, '--', folder,
                'research/vigilode_rdi/EXECUTION_STATE.json').decode().splitlines()
    for path in files:
        assert git(RESTORE, 'show', commit + ':' + path) == git(COORD, 'show', commit + ':' + path), path
    restored_state = json.loads(git(RESTORE, 'show', commit + ':research/vigilode_rdi/EXECUTION_STATE.json'))
    assert restored_state['status'] == 'CLOSED' and restored_state['ready'] == []
    assert restored_state['nodes']['Z1']['evidence_commit'] == z1
    assert not git(COORD, 'status', '--porcelain').strip()
    result = {
        'schema': 'RDI-final-coordinator-readback-restoration-v1',
        'status': 'PASS_FINAL_REMOTE_AND_RESTORED_DELIVERY',
        'checked_utc': datetime.now(timezone.utc).isoformat(),
        'coordinator_commit': commit, 'coordinator_tree': tree,
        'source_Z1_commit': z1, 'subtree': subtree,
        'remote_subtree_files': len(rb), 'remote_key_bytes': readback,
        'bundle': str(bundle), 'bundle_bytes': bundle.stat().st_size,
        'bundle_sha256': sha(bundle.read_bytes()), 'prerequisites': [before],
        'restored_files_verified': len(files),
        'DAG_status': 'CLOSED', 'ready': [], 'next': None,
        'local_agent_status': 'PREPARED_NOT_LAUNCHED',
        'resolved_contract_counts': receipt['resolved_stage_status_counts'],
        'preserved_partial_contracts': receipt['preserved_source_partial_contracts'],
        'coordinator_clean': True,
    }
    dump(WAVE / 'FINAL_REMOTE_RECEIPT.json', result)
    sums = {f.name: {'bytes': f.stat().st_size, 'sha256': sha(f.read_bytes())}
            for f in sorted(WAVE.iterdir()) if f.is_file() and f.name != 'CHECKSUMS.json'}
    dump(WAVE / 'CHECKSUMS.json', sums)
    print(json.dumps(result, indent=2))


if __name__ == '__main__':
    main()
