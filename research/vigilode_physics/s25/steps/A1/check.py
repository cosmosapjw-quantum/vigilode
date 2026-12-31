#!/usr/bin/env python3
"""A1: exact audit of the S24 order selector thomson.rs::choose at its decision boundaries.

    python3 check.py            run everything, write the tables and result.json
    python3 check.py --replay   the same without writing, compare with the record

Audited is the compiled Rust function behind `physics_s25 s24-choose`. Its inputs are binary64 numbers, hence dyadic
rationals, and the S24 bound is a rational function of them, so every decision is judged exactly. Logarithms, random
numbers and long doubles only choose the inputs.
"""
import csv
import json
import random
import subprocess
import sys
from collections import Counter
from fractions import Fraction
from functools import lru_cache
from itertools import product
from math import exp, expm1, inf, isfinite, lgamma, log, nan, nextafter, sqrt, ulp
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import lib25 as lib
from lib25 import HERE, REPO, S24, S24_CODE, at_least, at_most, bits, require, value

import numpy as np
from mpmath import eigsy, matrix, mp, mpf
from scipy.special import betainc
from scipy.stats import beta

SEED, CAP, FLOOR = 20261231, 64, 1e-13  # thomson.rs tries the orders 2..64 and accepts budgets from 1e-13
HORIZON, SCATTERING, NORM = 128., 1000., 4.  # its largest T, nu and norm0
GUARD, EXHAUSTED = "unsupported scales or unresolved initial radiation", "tail order exceeds resource cap"
U = Fraction(1, 2**53)
CALLER = 5*U/2  # sqrt(1 + q*q/5) lies at most this far below the exact norm: half of three roundings, then the root
FAMILIES, DISTANCES = ("time", "damping", "missing"), (0, 1, 2, 4, 8, 16, 32, 64)
BOUNDARIES, ORDINARY, DRAWS, DIGITS, CONFIDENCE = 2500, 20000, 100000, 40, 95
LEAK = .35  # time over which the proof in NOTE_KO.md uses the leak out of the low block, any value below 1/sqrt(7) does
RUST = REPO / "crates/rodas5p-integrators/examples/physics_s25"
EXAMPLES = {  # (t, nu, norm0, missing, budget), answer, first exact order. audit.rs tests the same bit patterns
    "time": ((2.25, 0., 1., 0., value("3fe4d41d41d41d41")), 2, 3),
    "damping": ((1., 5., 1., 0., value("3faa54d880bb3ee7")), 2, 3),
    "sum": ((11*2.**-28, 0., 1., nextafter(1., 0.), 1.), 2, 3),
    "largest": ((65.08211458184161, 0., 3.147413585080879, 0., 6.275017677334808e-10), 54, 55),
    "zero": ((2.**-538, 0., 1., 0., FLOOR), 2, 2),
    "caller": ((1.25, 0., sqrt(1. + 1./5.), 0., value("3fcc2b28a08f6725")), 2, 2),  # 3 for the exact norm
    "raised": ((2.75, 0., 1., 0., value("3fef1d41d41d41d5")), 3, 2),
    "refused": ((80., 0., 1., 0., value("3df711192c5d9487")), "refused", 64)}


# Rounding. Without underflow exact = computed (1 + d) and computed = exact (1 + e) with |d|, |e| <= U.

@lru_cache(maxsize=None)
def fixed_factor(L):
    """Product of the computed b^2 over the exact B_L. It is known, because b depends on the order alone."""
    if L == 1:
        return Fraction(1)
    j = float(L + 1)
    return fixed_factor(L - 1) * Fraction(sqrt(j*j / (4.*j*j - 1.)))**2 * lib.link_product(L - 1) / lib.link_product(L)


def roundings(L, term):
    """Other operations that can round. Divisions by 1 and by powers of two are exact."""
    n = L - 1
    return 4*n + 2 if term == "damping" else 6*n - 1 - sum(2**k <= 2*n for k in range(1, 7))


@lru_cache(maxsize=None)
def window(L, term):
    """Least and largest possible ratio computed/exact of a term."""
    spread = (1 + U)**roundings(L, term)
    return fixed_factor(L)/spread, fixed_factor(L)*spread


def hidden(L, term):
    """exact term <= computed term * (1 + hidden)."""
    return 1/window(L, term)[0] - 1


@lru_cache(maxsize=None)
def inflation(L):
    """The exact total of an order accepted by thomson.rs is at most budget * (1 + inflation)."""
    return (1 + U)*(1 + max(hidden(L, "time"), hidden(L, "damping"), 0)) - 1


# Exact judgement

@lru_cache(maxsize=4096)
def terms(t, nu, norm0, L):
    """Exact terms of order L. Without scattering there is only the first one."""
    out = {"time": Fraction(norm0)*lib.closure_gain(L, t, 0)}
    if nu:
        out["damping"] = Fraction(norm0)*lib.link_product(L)*Fraction(t)/Fraction(nu)**(2*L - 3)
    return out


def bound(case, L):
    """Exact S24 bound of order L for (t, nu, norm0, missing, ...)."""
    return Fraction(case[3]) + min(terms(*case[:3], L).values())


def first(case):
    """First order whose exact bound fits the budget, None beyond the cap."""
    return next((L for L in range(2, CAP + 1) if bound(case, L) <= case[4]), None)


