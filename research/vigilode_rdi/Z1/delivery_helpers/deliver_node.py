#!/usr/bin/env python3
"""Publish/read back and preserve one completed RDI node on the authorized host.

Used by the current final wave; does not modify science or coordinator state.
The caller records the coordinator with tools/vigilode_rdi.py separately.
"""
from pathlib import Path
import argparse
import datetime
import hashlib
import json
import shutil
import subprocess

BASE = Path('/home/cosmosapjw')
COORD = BASE / 'worktrees/vigilode-rdi-20261203'
PRESERVED = BASE / 'vigilode-preserved'
RESTORE = PRESERVED / '20261203-rdi-finalwave/restore.git'
REPOSITORY = 'cosmosapjw-quantum/vigilode'


def run(args, cwd=None):
    p = subprocess.run([str(x) for x in args], cwd=cwd, capture_output=True)
    if p.returncode:
        raise RuntimeError((args, p.returncode, p.stderr.decode(errors='replace')[-4000:]))
    return p.stdout


def git(repo, *args):
    return run(['git', '-C', repo, *args])


def sha(b):
    return hashlib.sha256(b).hexdigest()


def save(path, value):
    path.write_text(json.dumps(value, indent=2) + '\n')


def remote_readback(node, commit, keys):
    branch = 'research/vigilode-rdi-' + node.lower() + '-20261203'
    assert git(COORD, 'ls-remote', 'origin', 'refs/heads/' + branch).decode().split() == [commit, 'refs/heads/' + branch]
    info = json.loads(run(['gh', 'api', f'repos/{REPOSITORY}/git/commits/{commit}']))
    assert info['sha'] == commit
    local_tree = git(COORD, 'rev-parse', commit + '^{tree}').decode().strip()
    assert info['tree']['sha'] == local_tree
    folder = 'research/vigilode_rdi/' + node
    subtree = git(COORD, 'rev-parse', commit + ':' + folder).decode().strip()
    tree = json.loads(run(['gh', 'api', f'repos/{REPOSITORY}/git/trees/{subtree}?recursive=1']))
    assert not tree.get('truncated')
    remote_blobs = {x['path']: x['sha'] for x in tree['tree'] if x['type'] == 'blob'}
    local_blobs = {}
    for raw in git(COORD, 'ls-tree', '-r', '-z', commit + ':' + folder).split(b'\0'):
        if raw:
            meta, path = raw.split(b'\t', 1)
            local_blobs[path.decode()] = meta.split()[2].decode()
    assert remote_blobs == local_blobs
    checks = []
    for path in keys:
        local = git(COORD, 'show', commit + ':' + path)
        remote = run(['gh', 'api', '-H', 'Accept: application/vnd.github.raw+json', f'repos/{REPOSITORY}/contents/{path}?ref={commit}'])
        assert local == remote, path
        checks.append({'path': path, 'bytes': len(local), 'sha256': sha(local)})
    return {'status': 'PASS_EXACT_REMOTE_BYTES', 'commit': commit, 'tree': local_tree,
            'subtree': subtree, 'subtree_files': len(remote_blobs), 'key_files': checks}


