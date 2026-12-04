#!/usr/bin/env python3
"""Adversarial controls against plausible false-PASS records, no native reruns."""
from pathlib import Path
import copy
import json
import unittest
import profile_campaign as campaign

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
REFERENCE = json.loads((ROOT / 'research/vigilode_rdi/V2/REFERENCES.json').read_text())['cases']['H01']
RECORD = json.loads((HERE / 'profiling/smoke_001/h01_plain.json').read_text())
CONFIG = dict(case='H01', arm='ark43-sampled', rtol=1e-8, q=12, mode='plain', lifecycle='fresh')


class IndependentValidator(unittest.TestCase):
    def evaluate(self, doc, cfg=CONFIG):
        return campaign.validate_native(doc, cfg, REFERENCE)

    def test_real_record_is_well_formed_and_nominal_tol_is_not_accuracy(self):
        r = self.evaluate(RECORD)
        self.assertTrue(r['valid'])
        self.assertGreater(r['max_error'], CONFIG['rtol'])
        self.assertFalse(campaign.strict_gate([r['max_error']]*2, r['reference_proxy'], CONFIG['rtol'])['eligible'])

    def test_reported_valid_does_not_hide_wrong_clock(self):
        x = copy.deepcopy(RECORD)
        x['actual_output_times'][4] += 1e-6
        self.assertIn('frozen_physical_clock', self.evaluate(x)['failures'])

    def test_nonfinite_state_is_rejected_even_with_success_and_valid(self):
        x = copy.deepcopy(RECORD)
        x['states'][5][0] = float('nan')
        self.assertIn('finite_state_clock', self.evaluate(x)['failures'])

    def test_finite_inaccurate_output_cannot_enter_timing_gate(self):
        x = copy.deepcopy(RECORD)
        x['states'][5][0] += 1.0
        r = self.evaluate(x)
        self.assertTrue(r['valid'])
        self.assertFalse(campaign.strict_gate([r['max_error']]*2, r['reference_proxy'], 1e-4)['eligible'])

    def test_zero_exit_success_is_not_inferred_from_incomplete_status(self):
        x = copy.deepcopy(RECORD)
        x['status'] = 'incomplete'
        self.assertFalse(self.evaluate(x)['valid'])

    def test_instrumented_record_cannot_be_plain_timing(self):
        x = copy.deepcopy(RECORD)
        x['allocation_profile'] = {'alloc_calls': 0}
        x['callback_profile'] = {'exclusive_accounting_valid': True}
        failures = self.evaluate(x)['failures']
        self.assertIn('plain_no_allocator', failures)
        self.assertIn('plain_no_callback_hooks', failures)

    def test_phase_accounting_and_unsupported_control_are_not_metadata_only(self):
        x = copy.deepcopy(RECORD)
        x['solver_call_seconds'] *= 2
        x['api_receipt']['interior_error'] = 'w-filtered-enforce'
        failures = self.evaluate(x)['failures']
        self.assertIn('time_partition', failures)
        self.assertIn('requested_interior_off', failures)

    def test_proxy_dominated_and_unequal_error_pairs_are_excluded(self):
        self.assertFalse(campaign.strict_gate([1e-12]*2, 2e-12, 1e-6)['eligible'])
        self.assertFalse(campaign.strict_gate([1e-7, 2e-7], 1e-12, 1e-6)['eligible'])
        self.assertTrue(campaign.strict_gate([1e-7, 1.1e-7], 1e-12, 1e-6)['eligible'])

    def test_failed_parser_rows_preserve_findings_instead_of_crashing_summary(self):
        p = campaign.protocol_pairs()[0]
        rows = [dict(kind='primary', pair_id=p['id'], block=3, arm=arm,
                     independent_validation={'valid': False, 'failures': ['parse_error'], 'max_error': None})
                for arm in p['arms']]
        result, strata = campaign.summarize_pairs(rows, [p])
        self.assertFalse(result[0]['all_records_valid'])
        self.assertFalse(result[0]['bitwise_state_work_parity'])
        self.assertFalse(result[0]['timing_admitted'])
        self.assertEqual(strata, [])


if __name__ == '__main__':
    unittest.main(verbosity=2)
