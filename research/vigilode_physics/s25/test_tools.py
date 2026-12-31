#!/usr/bin/env python3
"""Negative controls of ledger.py and lib25.py. The ledger cases run in a throw-away repository."""
import contextlib
import io
import json
import os
import subprocess
import sys
import tempfile
import unittest
from fractions import Fraction
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
import lib25 as lib
import ledger
from ledger import S25
from mpmath import mp

GIT = {**os.environ, "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_CONFIG_SYSTEM": "/dev/null",
       **{f"GIT_{who}_{what}": "t@t" for who in ("AUTHOR", "COMMITTER") for what in ("NAME", "EMAIL")}}


class World:
    """Repository with a published S0 and an unpublished A1 that changed the shared tool.py."""

    def __init__(self, root, stray_commit=False):
        self.repo, self.backup = root / "repo", root / "backup"
        self.write("tool.py", "1")
        self.write("data.txt", "input")
        self.write("handoff.md", "outside", self.backup)
        self.git("init", "-q")
        self.base = self.commit()
        if stray_commit:
            self.write("other.txt", "not a step")
            self.commit()
        self.step("S0", self.base, None)
        self.sha = self.publish("S0")
        self.write("tool.py", "2")
        self.step("A1", self.sha, lib.previous_receipt("S0", self.repo, self.backup))
        self.run()

    def git(self, *args):
        return subprocess.run(["git", "-C", str(self.repo), *args], env=GIT, check=True,
                              capture_output=True, text=True).stdout.strip()

    def commit(self):
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "x")
        return self.git("rev-parse", "HEAD")

    def publish(self, name):
        """Status page, commit and the receipt of a push that was read back."""
        self.run()
        sha = self.commit()
        line = "\t".join([name, "branch", sha, self.git("rev-parse", "HEAD^{tree}"), sha])
        self.write(f"{name}/{sha}/push.tsv", line + "\n", self.backup)
        return sha

    def write(self, name, text, root=None):
        path = (root or self.repo) / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def step(self, name, parent, receipt):
        here = f"{S25}/steps/{name}"
        for file in ("check.py", "NOTE_KO.md", "t.csv"):
            self.write(f"{here}/{file}", f"{name} {file}")
        self.write(f"raw/{name}/log", name, self.backup)
        sha = lambda path, root=self.repo: ledger.digest((root / path).read_bytes())
        r = {key: {str: "text", list: [], dict: {}}[kind] for kind, keys in ledger.FIELDS.items() for key in keys.split()}
        r |= {"schema": ledger.SCHEMA, "id": name, "verdict": "PASS_SCOPED", "parent_sha": parent, "previous_receipt": receipt,
              "hypotheses_ko": ["one", "two"], "commands": ["true"], "environment": {"python": "3"},
              "after": {"gap": 0.00125, "note": None}, "headline_ko": "gap {after.gap:.2e}",
              "evidence": dict.fromkeys(ledger.EVIDENCE, "none"), "tests": {"true": {"passed": 1, "failed": 0}},
              "failures_ko": {f"{name}-1": "counterexample"}, "resolved": ["S0-1"] if name == "A1" else [],
              "next": {"id": "B1", "experiment_ko": f"after {name}", "command": "true"},
              "sources": {p: sha(p) for p in ("tool.py", f"{here}/check.py", f"{here}/NOTE_KO.md")},
              "inputs": {"data.txt": sha("data.txt"), str(self.backup / "handoff.md"): sha("handoff.md", self.backup)},
              "tables": {f"{here}/t.csv": sha(f"{here}/t.csv")},
              "raw": [{"path": f"raw/{name}/log", "sha256": sha(f"raw/{name}/log", self.backup)}]}
        self.write(f"{here}/result.json", json.dumps(r))

    def edit(self, name, change):
        path = self.repo / S25 / "steps" / name / "result.json"
        r = json.loads(path.read_text())
        change(r)
        path.write_text(json.dumps(r))

    def run(self, *args):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = ledger.main(list(args), self.repo, self.backup, self.base)
        return code, out.getvalue()


def put(**new):
    return lambda w: w.edit("A1", lambda r: r.update(new))


def cycle(w):
    receipt = {"id": "A1", "sha": w.base, "remote": w.base, "tree": "0", "receipt": "x", "sha256": "0"}
    w.edit("S0", lambda r: r.update(previous_receipt=receipt))


