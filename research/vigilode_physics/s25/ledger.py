#!/usr/bin/env python3
"""Ledger of the S25 steps.

    python3 ledger.py          build STATUS_KO.md from steps/*/result.json
    python3 ledger.py --check  verify records, hashes, receipts and STATUS_KO.md

Texts (fields *_ko, evidence) take every decimal number and every count from their own record through
str.format placeholders such as {after.gap:.3e}. NUMBER finds the usual typed forms, not every one. A commit
cannot contain its own SHA, so the next step stores it in previous_receipt. Files of older steps are compared
with the blobs of that commit, files of the newest step with the worktree. The folder of a published step must
stay as committed, shared tools may change. failures_ko maps a key to a counterexample, which stays open until
a step lists the key in resolved. Standard library only.
"""
import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path
from types import SimpleNamespace

REPO = Path(__file__).resolve().parents[3]
BK = Path("/home/cosmosapjw/vigilode-preserved/physics-s25")
BASE = "75f81d6fe714bf58084f72ff7a03ad4576cca87e"
S25 = "research/vigilode_physics/s25"
SCHEMA = "vigilode.s25.step.v1"
VERDICTS = ("PASS_SCOPED", "PARTIAL", "FAIL_REPRODUCED", "BLOCKED", "NOT_RUN")
FIELDS = {
    str: "schema id title_ko question_ko variable_ko fixed_ko norm_ko criterion_ko on_failure_ko parent_sha "
         "reference_ko change_ko verdict scope_ko headline_ko delta_ko",
    list: "hypotheses_ko raw commands corrections_ko discarded_ko resolved",
    dict: "sources inputs tables environment before after failures_ko evidence tests next",
}
MAY_BE_EMPTY = set("raw corrections_ko discarded_ko resolved inputs tables before failures_ko".split())
EVIDENCE = {"proof", "independent_numerics", "implementation_regression", "real_input"}
RECEIPT = {"id", "sha", "tree", "remote", "receipt", "sha256"}
NEXT = {"id", "experiment_ko", "command"}
STEP = re.compile(r"([SA-F])(\d+)([a-z]?)")
COUNTER = r"(?:[개건행칸점회장배벌종번쌍곳줄열초분%]|조건|가지|단계|시간|자리|(?:[kKMGT]i?B|ms|s)\b)"
NUMBER = re.compile(  # heuristic: "L=2 행", an order such as "8차", versions and hashes are names
    r"(?<![\w.])(?:"
    r"\d*\.\d+(?:[eE][-+\u2212]?\d+)?(?!\d|\.\d)|\d+[eE](?:[-+\u2212]\d+|\d+(?!\w))"  # decimals, also before a unit
    r"|10\^(?:\{[-+\u2212]?\d+\}|[-+\u2212]?\d+)"  # powers of ten
    rf"|\d+(?={COUNTER})|(?<!=)\d+(?=\s{COUNTER}))",  # counts, also directly after "=" as in "p=7배"
    re.ASCII)


def rank(name):
    """Sort key: S0, A1, A3, A3a, A10, B1, ..., F2."""
    letter, number, suffix = STEP.fullmatch(name).groups()
    return "SABCDEF".index(letter), int(number), suffix


def git(repo, *args):
    """Output of a read-only git command, None if it fails."""
    done = subprocess.run(["git", "--no-optional-locks", "-C", str(repo), *args], capture_output=True)
    return done.stdout if done.returncode == 0 else None


def read(path):
    return path.read_bytes() if path.is_file() else None


def digest(data):
    return None if data is None else hashlib.sha256(data).hexdigest()


def texts(record):
    """Yield (field, text) for everything a reader sees."""
    for key, value in record.items():
        if key == "next":
            yield "next.experiment_ko", value["experiment_ko"]
        elif key.endswith("_ko") or key == "evidence":
            pairs = value.items() if isinstance(value, dict) else enumerate(value) if isinstance(value, list) else [("", value)]
            yield from ((f"{key}.{k}".rstrip("."), text) for k, text in pairs)


def values(record):
    """Record as attributes for str.format. A null is no value."""
    def space(pairs):
        return SimpleNamespace(**{k: v for k, v in pairs.items() if v is not None})
    return vars(json.loads(json.dumps(record), object_hook=space))


