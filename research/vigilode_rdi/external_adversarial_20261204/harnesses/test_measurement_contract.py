#!/usr/bin/env python3
"""Adversarial measurement-preservation tests; no production solver mutation."""
from __future__ import annotations
import copy
import gzip
import json
import pathlib
import tempfile
import unittest
from measurement_records import (SCHEMA, archive, independent_errors, physical_hash,
    preserve_trajectory, validate_row, verify_archive, verify_sidecar)


class ContractTests(unittest.TestCase):
    def setUp(self):
        self.reference = {'n': 1, 'times': [0.0, 0.5, 1.0], 'states': [[1.0], [1.1], [1.2]], 'reference_proxy': 1e-14}
        self.refs = {'H01': self.reference}
        self.states = [[1.0], [1.1000001], [1.2000001]]
        errors = independent_errors(self.reference['times'], self.states, self.reference)
        check = dict(status='success', complete=True, valid=True, clock_valid=True,
                     trajectory_matches_primary=True, wall_seconds=0.1,
                     **{k: v for k, v in errors.items() if k != 'initial_state_error'})
        self.row = dict(measurement_schema=SCHEMA, ecosystem='rust_vigilode', case='H01', arm='fixture',
            status='success', reference_proxy=1e-14, timing_scope='solver_setup_integration_requested_output',
            cold_wall_seconds=None, alloc_calls=None, alloc_bytes=None, allocation_scope='not_measured',
            primary_validation=copy.deepcopy(check), repeat_validation=[copy.deepcopy(check)],
            timed_samples=[0.1], warm_wall_seconds=0.1, timed_repeats_validated=True,
            requested_times=self.reference['times'], requested_states=self.states, trajectory_variants=[],
            **{k: v for k, v in errors.items() if k != 'initial_state_error'})

    def test_valid_trajectory_and_error_envelope(self):
        self.assertEqual(validate_row(self.row, self.refs)['status'], 'verified')

    def test_missing_or_nonboolean_completion_flags_are_rejected(self):
        for key in ('valid', 'clock_valid', 'complete'):
            for bad in (None, False, 0, 'true'):
                with self.subTest(key=key, bad=bad):
                    row = copy.deepcopy(self.row)
                    row['repeat_validation'][0][key] = bad
                    with self.assertRaises(ValueError):
                        validate_row(row, self.refs)
            row = copy.deepcopy(self.row)
            row['repeat_validation'][0].pop(key)
            with self.assertRaises(ValueError):
                validate_row(row, self.refs)

    def test_failed_primary_cannot_hide_behind_successful_repeat(self):
        row = copy.deepcopy(self.row)
        row['primary_validation'].update(status='failed', valid=False, complete=False)
        with self.assertRaises(ValueError):
            validate_row(row, self.refs)

    def test_failed_repeat_and_over_cap_times_rejected(self):
        for modification in ({'status': 'timeout'}, {'wall_seconds': 8.1}):
            row = copy.deepcopy(self.row)
            row['repeat_validation'][0].update(modification)
            with self.assertRaises(ValueError):
                validate_row(row, self.refs)

    def test_clock_initial_state_nonfinite_and_shape_rejected(self):
        bad_rows = []
        row = copy.deepcopy(self.row); row['requested_times'][-1] = 0.99; bad_rows.append(row)
        row = copy.deepcopy(self.row); row['requested_states'][0][0] += 1e-5; bad_rows.append(row)
        row = copy.deepcopy(self.row); row['requested_states'][1][0] = float('nan'); bad_rows.append(row)
        row = copy.deepcopy(self.row); row['requested_states'][1].append(0); bad_rows.append(row)
        for row in bad_rows:
            with self.assertRaises(ValueError):
                validate_row(row, self.refs)

    def test_unobserved_allocation_zero_and_fabricated_cold_rejected(self):
        row = copy.deepcopy(self.row); row.update(alloc_calls=0, alloc_bytes=0)
        with self.assertRaises(ValueError):
            validate_row(row, self.refs)
        row = copy.deepcopy(self.row); row.update(cold_wall_seconds=-1, cold_timing_scope='fresh_process_lifecycle', cold_measurement_status='measured')
        with self.assertRaises(ValueError):
            validate_row(row, self.refs)

    def test_changed_valid_repeat_preserved_with_worst_error(self):
        row = copy.deepcopy(self.row)
        changed = [[1.0], [1.10001], [1.200001]]
        errors = independent_errors(row['requested_times'], changed, self.reference)
        row['trajectory_variants'] = [{'trajectory_sha256': 'variant', 'requested_times': row['requested_times'], 'requested_states': changed}]
        row['repeat_validation'][0].update(trajectory_sha256='variant', trajectory_matches_primary=False,
            **{k: v for k, v in errors.items() if k != 'initial_state_error'})
        with self.assertRaises(ValueError):
            validate_row(row, self.refs)  # primary-only error underreports the repeat
        for key in ('dense_error', 'interior_dense_error', 'endpoint_error'):
            row[key] = max(row[key], errors[key])
        audit = validate_row(row, self.refs)
        self.assertEqual(audit['sample_recomputation'][0]['physical_trajectory_sha256'], physical_hash(row['requested_times'], changed))
        row['trajectory_variants'] = []
        with self.assertRaises(ValueError):
            validate_row(row, self.refs)

    def test_same_physical_floats_deduplicate_across_json_number_formats(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            a = preserve_trajectory({'requested_times': [0, 1], 'requested_states': [[1], [2]]}, root)
            b = preserve_trajectory({'requested_times': [0.0, 1.0], 'requested_states': [[1.0], [2.0]]}, root)
            self.assertEqual(a, b)
            self.assertEqual(len(list((root / 'trajectories').glob('*'))), 1)

    def test_sidecar_corruption_and_metadata_mismatch_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            descriptor = preserve_trajectory(self.row, root)
            for changes in ({'shape': [999, 999]}, {'encoding': 'bogus'}, {'path': '../outside'}):
                with self.assertRaises((ValueError, FileNotFoundError)):
                    verify_sidecar(dict(descriptor, **changes), root)
            path = root / descriptor['path']
            path.write_bytes(path.read_bytes()[:-1] + b'!')
            with self.assertRaises(ValueError):
                verify_sidecar(descriptor, root)

    def test_archive_roundtrip_and_reference_identity(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            refs = root / 'REFERENCES.json'; refs.write_text(json.dumps({'cases': self.refs}))
            raw = root / 'input.jsonl'; raw.write_text(json.dumps(self.row) + '\n')
            archive([raw], refs, root / 'archive')
            self.assertEqual(verify_archive(root / 'archive', refs)['timed_samples'], 1)
            with self.assertRaises(ValueError):
                archive([raw], refs, root / 'archive')
            row = dict(self.row, reference_sha256='f' * 64)
            raw.write_text(json.dumps(row) + '\n')
            with self.assertRaises(ValueError):
                archive([raw], refs, root / 'bad-reference')


if __name__ == '__main__':
    unittest.main(verbosity=2)