A1, S0 = f"{S25}/steps/A1", f"{S25}/steps/S0"
REFUSED = {  # one defect -> text that must appear in the refusal
    "stale_status": (lambda w: w.write(f"{S25}/STATUS_KO.md", "old"), "STATUS_KO.md is stale"),
    "newest_number_changed": (lambda w: w.edit("A1", lambda r: r["after"].update(unshown=1)), "STATUS_KO.md is stale"),
    "status_missing": (lambda w: (w.repo / S25 / "STATUS_KO.md").unlink(), "STATUS_KO.md is stale"),
    "result_missing": (lambda w: (w.repo / A1 / "result.json").unlink(), "A1: result.json"),
    "field_missing": (lambda w: w.edit("A1", lambda r: r.pop("norm_ko")), "norm_ko"),
    "text_empty": (put(criterion_ko=""), "criterion_ko"),
    "field_empty": (put(commands=[]), "commands: missing, empty"),
    "verdict_unknown": (put(verdict="PASS"), "verdict: PASS is not one of"),
    "id_differs_from_folder": (put(id="A2"), "schema or id"),
    "raw_malformed": (put(raw=[{"path": "raw/A1/log"}]), "raw: needs path and sha256"),
    "raw_never_written": (put(raw=[{"path": "raw/A1/absent", "sha256": None}]), "a hash is null"),
    "source_never_written": (lambda w: w.edit("A1", lambda r: r["sources"].update({"absent.py": None})), "a hash is null"),
    "test_count_malformed": (put(tests={"true": {"passed": "1", "failed": 0}}), "tests: needs counts"),
    "text_is_a_number": (put(discarded_ko=[3]), "discarded_ko.0: not a text"),
    "pass_with_failed_test": (put(tests={"a": {"passed": 3, "failed": 0}, "b": {"passed": 3, "failed": 1}}), "failed test"),
    "pass_without_test": (put(tests={"true": {"passed": 0, "failed": 0}}), "without a passed one"),
    "placeholder_unknown": (put(delta_ko="{after.other:.1e}"), "delta_ko: placeholder"),
    "placeholder_null": (put(delta_ko="{after.note}"), "delta_ko: placeholder"),
    "number_typed": (put(scope_ko="error 3.40e\u221214"), "scope_ko: literal number"),
    "count_typed": (put(scope_ko="표 8개, 12배, 30%, 24조건, 2벌, 표 48 개, 6MB, p=7배"),
                    "scope_ko: literal number 8, 12, 30, 24, 2, 48, 6, 7"),
    "number_with_unit_typed": (put(scope_ko="1.5s, 3.2GB, 2.1e-9rad, .5, 10^-14"),
                               "scope_ko: literal number 1.5, 3.2, 2.1e-9, .5, 10^-14"),
    "number_typed_for_next_step": (put(next={"id": "B1", "experiment_ko": "1.5", "command": "true"}),
                                   "next.experiment_ko: literal number 1.5"),
    "evidence_class_missing": (put(evidence={"proof": "none"}), "evidence"),
    "evidence_text_empty": (put(evidence=dict.fromkeys(ledger.EVIDENCE, "")), "evidence: needs non-empty"),
    "note_not_hashed": (put(sources={"tool.py": "0"}), "needs check.py and NOTE_KO.md"),
    "source_changed": (lambda w: w.write("tool.py", "3"), "A1: tool.py: hash differs from the worktree"),
    "input_changed": (lambda w: w.write("data.txt", "x"), "A1: data.txt: hash differs from the worktree"),
    "outside_input_changed": (lambda w: w.write("handoff.md", "x", w.backup), "handoff.md: missing or changed"),
    "table_changed": (lambda w: w.write(f"{A1}/t.csv", "x"), "A1/t.csv: hash differs from the worktree"),
    "old_source_hash_wrong": (lambda w: w.edit("S0", lambda r: r["sources"].update({"tool.py": "0"})),
                              "S0: tool.py: hash differs from commit"),
    "old_table_changed": (lambda w: w.write(f"{S0}/t.csv", "x"), "S0/t.csv: published record was changed"),
    "old_record_changed": (lambda w: w.edit("S0", lambda r: r.update(title_ko="new")), "published record was changed"),
    "old_note_changed": (lambda w: w.write(f"{S0}/NOTE_KO.md", "x"), "S0/NOTE_KO.md: published record was changed"),
    "old_check_missing": (lambda w: (w.repo / S0 / "check.py").unlink(), "S0/check.py: published record was changed"),
    "raw_changed": (lambda w: w.write("raw/S0/log", "x", w.backup), "raw/S0/log: missing or changed"),
    "raw_missing": (lambda w: (w.backup / "raw/A1/log").unlink(), "raw/A1/log: missing or changed"),
    "receipt_changed": (lambda w: w.write(f"S0/{w.sha}/push.tsv", "x", w.backup), "push.tsv: missing or changed"),
    "receipt_missing": (put(previous_receipt=None), "only S0"),
    "receipt_key_missing": (lambda w: w.edit("A1", lambda r: r.pop("previous_receipt")), "previous_receipt: missing"),
    "receipt_of_unknown_step": (lambda w: w.edit("A1", lambda r: r["previous_receipt"].update(id="A9")), "A9 is unknown"),
    "first_step_on_other_base": (lambda w: w.edit("S0", lambda r: r.update(parent_sha=w.sha)), "only S0 on"),
    "receipt_other_remote": (lambda w: w.edit("A1", lambda r: r["previous_receipt"].update(remote="0")), "remote differ"),
    "receipt_other_tree": (lambda w: w.edit("A1", lambda r: r["previous_receipt"].update(tree="0")), "tree does not belong"),
    "steps_form_a_cycle": (cycle, "do not form one chain"),
    "head_without_predecessor": (lambda w: w.git("reset", "-q", "--soft", w.base), "not an ancestor of HEAD"),
    "failure_key_reused": (put(failures_ko={"S0-1": "other"}), "a key is used twice"),
    "failure_key_unknown": (put(resolved=["A9-1"]), "unknown key A9-1"),
}


