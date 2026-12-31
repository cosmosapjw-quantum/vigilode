#!/usr/bin/env python3
"""S0: replay the stored S24 evidence from the base commit and fix the reference values of S25.

    python3 check.py            replay, compare, write the tables and result.json
    python3 check.py --replay   the same without writing, compare with the record

The native S24 output is read from the repository. No Rust code runs here.
"""
import ast
import contextlib
import csv
import io
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from decimal import Decimal
from fractions import Fraction
from functools import lru_cache
from math import factorial, prod, sqrt
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
import lib25 as lib
from lib25 import BASE, BK, REPO, S24, S24_CODE, ledger, require

import numpy as np
import verify as s24

IMPLEMENTATION = "1345d60e800def140f6ec0bb0e16f6f61c3e1ee8"  # S24 commit whose binary wrote the native tables
HANDOFF = BK.parent / "VigilODE_S25_Claude_Code_Handoff_KO.md"
RECOMPUTED = ("low_block.csv", "periodic_check.csv", "pulse_check.csv")  # reproduce.sh copies the other five tables
VERIFY = (S24 / "verify.py").read_text()
REPRODUCE = (S24 / "reproduce.sh").read_text()
LIMITS = {  # existing S24 tolerances, read from the code that applies them
    "polar": (VERIFY, r"\['relative_rms'\]\)<(\S+) for x in rows\),'angular'"),
    "impulse_gap": (VERIFY, r"check\(diff<(\S+) and mass<"),
    "impulse_sign": (VERIFY, r"a\.min\(\)>=([^,]+),'state or sign'"),
    "impulse_mass": (VERIFY, r"and mass<([^,]+),'semigroup accuracy'"),
    "density_mass": (VERIFY, r"\['relative_mass'\]\)<=(\S+) and"),
    "density_truncation": (VERIFY, r"\['truncation'\]\)<=(\S+) for"),
    "periodic_symbol": (VERIFY, r"check\(abs\(amp-a\)<(\S+) and"),
    "periodic_rms": (VERIFY, r"abs\(amp-np\.exp\(-\.4\*k\*k\)\)\)<([^,]+),'symbol'"),
    "periodic_mass": (VERIFY, r"\['mass_error'\]\)<([^,]+),'sign / mass'"),
    "temporal": (VERIFY, r"check\(time<(\S+) and defect<"),
    "ref_gap": (VERIFY, r"and defect<([^,]+),"),
    "bound_rel": (VERIFY, r"<(\S+)\*bound,'bound value'"),
    "closure_slack": (VERIFY, r"closure<=bound\+(\S+) and"),
    "total_slack": (VERIFY, r"total<=bound\+([^,]+),"),
    "refinement": (VERIFY, r"check\(both<([^,]+),"),
    "table_atol": (REPRODUCE, r"atol=([^,]+),"),
    "table_rtol": (REPRODUCE, r"rtol=([^)]+)\)"),
}
PRINTED = {  # rounded S24 values quoted by the handoff
    "polar_max": r"최대 상대 RMS 약 ([\d.e-]+)",
    "impulse_gap": r"반이산 해 최대차 약 ([\d.e-]+)",
    "periodic8": r"N=32에서 약 ([\d.e-]+)",
    "total_b0": r"고정 L=2에서 ([\d.e-]+)",
    "total_b1e7": r"절단 예산 1e-7에서 ([\d.e-]+)",
    "impulse_negative": r"충격 9건 음수 (\d+)건",
}
SHIFT = {"sphere": 9e-11, "E": 5e-11}  # changes of the native output below the S24 table tolerance
INSIDE, OUTSIDE = .9, 1.1  # shifts of native output in units of the limit that verify.py puts on it
DIGITS = 40  # of the solution that measures the rounding of the exponential
BUDGETS = {"b0": "0.0", "b1e4": "0.0001", "b1e7": "1e-07"}
READ, INDEPENDENT = "read from native output", "independent of native output"
COMPARED = "native output against independent solution"
SYMBOL = ("read from native output, confirmed by an independent Fourier symbol",
          "|value - error of the independent symbol| < limit", "periodic_rms", "symbol")
