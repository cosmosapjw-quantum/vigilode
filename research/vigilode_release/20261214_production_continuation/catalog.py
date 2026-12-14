"""Read frozen development data and generate proposal IDs. No production writes."""
import argparse
from collections import Counter, defaultdict
from fractions import Fraction as Q
import gzip
import itertools
import json
import math
from pathlib import Path
from statistics import geometric_mean, median
import sys

HERE = Path(__file__).resolve().parent
D = HERE.parent / '20261213_rc_production_dag'
E = HERE.parent / '20261213_rc_dag_exec' / 'nodes'
sys.path.insert(0, str(D))
from generate import grammars, identity, canonical, require
from space import records, CORE, ids
from track import parse

ARM = 'frg_current_w_projection_only_poly1'
OPTIONAL = sorted(set(range(1, 27)) - CORE)
COUNTS = {'NATIVE_TESTED': 103, 'TYPE_REJECTED': 518, 'UNBOUND': 6694}


def read_rows(path):
    with gzip.open(E / path, 'rb') as f:
        return [parse(line) for line in f]


def verify_masks(rows, expected):
    seen = set()
    for row in rows:
        k = row['id']
        require(k in expected and k not in seen, 'unknown or duplicate mask')
        seen.add(k)
        require('status' not in row and row.get('final_status') in COUNTS,
                'ambiguous, missing, unknown or pending final_status')
        for key in ['family', 'modules', 'removable']:
            require(expected[k][key] == row[key], 'mask definition drift')
        require(row['evidence_owner_node'] in {'M20', 'M21', 'M22', 'M23'}
                and row['evidence_summary'], 'missing provenance')
    require(seen == set(expected), 'missing ID')


def catalog():
    expected = {r['id']: r for r in records()}
    masks = read_rows('M30/masks_7315_reconciled.jsonl.gz')
    verify_masks(masks, expected)
    require(len(expected) == 7315 and Counter(r['final_status'] for r in masks) == COUNTS,
            'historical counts changed')
    recipes = sorted(grammars(), key=lambda r: r['recipe_id'])
    frozen = read_rows('M10/grammar_2823_shards.jsonl.gz')
    require(len(frozen) == len(recipes) == 2823, 'grammar size')
    for r, f in zip(recipes, sorted(frozen, key=lambda z: z['recipe_id']), strict=True):
        require(all(r[k] == f[k] for k in ('recipe_id', 'recipe', 'group')), 'recipe drift')
    return sorted(masks, key=lambda r: r['id']), recipes


def project(mask, recipe, index, mode):
    spec = dict(schema='proposal-v1', mode=mode, mask_id=mask['id'],
                recipe_id=recipe['recipe_id'], scope='dev')
    return dict(**spec, job=identity(spec), index=index, family=mask['family'],
                modules=mask['modules'], group=recipe['group'], proposal_only=True,
                previous_mask_status=mask.get('final_status'), status='NEEDS_TYPE_CHECK')


def at(masks, recipes, index, mode):
    require(0 <= index < size(masks, recipes, mode), 'index outside stream')
    m, r = divmod(index, len(recipes))
    if mode == 'typed':
        mask = masks[m]
    else:
        modules = ids(CORE | {v for i, v in enumerate(OPTIONAL) if m & (1 << i)})
        mask = dict(family='cross_context_review', modules=modules,
                    id=identity(dict(modules=modules, version=1)))
    return project(mask, recipes[r], index, mode)


def size(masks, recipes, mode):
    require(mode in ('typed', 'powerset'), 'mode')
    return (len(masks) if mode == 'typed' else 2**len(OPTIONAL)) * len(recipes)


def indices(total, shard, shards, cursor, limit):
    require(0 <= shard < shards and 0 <= cursor and 1 <= limit <= 65536, 'page bounds')
    start = shard + cursor * shards
    return range(start, min(total, start + limit * shards), shards)


def frontier(cells, prefix):
    f = []
    for err, steps in sorted((c[prefix+'peak_rel_l2_err'], c[prefix+'accepted_steps'])
                             for c in cells):
        require(0 < err < math.inf and type(steps) is int and steps > 0, 'invalid work')
        if f and abs(math.log10(err/f[-1][0])) < 1e-9:
            f[-1] = (f[-1][0], min(f[-1][1], steps))
        elif not f or steps < f[-1][1]:
            f.append((err, steps))
    return f