def judge(case, answer):
    """Outcome of one answer of thomson.rs. Sizes are in ulp of the budget.

    under: certified although the exact bound exceeds the budget. over: an order that fits was dropped for a higher one
    or for a refusal. low: right order, but a reported value lies below the exact one. agree: none of these.
    guard: refused by the input check. invalid: the same for a negative or non-finite number."""
    t, nu, norm0, missing, budget = case
    row = dict(answer="refused", exact_order="none", outcome="invalid", excess_ulp="", low_ulp="")
    valid = all(isfinite(x) and x >= 0 for x in case)
    allowed = valid and t <= HORIZON and nu <= SCATTERING and norm0 <= NORM and FLOOR <= budget and missing < budget
    require(allowed == (answer != GUARD), f"input check at {case}: {answer}")
    if not valid:
        return row
    fits = first(case)
    row |= {"exact_order": fits or "none", "outcome": "agree" if allowed else "guard"}
    if not allowed:
        return row
    L = CAP + 1 if answer == EXHAUSTED else int(answer.split()[0])
    if fits and L > fits:  # only the rounding of the terms can do this, the last addition is monotone
        row["outcome"] = "over"
        most = min(true*window(fits, term)[1] for term, true in terms(t, nu, norm0, fits).items())
        require(Fraction(missing) + most > budget, f"{case} loses order {fits} without rounding")
    if L > CAP:
        return row
    *words, total = answer.split()[1:]
    exact, below = terms(t, nu, norm0, L), bound(case, L) > value(total)
    for (term, true), word in zip(exact.items(), words):
        if word == "-":  # omitted for a rounded nu T <= 1, never the smaller term
            require(Fraction(t)*Fraction(nu) <= 1 + U and true > exact["time"], f"{case} lacks a term that counts")
            continue
        below |= true > value(word)
        least, most = window(L, term)
        require(true < 2.**-1000 or least <= Fraction(value(word))/true <= most, f"{term} of {case} is not only rounded")
    excess, unit = bound(case, L) - Fraction(budget), Fraction(ulp(budget))
    require(excess <= Fraction(budget)*inflation(L), f"{case} exceeds the proved limit")
    if excess > 0:
        row["outcome"] = "under"
    elif below and row["outcome"] == "agree":
        row["outcome"] = "low"
    return row | dict(answer=L, excess_ulp=float(excess/unit), low_ulp=float((bound(case, L) - Fraction(value(total)))/unit))


# Inputs

def edge(exact):
    """Neighbouring binary64 budgets of an exact bound: the last one below it and the first one that covers it."""
    x = float(exact)
    x = nextafter(x, inf) if x < exact else x
    return nextafter(x, 0.), x


def step(x, n):
    """The binary64 number n places after x > 0."""
    return nextafter(x, inf if n > 0 else 0., steps=abs(n))


@lru_cache(maxsize=None)
def log_link(L):
    return log(lib.link_product(L).numerator) - log(lib.link_product(L).denominator)


def horizon(L, gain):
    """T at which the time term of order L per unit norm equals gain, rounded."""
    return exp((log(gain) + lgamma(2*L - 1) - log_link(L)) / (2*L - 2))


def crossing(L):
    """nu T above which the damping term of order L is the smaller one: ((2r)!)^(1/(2r-1)) >= 2."""
    return exp(lgamma(2*L - 1) / (2*L - 3))


def hand_picked():
    """(group, case) at which a rounding or an input limit can matter."""
    out = [(f"example {name}", case) for name, (case, *_) in EXAMPLES.items()]

    def edges(group, *inputs, near):
        out.extend((group, (*inputs, budget)) for budget in edge(bound(inputs, first((*inputs, near)))))

    # below the examples time (odd part of T, as factors 2 only scale it) and damping (nu T of positive integers)
    integers = [(t, nu) for t, nu in product((1., 2., 3., 4.), repeat=2) if t*nu < 5]
    for t, nu in [(k/4, 0.) for k in (1, 3, 5, 7)] + integers:
        edges("smaller inputs", t, nu, 1., 0., near=bound((t, nu, 1., 0.), 2))
    for t, nu, budget in product((2., 8., 16.), (0., 1., 10., 100.), (1e-4, 1e-7)):
        inputs = t, nu, sqrt(1. + .5*.5/5.), 0.
        out.append(("S24 input", (*inputs, budget)))
        edges("S24 input, next budgets", *inputs, near=budget)
    for budget, floats, share in product((1., 1e-4, FLOOR), (1, 2, 4), (.5, .999, 1.001, 1.45, 1.55, 2.)):
        missing = step(budget, -floats)
        t = sqrt(share*(budget - missing)*70/9)  # time term of order 2 = share of the gap
        out.append(("missing next to budget", (t, 0., 1., missing, budget)))
    for t, missing in product((0., -0., 5e-324, nextafter(2.**-1022, 0.), 2.**-1022, 2.**-536, 2.**-500, 1e-7),
                              (0., nextafter(FLOOR, 0.))):
        out.append(("small T", (t, 0., 1., missing, FLOOR)))
    for nu in (-0., 5e-324, 1e-300, 1e-3):
        edges("small nu", 2., nu, 1., 0., near=1e-3)
    for t, places in product((.1, 1., 3., 5., 10.), (-1, 0, 1, 2)):
        edges("nu T next to 1", t, step(1/t, places), 1., 0., near=1e-3)
    edges("input limits", HORIZON, SCATTERING, NORM, 0., near=1e-6)
    beyond = {x: nextafter(x, inf) for x in (HORIZON, SCATTERING, NORM)}
    out += [("input limits", case) for case in (
        (64., 0., 1., 0., FLOOR), (HORIZON, 0., 1., 0., FLOOR), (beyond[HORIZON], 0., 1., 0., 1e4),
        (1., beyond[SCATTERING], 1., 0., 1.), (1., 0., beyond[NORM], 0., 1.),
        *((64., 0., 1., 0., step(FLOOR, n)) for n in (-1, 1)), (0., 0., 1., 0., nextafter(FLOOR, 0.)),
        (0., 0., 1., 1., 1.), (1., 0., 0., 1., 1.), (-0., -0., -0., -0., 1.))]
    out += [("order cap", (t, 0., 1., 0., budget)) for t in (80., 90.) for budget in edge(bound((t, 0., 1., 0.), CAP))]
    for bad, k in product((nan, inf, -inf, -5e-324), range(5)):
        case = [1., 1., 1., 0., 1.]
        case[k] = bad
        out.append(("invalid", tuple(case)))
    return out