STATE = (COMPARED, "|native state - matrix exponential| < limit", "temporal", "integrator or Jones mismatch")
NONE = (INDEPENDENT, "none", None, "")
BASIS = {  # how verify.py obtains a value, its condition on the value, the limit, the label of the refusal
    "polar_max": (READ, "0 <= value < limit", "polar", "angular"),
    "impulse_min": (READ, "value >= limit", "impulse_sign", "state or sign"),
    "impulse_gap": (COMPARED, "value < limit", "impulse_gap", "semigroup accuracy"),
    "impulse_drift": (READ, "value <= limit", "density_mass", "density"),
    "periodic": SYMBOL, "periodic8": SYMBOL,
    "refinement": (READ, "value < limit", "refinement", "temporal refinement"),
    "temporal": (COMPARED, "value < limit", "temporal", "integrator or Jones mismatch"),
    "ref_gap": (INDEPENDENT, "value < limit", "ref_gap", "integrator or Jones mismatch"),
    "closure": (INDEPENDENT, "value <= bound + limit", "closure_slack", "closure failure"),
    "total": STATE, "E_error": STATE, "Q2_error": STATE, "closure_b0": NONE, "scalar_only": NONE,
}


def single(pattern, text):
    found = re.findall(pattern, text)
    require(len(found) == 1, f"{pattern} occurs {len(found)} times")
    return found[0]


def rows_of(data):
    return list(csv.DictReader(data.decode().splitlines()))


def basis_of(name):
    return BASIS[name if name in BASIS else name.rsplit("_", 1)[0]]


def flat(metrics):
    """Named reference values of metrics.json."""
    density, transport = metrics["density"], metrics["transport"]
    out = {"polar_max": metrics["polar_max"], "impulse_min": density["min"], "impulse_gap": density["gap"],
           "impulse_drift": density["drift"], **metrics["periodic"],
           "refinement": transport["refinement"], "ref_gap": transport["ref_gap"], "temporal": transport["temporal"],
           "scalar_only": transport["scalar_only_E_error"]}
    for tag, key in BUDGETS.items():
        out |= {f"{name}_{tag}": transport[key][name] for name in ("closure", "total", "E_error", "Q2_error")}
    return out


def replay(folder):
    """Run the unmodified reproduce.sh of a folder. Return exit code, log and produced files."""
    with tempfile.TemporaryDirectory() as tmp:
        done = subprocess.run(["bash", str(folder / "reproduce.sh")], env={**os.environ, "TMPDIR": tmp},
                              stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        files = {p.name: p.read_bytes() for p in Path(tmp).glob("*/*")}
        log = re.sub(rf"{re.escape(tmp)}/\S+", "WORK", done.stdout)
        return done.returncode, f"{log}exit {done.returncode}\n", files


def value_cells(rows, limit):
    """(row, column, unseen) of every compared number. Unseen: S24's comparison cannot tell it from zero."""
    skip = ast.literal_eval(single(r"if key in (\[.*?\]):raise", REPRODUCE)) + ["rhs", "iters", "kernel"]
    return [(row, key, bool(float(text) and np.isclose(float(text), 0., atol=limit["table_atol"], rtol=limit["table_rtol"])))
            for row in rows for key, text in row.items() if key not in skip and text]


def compare(folder, log, new, limit):
    """Tables which S24 calls matched, with byte identity (Git stores them with LF) and cells it cannot tell from zero."""
    out = []
    for name, count in re.findall(r"^matched (\S+) (\d+)$", log, re.M):
        stored = (folder / "results" / name).read_bytes()
        cells = value_cells(rows_of(stored), limit)
        out.append(dict(table=name, rows=int(count), origin="recomputed" if name in RECOMPUTED else "copy of the stored table",
                        byte_identical=stored == new[name].replace(b"\r\n", b"\n"), value_cells=len(cells),
                        unseen_by_table_comparison=sum(unseen for *_, unseen in cells)))
    return out


def erased(limit):
    """Stored results with 0 for every value which the S24 comparison cannot see, and empty metrics."""
    zeroed, files = 0, {"metrics.json": "{}\n"}
    for name in RECOMPUTED:
        rows = rows_of((S24 / "results" / name).read_bytes())
        for row, key, unseen in value_cells(rows, limit):
            if unseen:
                row[key], zeroed = "0.0", zeroed + 1
        files[name] = lib.csv_text(rows)
    return zeroed, files


def shifted():
    """Native tables with a larger error on the sphere and a shifted polarised monopole E."""
    sphere, polarised = (rows_of((S24 / "results" / name).read_bytes()) for name in ("polar.csv", "thomson.csv"))
    for row in sphere:
        row["relative_rms"] = repr(SHIFT["sphere"])
    for row in polarised:
        row["E"] = repr(float(row["E"]) + SHIFT["E"])
    return {"polar.csv": lib.csv_text(sphere), "thomson.csv": lib.csv_text(polarised)}


def damaged_replay(files, limit):
    """Unmodified S24 replay on a copy in which some result files are replaced and the manifest is refreshed."""
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp) / "a/b/c" / S24.name  # reproduce.sh looks three levels up for the repository
        shutil.copytree(S24, folder)
        manifest = folder / "results/SHA256SUMS"
        for name, text in files.items():
            path = folder / "results" / name
            sums = manifest.read_text().replace(ledger.digest(path.read_bytes()), ledger.digest(text.encode()))
            manifest.write_text(sums)
            path.write_text(text)
        code, log, new = replay(folder)
        tables = compare(folder, log, new, limit)
        require(code == 0 and len(tables) == 8, "S24 refuses the damaged copy, its comparison is not blind")
        return log, new, tables