def interpolate(f, t):
    if len(f) == 1 and math.isclose(t, f[0][0], rel_tol=1e-12):
        return f[0][1]
    for (a, x), (b, y) in zip(f, f[1:]):
        if a*(1-1e-12) <= t <= b*(1+1e-12):
            return x * (y/x)**(math.log(t/a)/math.log(b/a))
    raise ValueError('unmatched step curve')


def g7():
    doc = parse((E/'M40/generic.json').read_bytes())
    result = {}
    for arm, cases in doc['per_problem_detailed_curves'].items():
        agg, grid, speeds = [], [], []
        for name, data in cases.items():
            if not data['in_core_3x3_panel']:
                continue
            rows = data['cells']
            require(len(rows) == 3 and all(x['ok'] is True for x in rows), 'failed case')
            c, b = (frontier(rows, p) for p in ('', 'base_'))
            lo, hi = max(c[0][0], b[0][0]), min(c[-1][0], b[-1][0])
            require(lo <= hi, 'unmatched')
            ratios = []
            for j in range(9):
                t = lo*(hi/lo)**(j/8)
                ratio = interpolate(c, t) / interpolate(b, t)
                grid.append((ratio, name, t))
                ratios.append(ratio)
            agg.append(geometric_mean(ratios))
            require(math.isclose(agg[-1], data['same_error_accepted_steps_ratio'],
                                 rel_tol=1e-10), 'G7 drift')
            times = data['same_error_block_speedups']
            require(len(times) == 8 and all(0 < t < math.inf for t in times), 'timing')
            speeds.append(median(times))
        require(len(grid) == 81, 'grid hole')
        result[arm] = dict(historical_max_geomean=max(agg), max_grid_point=max(grid),
                           exceeded=sum(x > 1.20 for x, _, _ in grid), points=len(grid),
                           dev_warm_speedup=median(speeds))
    require(len(result) == 8 and result[ARM]['exceeded'] == 6, 'panel identity')
    return result


def fixtures():
    # Exact triangular solution for W=L U, P=I. This is a predicate challenge.
    d, e = Q(1, 2**45), Q(1, 2**24)
    z3 = d/(2*e)
    z2 = 2*(z3-d)
    z1 = -z2
    require((z1+z2, z1/2+z3, z2/4+(-Q(1, 2)+e)*z3) == (0, d, 0), 'residual')
    wrms = math.sqrt(float((z1*z1+z2*z2+z3*z3)*10**14/3))
    require(wrms > 4 and 2*d < Q(1, 4*10**7), 'amplification')
    m = sys.float_info.max
    mid = 0.5*m + 0.5*(m+0.5*m)
    require(math.isinf(mid) and m-m == 0, 'midpoint')
    return dict(error_exact=list(map(str, (z1,z2,z3))), wrms=wrms,
                midpoint='nonfinite', defect=0, scope='not a native solver repro')


def report(masks, recipes):
    families = defaultdict(Counter)
    blockers, single = Counter(), Counter()
    for m in masks:
        families[m['family']][m['final_status']] += 1
        if m['final_status'] == 'UNBOUND':
            rules = m['unbound_rules']
            blockers.update(rules)
            if len(rules) == 1:
                single.update(rules)
    return dict(claim='development audit only', release_authority='NONE',
                mask_status=COUNTS, by_family=families, rule_occurrences=blockers,
                single_rule_questions=single, recipe_counts=Counter(r['group'] for r in recipes),
                optional_modules=ids(OPTIONAL), grid=g7(), fixtures=fixtures(),
                streams={s: size(masks, recipes, s) for s in ('typed','powerset')},
                catalog_digest=identity([[x['id'] for x in masks],
                                         [x['recipe_id'] for x in recipes]]))


def main():
    a = argparse.ArgumentParser(description=__doc__)
    a.add_argument('--stream', choices=['typed','powerset'])
    a.add_argument('--shards', type=int, default=1)
    a.add_argument('--shard', type=int, default=0)
    a.add_argument('--cursor', type=int, default=0, help='offset within the shard')
    a.add_argument('--limit', type=int, default=32)
    args = a.parse_args()
    masks, recipes = catalog()
    if args.stream:
        total = size(masks, recipes, args.stream)
        for i in indices(total, args.shard, args.shards, args.cursor, args.limit):
            sys.stdout.buffer.write(canonical(at(masks, recipes, i, args.stream))+b'\n')
    else:
        print(json.dumps(report(masks, recipes), ensure_ascii=False, indent=2,
                         sort_keys=True, allow_nan=False))


if __name__ == '__main__':
    main()