def preserve(args):
    node = args.node
    commit = args.commit
    coordinator = args.coordinator
    worktree = BASE / ('worktrees/vigilode-rdi-' + node.lower() + '-20261203')
    branch = 'research/vigilode-rdi-' + node.lower() + '-20261203'
    assert git(worktree, 'rev-parse', 'HEAD').decode().strip() == commit
    assert not git(worktree, 'status', '--porcelain').strip()
    assert git(COORD, 'rev-parse', 'HEAD').decode().strip() == coordinator
    assert not git(COORD, 'status', '--porcelain').strip()
    coord_ref = 'refs/heads/research/vigilode-rdi-20261203'
    assert git(COORD, 'ls-remote', 'origin', coord_ref).decode().split() == [coordinator, coord_ref]
    directory = PRESERVED / ('20261203-rdi-' + node.lower())
    directory.mkdir(exist_ok=False)
    readback = remote_readback(node, commit, args.key)
    save(directory / 'REMOTE_READBACK.json', readback)
    bundle = directory / ('rdi-' + node.lower() + '.incremental.bundle')
    git(COORD, 'bundle', 'create', str(bundle), 'refs/heads/' + branch, coord_ref,
        *['^' + value for value in args.exclude])
    verify = git(COORD, 'bundle', 'verify', str(bundle)).decode()
    restored_binaries = []
    for filename in args.binary:
        src = Path(filename)
        target = directory / src.name
        assert not target.exists()
        shutil.copy2(src, target)
        assert sha(src.read_bytes()) == sha(target.read_bytes())
        restored_binaries.append({'name': target.name, 'source': str(src), 'sha256': sha(target.read_bytes()), 'bytes': target.stat().st_size})
    git(RESTORE, 'bundle', 'verify', str(bundle))
    git(RESTORE, 'fetch', str(bundle), 'refs/heads/*:refs/heads/*')
    assert git(RESTORE, 'rev-parse', 'refs/heads/' + branch).decode().strip() == commit
    assert git(RESTORE, 'rev-parse', coord_ref).decode().strip() == coordinator
    assert git(RESTORE, 'rev-parse', commit + '^{tree}').decode().strip() == readback['tree']
    folder = 'research/vigilode_rdi/' + node
    files = git(COORD, 'ls-tree', '-r', '--name-only', commit, '--', folder).decode().splitlines()
    verified = []
    for path in files:
        original = git(COORD, 'show', commit + ':' + path)
        recovered = git(RESTORE, 'show', commit + ':' + path)
        assert original == recovered
        verified.append({'path': path, 'bytes': len(recovered), 'sha256': sha(recovered)})
    frozen = json.loads(git(RESTORE, 'show', commit + ':research/vigilode_rdi/H2/FROZEN_CANDIDATE.json'))
    for pin in frozen['candidate_source_pins']:
        recovered = git(RESTORE, 'show', frozen['source_commit'] + ':' + pin['path'])
        assert sha(recovered) == pin['sha256']
    restore = {'status': 'PASS_RESTORED_SOURCE_AND_BINARIES', 'seed_receipt': '../20261203-rdi-finalwave/RESTORE_SEED.json',
               'evidence_commit': commit, 'coordinator_commit': coordinator, 'tree': readback['tree'],
               'node_files_verified': len(verified), 'frozen_source_pins_verified': len(frozen['candidate_source_pins']),
               'files': verified, 'binaries': restored_binaries,
               'representative_replays': 'record separately in REPLAY_RECEIPT.json'}
    save(directory / 'RESTORE_RECEIPT.json', restore)
    receipt = {'status': 'PRESERVED_AND_RESTORED', 'node': node, 'evidence_commit': commit,
               'coordinator_commit': coordinator, 'bundle': bundle.name, 'bundle_sha256': sha(bundle.read_bytes()),
               'bundle_bytes': bundle.stat().st_size, 'prerequisites': args.exclude, 'binaries': restored_binaries,
               'created_utc': datetime.datetime.now(datetime.timezone.utc).isoformat()}
    save(directory / 'DELIVERY_RECEIPT.json', receipt)
    (directory / 'RESTORE.md').write_text('Incremental bundle; requires original base 5841f4ad208c7a8ab9eba067b65a1e969b60f56b and preceding RDI bundles. Restore seed chain is recorded in ../20261203-rdi-finalwave/RESTORE_SEED.json. Fetch named refs in order H0,H1,T1,T2,P1,P2,K1,K2,H2,V1,V2,Z1 as available. This node: ' + commit + '. Coordinator: ' + coordinator + '. Actual source restoration verified; representative executable replay recorded separately. Not a standalone repository.\n')
    save(directory / 'CHECKSUMS.json', {p.name: {'bytes': p.stat().st_size, 'sha256': sha(p.read_bytes())} for p in directory.iterdir() if p.is_file()})
    print(json.dumps({k: v for k, v in receipt.items() if k != 'binaries'}))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--node', choices=['V1', 'V2', 'Z1'], required=True)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--coordinator', required=True)
    parser.add_argument('--exclude', action='append', default=[])
    parser.add_argument('--key', action='append', default=[])
    parser.add_argument('--binary', action='append', default=[])
    preserve(parser.parse_args())
