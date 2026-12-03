"""Exact GARK-ROW construction, independent colored words, and control replay."""
from collections import defaultdict
from fractions import Fraction as Q
from functools import cache
from hashlib import sha256
from itertools import combinations_with_replacement, product
import json
from math import factorial, prod
from pathlib import Path
import subprocess

import sympy as sp
from mathharness_vigilode import __version__
from mathharness_vigilode.exact import screen, screen_imex_ark

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
BASE = "cd5b293330b238322ab49acca40497a537f6d3e7"


def digest(name):
    data = (ROOT/name).read_bytes()
    assert subprocess.check_output(["git","show",BASE+":"+str(name)],cwd=ROOT)==data
    return sha256(data).hexdigest()


def weights(counts):
    return {m:prod(Q(m,m-n) for n in counts if m!=n) for m in counts}


def recipe(counts, a, gamma, eta, changed_weight=False, delete_edge=False):
    hi, lo = weights(counts), weights(counts[:3])
    if changed_weight:
        hi[counts[0]] += Q(1,128)
        hi[counts[1]] -= Q(1,128)
    stages = []
    for m in counts:
        start = len(stages)
        for j in range(m):
            past = {k:Q(1,m) for k in range(start,len(stages))}
            e = len(stages)
            stages.append(dict(color="F", a=past, gamma={}, b=hi[m]/m, low=lo.get(m,Q(0))/m))
            ai = past.copy()
            if a and not (delete_edge and m == counts[-1] and j == m-1):
                ai[e] = a/m
            gi = {e+1:gamma/m} if gamma else {}
            if eta:
                gi[e] = eta/m
            stages.append(dict(color="G", a=ai, gamma=gi, b=hi[m]/m, low=lo.get(m,Q(0))/m))
    return stages,hi,lo


@cache
def size(tree):
    return 1+sum(map(size,tree[2]))


@cache
def density(tree):
    return size(tree)*prod(map(density,tree[2]))


@cache
def trees(order, w_mode):
    ordinary = ("F","G")
    if order==1:
        return tuple((q,False,()) for q in ordinary)
    pool = sum((trees(k,w_mode) for k in range(1,order)),())
    children = [group for k in range(1,order)
                for group in combinations_with_replacement(pool if k==1 else
                    tuple(t for t in pool if size(t)<=order-k),k)
                if sum(map(size,group))==order-1]
    out = [(q,False,group) for q in ordinary for group in children]
    if w_mode:
        out.extend(("G",True,(child,)) for child in trees(order-1,True))
    return tuple(out)


@cache
def has_fat(tree):
    return tree[1] or any(map(has_fat,tree[2]))


def conditions(stages, w_mode):
    """Normalized elementary weights: divide mathematical B-series by symmetry separately."""
    @cache
    def stage_value(i,tree):
        color,fat,children = tree
        row = stages[i]
        if row["color"]!=color:
            return Q(0)
        if not children:
            return Q(1)
        def contract(key,child):
            return sum((w*stage_value(j,child) for j,w in row[key].items()),Q(0))
        if fat:
            return contract("gamma",children[0])
        if len(children)==1 and not w_mode:
            return contract("a",children[0])+contract("gamma",children[0])
        return prod(contract("a",child) for child in children)

    result = {}
    for field, order_cap in (("b",5),("low",4)):
        rows = []
        for p in range(1,order_cap+1):
            failed = []
            enumeration = trees(p,w_mode)
            for tree in enumeration:
                val = sum((row[field]*stage_value(i,tree) for i,row in enumerate(stages)),Q(0))
                target = Q(0) if has_fat(tree) else Q(1,density(tree))
                if val != target:
                    failed.append((str(tree),str(val-target)))
            rows.append(dict(order=p,equations=len(enumeration),
                             fat_equations=sum(map(has_fat,enumeration)),
                             failures=len(failed),first_failed=failed[0] if failed else None))
        result[field]=rows
    return result