def native_cells(files):
    """Native cells behind every reference value that depends on them: {name: [(file, place, column, weight)]}."""
    def top(name, key, **fixed):
        rows = rows_of(files[name])
        return max((i for i, row in enumerate(rows) if all(row[k] == v for k, v in fixed.items())),
                   key=lambda i: float(rows[i][key]))

    def field(key, sign):
        rows = rows_of(files["pulse_check.csv"])
        return "positive_{g}_{n}.bin".format(**max(rows, key=lambda row: sign*float(row[key])))

    fine = top("low_block.csv", "temporal", p="12")  # its partner with p = 10 is the row before
    worst, lowest = field("oracle_gap", 1), field("minimum", -1)
    out = {"polar_max": [("polar.csv", top("polar.csv", "relative_rms"), "relative_rms", 1)],
           "impulse_min": [(lowest, int(np.frombuffer(files[lowest]).argmin()), None, 1)],
           "impulse_gap": [(worst, 0, None, 1), (worst, 1, None, -1)],  # neighbours of equal weight keep the mass
           "impulse_drift": [("positive.csv", top("positive.csv", "relative_mass"), "relative_mass", 1)],
           "refinement": [("thomson.csv", fine, "E", .5), ("thomson.csv", fine - 1, "E", -.5)],
           "temporal": [("thomson.csv", top("low_block.csv", "temporal"), "E", 1)]}  # the rows of both tables correspond
    for name in ("periodic", "periodic8"):
        out[name] = [(f"{name}.csv", top(f"{name}.csv", "relative_rms", n="32", k="1"), "relative_rms", 1)]
    for tag, budget in BUDGETS.items():
        for name, column in (("total", "E"), ("E_error", "E"), ("Q2_error", "Q2")):
            out[f"{name}_{tag}"] = [("thomson.csv", top("low_block.csv", name, p="10", budget=budget), column, 1)]
    return out


def moved(files, cells, shift):
    """Copy of the native files in which every given cell moves by weight * shift."""
    out = dict(files)
    for name, place, column, weight in cells:
        if column:
            rows = rows_of(out[name])
            rows[place][column] = repr(float(rows[place][column]) + weight*shift)
            out[name] = lib.csv_text(rows).encode()
        else:
            field = np.frombuffer(out[name]).copy()
            field[place] += weight*shift
            out[name] = field.tobytes()
    return out