def log_uniform(rng, low, high):
    return exp(rng.uniform(log(low), log(high)))


def boundary(rng, family):
    """Random (t, nu, norm0, missing) and an order L that is the first to fit a budget next to its exact bound.

    The gain of the bound stays below 2: the closure error never exceeds 2 norm0, larger budgets need no bound."""
    while True:
        L, norm0, missing = rng.randint(2, CAP), NORM*(1 - rng.random()), 0.
        room = log_uniform(rng, FLOOR, 2*norm0)
        if family == "missing":
            budget = log_uniform(rng, FLOOR, min(1., 4*norm0))
            room = budget*log_uniform(rng, 2.**-52, .5)
            missing = budget - room
        if family == "damping" or family == "missing" and rng.random() < .5:
            t = log_uniform(rng, 1e-2, HORIZON)
            nu = exp((log(t*norm0/room) + log_link(L)) / (2*L - 3))
            usable = nu <= SCATTERING and nu*t > crossing(L)
        else:
            t = horizon(L, room/norm0)
            nu = rng.choice((0., min(SCATTERING, rng.random()*crossing(L)/t)))
            usable = t <= HORIZON
        inputs = t, nu, norm0, missing
        if usable and bound(inputs, L) > 1.001*FLOOR and first((*inputs, bound(inputs, L))) == L:
            return inputs, L


def aimed(rng):
    """Budgets on both sides of random boundaries. The group names family, side and distance in floats."""
    for family, _ in product(FAMILIES, range(BOUNDARIES)):
        inputs, L = boundary(rng, family)
        for (side, sign), start in zip((("exceeded", -1), ("kept", 1)), edge(bound(inputs, L))):
            for distance in DISTANCES:
                yield f"{family} {side} {distance}", (*inputs, step(start, sign*distance))


def ordinary(rng):
    """Random inputs that are not aimed at a boundary."""
    for _ in range(ORDINARY):
        budget = log_uniform(rng, FLOOR, 1.)
        yield "ordinary", (log_uniform(rng, 1e-3, HORIZON), rng.choice((0., log_uniform(rng, 1e-3, SCATTERING))),
                           NORM*(1 - rng.random()), rng.choice((0., budget*rng.random())), budget)


def ask(named, log_lines, wrong_only=True):
    """Judged answers of the Rust program to (group, case) pairs. Wrong decisions, or all, go to the raw log as bits."""
    named, rows = list(named), []
    for (group, case), answer in zip(named, lib.example("s24-choose", [case for _, case in named])):
        rows.append(dict(group=group, **dict(zip(("t", "nu", "norm0", "missing", "budget"), case))) | judge(case, answer))
        exact, outcome = rows[-1]["exact_order"], rows[-1]["outcome"]
        if not wrong_only or outcome in ("under", "over"):
            log_lines.append(f"{group}: {' '.join(map(bits, case))} -> {answer} | exact {exact} {outcome}\n")
    return rows


# Largest excess of every order, searched in numpy and confirmed by the Rust program

def recurrence(t, nu, norm0, L, real):
    """Both terms of order L by the operations of thomson.rs in the number type real, on arrays."""
    path, damp = norm0, norm0*t*nu
    for l in range(2, L + 1):
        j, r = real(l + 1), real(2*(l - 1))
        b = np.sqrt(j*j / (4*j*j - 1))
        path, damp = path*((t*b/r)*(t*b/(r - 1))), damp*(b/nu)*(b/nu)
    return {"time": path, "damping": damp}


def lowest(rng, L, term):
    """(t, nu, norm0) with a large underestimate: best horizon (or nu at the largest horizon), then best norm."""
    if term == "time":
        ranges = horizon(L, FLOOR/2), min(HORIZON, horizon(L, 2.))
    else:
        low, high = (exp((log(HORIZON/gain) + log_link(L)) / (2*L - 3)) for gain in (2., FLOOR/2))
        ranges = max(low, crossing(L)/HORIZON), min(high, SCATTERING)
    x, norm0 = np.exp(rng.uniform(*np.log(ranges), DRAWS)), np.full(DRAWS, 3.)
    for sweep in range(2):
        t, nu = (x, np.ones(DRAWS)) if term == "time" else (np.full(DRAWS, HORIZON), x)
        true = recurrence(*(np.asarray(y, np.longdouble) for y in (t, nu, norm0)), L, np.longdouble)[term]
        k = int(np.argmin(recurrence(t, nu, norm0, L, np.float64)[term]/true))
        if sweep == 0:
            x, norm0 = np.full(DRAWS, x[k]), rng.uniform(2., NORM, DRAWS)
    return float(t[k]), float(nu[k]) if term == "damping" else 0., float(norm0[k])


