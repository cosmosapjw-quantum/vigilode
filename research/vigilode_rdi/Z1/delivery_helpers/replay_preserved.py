#!/usr/bin/env python3
"""Replay representative backed-up executables using actually restored inputs.

Operational recovery check only. All stdout/stderr and independently measured
errors are preserved; these observations never enter V2 performance statistics.
"""
import argparse
from datetime import datetime, timezone
import gzip
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time
import numpy as np


BASE = Path('/home/cosmosapjw/vigilode-preserved')
RESTORE = BASE / '20261203-rdi-finalwave/restore.git'


def sha(data):
    return hashlib.sha256(data).hexdigest()


def restored(commit, path):
    return subprocess.check_output(['git', '-C', str(RESTORE), 'show', commit + ':' + path])


def dump(path, value):
    path.write_text(json.dumps(value, indent=2, allow_nan=False) + '\n')


def observe(native, reference):
    assert native['status'].lower() in ['success', 'complete', 'completed', 'ok']
    assert native['final_t'] == reference['T']
    assert native['times'] == reference['times']
    ys = np.asarray(native['states'], dtype=float)
    rr = np.asarray(reference['states'], dtype=float)
    assert ys.shape == rr.shape and np.all(np.isfinite(ys))
    assert np.array_equal(ys[0], np.asarray(reference.get('initial', rr[0])))
    e = np.linalg.norm(ys - rr, axis=1) / np.maximum(np.linalg.norm(rr, axis=1), 1e-30)
    return {'status': 'VERIFIED_COMPLETE_OBSERVATION', 'E': float(np.max(e)), 'E_interior': float(np.max(e[1:-1])), 'E_endpoint': float(e[-1]), 'reference_proxy': reference['reference_proxy'], 'output_count': len(ys), 'states_shape': list(ys.shape)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--node', choices=['V1', 'V2', 'Z1'], required=True)
    parser.add_argument('--v1-commit', required=True)
    parser.add_argument('--v2-commit')
    parser.add_argument('--core', type=int, default=0)
    args = parser.parse_args()
    directory = BASE / ('20261203-rdi-' + args.node.lower())
    if (directory / 'REPLAY_RECEIPT.json').exists():
        raise RuntimeError('Existing replay receipt preserved; choose an explicit repair instead of overwrite')
    delivery = json.loads((directory / 'DELIVERY_RECEIPT.json').read_text())
    references_bytes = restored(args.v1_commit, 'research/vigilode_rdi/V1/REFERENCES.json')
    references = json.loads(references_bytes)['cases']
    binaries = {x['name']: x for x in delivery['binaries']}
    for name, record in binaries.items():
        assert sha((directory / name).read_bytes()) == record['sha256']
    calls = [('corrected_dense_h01', 'rdi_validation', ['solve', 'H01', 'k1', '1e-8'], 'H01', None)]
    if 'rdi_validation.observation_clipped.bin' in binaries:
        original = json.loads(restored(args.v1_commit, 'research/vigilode_rdi/V1/fixed/H01_32.json'))
        calls.append(('retained_fixed_h01', 'rdi_validation.observation_clipped.bin', ['solve', 'H01', 'k1', '1e-9', '32'], 'H01', original))
    if 'sundials_single' in binaries:
        if not args.v2_commit:
            raise RuntimeError('Exact V2 commit required for the external restored fixture')
        fixture = restored(args.v2_commit, 'research/vigilode_rdi/V2/fixtures/IMEX-1.json')
        (directory / 'REPLAY_IMEX1_INPUT.json').write_bytes(fixture)
        original = json.loads(gzip.decompress(restored(args.v2_commit, 'research/vigilode_rdi/V2/raw/external-IMEX-1_sundials_ark548_klu_00.json.gz')))
        calls.append(('restored_external_klu_imex1', 'sundials_single', [str(directory / 'REPLAY_IMEX1_INPUT.json'), 'IMEX-1', 'sundials_ark548_klu', '0.01'], 'IMEX-1', original))
    env = dict(os.environ, OPENBLAS_NUM_THREADS='1', OMP_NUM_THREADS='1', RAYON_NUM_THREADS='1', PYTHONDONTWRITEBYTECODE='1')
    rows = []
    for label, binary, argv, case, original in calls:
        command = ['taskset', '-c', str(args.core), 'prlimit', '--as=8589934592:8589934592', 'timeout', '--signal=TERM', '--kill-after=5s', '120s', str(directory / binary), *argv]
        start = time.monotonic()
        process = subprocess.run(command, cwd=directory, env=env, capture_output=True, timeout=130)
        (directory / (label + '.stdout')).write_bytes(process.stdout)
        (directory / (label + '.stderr')).write_bytes(process.stderr)
        row = {'label': label, 'command': command, 'binary_sha256': binaries[binary]['sha256'], 'exit_code': process.returncode, 'process_wall_seconds': time.monotonic() - start, 'stdout_sha256': sha(process.stdout), 'stderr_sha256': sha(process.stderr)}
        try:
            assert process.returncode == 0
            native = json.loads(process.stdout)
            row['measurement'] = observe(native, references[case])
            if label == 'corrected_dense_h01':
                metadata = native['extra']['observation']
                assert metadata['integration_output_schedule'] == [0., references[case]['T']]
                assert metadata['native_observed_times'] == [0., references[case]['T']]
                assert native['extra']['output_clipped_steps'] == 0
                assert row['measurement']['E'] + row['measurement']['reference_proxy'] <= 1e-6
                row['observer_semantics'] = metadata
            if original is not None:
                # The native fixed-step and KLU paths are deterministic here;
                # FFTW byte identity is deliberately not assumed or tested.
                difference = float(np.max(np.abs(np.asarray(native['states']) - np.asarray(original['states']))))
                scale = max(float(np.max(np.abs(original['states']))), 1e-30)
                row['maximum_relative_to_original_trajectory'] = difference / scale
                assert difference / scale <= 1e-12
            row['passed'] = True
        except (AssertionError, ValueError, KeyError, TypeError) as exc:
            row['passed'] = False
            row['error'] = repr(exc)
        rows.append(row)
        dump(directory / 'REPLAY_CHECKPOINT.json', rows)
    receipt = {'schema': 'RDI-preserved-binary-replay-v1', 'status': 'PASS_RESTORED_BINARY_REPLAY' if all(r['passed'] for r in rows) else 'FAILED_RESTORED_BINARY_REPLAY', 'evidence_commit': delivery['evidence_commit'], 'restored_reference_commit': args.v1_commit, 'restored_reference_sha256': sha(references_bytes), 'restored_external_commit': args.v2_commit, 'executed_at_utc': datetime.now(timezone.utc).isoformat(), 'scope': 'operational restoration, same represented problem and focused numerical/output replay; excluded from performance statistics', 'rows': rows}
    dump(directory / 'REPLAY_RECEIPT.json', receipt)
    print(json.dumps({'status': receipt['status'], 'node': args.node, 'executed': len(rows), 'passed': sum(r['passed'] for r in rows)}, indent=2))
    if not all(r['passed'] for r in rows):
        raise SystemExit(1)


if __name__ == '__main__':
    main()
