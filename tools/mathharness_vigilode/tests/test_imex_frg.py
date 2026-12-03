import copy
import json
import os
import subprocess
import sys
import unittest
from fractions import Fraction
from pathlib import Path

from mathharness_vigilode import __version__
from mathharness_vigilode.exact import screen_imex_ark
from mathharness_vigilode.search import mutate

PKG_ROOT = Path(__file__).resolve().parent.parent
FIXTURE_PATH = PKG_ROOT / "fixtures" / "ark4_3_6l2sa_imex.json"
GRAMMARS_PATH = PKG_ROOT / "MUTATION_GRAMMARS.json"

IMPLICIT_TREES = (
    "p1",
    "p2",
    "p3_bush",
    "p3_AI",
    "p4_c3",
    "p4_cAIc",
    "p4_AIc2",
    "p4_AIAIc",
)
ALL_14_TREES = (
    "p1",
    "p2",
    "p3_bush",
    "p3_AI",
    "p3_AE",
    "p4_c3",
    "p4_cAIc",
    "p4_cAEc",
    "p4_AIc2",
    "p4_AEc2",
    "p4_AIAIc",
    "p4_AIAEc",
    "p4_AEAIc",
    "p4_AEAEc",
)


def _run_cli(*args):
    env = dict(os.environ)
    env["PYTHONPATH"] = str(PKG_ROOT)
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    return subprocess.run(
        [sys.executable, "-m", "mathharness_vigilode", *args],
        capture_output=True,
        text=True,
        env=env,
        check=True,
    )


class ImexFrgV1Tests(unittest.TestCase):
    def test_project_version(self):
        self.assertEqual(__version__, "0.3.0+rdi")
        proc = _run_cli("--version")
        self.assertEqual(proc.stdout.strip(), "0.3.0+rdi")

    def test_ark4_3_6l2sa_cli_and_exact_screen(self):
        proc = _run_cli("screen", str(FIXTURE_PATH), "--mode", "imex-ark")
        rep = json.loads(proc.stdout)

        self.assertEqual(rep["kind"], "partitioned_imex_ark_order4_screen")
        self.assertEqual(rep["mode"], "imex-ark")
        self.assertTrue(rep["passes_order4_l_stable"])
        self.assertEqual(rep["critical_depth"], 5)
        self.assertEqual(rep["implicit_stage_count"], 5)
        self.assertEqual(rep["implicit_solve_depth"], 5)

        self.assertEqual(rep["max_row_sum_imp_err"], 0.0)
        self.assertLess(rep["max_row_sum_exp_err"], 1e-24)

        self.assertEqual(set(rep["order4_trees"].keys()), set(ALL_14_TREES))
        for name in ALL_14_TREES:
            self.assertLess(rep["order4_trees"][name]["abs"], 1e-24, name)
        for name in IMPLICIT_TREES:
            self.assertEqual(rep["order4_trees"][name]["exact"], "0", name)
            self.assertEqual(rep["order4_trees"][name]["abs"], 0.0, name)
        self.assertTrue(rep["implicit_trees_exact_zero"])

        self.assertLess(rep["max_embedded_order3_err"], 1e-24)
        for name in ("hat_p1", "hat_p2", "hat_p3_bush", "hat_p3_AI"):
            self.assertEqual(rep["embedded_order3_trees"][name]["exact"], "0", name)

        self.assertEqual(rep["tau_i2"], ["0"] * 6)
        self.assertEqual(rep["max_tau_i2_err"], 0.0)
        self.assertEqual(rep["stiff_tau2_contamination_exact"], "0")
        self.assertEqual(rep["stiff_tau2_contamination"], 0.0)

        self.assertEqual(rep["r_inf_main"], "0")
        self.assertEqual(rep["r_inf_main_abs"], 0.0)
        self.assertEqual(Fraction(rep["r_inf_embedded"]), Fraction(-3, 20))

        dense = rep["dense_output"]
        self.assertLess(dense["max_dense_order3_err"], 1e-13)
        self.assertLess(dense["max_dense_stiff_blowup_coeff"], 1e-13)
        self.assertLessEqual(dense["r_inf_max_abs"], 1.0)
        coeffs = dense["r_inf_poly_coeffs"]
        self.assertEqual(coeffs["theta0"], "1")
        self.assertAlmostEqual(coeffs["theta1_float"], -1.0, places=12)
        self.assertAlmostEqual(coeffs["theta2_float"], 0.0, places=12)
        self.assertAlmostEqual(coeffs["theta3_float"], 0.0, places=12)

    def test_negative_control_perturbed_a_exp_fails_cleanly(self):
        tab = json.loads(FIXTURE_PATH.read_text())
        bad = copy.deepcopy(tab)
        bad["a_exp"][3][2] = str(Fraction(bad["a_exp"][3][2]) + Fraction(1, 10000))
        rep = screen_imex_ark(bad)
        self.assertFalse(rep["passes_order4_l_stable"])
        self.assertGreater(rep["max_order4_tree_err"], 1e-6)
        self.assertGreater(rep["max_row_sum_exp_err"], 1e-6)

        upper = copy.deepcopy(tab)
        upper["a_exp"][0][1] = "1/10"
        with self.assertRaises(ValueError):
            screen_imex_ark(upper)

        nonfinite = copy.deepcopy(tab)
        nonfinite["dense_d1"][0] = float("nan")
        with self.assertRaises(ValueError):
            screen_imex_ark(nonfinite)

    def test_mutation_grammars_imex_frg_v1_preserves_legacy_keys(self):
        grammars = json.loads(GRAMMARS_PATH.read_text())
        for key in ("G1", "G2", "G3", "A1", "A2"):
            self.assertIn(key, grammars)
        for key in ("ROS-IMEX", "FrgCurrentW", "FrgImexPencilTx"):
            self.assertIn(key, grammars)
            entry = grammars[key]
            self.assertEqual(entry.get("program"), "VIGILODE-IMEX-FRG-v1")
            out = mutate(entry["seed"], entry["axes"], limit=4)
            self.assertGreaterEqual(len(out), 1)
            self.assertTrue(all(x["recipe"]["parameters"] != entry["seed"]["parameters"] for x in out))


if __name__ == "__main__":
    unittest.main()