def extremes(log_lines):
    """For every order and term the proved limit and the largest excess found, relative in units of 2^-53 and in ulp."""
    rng = np.random.default_rng(SEED)
    found = [(L, term, (*lowest(rng, L, term), 0.)) for term in ("time", "damping") for L in range(2, CAP + 1)]
    answers = lib.example("s24-choose", [(*inputs, edge(bound(inputs, L))[0]) for L, _, inputs in found])
    named = [(f"extreme {term} {L}", (*inputs, value(answer.split()[3])))  # the smallest budget that certifies L
             for (L, term, inputs), answer in zip(found, answers)]
    rows = []
    for (L, term, inputs), row in zip(found, ask(named, log_lines)):
        require((row["answer"], row["outcome"]) == (L, "under"), f"no false certificate at {row}")
        rows.append(dict(term=term, L=L, roundings=roundings(L, term), fixed_part_u=float((fixed_factor(L) - 1)/U),
                         proved_u=float(hidden(L, term)/U), found_u=float((bound(inputs, L)/Fraction(row["budget"]) - 1)/U),
                         **{key: row[key] for key in ("excess_ulp", "exact_order", "t", "nu", "norm0", "budget")}))
    return rows


# Closure error itself in high precision

def low_block(R, nu, t):
    """P exp(t A_R) P, column = initial coordinate, by the Taylor series of the action on a vector.
    Layout of thomson.rs: I_0..I_R, Q_2..Q_R."""
    q = R - 1  # Q_j sits at q + j
    entries = [(k, k, -mpf(nu)) for k in range(1, 2*R)]
    for spin, start in ((0, 0), (2, q)):
        for j in range(spin, R):
            b = mp.sqrt(mpf((j + 1)**2 - spin**2) / (4*(j + 1)**2 - 1))
            entries += [(start + j + 1, start + j, b), (start + j, start + j + 1, -b)]
    gain = {2: mpf(1), q + 2: -mp.sqrt(6)}
    entries += [(row, column, nu*gain[row]*gain[column]/10) for row in gain for column in gain]
    low = matrix(4)
    for column, start in enumerate((0, 1, 2, q + 2)):
        term, k = [mpf(at == start) for at in range(2*R)], 0
        total = term
        while max(map(abs, term)) > mpf(10)**-mp.dps or k <= t*(1 + nu):
            k, last, term = k + 1, term, [mpf(0)]*(2*R)
            for at, source, weight in entries:
                term[at] += weight*last[source]
            term = [t*x/k for x in term]
            total = [x + y for x, y in zip(total, term)]
        low[:, column] = matrix([total[at] for at in (0, 1, 2, q + 2)])
    return low


def other_basis(R, nu, t):
    """The I_2 column of low_block from lib25.precise, an integer series in another basis."""
    pairs = zip((-1, -1, 1, 1), *(lib.precise(R, nu, t, q, mp.dps) for q in (1, 0)))
    return matrix([mp.sqrt(5)*sign*mpf((x - y).numerator)/(x - y).denominator for sign, x, y in pairs])


def operator_norm(D):
    return mp.sqrt(max(eigsy(D.T*D, eigvals_only=True)))


def expected_slack(L, nu, t):
    """Leading terms of 1 - error/bound for t -> 0, counted by hand from the shortest and next shortest walks."""
    n, square = 2*(L - 1), lambda j: Fraction((j + 1)**2, (2*j + 1)*(2*j + 3))
    walks = 2*square(1) + 2*sum(square(j) for j in range(2, L)) + square(L) + square(L + 1)
    return float(Fraction(5*n + 4, 5*n + 5)*Fraction(nu*t) + (walks/((n + 1)*(n + 2)) - square(1)/(n + 1)**2)*Fraction(t)**2)


def proved_slack(L, nu, t):
    """Lower bound of 1 - error/bound, derived in NOTE_KO.md from the leak out of the low block and the decay on the way."""
    n, s, x = 2*(L - 1), min(t, LEAK), nu*t
    if x > crossing(L):  # the damping term is the smaller one
        return -expm1(-x)/x
    leak = max(0., 1/sqrt(7.) - s*(1 + nu)**2/2)**2 * t*t * float(betainc(3, n, s/t)) / ((n + 1)*(n + 2))
    return max(leak, min(x, 1.)/6)


def proved_margin():
    """Least ratio of the proved slack to all that rounding hides, for certificates without omitted initial data.

    The slack rises and then falls with t, so both ends of the range decide. The bound must exceed FLOOR."""
    return min(proved_slack(L, 0., t)/float(hidden(L, "time") + CALLER)
               for L in range(2, CAP + 1) for t in (horizon(L, FLOOR/NORM), HORIZON))


def proved_excess():
    """Largest excess of closure error plus omitted norm over a certified budget, in ulp of it: half an ulp from the
    last addition and the maximum over t of NORM B_L t^n/n! (h - a t^2), where a t^2 is the slack at small t."""
    worst = 0.
    for L in range(2, CAP + 1):
        n, h = 2*(L - 1), float(hidden(L, "time") + CALLER)
        a = .999/7/((n + 1)*(n + 2))  # (1/sqrt(7) - t/2)^2 > .999/7 for t < 1e-4
        square = h*n/((n + 2)*a)
        require(h/a < 1e-8, "the maximum lies outside the range of the small-t slack")
        worst = max(worst, NORM*exp(n/2*log(square) + log_link(L) - lgamma(n + 1))*(h - a*square))
    return .5 + worst/ulp(FLOOR)