def independent_words(stages, exact_j, output, order):
    """Expand linear maps by ordered strings, constructing the inverse by powers."""
    ks = []
    total = defaultdict(Q)
    for i,row in enumerate(stages):
        q = row["color"]
        rhs = defaultdict(Q,{q:Q(1)})
        for key, letter in (("a",q),("gamma","G" if exact_j else "W")):
            for j,alpha in row[key].items():
                if j==i:
                    continue
                for word,value in ks[j].items():
                    if len(word)<order:
                        rhs[letter+word] += alpha*value
        diagonal = row["gamma"].get(i,Q(0))
        symbol = "G" if exact_j else "W"
        k = defaultdict(Q)
        for word,value in rhs.items():
            for n in range(order-len(word)+1):
                k[symbol*n+word] += diagonal**n*value
        ks.append(k)
        for word,value in k.items():
            total[word] += row[output]*value
    result = []
    for n in range(1,order+1):
        errors = []
        for w in map("".join,product("FG" if exact_j else "FGW",repeat=n)):
            target = Q(0) if "W" in w else Q(1,factorial(n))
            errors.append(total[w]-target)
        result.append(dict(order=n,words=len(errors),nonzero=sum(x!=0 for x in errors)))
    return result


def scalar(counts, gamma, weights_by_branch):
    z = sp.Symbol("z")
    r = sp.cancel(sum(sp.Rational(c.numerator,c.denominator)*
                      ((1+(1-gamma)*z/m)/(1-gamma*z/m))**m
                      for m,c in weights_by_branch.items()))
    at_i = sp.simplify(sp.Abs(r.subs(z,sp.I))**2)
    limit = sp.limit(r,z,-sp.oo)
    return dict(rational=str(r),limit=str(limit),imaginary_i_abs2=str(at_i),
                imaginary_i_abs2_float=float(at_i),counterexample_a_stability=bool(at_i>1),
                poles=[str(Q(m)/gamma) for m in counts] if gamma else [])


def summarize(stages):
    depth, solves = [], []
    for i,row in enumerate(stages):
        edges = (set(row["a"])|set(row["gamma"]))-{i}
        depth.append(1+max((depth[j] for j in edges),default=0))
        solves.append(int(i in row["gamma"])+max((solves[j] for j in edges),default=0))
    return dict(colored_nodes=len(stages),shifted_solves=sum(i in r["gamma"] for i,r in enumerate(stages)),
                depth=max(depth),shift_depth=max(solves))


def admission(c):
    return not any(r["failures"] for f,p in [("b",4),("low",3)] for r in c[f][:p])


