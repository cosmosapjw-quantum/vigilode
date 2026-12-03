"""Black-box checks on the evaluator's public research CLI, using independent stage oracles."""
import argparse
import json
from pathlib import Path
import subprocess

import mpmath as mp
import numpy as np

from independent_oracle import METHODS, TOL, ark, difference, dopri, inputs, rodas

REF = {"DOPRI5": dopri, "RODAS5P": rodas, "ARK43": ark}


def one(binary, method, f, g, y, h):
    args = dict(method=method, f=f.tolist(), g=g.tolist(), y0=y, h=h)
    run = subprocess.run([binary, "--evaluate"], input=json.dumps(args), text=True,
                         capture_output=True, check=True, timeout=120)
    return json.loads(run.stdout)


def check(binary):
    f_ref, g_ref, _, _ = inputs("noncommuting")
    f, g = (np.asarray(x.tolist(), dtype=float) for x in (f_ref, g_ref))
    zero = np.zeros((2, 2))
    y = [2.0, -1.0]  # Off the eigenline of F+G through the original H0 initial state.
    h = 1/8
    assert np.linalg.det(np.column_stack([y, (f+g) @ y])) != 0
    results = []
    for method in METHODS:
        mains = {}
        for name, e, i in (("original", f, g), ("all_explicit", f+g, zero),
                           ("all_implicit", zero, f+g), ("zero_field", zero, zero)):
            row = one(binary, method, e, i, y, h)
            oracle = REF[method](mp.matrix(e.tolist()), mp.matrix(i.tolist()), mp.matrix(y), mp.mpf(h), False)
            by_channel = {}
            for channel, expected in oracle.items():
                abs_err, norm_err = difference(row[channel], expected)
                assert norm_err <= TOL, (method, name, channel, abs_err, norm_err)
                by_channel[channel] = abs_err
            if name == "zero_field":
                for channel in ("main", "embedded", "dense_half"):
                    assert row[channel] == y
                assert np.count_nonzero(row["stages"]) == 0
            mains[name] = np.array(row["main"])
            results.append(dict(method=method, case=name, main=row["main"], max_abs=max(by_channel.values())))
        gaps = [float(max(abs(mains[k]-mains["original"]))) for k in ("all_explicit", "all_implicit")]
        if method in ("DOPRI5", "RODAS5P"):
            assert max(gaps) < 5e-13
        else:
            assert min(gaps) > 1e-12
        results[-1]["same_sum_split_main_gaps"] = dict(zip(("all_explicit","all_implicit"),gaps))
    return {"status":"PASS_SCOPED", "fixture":"linear, same total F+G in three distinct splittings",
            "y0":y,"h":h,"rows":results}


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("binary",type=Path)
    args = parser.parse_args()
    print(json.dumps(check(args.binary.resolve()), indent=2, allow_nan=False))