def sharpness():
    """Closure error over its bound. Reference orders are raised by 8 to show convergence."""
    rows = []
    smallest = [(L, 0., horizon(L, FLOOR/NORM)) for L in (2, 3, 4, 8, 16, 32, 64)]
    for L, nu, t in [*product((2, 3, 5, 8), (0., 1., 10.), (1e-8, 1e-4, 1e-2, 1., 4.)), *smallest]:
        gain = lib.closure_gain(L, t, nu)
        mp.dps = DIGITS + int(t*(1 + nu) + max(0., log(gain.denominator) - log(gain.numerator))/log(10))
        limit, R = mpf(gain.numerator)/gain.denominator, L + 20 + int(t/2)
        cut, coarse, full = (low_block(order, nu, t) for order in (L, R - 8, R))
        error, other = operator_norm(full - cut), other_basis(R, nu, t) - other_basis(L, nu, t)
        row = dict(L=L, nu=nu, t=t, reference_order=R, reference_change=float(abs(operator_norm(coarse - cut)/error - 1)),
                   basis_gap=float(mp.norm((full - cut)[:, 2] - other)/mp.norm(other)), error_over_bound=float(error/limit),
                   slack=float(1 - error/limit), expected_small_t=expected_slack(L, nu, t), proved_slack=proved_slack(L, nu, t))
        require(max(row["reference_change"], row["basis_gap"]) < 1e-6*row["slack"], f"{row}: slack not resolved to six digits")
        require(row["proved_slack"] <= row["slack"], f"{row}: proved slack too large")
        require(t != 1e-8 or abs(row["slack"]/row["expected_small_t"] - 1) < (1 + nu)*t, f"{row}: unexpected limit t -> 0")
        rows.append(row)
    return rows


def attained_excess():
    """Closure error minus budget for data that attain the bound of the example "sum", in ulp of the budget.

    nu = 0: start from unit I_2 and omit w = missing exp(-T S) v with v along the closure error d. The low error is
    then missing v + d with norm missing + |d|, because exp(T S) is orthogonal."""
    mp.dps = 60
    t, nu, _, missing, budget = EXAMPLES["sum"][0]
    d = mp.norm((low_block(16, nu, t) - low_block(2, nu, t))[:, 2])
    return float((mpf(missing) + d - budget)/ulp(budget))


# Report

def counts(rows):
    return dict.fromkeys(("under", "over", "low", "agree", "guard", "invalid"), 0) | Counter(row["outcome"] for row in rows)


def rate(rows):
    """Share of wrong decisions with its two-sided Clopper-Pearson interval, rounded outward. Refused inputs do not count."""
    n, tail = counts(rows), .5 - CONFIDENCE/200
    wrong, cases = n["under"] + n["over"], len(rows) - n["guard"]
    low, high = beta.ppf(tail, wrong, cases - wrong + 1) if wrong else 0., beta.ppf(1 - tail, wrong + 1, cases - wrong)
    return dict(under=n["under"], over=n["over"], guard=n["guard"], cases=cases, rate=wrong/cases,
                low=at_least(low), high=at_most(high))


def sweep_table(rows):
    """{group: row} with the wrong decisions by family, side of the boundary and distance of the budget."""
    cells = {}
    for row in rows:
        cells.setdefault(row["group"], []).append(row)
    return {group: dict(zip(("family", "side", "distance_ulp"), group.split())) | rate(cell) | {
        "worst_excess_ulp": max((row["excess_ulp"] for row in cell if row["outcome"] == "under"), default="")}
        for group, cell in cells.items()}


def caller_norm(q):
    """Norm sqrt(1 + q^2/5) of the known state as thomson.rs::run computes it, minus the exact one, in 2^-53 of it."""
    square = 1 + Fraction(q)**2/5
    return float((Fraction(sqrt(1. + q*q/5.))**2 - square) / (2*square) / U)


def read(path):
    return list(csv.DictReader(path.read_text().splitlines()))


def s0_numbers(bound_gap):
    """Published and corrected numbers of S0: reproduce.sh also compares the small values that stand in a recomputed
    table, not only verify.py, and three upper bounds were too small. bound_gap is the exact value of the third."""
    folder = HERE / "steps/S0"
    record = json.loads((folder / "result.json").read_text())
    atol, rtol = (record["before"]["limit"][key] for key in ("table_atol", "table_rtol"))
    compared = {text for table in read(folder / "tables.csv") if table["origin"] == "recomputed"
                for row in read(S24 / "results" / table["table"]) for text in row.values()}
    small = [row for row in read(folder / "references.csv") if row["unseen_by_table_comparison"] == "True"]
    size, limits = ({row["name"]: float(row[key]) for row in small} for key in ("value", "s24_limit"))
    tighter = {row["name"]: atol for row in small if row["value"] in compared and atol < limits[row["name"]]}
    require("refinement" not in tighter, "refinement stands in a compared table")
    # refinement is the distance of two solutions, and the tables limit the distance temporal of each from a third one
    limits |= tighter | {"refinement": 2*(atol + (1 + rtol)*size["temporal"])}
    published = {k: record["after"]["lib"][k] for k in ("rounding", "closure_rounding", "bound_rel_gap")}
    corrected = {k: at_most(x) for k, x in (published | {"bound_rel_gap": bound_gap}).items()} | {
        "table_atol": atol, "small": len(small), "tighter": len(tighter), "refinement": at_most(limits["refinement"]),
        "ratio": at_least(min(limits[name]/x for name, x in size.items() if name != "periodic8"))}
    return published | {"ratio": record["after"]["small"]["others_least_ratio"]}, corrected


