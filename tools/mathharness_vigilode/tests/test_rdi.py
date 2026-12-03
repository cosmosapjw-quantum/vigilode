import json
from fractions import Fraction as Q
from pathlib import Path
import unittest

from mathharness_vigilode.exact import _cubic_max_abs_on_unit_interval, screen_imex_ark
from mathharness_vigilode.rdi import audit, changed, E_H0, FIXTURE, L_H0, response, SINGLES

ROOT = Path(__file__).resolve().parents[3]


class RdiStageMutation(unittest.TestCase):
    def test_cubic_enclosure(self):
        # max_{[0,1]} (t-t^3) = 2/(3 sqrt(3)). No rational sample attains it.
        for sign in (-1, 1):
            upper = _cubic_max_abs_on_unit_interval(Q(0), Q(sign), Q(0), Q(-sign))
            self.assertGreaterEqual(upper**2, Q(4, 27))
            self.assertLess(upper**2 - Q(4, 27), Q(1, 2**90))
        self.assertEqual(_cubic_max_abs_on_unit_interval(Q(0), Q(1), Q(-1), Q(0)), Q(1, 4))

    def test_sub_tolerance_stiff_endpoint(self):
        tab = json.loads((ROOT/FIXTURE).read_text())
        base = screen_imex_ark(tab)
        endpoints = base["stiff_endpoint_limits_exact"]
        self.assertEqual(endpoints["main"]["finite_limit"], "0")
        self.assertEqual(endpoints["embedded"]["finite_limit"], "-3/20")
        # The first explicit stage has w_inf[0]=1, u_sub[0]=0. A dyadic
        # perturbation changes the slope exactly while preserving the constant.
        delta = Q(1, 2**65)
        for field in ("b", "b_hat"):
            tab[field][0] = str(Q(tab[field][0]) + delta)
        rep = screen_imex_ark(tab)
        self.assertTrue(rep["passes_order4_l_stable"])
        for key, old in (("main", "r_inf_main"), ("embedded", "r_inf_embedded")):
            entry = rep["stiff_endpoint_limits_exact"][key]
            self.assertFalse(entry["leading_is_zero"])
            self.assertEqual(Q(entry["leading_coefficient"]), delta)
            self.assertIsNone(entry["finite_limit"])
            self.assertEqual(entry["constant_term"], base[old])
            self.assertEqual(rep[old], base[old])

    def test_feedback_and_channels(self):
        result = audit(ROOT)
        rows = {r["name"]: r for r in result["recipes"]}
        self.assertEqual(len(rows), 5)
        self.assertEqual(len({r["recipe_id"] for r in rows.values()}), len(rows))
        self.assertTrue(rows["baseline"]["inherited_screen_pass"])
        for name, row in rows.items():
            if name == "baseline":
                continue
            self.assertFalse(row["equal_scalar_main_detected"])
            self.assertTrue(row["full_probe_detected"])
            self.assertFalse(row["inherited_screen_pass"])
        self.assertEqual(result["second_round_parents"], [r["recipe_id"] for r in rows.values() if r["round"] == 1])
        for name, channels in (("embedded", ["embedded"]), ("dense-interior", ["dense_half"])):
            with self.subTest(name=name):
                detected = [k for k, v in rows[name]["noncommuting_witnesses"].items() if v["detected"]]
                self.assertEqual(detected, channels)

    def test_closed_form_dense_witness(self):
        tab = json.loads((ROOT/FIXTURE).read_text())
        baseline = response(tab, E_H0, L_H0)
        mutant = response(changed(tab, SINGLES["dense-interior"]), E_H0, L_H0)
        # delta-D(theta) = delta theta(1-theta) e_1 and stage 1 equals y.
        # (E+L)y = (-2,-4) at y=(1,2).
        diff = tuple(x-y for x,y in zip(mutant["dense_half"], baseline["dense_half"]))
        self.assertEqual(diff, (Q(-2, 2048), Q(-4, 2048)))


if __name__ == "__main__":
    unittest.main()
