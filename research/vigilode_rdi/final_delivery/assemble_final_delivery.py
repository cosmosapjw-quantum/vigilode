#!/usr/bin/env python3
"""Assemble only observed post-publication evidence for the closed RDI DAG."""
from pathlib import Path
from datetime import datetime, timezone
import argparse
import hashlib
import json
import shutil
import subprocess

BASE = Path('/home/cosmosapjw')
COORD = BASE / 'worktrees/vigilode-rdi-20261203'
PRESERVED = BASE / 'vigilode-preserved'
WAVE = PRESERVED / '20261203-rdi-finalwave'
BENCH = BASE / 'worktrees/vigilode-rdi-local-bench-20261203'


def git(*args):
    return subprocess.check_output(['git', '-C', str(COORD), *args])


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def dump(path, data):
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2, allow_nan=False) + '\n')


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--z1', required=True)
    p.add_argument('--coordinator-record', required=True)
    a = p.parse_args()
    assert git('rev-parse', 'HEAD').decode().strip() == a.coordinator_record
    assert not git('status', '--porcelain').strip()
    coordref = 'refs/heads/research/vigilode-rdi-20261203'
    assert git('ls-remote', 'origin', coordref).decode().split() == [a.coordinator_record, coordref]
    state = json.loads(git('show', 'HEAD:research/vigilode_rdi/EXECUTION_STATE.json'))
    assert state['status'] == 'CLOSED' and state['ready'] == []
    assert len(state['nodes']) == 12
    assert all(n['state'] == 'TERMINAL' for n in state['nodes'].values())
    assert state['nodes']['Z1']['evidence_commit'] == a.z1
    runtime = BENCH / 'research/vigilode_rdi/local_benchmark/runtime'
    preparation = json.loads((runtime / 'PREPARATION.json').read_text())
    assert preparation['status'] == 'PREPARED_NOT_LAUNCHED'
    assert preparation['launched'] is False and preparation['source_commit'] == a.z1
    smoke = json.loads((runtime / 'results/preparation_smoke/RESULT.json').read_text())
    assert smoke['status'] == 'PASS_FOCUSED_HANDOFF_SMOKE'
    assert smoke['passed'] == smoke['total'] == 4 and smoke['source_commit'] == a.z1
    cleanup = json.loads((WAVE / 'WORKTREE_CLEANUP.json').read_text())
    assert {x['node'] for x in cleanup['rows']} == {'V1', 'V2', 'Z1'}
    assert all(x['disposition'] == 'REMOVED_NORMAL_VERIFIED_SUPERSEDED' for x in cleanup['rows'])
    node_receipts = {}
    for node in ['V1', 'V2', 'Z1']:
        folder = PRESERVED / ('20261203-rdi-' + node.lower())
        delivery = json.loads((folder / 'DELIVERY_RECEIPT.json').read_text())
        restored = json.loads((folder / 'RESTORE_RECEIPT.json').read_text())
        replay = json.loads((folder / 'REPLAY_RECEIPT.json').read_text())
        remote = json.loads((folder / 'REMOTE_READBACK.json').read_text())
        exact = state['nodes'][node]['evidence_commit']
        assert delivery['status'] == 'PRESERVED_AND_RESTORED' and delivery['evidence_commit'] == exact
        assert restored['status'] == 'PASS_RESTORED_SOURCE_AND_BINARIES'
        assert restored['evidence_commit'] == exact
        assert replay['status'] == 'PASS_RESTORED_BINARY_REPLAY'
        assert remote['status'] == 'PASS_EXACT_REMOTE_BYTES' and remote['commit'] == exact
        sums = json.loads((folder / 'CHECKSUMS.json').read_text())
        for name, entry in sums.items():
            assert name != 'CHECKSUMS.json'
            assert sha(folder / name) == entry['sha256'], (node, name)
        node_receipts[node] = {
            'evidence_commit': exact, 'tree': remote['tree'],
            'backup_directory': str(folder), 'bundle': delivery['bundle'],
            'bundle_sha256': delivery['bundle_sha256'],
            'bundle_bytes': delivery['bundle_bytes'],
            'remote_status': remote['status'], 'restore_status': restored['status'],
            'restored_node_files': restored['node_files_verified'],
            'replay_status': replay['status'],
            'cleanup': 'REMOVED_NORMAL_VERIFIED_SUPERSEDED',
        }
    stages = {}
    for node, item in state['nodes'].items():
        path = 'research/vigilode_rdi/' + node + '/RESULT.json'
        result = json.loads(git('show', item['evidence_commit'] + ':' + path))
        for key, value in result['stages'].items():
            stages[node + '.' + key] = value['status']
    assert len(stages) == 240
    source_counts = {s: list(stages.values()).count(s) for s in sorted(set(stages.values()))}
    source_not_done = {key: value for key, value in stages.items() if value != 'DONE'}
    assert stages['Z1.C10'] == 'PARTIAL'
    stages['Z1.C10'] = 'DONE'
    resolved_counts = {s: list(stages.values()).count(s) for s in sorted(set(stages.values()))}
    out = COORD / 'research/vigilode_rdi/final_delivery'
    out.mkdir(exist_ok=False)
    for node in node_receipts:
        source = PRESERVED / ('20261203-rdi-' + node.lower())
        target = out / node
        target.mkdir()
        for name in ['DELIVERY_RECEIPT.json', 'REMOTE_READBACK.json', 'RESTORE_RECEIPT.json',
                     'REPLAY_RECEIPT.json', 'CLEANUP_RECEIPT.json', 'CHECKSUMS.json', 'RESTORE.md']:
            shutil.copyfile(source / name, target / name)
    for name in ['WORKTREE_CLEANUP.json', 'RESTORE_SEED.json', 'Z1_INTEGRATION.json']:
        shutil.copyfile(WAVE / name, out / name)
    shutil.copytree(runtime, out / 'local_preparation')
    shutil.copyfile(Path(__file__), out / 'assemble_final_delivery.py')
    shutil.copyfile(WAVE / 'publish_final_delivery.py', out / 'publish_final_delivery.py')
    preparation_recovery = None
    if (WAVE / 'CHECKOUT_RECOVERY.json').exists():
        preparation_recovery = json.loads((WAVE / 'CHECKOUT_RECOVERY.json').read_text())
        assert preparation_recovery['status'] == 'PASS_RECOVERED_OWNED_CHECKOUT_AND_PREPARED'
        target = out / 'checkout_recovery'
        target.mkdir()
        for name in ['CHECKOUT_INITIAL_FAILURE.json', 'CHECKOUT_RECOVERY.json',
                     'FAILED_CHECKOUT_STATUS.txt', 'recover_owned_checkout.py', 'CHECKOUT_RECOVERY.log']:
            shutil.copyfile(WAVE / name, target / name)
        shutil.copytree(WAVE / 'FAILED_CHECKOUT_ADMINISTRATIVE_BACKUP', target / 'administrative_backup')
    decision = json.loads(git('show', a.z1 + ':research/vigilode_rdi/Z1/FINAL_DECISION.json'))
    receipt = {
        'schema': 'VIGILODE-RDI-final-operational-closure-v1',
        'created_utc': datetime.now(timezone.utc).isoformat(),
        'status': 'COMPLETE_PUBLISHED_RESTORED_PREPARED_AND_CLEANED',
        'dag': state['dag'], 'dag_status': 'CLOSED', 'terminal_nodes': 12,
        'ready': [], 'next': None, 'source_Z1_commit': a.z1,
        'coordinator_record_commit': a.coordinator_record,
        'scientific_decision': decision['decision'],
        'scientific_outcome': decision['scientific_outcome'],
        'new_mixed_solver_adopted': False, 'production_default_changed': False,
        'source_stage_status_counts': source_counts,
        'resolved_stage_status_counts': resolved_counts,
        'preserved_source_partial_contracts': {key: value for key, value in source_not_done.items() if key != 'Z1.C10'},
        'inherited_literature_limit': 'H0.R2 remains PARTIAL: historical source lock and excerpts were read; full primary theorem review was deferred. This closure does not upgrade that historical status or claim comprehensive ARK order-reduction literature verification.',
        'stage_resolution': {'Z1.C10': {
            'source_status': 'PARTIAL', 'status': 'DONE',
            'source_commit': a.z1,
            'reason': 'Exact source was pushed/read back, restored and replayed; actual local preparation and four-probe smoke passed; three verified superseded worktrees removed normally.',
            'evidence': ['Z1/REMOTE_READBACK.json', 'Z1/RESTORE_RECEIPT.json',
                         'Z1/REPLAY_RECEIPT.json', 'WORKTREE_CLEANUP.json',
                         'local_preparation/PREPARATION.json',
                         'local_preparation/results/preparation_smoke/RESULT.json']}},
        'nodes': node_receipts,
        'local_agent': {'status': 'PREPARED_NOT_LAUNCHED', 'launched': False,
                        'worktree': str(BENCH), 'branch': preparation['branch'],
                        'source_commit': a.z1, 'smoke_passed': 4, 'smoke_total': 4,
                        'agent_input_sha256': preparation['agent_input_sha256'],
                        'launch_instruction': preparation['launch_instruction']},
        'local_preparation_recovery': preparation_recovery,
        'backup_scope': 'Incremental Git bundles plus original base and named predecessor chain; actual restoration and representative binary replay. Not a standalone complete-history repository archive.',
        'publication_receipt_scope': 'This receipt closes already-observed Z1 operations. Its own normal coordinator push/readback and extra bundle are recorded externally in the finalwave directory to avoid self-reference.',
        'unrelated_worktrees': 'preserved', 'force_used': False,
        'branches_deleted': [], 'new_research_nodes': 0, 'release_created': False,
    }
    dump(out / 'DELIVERY_FINAL.json', receipt)
    (out / 'README.md').write_text(
        '# Final operational closure\n\n'
        'The final scientific authority is Z1 commit `' + a.z1 + '`. Its source RESULT marks C10 PARTIAL because publication, recovery, and cleanup follow source creation. `DELIVERY_FINAL.json` binds that exact source and resolves Z1.C10 to DONE using actual receipts. This does not rewrite the source or change its scientific outcome. The finite DAG is CLOSED with 12/12 terminal nodes and next=null.\n\n'
        'The local benchmark worktree is actually prepared and four bounded probes passed. No coding agent has been launched. `local_preparation/AGENT_INPUT.md` is the exact runnable task prompt; the matching original runtime remains in the prepared worktree. The independent local benchmark is outside the closed DAG.\n\n'
        'Backup bundles are incremental and require the recorded original base/predecessor chain. Restored source identities and representative binaries were actually checked. The per-node CHECKSUMS receipts describe the preserved directories; those directories contain the bundles and executable files.\n\n'
        'The coordinator push containing this receipt has its own external readback/restore receipt under `/home/cosmosapjw/vigilode-preserved/20261203-rdi-finalwave/`; it cannot contain its own future commit identity.\n'
    )
    files = {str(f.relative_to(out)): {'bytes': f.stat().st_size, 'sha256': sha(f)}
             for f in sorted(out.rglob('*')) if f.is_file()}
    dump(out / 'ARTIFACT_MANIFEST.json', {'schema': 'RDI-final-delivery-payload-sha256-v1',
                                         'excludes_self': True, 'files': files})
    print(json.dumps({'status': receipt['status'], 'source_stage_counts': source_counts,
                      'resolved_stage_counts': resolved_counts,
                      'payload_files': len(files), 'directory': str(out)}, indent=2))


if __name__ == '__main__':
    main()
