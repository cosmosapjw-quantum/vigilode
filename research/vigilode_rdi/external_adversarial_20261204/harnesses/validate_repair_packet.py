#!/usr/bin/env python3
"""Finite validation of the preserved packet and its numerical rejection gates."""
from __future__ import annotations
import argparse
import copy
import io
import json
import pathlib
import unittest
from measurement_records import verify_archive
from test_measurement_contract import ContractTests
from run_rust_native_warm import validate_sample


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--archive', type=pathlib.Path, required=True)
    ap.add_argument('--references', type=pathlib.Path, required=True)
    ap.add_argument('--output', type=pathlib.Path, required=True)
    args = ap.parse_args()
    if args.output.exists():
        ap.error('validation output must be new')
    stream = io.StringIO()
    result = unittest.TextTestRunner(stream=stream, verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(ContractTests))
    archive = verify_archive(args.archive, args.references)
    reference = {'times': [0.0, 0.5, 1.0], 'states': [[1.0], [1.1], [1.2]], 'n': 1}
    raw = {'status': 'success', 'times': reference['times'], 'states': reference['states'], 'final_t': 1.0, 'wall_seconds': 0.01}
    primary = validate_sample(raw, reference, 8)
    checks = [{'name': 'rust_valid_sample', 'pass': primary['valid'] is True}]
    mutations = [
        ('solver_failure', {'status': 'failed'}),
        ('wrong_clock', {'times': [0.0, 0.5, 0.9]}),
        ('wrong_final_time', {'final_t': 0.9}),
        ('wrong_initial', {'states': [[1.01], [1.1], [1.2]]}),
        ('nonfinite', {'states': [[1.0], [float('nan')], [1.2]]}),
        ('wrong_shape', {'states': [[1.0], [1.1]]}),
        ('over_cap', {'wall_seconds': 8.1}),
        ('invalid_timer', {'wall_seconds': 0.0}),
    ]
    for name, change in mutations:
        sample = dict(copy.deepcopy(raw), **change)
        checks.append({'name': 'rust_' + name + '_rejected', 'pass': validate_sample(sample, reference, 8)['valid'] is False})
    changed = copy.deepcopy(raw); changed['states'][1][0] += 1e-10
    check = validate_sample(changed, reference, 8, primary['trajectory_sha256'])
    checks.append({'name': 'rust_finite_hash_variant_not_a_solver_failure', 'pass': check['valid'] is True and check['trajectory_matches_primary'] is False})
    passed = result.wasSuccessful() and all(c['pass'] for c in checks) and archive['status'] == 'verified'
    doc = {'schema': 'RDI-repair-final-verification-v1', 'status': 'PASS' if passed else 'FAIL',
           'meaning': 'finite measurement/preservation correctness; not universal solver accuracy or performance',
           'contract_test_methods': result.testsRun, 'contract_test_log': stream.getvalue(),
           'rust_sample_checks': checks, 'archive_roundtrip': archive}
    args.output.write_text(json.dumps(doc, indent=2) + '\n')
    print(json.dumps({k: doc[k] for k in ('status', 'contract_test_methods', 'archive_roundtrip')}))
    return 0 if passed else 1


if __name__ == '__main__':
    raise SystemExit(main())
