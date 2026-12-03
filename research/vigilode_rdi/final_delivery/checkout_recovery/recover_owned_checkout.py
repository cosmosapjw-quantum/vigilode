#!/usr/bin/env python3
"""Finish this turn's authenticated interrupted fresh checkout, without overwrites.

The source preparer timed out while Git was populating its newly owned checkout.
This one-off recovery preserves administrative state, rebuilds only the index,
requires all existing files to match source, and creates only missing files.
No reset/force, source modification, numerical cap change or agent launch.
"""
from pathlib import Path
from datetime import datetime, timezone
import hashlib
import importlib.util
import json
import os
import shutil
import subprocess

BASE = Path('/home/cosmosapjw')
REPO = BASE / 'worktrees/vigilode-rdi-20261203'
WORKTREE = BASE / 'worktrees/vigilode-rdi-local-bench-20261203'
WAVE = BASE / 'vigilode-preserved/20261203-rdi-finalwave'
SOURCE = '71f474088370cec3e75c4262ae48e2b3e6dab5c8'
BRANCH = 'research/vigilode-rdi-local-bench-20261203'


def run(args, cwd=WORKTREE, data=None):
    p = subprocess.run(args, cwd=cwd, input=data, capture_output=True, timeout=300)
    with (WAVE / 'CHECKOUT_RECOVERY.log').open('ab') as f:
        f.write(('ARGV ' + repr(args) + '\n').encode() + p.stdout + p.stderr)
    if p.returncode:
        raise RuntimeError((args, p.returncode, p.stderr.decode(errors='replace')[-3000:]))
    return p.stdout


def git(*args, cwd=WORKTREE, data=None):
    return run(['git', *args], cwd=cwd, data=data)


def dump(path, value):
    path.write_text(json.dumps(value, indent=2, ensure_ascii=False) + '\n')


