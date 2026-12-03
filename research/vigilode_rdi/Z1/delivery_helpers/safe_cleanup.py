#!/usr/bin/env python3
"""Remove only exact, published, backed-up, inactive final-wave worktrees.

There is no force/prune/branch deletion operation. Unknown, dirty, ignored or
active state is preserved and reported. Run only after the final-wave agents
have completed and binary restoration replays have been recorded.
"""
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import subprocess


BASE = Path('/home/cosmosapjw')
COORD = BASE / 'worktrees/vigilode-rdi-20261203'
PRESERVED = BASE / 'vigilode-preserved'
FINAL = PRESERVED / '20261203-rdi-finalwave'


def git(repo, *args):
    p = subprocess.run(['git', '-C', str(repo), *args], capture_output=True)
    if p.returncode:
        raise RuntimeError((args, p.returncode, p.stderr.decode(errors='replace')[-2000:]))
    return p.stdout


def dump(path, data):
    path.write_text(json.dumps(data, indent=2) + '\n')


def active_references(path):
    prefix = str(path)
    found = []
    denied = 0
    for entry in Path('/proc').iterdir():
        if not entry.name.isdigit() or int(entry.name) == os.getpid():
            continue
        try:
            cwd = os.readlink(entry / 'cwd')
        except FileNotFoundError:
            continue
        except PermissionError:
            denied += 1
            continue
        try:
            command = (entry / 'cmdline').read_bytes()
        except (FileNotFoundError, PermissionError):
            command = b''
        if cwd == prefix or cwd.startswith(prefix + '/') or prefix.encode() in command:
            found.append({'pid': int(entry.name), 'cwd_matches': cwd == prefix or cwd.startswith(prefix + '/'), 'command_references_worktree': prefix.encode() in command})
    return {'matching_accessible_processes': found, 'inaccessible_process_cwd_count': denied, 'scope': 'accessible live process cwd and argv; unrelated process arguments are never logged'}


def main():
    receipt_path = FINAL / 'WORKTREE_CLEANUP.json'
    if receipt_path.exists():
        raise RuntimeError('Cleanup receipt already exists; inspect rather than overwrite')
    before = git(COORD, 'worktree', 'list', '--porcelain').decode()
    rows = []
    for node in ['V1', 'V2', 'Z1']:
        worktree = BASE / ('worktrees/vigilode-rdi-' + node.lower() + '-20261203')
        preserved = PRESERVED / ('20261203-rdi-' + node.lower())
        row = {'node': node, 'worktree': str(worktree), 'disposition': 'RETAINED_PENDING_CHECKS'}
        rows.append(row)
        try:
            delivery = json.loads((preserved / 'DELIVERY_RECEIPT.json').read_text())
            remote = json.loads((preserved / 'REMOTE_READBACK.json').read_text())
            restored = json.loads((preserved / 'RESTORE_RECEIPT.json').read_text())
            replay = json.loads((preserved / 'REPLAY_RECEIPT.json').read_text())
            commit = delivery['evidence_commit']
            branch = 'research/vigilode-rdi-' + node.lower() + '-20261203'
            row['evidence_commit'] = commit
            assert delivery['status'] == 'PRESERVED_AND_RESTORED'
            assert remote['status'] == 'PASS_EXACT_REMOTE_BYTES' and remote['commit'] == commit
            assert restored['status'] == 'PASS_RESTORED_SOURCE_AND_BINARIES' and restored['evidence_commit'] == commit
            assert replay['status'] == 'PASS_RESTORED_BINARY_REPLAY'
            assert git(worktree, 'rev-parse', 'HEAD').decode().strip() == commit
            assert git(worktree, 'branch', '--show-current').decode().strip() == branch
            assert git(COORD, 'ls-remote', 'origin', 'refs/heads/' + branch).decode().split() == [commit, 'refs/heads/' + branch]
            status = git(worktree, 'status', '--porcelain=v1', '--untracked-files=all').decode()
            ignored = git(worktree, 'ls-files', '--others', '--ignored', '--exclude-standard', '-z').split(b'\0')
            ignored = [p.decode() for p in ignored if p]
            row['tracked_or_untracked_changes'] = status
            row['ignored_files'] = ignored
            row['process_check'] = active_references(worktree)
            if status or ignored or row['process_check']['matching_accessible_processes']:
                row['disposition'] = 'RETAINED_DIRTY_IGNORED_OR_ACTIVE'
            else:
                git(COORD, 'worktree', 'remove', str(worktree))
                row['disposition'] = 'REMOVED_NORMAL_VERIFIED_SUPERSEDED'
                row['path_exists_after'] = worktree.exists()
                assert not row['path_exists_after']
                assert git(COORD, 'rev-parse', 'refs/heads/' + branch).decode().strip() == commit
                row['branch_ref_retained'] = True
        except Exception as exc:
            row['disposition'] = 'RETAINED_CHECK_OR_REMOVAL_FAILED'
            row['error'] = str(exc)
        dump(FINAL / 'WORKTREE_CLEANUP_CHECKPOINT.json', {'rows': rows})
    after = git(COORD, 'worktree', 'list', '--porcelain').decode()
    result = {'schema': 'RDI-final-wave-safe-cleanup-v1', 'checked_utc': datetime.now(timezone.utc).isoformat(), 'before': before, 'after': after, 'rows': rows, 'force_used': False, 'prune_used': False, 'branches_deleted': [], 'unrelated_and_dirty_worktrees': 'retained', 'prepared_local_benchmark_worktree': 'retained outside the removal allowlist'}
    dump(receipt_path, result)
    for row in rows:
        if row['disposition'] == 'REMOVED_NORMAL_VERIFIED_SUPERSEDED':
            dump(PRESERVED / ('20261203-rdi-' + row['node'].lower()) / 'CLEANUP_RECEIPT.json', row)
    print(json.dumps({'rows': [{k: row.get(k) for k in ['node', 'evidence_commit', 'disposition', 'error']} for row in rows], 'receipt': str(receipt_path)}, indent=2))


if __name__ == '__main__':
    main()