def refusal(files):
    """Message with which verify.py refuses this native output, empty if it accepts."""
    with tempfile.TemporaryDirectory() as tmp, contextlib.redirect_stdout(io.StringIO()):
        for name, data in files.items():
            (Path(tmp) / name).write_bytes(data)
        try:
            s24.audit(Path(tmp))
        except ValueError as error:
            return str(error)
    return ""


def conditions_bind(files, limit):
    """BASIS states the condition that really binds: verify.py accepts a shift just inside and refuses one just outside."""
    cells = native_cells(files)
    pure = {name: lru_cache(maxsize=None)(getattr(s24, name)) for name in ("oracle4", "projected", "pulse")}
    with mock.patch.multiple(s24, **pure):  # only for speed
        for name, places in cells.items():
            _, condition, key, label = basis_of(name)
            signs = (1, -1) if condition.startswith("|") else (1,)
            outside = [sign*OUTSIDE*limit[key] for sign in signs] if limit[key] else [-1e-300]  # limit 0: the sign
            for shift in [sign*INSIDE*limit[key] for sign in signs]:
                require(not refusal(moved(files, places, shift)), f"verify.py refuses {name} moved by {shift}")
            for shift in outside:
                require(label in refusal(moved(files, places, shift)), f"verify.py accepts {name} moved by {shift}")
    return len(cells)


def library_against_s24(limit):
    """Exact order and bound, generator, closure error and rounding of lib25 on the 24 S24 conditions and three budgets."""
    def distance(a, b):
        return sqrt(sum((Fraction(x) - Fraction(y))**2 for x, y in zip(a, b)))

    out, full = [], {}
    native = {tuple(float(r[k]) for k in ("t", "nu", "q", "budget")): r["bound"]
              for r in rows_of((S24 / "results/thomson.csv").read_bytes())}
    for r in rows_of((S24 / "results/low_block.csv").read_bytes()):
        if r["p"] != "10":
            continue
        t, nu, L, q, budget = int(r["t"]), int(r["nu"]), int(r["L"]), Fraction(r["q"]), Fraction(r["budget"])
        exact = lib.evolve(L, nu, t, float(q))
        closure = float(np.linalg.norm(exact - lib.oracle4(t, nu, float(q), 120)))
        norm_sq, precise = 1 + q*q/5, lib.precise(L, nu, t, q, DIGITS)
        if (t, nu, q) not in full:  # the untruncated solution up to a closure bound of 1e-30
            full[t, nu, q] = lib.precise(lib.first_order(t, nu, norm_sq, 0, Fraction(1, 10**30)), nu, t, q, DIGITS)
        row = dict(t=t, nu=nu, q=float(q), budget=float(budget), L=L, L_exact="", bound_exact="", bound_rel_gap="",
                   distance="", closure=closure, closure_gap=abs(closure - float(r["closure"])),
                   evolve_gap=float(np.linalg.norm(exact - s24.projected(L, nu, t, float(q)))),
                   evolve_rounding=distance(exact, precise), closure_precise=distance(precise, full[t, nu, q]))
        if budget:
            square = norm_sq * lib.closure_gain(L, t, nu)**2
            require(square == s24.bound_sq(L, nu, t), f"exact bound differs from S24 at {t, nu, L}")
            bound = sqrt(square)
            ratios = [sqrt(norm_sq * lib.closure_gain(k, t, nu)**2 / budget**2) for k in range(2, L + 1)]
            row |= dict(L_exact=lib.first_order(t, nu, norm_sq, 0, budget), bound_exact=bound,
                        bound_rel_gap=abs(float(native[t, nu, float(q), float(budget)])/bound - 1),
                        distance=min(abs(ratio - 1) for ratio in ratios))  # closest candidate to the budget, relative
            require(row["L_exact"] == L, f"exact order differs from S24 at {row}")
            require(row["bound_rel_gap"] < limit["bound_rel"], f"bound of thomson.rs at {row}")
            require(closure <= bound, f"closure error above its bound at {row}")  # S24 allows a slack of 1e-10
        require(max(row["evolve_gap"], row["closure_gap"]) < limit["ref_gap"], f"lib25 differs from S24 at {row}")
        require(max(row["evolve_rounding"], abs(closure - row["closure_precise"])) < limit["ref_gap"], f"rounding at {row}")
        out.append(row)
    return out