def main():
    recovery = WAVE / 'FAILED_CHECKOUT_ADMINISTRATIVE_BACKUP'
    assert not recovery.exists(), 'Do not repeat a partial recovery blindly'
    assert git('rev-parse', 'HEAD').decode().strip() == SOURCE
    assert git('branch', '--show-current').decode().strip() == BRANCH
    admin = Path(git('rev-parse', '--absolute-git-dir').decode().strip())
    assert admin.name == WORKTREE.name
    assert (admin / 'locked').read_text().strip() == 'initializing'
    assert not (WORKTREE / 'research/vigilode_rdi/local_benchmark/runtime').exists()
    processes = []
    for p in Path('/proc').iterdir():
        if not p.name.isdigit() or int(p.name) == os.getpid():
            continue
        try:
            cmd = (p / 'cmdline').read_bytes()
            cwd = os.readlink(p / 'cwd')
        except (FileNotFoundError, PermissionError, ProcessLookupError):
            continue
        if str(WORKTREE).encode() in cmd or cwd == str(WORKTREE):
            processes.append(int(p.name))
    assert not processes, ('Worktree still active', processes)
    shutil.copytree(admin, recovery)
    status = git('status', '--porcelain=v1', '--untracked-files=all')
    (WAVE / 'FAILED_CHECKOUT_STATUS.txt').write_bytes(status)
    failure = {'schema': 'RDI-owned-checkout-initial-failure-v1',
               'failure': 'source helper git worktree add exceeded its generic30-second subprocess timeout',
               'source_commit': SOURCE, 'worktree': str(WORKTREE), 'branch': BRANCH,
               'original_process_pid': 4126298, 'original_exit_code': 2,
               'source_preparer_changed': False, 'numerical_run_caps_changed': False,
               'original_status_rows': len(status.splitlines()),
               'original_status_sha256': hashlib.sha256(status).hexdigest(),
               'administrative_backup': str(recovery),
               'recovery_operation_timeout_seconds': 300,
               'checked_utc': datetime.now(timezone.utc).isoformat()}
    dump(WAVE / 'CHECKOUT_INITIAL_FAILURE.json', failure)
    lock = admin / 'index.lock'
    if lock.exists():
        lock.rename(recovery / 'stale_index.lock.removed_from_active_admin')
    # The index was not committed by the interrupted fresh checkout. Populate
    # metadata from the already pinned commit without changing working files.
    git('read-tree', SOURCE)
    changes = git('diff', '--name-status', '--no-renames').decode().splitlines()
    unexpected = [s for s in changes if not s.startswith('D\t')]
    assert not unexpected, ('Existing source bytes differ; preserved for inspection', unexpected[:10])
    assert not git('ls-files', '--others', '--exclude-standard').strip()
    missing = git('ls-files', '--deleted', '-z')
    if missing:
        git('checkout-index', '--stdin', '-z', data=missing)
    assert not git('status', '--porcelain=v1', '--untracked-files=all').strip()
    assert git('write-tree').decode().strip() == git('rev-parse', SOURCE + '^{tree}').decode().strip()
    git('worktree', 'unlock', str(WORKTREE), cwd=REPO)
    module_path = WORKTREE / 'research/vigilode_rdi/Z1/prepare_local_bench.py'
    assert hashlib.sha256(module_path.read_bytes()).hexdigest() == '07aafd0adfb84db30171b689f2e3912e35891db33395942152041bd9db945aba'
    spec = importlib.util.spec_from_file_location('published_preparer', module_path)
    helper = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(helper)
    identity = helper.authenticate_source(REPO, SOURCE)
    environment = helper.preflight(0)
    runtime = WORKTREE / helper.RUNTIME_REL
    runtime.mkdir(parents=True, exist_ok=False)
    result_dir = runtime / 'results'
    result_dir.mkdir()
    context = {'source_commit': SOURCE, 'source_tree': identity['source_tree'],
               'source_repo': str(REPO), 'worktree': str(WORKTREE), 'branch': BRANCH,
               'runtime_dir': str(runtime), 'results_dir': str(result_dir),
               'cargo_target_dir': str(WORKTREE / 'target/rdi-local-benchmark'),
               'timing_cpu': 0, 'frozen_source_commit': identity['frozen_source_commit'],
               'candidate_id': identity['frozen_candidate_id'],
               'coordinator_identity': '14cf8483dc3e0bdf907f5061ff496020455618e2',
               'execution': 'No agent has been launched. Owned checkout recovered after preparation timeout.',
               'permissions': 'Normal workspace-write; no approval bypass or config/rules changes.'}
    combined = identity.pop('prompt') + '\n\n## Invocation-bound runtime context\n\n```json\n' + helper.json_text(context) + '```\n'
    for name, value in [('AGENT_INPUT.md', combined), ('RUNTIME_CONTEXT.json', helper.json_text(context)),
                        ('SOURCE_IDENTITY.json', helper.json_text(identity)), ('PREFLIGHT.json', helper.json_text(environment))]:
        helper.write_new(runtime / name, value)
    preparation = {'schema': helper.SCHEMA, 'prepared_at_utc': helper.now(),
                   'worktree': str(WORKTREE), 'branch': BRANCH, 'source_commit': SOURCE, 'cpu': 0,
                   'prompt_sha256': identity['prompt_sha256'],
                   'agent_input_sha256': helper.digest(combined.encode()),
                   'status': 'PREPARED_NOT_LAUNCHED', 'launched': False, 'pid': None, 'exit_code': None,
                   'codex_command': helper.command(environment['codex_path'], WORKTREE, runtime),
                   'preflight': environment,
                   'launch_instruction': 'Use the unchanged published helper with matching arguments and --launch.',
                   'preparation_recovery': str(WAVE / 'CHECKOUT_RECOVERY.json')}
    helper.write_new(runtime / helper.RECEIPT_NAME, helper.json_text(preparation))
    # Exercise the actual original launch guard without launching the process.
    checked = helper.verify_prepared(WORKTREE, BRANCH, identity, 0)
    assert checked['status'] == 'PREPARED_NOT_LAUNCHED' and not checked['launched']
    recovery_receipt = {'status': 'PASS_RECOVERED_OWNED_CHECKOUT_AND_PREPARED',
                        'source_commit': SOURCE, 'source_tree': identity['source_tree'],
                        'missing_source_files_created': len([p for p in missing.split(b'\0') if p]),
                        'existing_source_files_overwritten': 0, 'reset_used': False, 'force_used': False,
                        'source_preparer_unchanged': True, 'original_launch_guard': 'PASS',
                        'numerical_run_caps_changed': False, 'local_agent_launched': False,
                        'initial_failure': str(WAVE / 'CHECKOUT_INITIAL_FAILURE.json'),
                        'administrative_backup_files': {str(p.relative_to(recovery)): hashlib.sha256(p.read_bytes()).hexdigest() for p in recovery.rglob('*') if p.is_file()},
                        'completed_utc': datetime.now(timezone.utc).isoformat()}
    dump(WAVE / 'CHECKOUT_RECOVERY.json', recovery_receipt)
    print(json.dumps({'recovery': recovery_receipt, 'preparation_status': preparation['status'],
                      'worktree': str(WORKTREE)}, indent=2))


if __name__ == '__main__':
    main()