def main():
    fixtures = ["research/vigilode_rdi/H1/"+p for p in
                ("RESULT.json","LIMIT_MAP.json","COEFFICIENTS.json","ARK_STIFF_LIMIT.json")]
    fixtures += ["research/vigilode_dual/nodes/G2/REPORT.md","fixtures/rodas5p_coefficients_snapshot.json",
                 "tools/mathharness_vigilode/fixtures/ark4_3_6l2sa_imex.json",
                 "crates/rodas5p-integrators/src/dopri5.rs",
                 "crates/vigilode/examples/imex_adversarial_bench/peers.rs"]
    pins = {path:digest(path) for path in fixtures}
    h1_result = json.loads((ROOT/fixtures[0]).read_text())
    for port in h1_result["ports"].values():
        assert digest(port["path"])==port["sha256"]
    h1 = json.loads((ROOT/fixtures[2]).read_text())
    assert [r["method"] for r in h1["graphs"]]==["DOPRI5","RODAS5P","ARK43"]
    specs = [
        ("base", (1,2,3,4), Q(1,2), Q(1), Q(0),False,False),
        ("current-W-cross", (1,2,3,4), Q(1,2), Q(1), Q(1,2),False,False),
        ("alternate-evaluation", (1,2,3,4), Q(1), Q(1), Q(0),False,False),
        ("lower-shift", (1,2,3,4), Q(1,2), Q(1,2), Q(0),False,False),
        ("separated-columns", (1,2,3,5), Q(1,2), Q(1), Q(0),False,False),
        ("weights-corrupted", (1,2,3,4), Q(1,2), Q(1), Q(0),True,False),
        ("edge-removed", (1,2,3,4), Q(1,2), Q(1), Q(0),False,True),
        ("explicit-degeneration", (1,2,3,4), Q(1,2), Q(0), Q(0),False,False),
    ]
    recipes, candidates = [], []
    for name,ns,a,g,eta,bad_weight,bad_edge in specs:
        stages,hi,lo = recipe(ns,a,g,eta,bad_weight,bad_edge)
        w,j = conditions(stages,True),conditions(stages,False)
        st = scalar(ns,g,hi)
        counts=summarize(stages)
        allowed = admission(w) and admission(j) and a!=0 and g>0 and st["limit"]=="0"
        recipes.append(dict(id=name,counts=ns,a=a,gamma=g,eta=eta,high_weights=hi,low_weights=lo,
                            ordered_w_trees=w,exact_j_trees=j,scalar=st,graph=counts,eligible=allowed))
        if allowed:
            candidates.append(((counts["shifted_solves"],g!=1,eta!=0,a),name,stages))
    _, name, stages = min(candidates,key=lambda v:v[0])
    assert name=="base"
    # A projection with exact J can pass at order two while the same operator
    # treated as independent W fails. This uses the inherited raw-U tool.
    exact_only = {"A":[["0"]],"C":[["0"]],"b_code":["2"],"gamma":"1/2"}
    j_example, w_example = (screen(exact_only,2,m) for m in ("exact-J","W"))
    assert j_example["exact_scalar_conditions"] and not w_example["exact_scalar_conditions"]
    word_cert = {mode:{b:independent_words(stages,mode=="exact_J",b,p)
                       for b,p in [("b",4),("low",3)]} for mode in ("exact_J","independent_W")}
    assert all(r["nonzero"]==0 for family in word_cert.values() for rows in family.values() for r in rows)
    assert not any(r["eligible"] for r in recipes if r["id"] in ("edge-removed","weights-corrupted"))
    ar = screen_imex_ark(json.loads((ROOT/fixtures[6]).read_text()))
    assert ar["passes_order4_l_stable"]
    rodas = json.loads((ROOT/fixtures[5]).read_text())
    controls = {"ark43_harness_tolerance_screen":ar["passes_order4_l_stable"],
                "ark43_exact_stiff_endpoint_metadata":ar["stiff_endpoint_limits_exact"],
                "rodas_scalar":{m:screen(rodas,4,m) for m in ("exact-J","W")}}
    graph = dict(id="split-extrapolation-43",color_stages=stages,
                 branch_counts=[1,2,3,4],clock_color="F",dense=None)
    (HERE/"TABLEAU_CANDIDATES.json").write_text(json.dumps(
        dict(selected=[graph],native_scope="2D autonomous or supplied clock callbacks",
             total_recipes=len(recipes),graph_shape=summarize(stages)),indent=2,default=str)+"\n")
    (HERE/"ORDER_CERTIFICATES.json").write_text(json.dumps(
        dict(h1_commit=BASE,source_sha256=pins,sympy=sp.__version__,mathharness=__version__,
             recipes=recipes,independent_ordered_words=word_cert,control_checks=controls,
             selection=name,exact_j_vs_w_counterexample={"exact_j":j_example,"independent_w":w_example},
             embedded_implicit_scalar=scalar((1,2,3),Q(1),weights((1,2,3))),heldout_calls=0),indent=2,default=str)+"\n")
    print(name,summarize(stages),"recipes",len(recipes))
    for item in recipes:
        print(item["id"],item["eligible"],item["scalar"]["imaginary_i_abs2_float"],
              [x["failures"] for x in item["ordered_w_trees"]["b"]])


if __name__=="__main__":
    main()