def odd_factorial(n):
    return prod(range(n, 0, -2))


def main():
    files = lib.check_s24()
    require(ledger.git(REPO, "diff", "--name-only", IMPLEMENTATION, BASE, "--", "crates", "Cargo.toml", "Cargo.lock",
                       "rust-toolchain.toml", "fixtures") == b"", "native sources changed after the S24 implementation commit")
    limit = {name: float(single(pattern, text)) for name, (text, pattern) in LIMITS.items()}
    handoff = HANDOFF.read_text()
    printed = {name: single(pattern, handoff) for name, pattern in PRINTED.items()}

    zeroed, files_erased = erased(limit)
    damaged_log, _, damaged = damaged_replay(files_erased, limit)
    shifted_log, shifted_new, _ = damaged_replay(shifted(), limit)
    raw = [lib.raw("S0", "damaged_replay.log", damaged_log), lib.raw("S0", "shifted_replay.log", shifted_log)]
    refused = [t["table"] for t in damaged if not t["byte_identical"]]
    require(refused == list(RECOMPUTED), "byte comparison must refuse exactly the damaged tables")

    code, log, new = replay(S24)
    raw += [lib.raw("S0", "replay.log", log)]
    require(code == 0, "reproduce.sh failed, see BK/raw/S0/replay.log")
    require(log == damaged_log, "the S24 output tells the damaged copy from the original")
    tables = compare(S24, log, new, limit)
    stored = (S24 / "results/metrics.json").read_bytes()
    require(len(tables) == 8 and all(t["byte_identical"] for t in tables) and new["metrics.json"] == stored,
            "no byte identity: classify the environment, then judge with the S24 tolerances")
    require(shifted_new["metrics.json"] != stored, "byte comparison must refuse the shifted native output")
    before, after = flat(json.loads(stored)), flat(json.loads(new["metrics.json"]))

    references = []
    for name, value in after.items():
        basis, condition, key, label = basis_of(name)
        units = ""
        if name in printed:
            unit = Decimal((0, (1,), Decimal(printed[name]).as_tuple().exponent))
            units = float((Decimal(printed[name]) - Decimal(value)) / unit)
            require(abs(units) < 1, f"handoff value of {name} is off by {units} units of its last digit")
        references.append(dict(name=name, value=value, basis=basis, s24_condition=condition,
                               s24_limit=limit[key] if key else "", s24_refusal=label,
                               unseen_by_table_comparison=0 < value <= limit["table_atol"],
                               handoff=printed.get(name, ""), handoff_minus_value_in_last_digits=units))
    shifted_values = conditions_bind(new, limit)
    small = {r["name"]: r["s24_limit"]/r["value"] for r in references if r["unseen_by_table_comparison"]}
    guarded = small.pop("periodic8")  # the only small value whose limit is below the value itself
    require(guarded < 1 < min(small.values()), f"limits in units of the small values: {guarded}, {small}")
    rounded_up = [r["name"] for r in references if r["handoff"] and abs(r["handoff_minus_value_in_last_digits"]) > .5]
    require(rounded_up == ["total_b1e7"], f"handoff values that are no nearest rounding: {rounded_up}")
    impulses = rows_of(new["pulse_check.csv"])
    negative = sum(float(r["minimum"]) < 0 for r in impulses)
    require(len(impulses) == 9 and negative == int(printed["impulse_negative"]), "sign of the impulse fields")

    library = library_against_s24(limit)
    for L in range(2, 65):  # independent closed form of the link product
        closed = Fraction(45*factorial(L + 1)**2, 4*odd_factorial(2*L + 1)*odd_factorial(2*L + 3))
        require(lib.link_product(L) == closed, f"closed form of B_{L}")

    command = "python3 research/vigilode_physics/s25/test_tools.py"
    unit_tests = subprocess.run(command.split(), cwd=REPO, capture_output=True, text=True)
    require(unit_tests.returncode == 0, f"test_tools.py: {unit_tests.stderr[-2000:]}")
    count = int(single(r"Ran (\d+) tests", unit_tests.stderr))
    raw += [lib.raw("S0", name) for name in ("sha256_check.log", "reproduce.log", "cargo_warm.log")]
    warm = (ledger.read(BK / "raw/S0/cargo_warm.log") or b"").decode()
    target = re.search(r"^(/\S+) pins", warm, re.M)
    require(lib.REPLAY or target and warm.count("\nexit 0\n") == 2, "build cache was not warmed")

    copied = [t for t in tables if t["table"] not in RECOMPUTED]
    precise = max(r["closure_precise"] for r in library if r["budget"] == 1e-7)
    before |= {"limit": limit, "handoff": printed, "damaged": {"zeroed": zeroed, "matched": len(damaged), **SHIFT},
               "shift": {"inside": INSIDE, "outside": OUTSIDE}}
    after |= {
        "damaged": {"refused": len(refused), "copies": 2}, "impulse_negative": negative, "manifest_files": files,
        "budget": {"coarse": 1e-4, "fine": 1e-7},
        "fields": {"sphere": len(rows_of(new["polar.csv"])), "impulse": len(impulses)},
        "jones_nodes": sorted(int(n) for n in re.findall(r"oracle4\(t,nu,q,(\d+)\)", VERIFY)),
        "tables": {"matched": len(tables), "recomputed": len(RECOMPUTED), "copied": len(copied),
                   "native_rows": sum(t["rows"] for t in copied),
                   "cells": sum(t["value_cells"] for t in tables if t not in copied)},
        "references": len(references), "conditions": {
            "shifted": shifted_values, "none": sum(r["s24_condition"] == "none" for r in references)},
        "small": {"references": len(small) + 1, "guarded_percent": round(100*guarded), "others": len(small),
                  "others_least_ratio": min(small.values())},
        "handoff_units": {r["name"]: r["handoff_minus_value_in_last_digits"] for r in references if r["handoff"]},
        "lib": {"conditions": len({(r["t"], r["nu"], r["q"]) for r in library}),
                "orders": sum(r["L_exact"] != "" for r in library),
                "bound_rel_gap": max(r["bound_rel_gap"] or 0. for r in library),
                "distance": min(r["distance"] for r in library if r["distance"] != ""),
                "evolve_gap": max(r["evolve_gap"] for r in library), "closure_gap": max(r["closure_gap"] for r in library),
                "digits": DIGITS, "rounding": max(r["evolve_rounding"] for r in library),
                "closure_rounding": max(abs(r["closure"] - r["closure_precise"]) for r in library),
                "closure_b1e7": precise, "closure_b1e7_relative": abs(after["closure_b1e7"]/precise - 1)}}
    record = dict(
        id="S0",
        title_ko="S24 저장 근거의 재생과 S25 공용 검산기",
        question_ko="저장된 S24 근거가 공개된 기준 커밋에서 재생되는가? 어떤 값을 S25의 정확한 회귀 기준으로 쓸 수 있는가?",
        hypotheses_ko=[
            "자료와 검산 코드가 기준 커밋 그대로여서 다시 계산한 결과가 바이트까지 같다.",
            "라이브러리나 스레드 환경이 달라 허용오차 안에서만 같다.",
            "자료나 검산 코드가 바뀌어 해시 또는 표가 맞지 않는다."],
        variable_ko="작업트리와 실행 시점. S24 작업트리에서 저장한 결과를 S25 작업트리에서 다시 계산한다. 음성 대조에서는 저장된 "
                    "작은 값만 바꾼다.",
        fixed_ko="기준 커밋의 저장 자료와 S24 검산 코드, 단일 스레드 BLAS, 라이브러리 버전.",
        norm_ko="편광은 정규화한 저차 네 좌표의 2-노름이고 단위는 초기 단극자 진폭이다. 구면은 초기장 대비 면적 가중 상대 RMS, "
                "충격은 단위 충격에 대한 셀 밀도의 최대 절대차, 주기 모드는 초기 섭동 대비 상대 RMS다.",
        criterion_ko="파일 해시는 모두 같아야 한다. S24의 표 대조(절대 {before.limit.table_atol:g}, 상대 {before.limit.table_rtol:g})는 "
                     "그대로 통과해야 한다. 정확한 기준값으로 부르려면 metrics.json과 다시 계산한 표가 바이트까지 같아야 한다. "
                     "인계문의 반올림값은 인쇄된 마지막 자리보다 세밀한 정보가 없으므로 그 자리 한 단위 안인지만 본다. lib25는 S24 "
                     "검산의 기존 한계(상계 상대 {before.limit.bound_rel:g}, 기준해 {before.limit.ref_gap:g})로 판정한다.",
        on_failure_ko="해시나 표가 어긋나면 기록하지 않고 자료 변경으로 조사한다. 바이트만 다르고 허용오차 안이면 환경 차이로 "
                      "분류하고 정확한 기준이라는 판정을 내리지 않는다.",
        sources=[lib.HERE / "README_KO.md"],
        inputs=[*sorted(S24_CODE.glob("*.rs")),
                *(S24 / name for name in ("verify.py", "jones.py", "reproduce.sh", "results/SHA256SUMS")), HANDOFF],
        raw=raw,
        commands=["python3 research/vigilode_physics/s25/steps/S0/check.py",
                  "bash research/vigilode_physics/20261231_s24/reproduce.sh", command,
                  *re.findall(r"^\+ (.*)$", warm, re.M),
                  "python3 research/vigilode_physics/s25/ledger.py",
                  "python3 research/vigilode_physics/s25/ledger.py --check"],
        environment={"cargo_target": target[1] if target else None},
        before=before,
        after=after,
        reference_ko="편광 벡터 내적을 제곱한 Jones 방향 적분, 같은 차수의 행렬지수, 구면 자오 연산자의 행렬지수, 모멘트 방정식에서 "
                     "얻은 Fourier 승수. native 적분기와 다른 Python 코드다. 행렬지수의 반올림은 다른 기저에서 정수로 계산한 Taylor "
                     "급수로 잰다.",
        change_ko="Rust 변경 없음. 바이트 대조를 더한 S0 재생 검사, 공용 검산기 lib25.py, 원장 ledger.py, 음성 대조 test_tools.py를 "
                  "추가했다.",
        failures_ko={"S0-1": "S24 reproduce.sh는 metrics.json을 비우고 0이 아닌 표 값 {before.damaged.zeroed}개를 0으로 바꾼 저장본에도 "
                             "표 {before.damaged.matched}개가 모두 일치한다고 답한다.",
                     "S0-2": "S24 검산은 native 표의 구면 상대 RMS를 모두 {before.damaged.sphere:g}로 바꾸고 편광의 E를 "
                             "{before.damaged.E:g}만큼 옮긴 저장본도 통과시킨다."},
        resolved=["S0-1", "S0-2"],
        corrections_ko=[
            "인계문의 전체 오차 {before.handoff.total_b1e7}(예산 {after.budget.fine:g})는 저장값의 최근접 반올림 "
            "{after.total_b1e7:.5e}가 아니라 올림한 표기다. 회귀에는 저장값 {after.total_b1e7!r}를 쓴다.",
            "게시 전 첫 판은 주기 모드 두 값에 S24 한계가 없다고 적고, {before.limit.table_atol:g}보다 작은 값에는 모두 별도 "
            "허용오차가 필요하다고 했다. 실제로 verify.py는 두 값을 독립 Fourier 승수의 오차와 {before.limit.periodic_rms:g} "
            "이내인지 비교하며, 이 때문에 8차 값에서는 {after.small.guarded_percent}%가 넘는 변화가 거부된다. 편광 오차와 절단 "
            "오차, 충격 최솟값에 걸린 조건도 빠져 있었다.",
            "게시 전 첫 판은 표 대조 {after.tables.matched}개를 모두 시험 수에 넣었다. 그중 {after.tables.copied}개는 사본을 "
            "자기 자신과 비교한 것이어서 뺐다.",
            "게시 전 첫 판의 README는 노트의 숫자가 모두 확인된다고 읽혔다. 검사는 자주 쓰는 표기만 찾는다. 찾는 표기를 늘리고 "
            "한계를 적었다."],
        discarded_ko=[
            "환경 차이 때문에 허용오차 안에서만 같다는 가설. 이 호스트의 단일 스레드 실행에서는 바이트까지 같았다.",
            "자료나 검산 코드가 바뀌었다는 가설. S24 파일은 기준 커밋과 같고 저장 결과 {after.manifest_files}개는 해시 목록과 같았다."],
        evidence={
            "proof": "없음. S24의 상계 증명은 이 단계에서 다시 검토하지 않았다.",
            "independent_numerics": "저장된 native 상태를 Jones 적분, 행렬지수, Fourier 승수와 다시 비교했다. lib25의 행렬지수는 "
                                    "다른 기저의 {after.lib.digits}자리 급수와 {after.lib.rounding:.1e} 이내로 같다. 구면 값은 "
                                    "저장 표에서 읽은 것이므로 여기에 들지 않는다.",
            "implementation_regression": "lib25의 정확 판정이 S24 차수 {after.lib.orders}건을 모두 재현했다. 생성자의 결과는 S24 검산과 "
                                         "{after.lib.evolve_gap:.1e} 이내로 같다. 둘은 같은 행렬을 같은 scipy 함수로 계산하므로 "
                                         "이 일치는 정확도를 말해 주지 않는다. 도구 시험은 모두 통과했다.",
            "real_input": "없음. 실제 BRR 입력을 쓰지 않았다."},
        tests={"bash research/vigilode_physics/20261231_s24/reproduce.sh": {"passed": len(tables) - len(copied), "failed": 0},
               command: {"passed": count, "failed": 0}},
        verdict="PASS_SCOPED",
        scope_ko="저장된 native 출력 {after.tables.native_rows}행을 다시 검산한 결과다. Rust 적분기를 새로 실행하지 않았다. 표 "
                 "{after.tables.copied}개는 저장본을 복사해 대조하므로 일치가 자명하며 시험 수에 넣지 않았다. 바이트 동일성은 이 "
                 "호스트의 단일 스레드 환경에서만 확인했다. 기준값의 모든 자리가 참값인 것은 아니다. 예산 {after.budget.fine:g}의 "
                 "절단 오차는 {after.lib.digits}자리 계산과 상대 {after.lib.closure_b1e7_relative:.1e}만큼 다르다.",
        headline_ko="S24 저장 근거가 기준 커밋에서 재생된다. 표 {after.tables.matched}개가 일치하고, 다시 계산한 표 "
                    "{after.tables.recomputed}개와 metrics.json은 바이트까지 같다. 편광 저차 전체 오차의 최댓값은 고정 L=2에서 "
                    "{after.total_b0:.5f}, 예산 {after.budget.fine:g}에서 {after.total_b1e7:.5e}다.",
        delta_ko="기준값 {after.references}개는 저장값과 재생값이 모두 같다(충격 {before.impulse_gap:.3e} → {after.impulse_gap:.3e}, "
                 "편광 {before.total_b1e7:.3e} → {after.total_b1e7:.3e}). 작은 값을 바꾼 저장본 {after.damaged.copies}벌은 S24 검산을 "
                 "통과했으나 S25의 바이트 대조는 모두 거부한다.",
        next={"id": "A1",
              "experiment_ko": "thomson.rs::choose가 고른 차수를 판정 경계에서 정확 유리수 상계와 비교해 과소 인증과 보수적 거부를 "
                               "나눈다. 아래 스크립트는 A1에서 작성한다.",
              "command": "python3 research/vigilode_physics/s25/steps/A1/check.py"})
    lib.save(record, {"tables.csv": tables, "references.csv": references, "lib_vs_s24.csv": library})


if __name__ == "__main__":
    main()