class Ledger(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.world = World(Path(folder.name))

    def test_valid_chain_passes_and_links_commits(self):
        self.assertEqual(self.world.run("--check"), (0, "ledger ok: 2 steps, newest A1\n"))
        status = (self.world.repo / S25 / "STATUS_KO.md").read_text()
        rows = [line.split("|") for line in status.splitlines() if line.startswith("|[")]
        self.assertEqual([row[7] for row in rows], [self.world.sha[:9], "이 커밋"])
        self.assertIn("- **A1** (PASS_SCOPED) gap 1.25e-03", status)
        self.assertTrue("- A1-1 (A1)" in status and "S0-1" not in status)  # A1 resolved the first one

    def test_status_shows_the_newest_step_of_every_track(self):
        sha = self.world.publish("A1")
        self.world.step("A2", sha, lib.previous_receipt("A1", self.world.repo, self.world.backup))
        self.assertEqual((self.world.run()[0], self.world.run("--check")[0]), (0, 0))
        status = (self.world.repo / S25 / "STATUS_KO.md").read_text()
        self.assertEqual([line[4:6] for line in status.splitlines() if line.startswith("- **")], ["S0", "A2"])
        self.assertIn("**B1** after A2", status)

    def test_unknown_option_is_refused(self):
        self.assertEqual(subprocess.run([sys.executable, "-B", ledger.__file__, "--chek"], capture_output=True).returncode, 2)

    def test_committed_newest_step_still_passes(self):
        self.world.commit()
        self.assertEqual(self.world.run("--check")[0], 0)

    def test_hidden_folder_is_no_step(self):
        (self.world.repo / S25 / "steps/.cache").mkdir()  # type checkers leave such folders
        self.assertEqual(self.world.run("--check")[0], 0)

    def test_step_that_was_not_run_needs_no_numbers(self):
        empty = dict(after={}, tests={}, headline_ko="none")
        put(verdict="NOT_RUN", **empty)(self.world)
        self.assertEqual(self.world.run()[0], 0)
        put(verdict="PARTIAL", **empty)(self.world)
        code, out = self.world.run()
        self.assertEqual(code, 1)
        self.assertTrue("after: missing, empty" in out and "tests: missing, empty" in out)

    def test_absent_backup_is_reported(self):
        self.world.backup.rename(self.world.backup.with_name("away"))
        code, out = self.world.run("--check")
        self.assertEqual(code, 0)
        self.assertIn("5 external files were not checked", out)  # 2 logs, 2 inputs, 1 receipt

    def test_commit_between_two_steps_is_refused(self):
        with tempfile.TemporaryDirectory() as folder:
            code, out = World(Path(folder), stray_commit=True).run("--check")
        self.assertEqual(code, 1)
        self.assertIn("S0: parent_sha is not the parent of", out)

    def test_step_order(self):
        order = ["S0", "A3", "A3a", "A3b", "A4", "A10", "B1", "F2"]
        self.assertEqual(sorted(reversed(order), key=ledger.rank), order)

    def test_save_records_replays_and_refuses(self):
        w, here = self.world, self.world.repo / S25
        for name in ("lib25.py", "ledger.py", "test_tools.py"):
            w.write(f"{S25}/{name}", name)
        old = json.loads((here / "steps/A1/result.json").read_text())
        record = {key: value for key, value in old.items() if key not in ("schema", "tables", "parent_sha", "previous_receipt")}
        record |= {"sources": [], "inputs": [w.repo / "data.txt", w.backup / "handoff.md"]}
        rows = {"t.csv": [{"x": .1, "y": None}, {"x": 1e-300, "y": "a,b"}]}
        places = mock.patch.multiple(lib, REPO=w.repo, HERE=here, BK=w.backup)
        quiet = contextlib.redirect_stdout(io.StringIO())
        with places, quiet:
            with self.assertRaises(SystemExit):
                lib.save(record, rows)  # only S0 on the base commit has no predecessor
            with self.assertRaises(ValueError):
                lib.save(record | {"after": {"gap": float("nan")}}, rows, previous="S0")
            with self.assertRaisesRegex(SystemExit, "PASS is not one of"):
                lib.save(record | {"verdict": "PASS"}, rows, previous="S0")
            note = here / "steps/A1/NOTE_KO.md"
            note.write_text("gap 7.7e-05")
            with self.assertRaisesRegex(SystemExit, "quotes numbers that are not recorded: .'7.7e-05'"):
                lib.save(record, rows, previous="S0")
            note.write_text("gap 1.25e-3")
            lib.save(record, rows, previous="S0")
            self.assertEqual((here / "steps/A1/t.csv").read_bytes(), b'x,y\n0.1,\n1e-300,"a,b"\n')
            self.assertEqual((w.run()[0], w.run("--check")[0]), (0, 0))
            w.commit()
            with self.assertRaises(SystemExit):
                lib.save(record, rows, previous="S0")  # A1 is committed now
            with mock.patch.object(lib, "REPLAY", True):
                lib.save(record, rows, previous="S0")
                other = record | {"after": {"gap": 0.00126, "note": None}}
                for changed in ((other, rows), (record, {"t.csv": rows["t.csv"][:1]})):
                    with self.assertRaises(SystemExit):
                        lib.save(*changed, previous="S0")
        self.assertEqual(w.git("status", "--porcelain"), "")

    def test_receipt_must_describe_head(self):
        path = self.world.backup / "S0" / self.world.sha / "push.tsv"
        path.write_text(path.read_text().replace(f"{self.world.sha}\n", "0\n"))  # another remote SHA
        with self.assertRaises(SystemExit):
            lib.previous_receipt("S0", self.world.repo, self.world.backup)

    def test_receipt_of_an_older_commit_is_refused(self):
        self.world.commit()
        with self.assertRaises(SystemExit):
            lib.previous_receipt("S0", self.world.repo, self.world.backup)


def refusal(defect, expected):
    def test(self):
        defect(self.world)
        code, out = self.world.run("--check")
        self.assertEqual(code, 1)
        self.assertIn(expected, out)
    return test


for _name, _case in REFUSED.items():
    setattr(Ledger, f"test_refuses_{_name}", refusal(*_case))


class Library(unittest.TestCase):
    def test_exact_bound_decides_equality(self):
        edge = Fraction(9, 35) / 2  # B_2 T^2/2! at T = 1
        tiny = Fraction(1, 10**60)
        self.assertEqual(lib.first_order(1, 0, 1, 0, edge), 2)
        self.assertEqual(lib.first_order(1, 0, 1, 0, edge - tiny), 3)
        self.assertEqual(lib.first_order(1, 0, 1, tiny, edge), 3)
        self.assertIsNone(lib.first_order(1, 0, 1, 2*edge, edge))
        self.assertEqual(lib.first_order(1, 0, 0, edge, edge), 2)  # no known part, so nothing is left to bound

    def test_exact_bound_keeps_the_resource_contract_of_s24(self):
        self.assertEqual(lib.first_order(64, 0, 1, 0, 1e-13), 57)  # choose(64, ..) succeeds below its cap of 64
        self.assertIsNone(lib.first_order(128, 0, 1, 0, 1e-13))  # choose(128, ..) refuses

    def test_damping_term_decides_for_strong_scattering(self):
        edge = Fraction(16, 245) / 2  # B_3 T/nu^3 at T = 4, nu = 2, where the time term 4^4/4! is larger
        self.assertEqual(lib.first_order(4, 2, 1, 0, edge), 3)
        self.assertEqual(lib.first_order(4, 2, 1, 0, edge - Fraction(1, 10**60)), 4)
        self.assertEqual(lib.first_order(4, 0, 1, 0, edge), 5)

    def test_order_cap_is_that_of_s24(self):
        for L, found in ((64, 64), (65, None)):
            self.assertEqual(lib.first_order(1, 0, 1, 0, lib.closure_gain(L, 1, 0)), found)

    def test_truncated_solution_matches_independent_ones(self):
        """Within the limit 1e-10 of S24 for references: angular integral at a converged order, series at a low one."""
        for L, other in ((20, lib.oracle4(3, 3, .5)), (5, lib.precise(5, 3, 3, .5))):
            for ours, theirs in zip(lib.evolve(L, 3, 3, .5), other):
                self.assertLess(abs(ours - float(theirs)), 1e-10)

    def test_precise_solution_has_forty_decimals(self):
        with mp.workdps(60):  # free streaming: E = j_0(2) - q j_2(2)
            exact = mp.sin(2)/2 + mp.mpf(.5)*(mp.sin(2)/8 + 3*mp.cos(2)/4)
            E = lib.precise(25, 0, 2, .5)[0]
            self.assertLess(abs(mp.mpf(E.numerator)/E.denominator - exact), mp.mpf(10)**-40)
        for case in ((5, 2, 2, .5), (64, .1, 64, .5)):  # without guard digits rounding costs 3 and 58 digits
            coarse, fine = (lib.precise(*case, digits) for digits in (40, 60))
            self.assertLess(max(abs(a - b) for a, b in zip(coarse, fine)), Fraction(1, 10**40))

    def test_generator_is_skew_plus_dissipative(self):
        for L in (2, 3, 17):
            S, C = lib.generator(L)
            self.assertFalse((S + S.T).any())
            eigenvalues = {round(x, 12) + 0. for x in lib.np.linalg.eigvalsh(C).tolist()}
            self.assertEqual(eigenvalues, {-1., -.3, 0.})  # gain eigenvalue 0.7, TRANSPORT.md

    def test_s24_must_equal_the_base_commit_and_its_manifest(self):
        with tempfile.TemporaryDirectory() as folder:
            w = World(Path(folder))
            w.write("s24/results/t.csv", "x")
            w.write("s24/results/SHA256SUMS", ledger.digest(b"x") + "  results/t.csv\n")
            w.write("code/main.rs", "1")

            def check(base):
                with mock.patch.multiple(lib, REPO=w.repo, S24=w.repo/"s24", S24_CODE=w.repo/"code", BASE=base):
                    return lib.check_s24()
            base = w.commit()
            self.assertEqual(check(base), 1)
            for name in ("code/main.rs", "s24/added.txt"):
                w.write(name, "2")
                with self.assertRaisesRegex(SystemExit, "S24 files differ"):
                    check(base)
                w.commit()  # a commit does not hide the change
                with self.assertRaisesRegex(SystemExit, "S24 files differ"):
                    check(base)
                base = w.git("rev-parse", "HEAD")
            w.write(".git/info/exclude", "*.pyc\n")
            w.write("s24/stray.pyc", "a file that Git ignores")
            with self.assertRaisesRegex(SystemExit, "stray.pyc"):
                check(base)
            (w.repo / "s24/stray.pyc").unlink()
            w.write("s24/results/t.csv", "y")
            with self.assertRaisesRegex(SystemExit, "differs from its manifest"):
                check(w.commit())

    def test_library_must_be_imported_before_numpy(self):
        def run(code):  # numpy reads the BLAS setting once, when it is imported
            env = {key: value for key, value in os.environ.items() if key != "OPENBLAS_NUM_THREADS"}
            done = subprocess.run([sys.executable, "-B", "-c", code, "--replay"], cwd=lib.HERE, env=env,
                                  capture_output=True, text=True)
            return done.stdout + done.stderr
        self.assertIn("ImportError: import lib25 before numpy", run("import numpy, lib25"))
        self.assertEqual(run("import lib25; print(lib25.REPLAY)"), "True\n")
        self.assertTrue(sys.dont_write_bytecode)

    def test_raw_log_of_a_committed_step_is_kept(self):
        with tempfile.TemporaryDirectory() as folder, mock.patch.object(lib, "BK", Path(folder)):
            entry = lib.raw("S0", "log", "first")
            self.assertEqual(entry, {"path": "raw/S0/log", "sha256": ledger.digest(b"first")})
            (lib.BK / "S0").mkdir()  # publishing creates it right after the commit
            with self.assertRaises(SystemExit):
                lib.raw("S0", "log", "second")
            with mock.patch.object(lib, "REPLAY", True):
                self.assertEqual(lib.raw("S0", "log", "third"), entry)

    def test_missing_source_is_named(self):
        with self.assertRaisesRegex(SystemExit, "absent.py is missing"):
            lib.hashes([lib.HERE / "ledger.py", lib.HERE / "absent.py"])

    def test_bit_patterns_round_trip(self):
        for x in (0., -0., 5e-324, 1/3, -1.5, float("inf")):
            self.assertEqual(lib.bits(lib.value(lib.bits(x))), lib.bits(x))
        self.assertEqual((lib.bits(1.), lib.bits(-0.)), ("3ff0000000000000", "8000000000000000"))

    def test_another_checkout_builds_its_own_rust_code(self):
        with tempfile.TemporaryDirectory() as folder, mock.patch.object(lib, "REPO", Path(folder)):
            stand_in = Path(folder) / "cargo"
            stand_in.write_text("#!/bin/sh\npwd\n")
            stand_in.chmod(0o755)
            with mock.patch.dict(os.environ, PATH=f"{folder}:{os.environ['PATH']}"):
                self.assertEqual(lib.cargo("run"), f"{Path(folder).resolve()}\n")

    def test_missing_answer_of_the_rust_example_is_refused(self):
        with mock.patch.object(lib, "cargo", return_value="only one\n"), self.assertRaises(SystemExit) as stop:
            lib.example("mode", [(1.,), (2.,)])
        self.assertIn("1 answers to 2 cases", str(stop.exception))

    def test_stated_bounds_are_rounded_outward(self):
        for x, below, above in ((3.42631599e-14, 3.42e-14, 3.43e-14), (.00184, .00184, .00184), (0., 0., 0.), (371.2, 371., 372.)):
            self.assertEqual((lib.at_least(x), lib.at_most(x)), (below, above))
        self.assertEqual((lib.at_least(3.68, 2), lib.at_most(3.62, 2)), (3.6, 3.7))

    def test_note_numbers_need_a_record(self):
        record = {"before": {"printed": "2.5e-3"}, "after": {"gap": 3.397282455352979e-14, "ok": True, "rows": [12], "x": 6.8}}
        self.assertEqual(lib.loose_numbers("3.40e-14, 3.4e\u221214, 2.5e-3, 표 12개, L=5, 8차", record), [])
        self.assertEqual(lib.loose_numbers("3.39e-14, 1.0, 표 7개", record), ["3.39e-14", "1.0", "7"])
        typed = ["7.7e-05", "24", "0.00", "10^{-9}"]
        self.assertEqual(lib.loose_numbers("7.7e-05s, 24조건, 0.00, 10^{-9}, 6.8s", record), typed)

    def test_names_are_no_numbers(self):
        self.assertEqual(ledger.NUMBER.findall("S24, lib25, L=2 행, N=32, 8차, 2-노름, B_2, 2.4.2, 45e31b8e, x.5"), [])


if __name__ == "__main__":
    unittest.main()
