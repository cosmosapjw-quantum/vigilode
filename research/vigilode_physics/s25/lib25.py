"""Shared helpers of the S25 checks: S24 inputs, exact closure bound, projected generator, step records.

Import this module before numpy, it fixes the BLAS setting that byte-identical replays need.
S24 code is imported from its own folder and never copied or changed.
"""
import os
import sys

if "numpy" in sys.modules and os.environ.get("OPENBLAS_NUM_THREADS") != "1":
    raise ImportError("import lib25 before numpy")
os.environ.update(dict.fromkeys(("OMP_NUM_THREADS", "OPENBLAS_NUM_THREADS", "MKL_NUM_THREADS"), "1"))
sys.dont_write_bytecode = True  # no cache files next to the read-only S24 sources

import csv
import io
import json
import platform
import re
import struct
import subprocess
from decimal import ROUND_CEILING, ROUND_FLOOR, Context, Decimal, InvalidOperation, localcontext
from fractions import Fraction
from functools import lru_cache
from importlib.metadata import version
from math import factorial, isqrt, sqrt
from pathlib import Path

import numpy as np
from scipy.linalg import expm

import ledger
from ledger import BASE, BK, REPO, S25

HERE = REPO / S25
S24 = HERE.parent / "20261231_s24"
S24_CODE = REPO / "crates/rodas5p-integrators/examples/physics_s24"
CARGO = Path("/home/cosmosapjw/.claude/plugins/data/statsclaw-synced/workspace/vigilode/runs/vigilode-s25-20261231/bin/cargo25")
CARGO_CHECKOUT = Path("/home/cosmosapjw/worktrees/vigilode-physics-s25")  # cargo25 builds this one, wherever it is called
REPLAY = "--replay" in sys.argv[1:]
sys.path.insert(0, str(S24))
from jones import oracle4  # noqa: E402,F401  independent angular reference, re-exported for the steps


def require(ok, why):
    """Stop before anything is recorded when a criterion fails."""
    if not ok:
        sys.exit(f"FAILED {why}")


# S24 inputs

def check_s24():
    """S24 evidence and example sources equal the base commit without any added file, not even one that Git ignores.
    The stored results equal their manifest."""
    paths = [str(p.relative_to(REPO)) for p in (S24, S24_CODE)]
    changed = [ledger.git(REPO, *command, "--", *paths)
               for command in (("diff", "--name-only", BASE), ("status", "--porcelain=v1", "--ignored"))]
    require(changed == [b"", b""], f"S24 files differ from {BASE[:9]}: {changed}")
    manifest = [line.split() for line in (S24 / "results/SHA256SUMS").read_text().splitlines()]
    for sha, name in manifest:
        require(ledger.digest(ledger.read(S24 / name)) == sha, f"S24 {name} differs from its manifest")
    return len(manifest)


# Closure bound of S24 (TRANSPORT.md) in exact arithmetic

@lru_cache(maxsize=None)
def link_product(L):
    """B_L = product of (j+1)^2 / ((2j+1)(2j+3)) for j = 2..L."""
    return link_product(L - 1) * Fraction((L + 1)**2, (2*L + 1)*(2*L + 3)) if L > 1 else Fraction(1)


def closure_gain(L, T, nu):
    """B_L min(T^(2r)/(2r)!, T/nu^(2r-1)), r = L-1: the bound per unit of known initial norm.

    A float argument stands for its exact binary value. With nu = 0 only the time term exists."""
    T, nu, n = Fraction(T), Fraction(nu), 2*(L - 1)
    path = T**n / factorial(n)
    return link_product(L) * (min(path, T / nu**(n - 1)) if nu else path)


def first_order(T, nu, norm_sq, missing, budget, cap=64):
    """First L in 2..cap with missing + sqrt(norm_sq) closure_gain <= budget, or None.

    Both sides are squared, so the decision is exact for any rational squared norm."""
    room = Fraction(budget) - Fraction(missing)
    if room < 0:
        return None
    orders = (L for L in range(2, cap + 1) if Fraction(norm_sq)*closure_gain(L, T, nu)**2 <= room**2)
    return next(orders, None)