def shape(name, r):
    """Defects of one record that need no other file."""
    optional = MAY_BE_EMPTY | ({"after", "tests"} if r.get("verdict") in ("BLOCKED", "NOT_RUN") else set())
    wrong = [f"{key}: missing, empty or not a {kind.__name__}" for kind, keys in FIELDS.items() for key in keys.split()
             if not isinstance(r.get(key), kind) or not (r[key] or key in optional)]
    if "previous_receipt" not in r:
        wrong.append("previous_receipt: missing")
    if wrong:
        return wrong
    if r["schema"] != SCHEMA or r["id"] != name or not STEP.fullmatch(name):
        wrong.append("schema or id: unknown or different from the folder name")
    if r["verdict"] not in VERDICTS:
        wrong.append(f"verdict: {r['verdict']} is not one of {', '.join(VERDICTS)}")
    for key, need in (("evidence", EVIDENCE), ("next", NEXT), ("previous_receipt", RECEIPT)):
        part = r[key]
        if part is not None and not (set(part) == need and all(isinstance(v, str) and v for v in part.values())):
            wrong.append(f"{key}: needs non-empty {', '.join(sorted(need))}")
    if not {f"{S25}/steps/{name}/{file}" for file in ("check.py", "NOTE_KO.md")} <= set(r["sources"]):
        wrong.append("sources: needs check.py and NOTE_KO.md of the step")
    if any(set(e) != {"path", "sha256"} for e in r["raw"]):
        wrong.append("raw: needs path and sha256")
    elif None in [*r["sources"].values(), *r["inputs"].values(), *r["tables"].values(), *(e["sha256"] for e in r["raw"])]:
        wrong.append("a hash is null, so the file was missing when the step was recorded")
    passed, failed = ([t.get(k) for t in r["tests"].values()] for k in ("passed", "failed"))
    if any(type(n) is not int or n < 0 for n in passed + failed):
        wrong.append("tests: needs counts passed and failed")
    elif r["verdict"] == "PASS_SCOPED" and (any(failed) or not any(passed)):
        wrong.append("verdict: PASS_SCOPED with a failed test or without a passed one")
    if wrong:
        return wrong
    known = values(r)
    for field, text in texts(r):
        if not isinstance(text, str) or not text.strip():
            wrong.append(f"{field}: not a text")
            continue
        try:
            text.format(**known)
        except (KeyError, IndexError, AttributeError, ValueError, TypeError) as e:
            wrong.append(f"{field}: placeholder without a usable value ({type(e).__name__}: {e})")
        if literal := NUMBER.findall(re.sub(r"\{[^{}]*\}", "", text)):
            wrong.append(f"{field}: literal number {', '.join(literal)}, use a placeholder")
    return wrong


def audit(repo, backup, base):
    """Return records in step order, commits of published steps, defects, number of unchecked external files."""
    records, commits, wrong, unchecked = {}, {}, [], 0
    for folder in sorted((repo / S25 / "steps").glob("[!.]*")):
        try:
            r = json.loads((folder / "result.json").read_text())
        except (OSError, ValueError) as e:
            wrong.append(f"{folder.name}: result.json: {e}")
            continue
        wrong += [f"{folder.name}: {w}" for w in shape(folder.name, r)]
        records[folder.name] = r
    if wrong or not records:
        return records, commits, wrong or ["no steps"], unchecked
    records = {name: records[name] for name in sorted(records, key=rank)}

    for name, r in records.items():
        receipt = r["previous_receipt"]
        if receipt is None:
            if name != "S0" or r["parent_sha"] != base:
                wrong.append(f"{name}: previous_receipt: only S0 on {base[:9]} may have none")
        elif receipt["id"] not in records or receipt["id"] in commits:
            wrong.append(f"{name}: previous_receipt: {receipt['id']} is unknown or has two successors")
        elif not r["parent_sha"] == receipt["sha"] == receipt["remote"]:
            wrong.append(f"{name}: previous_receipt: parent, commit and remote differ")
        else:
            commits[receipt["id"]] = receipt["sha"]
    if len(records) != len(commits) + 1:
        wrong.append("previous_receipt: the steps do not form one chain")

    failures = [key for r in records.values() for key in r["failures_ko"]]
    if len(failures) != len(set(failures)):
        wrong.append("failures_ko: a key is used twice")
    for name, r in records.items():
        wrong += [f"{name}: resolved: unknown key {key}" for key in r["resolved"] if key not in failures]
        at = commits.get(name)
        outside = [(backup / e["path"], e["sha256"]) for e in r["raw"]]
        for path, sha in [*r["sources"].items(), *r["inputs"].items(), *r["tables"].items()]:
            if path.startswith("/"):
                outside.append((Path(path), sha))
            elif digest(git(repo, "cat-file", "blob", f"{at}:{path}") if at else read(repo / path)) != sha:
                wrong.append(f"{name}: {path}: hash differs from {'commit ' + at[:9] if at else 'the worktree'}")
        if at:
            own = [path for path in r["sources"] if path.startswith(f"{S25}/steps/{name}/")]
            for path in [*own, *r["tables"], f"{S25}/steps/{name}/result.json"]:
                if read(repo / path) != git(repo, "cat-file", "blob", f"{at}:{path}"):
                    wrong.append(f"{name}: {path}: published record was changed")
            if git(repo, "rev-parse", f"{at}^") != f"{r['parent_sha']}\n".encode():
                wrong.append(f"{name}: parent_sha is not the parent of {at[:9]}")
        elif git(repo, "merge-base", "--is-ancestor", r["parent_sha"], "HEAD") is None:
            wrong.append(f"{name}: parent_sha is not an ancestor of HEAD")
        if receipt := r["previous_receipt"]:
            outside.append((backup / receipt["receipt"], receipt["sha256"]))
            if git(repo, "rev-parse", f"{receipt['sha']}^{{tree}}") != f"{receipt['tree']}\n".encode():
                wrong.append(f"{name}: previous_receipt: tree does not belong to the commit")
        if backup.is_dir():
            wrong += [f"{name}: {path}: missing or changed" for path, sha in outside if digest(read(path)) != sha]
        else:
            unchecked += len(outside)
    return records, commits, wrong, unchecked


