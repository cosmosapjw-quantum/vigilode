"""Negative controls for the H1 independent comparator, using recorded native rows."""
import copy
import json
import unittest

from independent_oracle import HERE, compare


class OracleInputContracts(unittest.TestCase):
    def setUp(self):
        self.row = json.loads((HERE / "NATIVE.json").read_text())["rows"][0]

    def reject(self, edit, message):
        row = copy.deepcopy(self.row)
        edit(row)
        with self.assertRaisesRegex(ValueError, message):
            compare({"rows": [row]})

    def test_wrong_nonlinear_model(self):
        self.reject(lambda r: r.update(nonlinear=not r["nonlinear"]), "nonlinear flag")

    def test_nonfinite_stage(self):
        self.reject(lambda r: r["stages"][0].__setitem__(0, float("nan")), "shape or values")

    def test_wrong_stage_value(self):
        self.reject(lambda r: r["stages"][0].__setitem__(1, 0.125), "/stages: abs=")

    def test_missing_fixture(self):
        with self.assertRaisesRegex(ValueError, "missing rows"):
            compare({"rows": []})


if __name__ == "__main__":
    unittest.main()