# Projected generator of S24

def generator(L):
    """(S, C) with u' = (S + nu C) u in the layout of thomson.rs: I_0..I_L, Q_2..Q_L, phase i^l removed."""
    S = np.zeros((2*L, 2*L))
    for spin, start in ((0, 0), (2, L - 1)):  # degree j of a block sits at start + j
        for j in range(spin, L):
            b = sqrt(((j + 1)**2 - spin**2) / (4*(j + 1)**2 - 1))
            S[start + j + 1, start + j], S[start + j, start + j + 1] = b, -b
    v = np.zeros(2*L)
    v[2], v[L + 1] = 1., -sqrt(6.)
    C = np.outer(v, v)/10 - np.eye(2*L)
    C[0, 0] = 0.
    return S, C


def low(u):
    """Observed coordinates (E, phase dipole, I2, Q2) of a state in that layout."""
    return np.array([u[0], u[1], -u[2], -u[len(u)//2 + 1]])


def evolve(L, nu, t, q):
    """Low block of the truncated system at time t, exact in time, for the S24 input I = 1 + q P2, Q = 0."""
    S, C = generator(L)
    u = np.zeros(2*L)
    u[0], u[2] = 1., -q/sqrt(5.)
    return low(expm(t*(S + nu*C)) @ u)


def precise(L, nu, t, q, digits=40):
    """The numbers of evolve() as fractions, absolute error below 10^-digits, by another basis and algorithm.

    I = sum (2l+1) (-i)^l T_l P_l gives (2l+1) T_l' = l T_{l-1} - (l+1) T_{l+1}. The spin-2 chain e_l is scaled so that
    its coefficients are rational too. The Taylor series of exp(tA) runs in integers. Every division loses less than
    one unit, which the rest of the series enlarges at most by e^(t|A|) in the maximum norm. Guard digits cover that."""
    nu, t, e = Fraction(nu), Fraction(t), L - 1  # e_l sits at e + l
    A = {(k, k): -nu for k in range(1, 2*L)}
    for l in range(1, L + 1):
        A[l, l - 1], A[l - 1, l] = Fraction(l, 2*l + 1), -Fraction(l, 2*l - 1)
    for l in range(3, L + 1):
        A[e + l, e + l - 1], A[e + l - 1, e + l] = Fraction(1, 2*l + 1), Fraction(4 - l*l, 2*l - 1)
    for row, sign in ((2, 1), (e + 2, -1)):  # source (T_2 - 6 e_2)/10
        for column, weight in ((2, 1), (e + 2, -6)):
            A[row, column] = A.get((row, column), 0) + sign*weight*nu/10
    growth = t*max(sum(abs(c) for (row, _), c in A.items() if row == k) for k in range(2*L))  # t|A|
    one = 10**(digits + 10 + int(growth/2))  # 10^(growth/2) exceeds e^growth, 10 digits for the number of divisions
    term = [one, 0, -one*Fraction(q)//5] + [0]*(2*L - 3)
    total, k = term, 0
    entries = [(row, column, (t*c).numerator, (t*c).denominator) for (row, column), c in A.items() if t*c]
    while any(abs(x) > 1 for x in term):
        k, last, term = k + 1, term, [0]*(2*L)
        for row, column, n, d in entries:
            term[row] += last[column]*n // (d*k)
        total = [x + y for x, y in zip(total, term)]
    return [Fraction(sign*isqrt(n*one*one)*total[at], one*one)
            for sign, n, at in ((1, 1, 0), (1, 3, 1), (-1, 5, 2), (-1, 30, e + 2))]


# Rust example of S25

def cargo(command, *target, text=None):
    """Standard output of a cargo command for one target of rodas5p-integrators, built from the sources in REPO.

    cargo25 is cargo with the resource limits of this host, but it always builds CARGO_CHECKOUT. Another checkout runs
    plain cargo, which writes to its own target directory or to CARGO_TARGET_DIR."""
    program = CARGO if REPO == CARGO_CHECKOUT and CARGO.exists() else "cargo"
    done = subprocess.run([program, command, "--offline", "--locked", "--profile", "measurement",
                           "-p", "rodas5p-integrators", *target], cwd=REPO, input=text, capture_output=True, text=True)
    require(done.returncode == 0, f"cargo {command} {' '.join(target)}\n{done.stdout[-3000:]}{done.stderr[-3000:]}")
    return done.stdout


def example(mode, cases):
    """Answers of `physics_s25 <mode>`, one line for each case. A case is a sequence of floats, sent as bit patterns."""
    text = "".join(" ".join(map(bits, case)) + "\n" for case in cases)
    out = cargo("run", "--example", "physics_s25", "--", mode, text=text).splitlines()
    require(len(out) == len(cases), f"{mode}: {len(out)} answers to {len(cases)} cases")
    return out


def bits(x):
    """Bit pattern of a binary64 number in hexadecimal."""
    return struct.pack(">d", x).hex()


def value(word):
    """Binary64 number of a bit pattern."""
    return struct.unpack(">d", bytes.fromhex(word))[0]


# Records

def hashes(paths):
    """{path: sha256} with repository-relative paths, absolute ones outside the repository."""
    out = {}
    for path in map(Path, paths):
        sha = ledger.digest(ledger.read(path))
        require(sha, f"{path} is missing")
        out[str(path.relative_to(REPO) if path.is_relative_to(REPO) else path)] = sha
    return out


def previous_receipt(step, repo=REPO, backup=BK):
    """previous_receipt entry for the step published last: its commit is HEAD and was read back from the remote."""
    sha, tree = (ledger.git(repo, "rev-parse", ref).decode().strip() for ref in ("HEAD", "HEAD^{tree}"))
    path = backup / step / sha / "push.tsv"
    data = ledger.read(path)
    require(data, f"{path} is missing, HEAD is not the published commit of {step}")
    name, _branch, *rest = data.decode().rstrip("\n").split("\t")
    require([name, *rest] == [step, sha, tree, sha], f"{path} contradicts HEAD")
    return {"id": step, "sha": sha, "tree": tree, "remote": sha,
            "receipt": str(path.relative_to(backup)), "sha256": ledger.digest(data)}


def environment():
    """Versions and settings that decide the last bits of a result."""
    blas = np.show_config(mode="dicts")["Build Dependencies"]["blas"]
    cpu = re.search(r"model name\s*:\s*(.*)", Path("/proc/cpuinfo").read_text())
    return {"cpu": cpu[1], "kernel": platform.release(), "python": platform.python_version(),
            **{name: version(name) for name in ("numpy", "scipy", "mpmath")},
            "blas": f"{blas['name']} {blas['version']}", "blas_threads": 1}


def raw(step, name, text=None):
    """raw entry of BK/raw/<step>/<name>. A given text is stored there first, but never for a committed step."""
    path = BK / "raw" / step / name
    if text is not None and not REPLAY:
        require(not (BK / step).exists(), f"{step} is committed and its raw files are evidence, use --replay")
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    return {"path": str(path.relative_to(BK)), "sha256": ledger.digest(ledger.read(path))}


def run_tests(step, *targets):
    """Test counts for the record from test_tools.py and cargo targets such as "--test name", and the raw entry of the
    cargo output."""
    unit = subprocess.run([sys.executable, HERE / "test_tools.py"], capture_output=True, text=True)
    require(unit.returncode == 0, f"test_tools.py: {unit.stderr[-2000:]}")
    counts = {f"python3 {S25}/test_tools.py": {"passed": int(re.search(r"Ran (\d+) tests", unit.stderr)[1]), "failed": 0}}
    log = ""
    for target in targets:
        out = cargo("test", *target.split(), "--", "--test-threads=1")
        command = f"cargo test --offline --locked --profile measurement -p rodas5p-integrators {target} -- --test-threads=1"
        counts[command] = dict(zip(("passed", "failed"), map(int, re.search(r"(\d+) passed; (\d+) failed", out).groups())))
        log += f"$ {command}\n{out}\n"
    return counts, raw(step, "cargo_test.log", log)


def csv_text(rows):
    """CSV with LF line ends. Floats keep their shortest exact decimal form."""
    out = io.StringIO()
    writer = csv.DictWriter(out, list(rows[0]), lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
    return out.getvalue()


def at_most(x, digits=3):
    """x as it is stated when it bounds something from above: rounded up to that many significant digits."""
    return float(Context(prec=digits, rounding=ROUND_CEILING).create_decimal(repr(float(x))))


def at_least(x, digits=3):
    """The same for a bound from below, rounded down."""
    return float(Context(prec=digits, rounding=ROUND_FLOOR).create_decimal(repr(float(x))))


def loose_numbers(text, record):
    """Numbers found by ledger.NUMBER which before and after do not contain. Counts and zeros must be recorded
    exactly, other values up to the rounding shown."""
    def walk(x):
        if isinstance(x, (dict, list)):
            for y in x.values() if isinstance(x, dict) else x:
                yield from walk(y)
        elif not isinstance(x, bool):
            try:
                yield abs(Decimal(x))
            except (InvalidOperation, TypeError):
                pass  # an ordinary text or null

    known = list(walk([record["before"], record["after"]]))

    def recorded(token):
        shown = Decimal(re.sub(r"10\^\{?([-+]?\d+)\}?", r"1e\1", token.replace("\u2212", "-")))
        if token.isdigit() or not shown:
            return shown in known
        unit = Decimal((0, (1,), shown.as_tuple().exponent))
        with localcontext(prec=1000):
            return any(value.quantize(unit) == shown for value in known)
    return [token for token in ledger.NUMBER.findall(text) if not recorded(token)]


def save(record, tables, previous=None):
    """Write tables and result.json of a step, or with --replay compare with the stored record.

    record lists further source and input paths, the tools, check.py and the note are added here.
    tables maps file names to rows. previous is the step published last, None only for S0."""
    step = record["id"]
    folder = HERE / "steps" / step
    files = {folder / name: csv_text(rows) for name, rows in tables.items()}
    own = [HERE/"lib25.py", HERE/"ledger.py", HERE/"test_tools.py", folder/"check.py", folder/"NOTE_KO.md"]
    record = {"schema": ledger.SCHEMA, **record,
              "sources": hashes([*own, *record["sources"]]), "inputs": hashes(record["inputs"]),
              "tables": {str(path.relative_to(REPO)): ledger.digest(text.encode()) for path, text in files.items()},
              "environment": environment() | record.get("environment", {})}
    record = json.loads(json.dumps(record, allow_nan=False))
    loose = loose_numbers((folder / "NOTE_KO.md").read_text(), record)
    require(not loose, f"NOTE_KO.md quotes numbers that are not recorded: {loose}")
    if REPLAY:
        old = json.loads((folder / "result.json").read_text())
        changed = [f"{part}.{key}" for part in ("before", "after", "tables") for key in old[part] | record[part]
                   if old[part].get(key) != record[part].get(key)]
        require(not changed, f"replay of {step} differs from the record in {changed}")
        print(f"replay ok: {step}, all recorded numbers and {len(files)} tables are identical")
        return
    receipt = previous_receipt(previous, REPO, BK) if previous else None
    head = ledger.git(REPO, "rev-parse", "HEAD").decode().strip()
    require(receipt or (step, head) == ("S0", BASE), f"{step} is published or lacks its predecessor, use --replay")
    record |= {"parent_sha": head, "previous_receipt": receipt}
    wrong = ledger.shape(step, record)
    require(not wrong, f"record of {step}: {wrong}")
    for path, text in files.items():
        path.write_text(text)
    (folder / "result.json").write_text(json.dumps(record, ensure_ascii=False, indent=1) + "\n")
    print(f"recorded: {step} {record['verdict']}, {len(files)} tables")