TEXTS = dict(  # the ledger fills the placeholders
    title_ko="S24 차수 선택기의 판정 경계 정확 검산",
    question_ko="thomson.rs::choose가 배정밀도로 인증한 차수의 정확한 상계가 예산을 넘는 일이 있는가? 통과하는 차수를 버리는 일은 얼마나 "
                "잦은가?",
    hypotheses_ko=[
        "반올림은 안전한 쪽으로만 작용해 거짓 인증이 없다.",
        "예산이 정확한 상계 바로 옆일 때만 틀리고, 그 폭은 연산 횟수에서 나오는 한계 안이다.",
        "νT 분기나 입력 검사의 결함 때문에 경계에서 먼 입력도 틀린다.",
        "T→0에서 상계가 실제 오차에 닿으므로 거짓 인증이면 실제 절단 오차도 예산을 넘는다."],
    variable_ko="상계를 계산하는 산술. 같은 입력 비트에서 Rust의 배정밀도 판정을 유리수 판정과 비교한다.",
    fixed_ko="S24 선택기 소스, 상계 공식, 지원 범위, 빌드 프로필, 난수 시드.",
    norm_ko="초과량은 정확한 상계에서 예산을 뺀 값이며 예산의 ulp나 예산에 대한 상대값으로 적는다. 실제 절단 오차는 정규화한 저차 네 "
            "좌표의 2-노름이다.",
    criterion_ko="정확한 상계가 예산을 넘는 인증이 하나라도 있으면 엄밀한 인증이라는 주장을 기각한다. 모든 답이 연산 횟수에서 증명한 "
                 "반올림 한계 안에 있어야 원인을 부동소수점으로 본다. 경험적 허용오차는 두지 않았다.",
    on_failure_ko="한계를 벗어난 답이 나오면 반올림이 아닌 결함으로 보고 기록하지 않는다. 거짓 인증은 반례로 남기고 A2에서 고친다.",
    reference_ko="같은 입력 비트로 계산한 유리수 상계. 작은 반례는 Rust 시험 안에서 정수로 다시 비교한다. 실제 절단 오차는 mpmath 급수로 "
                 "구하고 lib25.precise와 대조했다.",
    change_ko="S24 선택기를 그대로 컴파일해 답을 비트로 출력하는 Rust 예제 physics_s25와, 그 결함을 남긴 고정 비트 시험을 추가했다. 원장의 "
              "숫자 검사와 S24 폴더 검사에 있던 빈틈도 막았다. 선택기는 고치지 않았다.",
    failures_ko={
        "A1-term": "항의 반올림 누적. T={after.example.time.t}, ν=0, M=1, 예산 {after.example.time.budget!r}에서 "
                   "L={after.example.time.answer}를 인증하지만 정확한 상계가 예산보다 {after.example.time.excess_ulp:.2f} ulp 커서 "
                   "L={after.example.time.exact_order}이 필요하다. 찾은 가장 큰 상대 초과는 L={after.example.largest.answer}의 "
                   "{after.extreme.relative:.1e}다.",
        "A1-sum": "마지막 덧셈의 반올림. η가 예산 {after.example.sum.budget} 바로 아래의 배정밀도 수이고 T={after.example.sum.t:.4g}이면 "
                  "정확한 합이 예산보다 {after.example.sum.excess_ulp:.2f} ulp 큰데도 L={after.example.sum.answer}를 인증한다. 누락 성분을 "
                  "절단 오차 방향으로 고르면 실제 오차도 예산을 {after.slack.attained_ulp:.2f} ulp 넘는다.",
        "A1-report": "보고한 path, damp, total은 상한이 아니다. S24 표의 입력 {before.inputs}건 중 {before.low}건은 표에 적힌 상계가 S24가 "
                     "넘긴 노름으로 정확히 계산한 값보다 상대 {before.low_relative:.2e}까지 작다. 경계를 겨냥하지 않은 입력의 "
                     "{after.ordinary_low_percent:.0f}%에서 정확한 값보다 작은 것이 있고, T={after.example.zero.t:.3g}에서는 양수인 상계를 "
                     "0으로 보고한다.",
        "A1-caller": "S24가 넘기는 노름 sqrt(1+q²/5)는 정확한 값보다 상대 {after.caller.worst_u:.2f}·2^-53까지 작았다. q=1, "
                     "T={after.example.caller.t}, 예산 {after.example.caller.budget!r}에서는 이 노름의 상계를 정확히 비교해도 "
                     "L={after.example.caller.exact_order}가 통과하지만 정확한 노름으로는 L={after.caller.exact_order}이 필요하다.",
        "A1-refusal": "통과하는 차수를 버린다. T={after.example.raised.t}, 예산 {after.example.raised.budget!r}에서는 "
                      "L={after.example.raised.exact_order} 대신 L={after.example.raised.answer}을 고르고, "
                      "T={after.example.refused.t:g}, 예산 {after.example.refused.budget!r}에서는 "
                      "L={after.example.refused.exact_order}가 통과하는데 자원 상한이라며 거부한다."},
    resolved=[],
    corrections_ko=[
        "S0가 작은 기준값에 적은 한계는 verify.py의 것뿐이다. reproduce.sh는 다시 계산한 표를 절대 허용오차 {after.s0.table_atol:g}로도 "
        "대조하며, 작은 값 {after.s0.small}개 중 {after.s0.tighter}개에서는 이쪽이 더 엄격하다. refinement는 대조하는 표에 없고, 표의 "
        "temporal을 거쳐 간접으로 {after.s0.refinement:.2e} 이하로 묶인다. 이 단계의 게시 전 첫 판은 이것도 직접 대조된다고 셌다. 8차 "
        "주기 모드를 뺀 나머지의 한계는 값의 {before.s0.ratio:.1f}배가 아니라 {after.s0.ratio:.2f}배 이상이다. 값의 변화를 판정하려면 별도 "
        "허용오차가 필요하다는 결론은 같다.",
        "S0의 세 상한은 실제보다 작다. 행렬지수의 반올림은 {before.s0.rounding:.1e}가 아니라 {after.s0.rounding:.2e} 이하, 절단 오차의 "
        "반올림은 {before.s0.closure_rounding:.1e}가 아니라 {after.s0.closure_rounding:.2e} 이하다. S24 표의 상계와 노름까지 정확히 계산한 "
        "상계의 상대차는 {before.s0.bound_rel_gap:.1e}가 아니라 {after.s0.bound_rel_gap:.2e} 이하다.",
        "게시 전 첫 판의 lib25.example은 어디서 불러도 S25 작업트리의 Rust 코드를 빌드했다. 다른 작업트리나 복원본에서 재생하면 그곳의 "
        "Rust 코드를 시험하지 않고도 통과했을 것이다. 이제 자기 작업트리를 빌드한다. 이 단계의 값은 S25 작업트리에서 구했으므로 그대로다.",
        "게시 전 첫 판은 S24 표의 입력 {before.inputs}건이 모두 맞다고 적었다. 맞는 것은 차수이고, 표에 적힌 상계는 {before.low}건에서 "
        "정확한 값보다 작다(A1-report).",
        "게시 전 첫 판은 시험에 남긴 반례를 모두 가장 작은 반례라고 불렀다. 감쇠 항에는 더 간단한 입력이 있어 바꾸었다. 이제 이 말은 뜻을 "
        "정해 확인한 time과 damping에만 쓴다.",
        "게시 전 첫 판은 S24 예제의 기존 시험이 통과했다고 적었지만 기록에는 그중 thomson.rs의 시험만 있었다. S24 예제의 시험 전체를 실행해 "
        "기록에 넣었다."],
    discarded_ko=[
        "반올림은 안전한 쪽으로만 작용한다는 가설. 모든 차수의 시간 항과 감쇠 항에서 거짓 인증을 찾았다.",
        "νT 분기나 입력 검사의 결함이라는 가설. νT가 1 이하일 때 생략한 감쇠 항은 시간 항의 두 배 이상이고, 모든 답이 증명한 반올림 한계 "
        "안에 있다.",
        "거짓 인증이면 실제 절단 오차도 예산을 넘는다는 가설. 초기 누락이 없으면 상계의 여유가 반올림이 감추는 양의 "
        "{after.slack.margin:.1f}배 이상이다."],
    evidence={
        "proof": "정확한 상계가 예산에서 상대 {after.extreme.proved:.2e}보다 멀리 떨어진 차수는 잘못 인증되거나 버려지지 않는다. νT 분기는 "
                 "최적화일 뿐이고 νT의 반올림은 판정을 바꾸지 못한다. 인증한 차수의 절단 오차와 초기 누락의 합이 예산을 넘는 양은 "
                 "{after.slack.proved_ulp:.3f} ulp 이하이며, 누락이 없으면 넘지 않는다. 증명은 NOTE_KO.md에 손으로 적었고 기계 검증은 하지 "
                 "않았다.",
        "independent_numerics": "답 {after.cases.judged}건을 유리수로 판정했다. 작용소 노름 {after.sharp.rows}건은 기준 차수를 바꿔도 상대 "
                                "{after.sharp.reference_change:.1e} 이하로만 변하고, 한 열은 다른 기저의 정수 급수와 상대 "
                                "{after.sharp.basis_gap:.1e} 이내로 같다.",
        "implementation_regression": "S24 선택기의 반례를 고정 비트 시험으로 남겼다. S24 예제의 기존 시험과 적분기 계약 시험도 통과했다.",
        "real_input": "없음. 실제 BRR 입력을 쓰지 않았다."},
    verdict="FAIL_REPRODUCED",
    scope_ko="choose의 상계 계산과 비교만 다룬다. 비율은 여기서 정한 표본 분포의 값이고 최대 초과량은 탐색에서 찾은 값이다. 시간 적분 "
             "오차와 실제 입력은 다루지 않았다.",
    headline_ko="S24 선택기는 배정밀도에서 엄밀한 인증이 아니다. 인증한 차수의 정확한 상계가 예산을 상대 {after.extreme.relative:.1e} 또는 "
                "{after.extreme.ulp:.0f} ulp까지 넘는 입력을 찾았고, 초과는 언제나 상대 {after.extreme.proved:.2e} 이하다. 실제 절단 오차는 "
                "초기 누락이 없으면 예산을 넘지 않고, 누락이 있으면 그 기여를 합해도 {after.slack.proved_ulp:.3f} ulp까지만 넘는다.",
    delta_ko="S24 입력 {before.inputs}건에서 틀린 판정 {before.wrong}건 → 정확한 상계 바로 아래 예산에서 거짓 인증 시간 항 "
             "{after.next.time.rate:.1%}, 감쇠 항 {after.next.damping.rate:.1%}, 초기 누락이 있는 입력 {after.next.missing.rate:.1%}. 경계를 "
             "겨냥하지 않은 입력 {after.cases.ordinary}건에서는 거짓 인증 {after.outcomes.ordinary.under}건.",
    next={"id": "A2",
          "experiment_ko": "증명한 반올림 한계로 대부분을 판정하고 모호한 구간만 정확히 비교하는 선택기를 만든다. 이 단계의 반례와 경계 "
                           "표본에서 거짓 인증과 잘못된 거부가 사라지는지 확인한다. 아래 스크립트는 A2에서 작성한다.",
          "command": "python3 research/vigilode_physics/s25/steps/A2/check.py"})


