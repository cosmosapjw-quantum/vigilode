"""C9 out-of-sample comparisons via the public research CLI. Three additional fixtures."""
import argparse
import json
import subprocess

import mpmath as mp

import independent_oracle as oracle


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", help="Path to the compiled rdi_h1 example")
    binary = parser.parse_args().binary
    # Off the H0 direction, plus the doubly zero partition.
    fixtures = (
        ("coupled", [[2, -3], [5, -1]], [[0, 7], [-3, -2]], [2, -1], 1/32, False),
        ("off_axis_nonlinear", [[-1, 1/2], [3, -2]], [[0, -2], [1, 0]], [0.5, -1.5], 1/16, True),
        ("zero_field", [[0, 0], [0, 0]], [[0, 0], [0, 0]], [3, -4], 1/2, False),
    )
    rows = []
    for name, f, g, v, h, nonlinear in fixtures:
        for method, evaluate in (("DOPRI5", oracle.dopri), ("ARK43", oracle.ark), ("RODAS5P", oracle.rodas)):
            payload = dict(method=method, f=f, g=g, y0=v, h=h, nonlinear=nonlinear)
            run = subprocess.run([binary, "--evaluate"], input=json.dumps(payload),
                                 capture_output=True, text=True, check=True)
            observed = json.loads(run.stdout)
            ref = evaluate(oracle.table(f), oracle.table(g), mp.matrix(list(map(oracle.mpq, v))),
                           oracle.mpq(h), nonlinear)
            by_channel = {key: oracle.difference(observed[key], value)[1] for key, value in ref.items()}
            worst = max(by_channel.values())
            if worst > 5e-13:
                raise ValueError((name, method, by_channel))
            rows.append({"case": name, "method": method, "scaled_max": worst})
    print(json.dumps(rows, indent=2))


if __name__ == "__main__":
    main()