def render(repo, records, commits):
    """STATUS_KO.md as text. The digests make it stale after any change of a record, not only of a shown number."""
    def cell(text):
        return text.replace("|", "\\|").replace("\n", " ")

    def listing(items):
        return [f"- {item}" for item in items] or ["없음."]

    known = {name: values(r) for name, r in records.items()}
    say = {name: lambda text, name=name: text.format(**known[name]) for name in records}
    newest = next(name for name in records if name not in commits)
    solved = {key for r in records.values() for key in r["resolved"]}
    digests = " ".join(f"{name}:{digest(read(repo / S25 / 'steps' / name / 'result.json'))[:16]}" for name in records)
    out = ["# S25 현황", "", "`ledger.py`가 `steps/*/result.json`에서 생성한다. 직접 고치지 않는다.",
           f"<!-- result.json sha256 {digests} -->", "", "## 현재 최선 결과", ""]
    for name in {name[0]: name for name in records}.values():  # last step of every track
        r = records[name]
        out += [f"- **{name}** ({r['verdict']}) {say[name](r['headline_ko'])}",
                f"  - 직전값 대비: {say[name](r['delta_ko'])}",
                f"  - 유효범위: {say[name](r['scope_ko'])}"]
    out += ["", "## 폐기한 가설", ""]
    out += listing(f"{name}: {say[name](text)}" for name, r in records.items() for text in r["discarded_ko"])
    step = records[newest]["next"]
    out += ["", "## 다음 실험", "", f"**{step['id']}** {say[newest](step['experiment_ko'])}", "", "~~~bash", step["command"], "~~~"]
    out += ["", "## 단계별 기록", "", "|ID|질문|전 → 후|코드 변경|테스트|판정|커밋|다음|", "|---|---|---|---|---|---|---|---|"]
    for name, r in records.items():
        passed, failed = (sum(t[k] for t in r["tests"].values()) for k in ("passed", "failed"))
        row = [f"[{name}](steps/{name}/NOTE_KO.md)", *(say[name](r[k]) for k in ("question_ko", "delta_ko", "change_ko")),
               f"통과 {passed}, 실패 {failed}", r["verdict"], commits.get(name, "")[:9] or "이 커밋", r["next"]["id"]]
        out.append("|" + "|".join(map(cell, row)) + "|")
    out += ["", "## 열린 반례", ""]
    out += listing(f"{key} ({name}): {say[name](text)}" for name, r in records.items()
                   for key, text in r["failures_ko"].items() if key not in solved)
    out += ["", "## 앞선 서술의 정정", ""]
    out += listing(f"{name}: {say[name](text)}" for name, r in records.items() for text in r["corrections_ko"])
    return "\n".join(out) + "\n"


def main(args, repo=REPO, backup=BK, base=BASE):
    if args not in ([], ["--check"]):
        print(__doc__)
        return 2
    records, commits, wrong, unchecked = audit(repo, backup, base)
    if not wrong:
        status, text = repo / S25 / "STATUS_KO.md", render(repo, records, commits).encode()
        if not args:
            status.write_bytes(text)
        elif read(status) != text:
            wrong.append("STATUS_KO.md is stale, run ledger.py")
    for line in wrong:
        print("FAILED", line)
    if unchecked:
        print(f"backup root {backup} is absent, {unchecked} external files were not checked")
    if not wrong:
        print(f"ledger ok: {len(records)} steps, newest {next(n for n in records if n not in commits)}")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