def main():
    lib.check_s24()
    log_lines, rng = [], random.Random(SEED)
    picked = ask(hand_picked(), log_lines, wrong_only=False)
    around, plain = ask(aimed(rng), log_lines), ask(ordinary(rng), log_lines)
    sweep, limits, sharp = sweep_table(around), extremes(log_lines), sharpness()

    example = {row["group"].removeprefix("example "): row for row in picked if row["group"].startswith("example ")}
    source, note = (RUST / "audit.rs").read_text().replace("_", ""), (HERE / "steps/A1/NOTE_KO.md").read_text()
    for name, (case, *expected) in EXAMPLES.items():
        require([example[name]["answer"], example[name]["exact_order"]] == expected, f"example {name}")
        require(name in ("zero", "sum") or f"0x{bits(case[4])}" in source, f"audit.rs does not test example {name}")
    smaller = [row["outcome"] for row in picked if row["group"] == "smaller inputs"]
    require(smaller and "under" not in smaller, "a false certificate below the examples time and damping")
    relative, ulps = (max(limits, key=lambda row: row[key]) for key in ("found_u", "excess_ulp"))
    require(relative["budget"] == example["largest"]["budget"], "example largest is not the largest excess of limits.csv")
    t, nu, _, missing, budget = EXAMPLES["caller"][0]
    caller_order = lib.first_order(t, nu, Fraction(6, 5), missing, budget)
    norms = [caller_norm(q) for q in np.linspace(-1., 2., 30001).tolist()]  # 1 + q P2 >= 0
    require(caller_order == 3 and max(map(abs, norms)) <= CALLER/U, "caller norm")
    weakest = max(range(2, CAP + 1), key=inflation)
    proved = max(inflation(weakest), *(window(L, term)[1] - 1 for L in range(2, CAP + 1) for term in ("time", "damping")))
    raised = Counter("refused" if row["answer"] == "refused" else row["answer"] - row["exact_order"]
                     for row in around if row["outcome"] == "over")
    facts = [f"최댓값은 L={weakest}의", f"L={example['largest']['answer']}|L={example['largest']['exact_order']}|",
             *(str(bound(EXAMPLES[name][0], 2)) for name in ("time", "damping", "raised"))]
    require(all(fact in note for fact in facts) and set(raised) == {1, "refused"}, f"NOTE_KO.md must state {facts}, {raised}")

    own = [row for row in picked if row["group"] == "S24 input"]
    printed = {tuple(float(row[key]) for key in ("t", "nu", "budget")): Fraction(float(row["bound"]))
               for row in read(S24 / "results/thomson.csv") if row["bound"]}
    deficits = [float(1 - printed[row["t"], row["nu"], row["budget"]]/bound(tuple(row.values())[1:6], row["answer"]))
                for row in own]  # of the bounds in the S24 table, relative to the exact ones for the norm that S24 passed
    published, corrected = s0_numbers(max(abs(x - caller_norm(.5)*float(U)) for x in deficits))  # for the exact norm
    before = {"inputs": len(own), "wrong": sum(row["outcome"] in ("under", "over") for row in own),
              "low": sum(x > 0 for x in deficits), "low_relative": at_most(max(deficits)), "s0": published}
    groups = {"picked": picked, "aimed": around, "ordinary": plain}
    after = {
        "cases": {name: len(rows) for name, rows in groups.items()} | {
            "boundaries": BOUNDARIES, "extreme": len(limits), "judged": sum(map(len, groups.values())) + len(limits)},
        "outcomes": {name: counts(rows) for name, rows in groups.items()},
        "next": {family: sweep[f"{family} exceeded 0"] for family in FAMILIES},
        "fit": {family: sweep[f"{family} kept 0"] for family in FAMILIES}, "raised_refused": raised["refused"],
        "confidence_percent": CONFIDENCE, "ordinary_wrong": rate(plain),
        "ordinary_low_percent": 100*counts(plain)["low"]/len(plain),
        "extreme": {"relative": relative["found_u"]*float(U), "ulp": ulps["excess_ulp"], "proved": at_most(proved)},
        "example": example,
        "caller": {"samples": len(norms), "worst_u": -min(norms), "limit_u": float(CALLER/U), "exact_order": caller_order},
        "sharp": {"rows": len(sharp), "digits": DIGITS, "early": sharp[0],
                  "free": {f"L{row['L']}": row["error_over_bound"] for row in sharp if (row["nu"], row["t"]) == (0., 1.)},
                  **{key: at_most(max(row[key] for row in sharp), 2) for key in ("reference_change", "basis_gap")}},
        "slack": {"leak": LEAK, "horizon": at_least(horizon(2, FLOOR/NORM), 2), "margin": at_least(proved_margin(), 2),
                  "attained_ulp": attained_excess(), "proved_ulp": at_most(proved_excess())},
        "s0": corrected}
    tests, cargo_log = lib.run_tests("A1", "--example physics_s25", "--example physics_s24", "--test mol_v2_r2_contracts")
    record = TEXTS | dict(
        id="A1", before=before, after=after, tests=tests, raw=[lib.raw("A1", "cases.txt", "".join(log_lines)), cargo_log],
        sources=[HERE / "README_KO.md", RUST / "main.rs", RUST / "audit.rs"],
        inputs=[S24_CODE / "thomson.rs", S24 / "TRANSPORT.md", S24 / "results/SHA256SUMS",
                *(HERE / "steps/S0" / name for name in ("result.json", "references.csv", "tables.csv"))],
        environment={"rustc": subprocess.run(["rustc", "-V"], cwd=REPO, capture_output=True, text=True).stdout.strip()},
        commands=["python3 research/vigilode_physics/s25/steps/A1/check.py", *tests,
                  "python3 research/vigilode_physics/s25/ledger.py", "python3 research/vigilode_physics/s25/ledger.py --check"])
    lib.save(record, {"boundary.csv": picked, "sweep.csv": list(sweep.values()), "limits.csv": limits, "sharpness.csv": sharp},
             previous="S0")


if __name__ == "__main__":
    main()
