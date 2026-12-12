#!/usr/bin/env python3
"""High-precision decomposition of the differential row of the scaled DAE."""
from decimal import Decimal as D, localcontext
import json
from pathlib import Path
import sys

with localcontext() as ctx:
    ctx.prec = 80
    fixture = json.loads(Path(sys.argv[1]).read_text())
    a = [[D(v) for v in row] for row in fixture["A"]]
    c = [[D(v) for v in row] for row in fixture["C"]]
    h = D(2) ** -18
    delta = h * D(fixture["gamma"])
    x0 = D("0.5")
    previous = []
    bound = D(sys.float_info.max) / D(2) ** 1023
    first = None
    rows = []
    for stage, (astage, cstage) in enumerate(zip(a, c), start=1):
        x = x0 + sum(v * k for v, k in zip(astage, previous))
        terms = [v * k / h for v, k in zip(cstage, previous)]
        b = -x
        for index, term in enumerate(terms, start=1):
            b += term
            if first is None and (abs(term) > bound or abs(b) > bound):
                first = {"stage": stage, "term_index": index,
                         "mass_term_divided_by_a": str(term), "partial_rhs_divided_by_a": str(b)}
        rows.append({"stage": stage, "normalized_rhs": str(b),
                     "max_mass_term": str(max(map(abs, terms), default=D(0)))})
        previous.append(delta * b / (1 + delta))
    assert first is not None and first["stage"] == 4
    print(json.dumps({"binary64_bound_divided_by_a": str(bound), "first_overflow": first,
                      "stages": rows}, indent=2))
