"""Focused safety checks using disposable real Git repos; never launch an agent."""
import argparse
from contextlib import redirect_stderr, redirect_stdout
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch


SPEC = importlib.util.spec_from_file_location("handoff", Path(__file__).with_name("prepare_local_bench.py"))
handoff = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(handoff)


class HandoffTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.repo = self.root / "repo"
        self.repo.mkdir()
        self.run_git("init", "--quiet")
        self.run_git("config", "user.name", "Disposable Test")
        self.run_git("config", "user.email", "test@example.invalid")
        self.files = ["Cargo.lock", "crates/rodas5p-integrators/src/frozen.rs",
                      "crates/vigilode/examples/rdi_h2.rs"]
        for path in self.files:
            self.write(path, "frozen\n")
        self.frozen = self.commit("frozen measured source")
        freeze = {"candidate_id": "RDI-K1-ARK43-TRANSPORT-FIXED-L",
                  "source_commit": self.frozen,
                  "source_tree": self.run_git("rev-parse", self.frozen + "^{tree}"),
                  "actual_training_driver": self.files[-1],
                  "candidate_source_pins": [
                      {"path": path, "sha256": hashlib.sha256(b"frozen\n").hexdigest(),
                       "git_blob": self.run_git("rev-parse", self.frozen + ":" + path)}
                      for path in self.files]}
        freeze_raw = json.dumps(freeze)
        self.write(handoff.FROZEN_PATH, freeze_raw)
        self.write(handoff.H2_RESULT_PATH, json.dumps({"ports": {"FROZEN_CANDIDATE": {
            "path": handoff.FROZEN_PATH,
            "sha256": hashlib.sha256(freeze_raw.encode()).hexdigest()}}}))
        self.write(handoff.DECISION_PATH, json.dumps({"node": "Z1", "decision": "retain", "next": None}))
        self.write(handoff.PROMPT_PATH, "Read exact sources; run the frozen benchmark.\n")
        # This models H2's later test addition without changing measured bytes.
        self.write(self.files[-1], "frozen\n// test-only later addition\n")
        self.source = self.commit("terminal integration with decision")
        self.worktree = self.root / "bench"
        self.environment = {"codex_path": "/not-executed/codex", "codex_version": "test",
                            "cpu": 0, "credentials_checked": False}

    def run_git(self, *args):
        return subprocess.check_output(["git", "-C", str(self.repo), *args], stderr=subprocess.PIPE).decode().strip()

    def write(self, path, value):
        target = self.repo / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(value)

    def commit(self, message):
        self.run_git("add", "--all")
        self.run_git("commit", "--quiet", "-m", message)
        return self.run_git("rev-parse", "HEAD")

    def args(self, launch=False):
        return argparse.Namespace(repo=self.repo, source_commit=self.source,
                                  worktree=self.worktree, branch="research/test-bench", cpu=0,
                                  prepare=not launch, launch=launch)

    def prepare(self):
        with patch.object(handoff, "preflight", return_value=self.environment):
            return handoff.prepare(self.args())

    def test_full_commit_argument_and_mutually_exclusive_modes(self):
        self.assertEqual(handoff.commit_value("A" * 40), "a" * 40)
        for value in ["HEAD", "a" * 39, "a" * 41, "f" * 40 + ";touch x"]:
            with self.assertRaises(argparse.ArgumentTypeError):
                handoff.commit_value(value)
        with redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            handoff.arguments(["--repo", str(self.repo), "--source-commit", self.source,
                               "--worktree", str(self.worktree), "--branch", "research/test",
                               "--prepare", "--launch"])

    def test_measured_pins_use_frozen_commit_not_training_terminal(self):
        result = handoff.authenticate_source(self.repo, self.source)
        driver = result["source_pins"][-1]
        self.assertNotEqual(driver["frozen_sha256"], driver["integration_sha256"])
        self.assertFalse(driver["require_integration_identity"])
        self.assertTrue(result["source_pins"][0]["require_integration_identity"])

    def test_changed_candidate_library_fails_before_worktree_creation(self):
        self.write(self.files[1], "candidate retuned on heldout\n")
        self.source = self.commit("forbidden retune")
        with self.assertRaisesRegex(handoff.HandoffError, "changes a frozen candidate"):
            handoff.prepare(self.args())
        self.assertFalse(self.worktree.exists())

    def test_existing_directory_is_not_overwritten(self):
        self.worktree.mkdir()
        marker = self.worktree / "existing.txt"
        marker.write_text("user data")
        for launch in (False, True):
            with self.assertRaises(handoff.HandoffError):
                handoff.prepare(self.args(launch))
        self.assertEqual(marker.read_text(), "user data")

    def test_preparation_default_never_calls_agent_and_binds_source(self):
        argv = ["--repo", str(self.repo), "--source-commit", self.source,
                "--worktree", str(self.worktree), "--branch", "research/test-bench"]
        with patch.object(handoff, "preflight", return_value=self.environment), \
                patch.object(handoff, "launch", side_effect=AssertionError("implicit launch")), \
                redirect_stdout(io.StringIO()):
            self.assertEqual(handoff.main(argv), 0)
        receipt = json.loads((self.worktree / handoff.RUNTIME_REL / handoff.RECEIPT_NAME).read_text())
        self.assertFalse(receipt["launched"])
        self.assertIsNone(receipt["pid"])
        self.assertIsNone(receipt["exit_code"])
        self.assertEqual(receipt["status"], "PREPARED_NOT_LAUNCHED")
        self.assertEqual(self.run_git("rev-parse", "research/test-bench"), self.source)
        agent_input = (self.worktree / handoff.RUNTIME_REL / "AGENT_INPUT.md").read_text()
        self.assertIn(self.source, agent_input)

    def test_launch_accepts_only_own_matching_preparation(self):
        self.prepare()
        with patch.object(handoff, "preflight", return_value=self.environment):
            path, receipt = handoff.prepare(self.args(launch=True))
        self.assertEqual(path, self.worktree)
        self.assertFalse(receipt["launched"])
        altered = self.worktree / self.files[1]
        altered.write_text("uncommitted frozen mutation")
        with self.assertRaisesRegex(handoff.HandoffError, "unexpected change"):
            handoff.prepare(self.args(launch=True))

    def test_changed_prompt_and_prior_output_are_refused(self):
        self.prepare()
        runtime = self.worktree / handoff.RUNTIME_REL
        prompt = runtime / "AGENT_INPUT.md"
        original = prompt.read_bytes()
        prompt.write_text("changed")
        with self.assertRaisesRegex(handoff.HandoffError, "input has changed"):
            handoff.prepare(self.args(launch=True))
        prompt.write_bytes(original)
        (runtime / "AGENT_EVENTS.jsonl").write_text("prior output")
        with self.assertRaisesRegex(handoff.HandoffError, "previous agent output"):
            handoff.prepare(self.args(launch=True))

    def test_command_has_no_model_approval_or_sandbox_bypass(self):
        argv = handoff.command("/usr/bin/codex", self.worktree, self.worktree / handoff.RUNTIME_REL)
        self.assertEqual(argv[:5], ["/usr/bin/codex", "exec", "-C", str(self.worktree), "--sandbox"])
        self.assertEqual(argv[5], "workspace-write")
        self.assertEqual(argv[-1], "-")
        for flag in ["--approve-for-me", "--dangerously-bypass-approvals-and-sandbox",
                     "--ignore-rules", "--ignore-user-config", "--trust", "-m", "--model"]:
            self.assertNotIn(flag, argv)

    def test_missing_final_decision_and_placeholder_refused(self):
        (self.repo / handoff.DECISION_PATH).unlink()
        bad = self.commit("missing final decision")
        with self.assertRaises(handoff.HandoffError):
            handoff.authenticate_source(self.repo, bad)
        self.write(handoff.DECISION_PATH, json.dumps({"node": "Z1", "decision": "retain", "next": None}))
        self.write(handoff.PROMPT_PATH, "<V2_REPRODUCE_COMMAND>")
        bad = self.commit("unfilled prompt")
        with self.assertRaisesRegex(handoff.HandoffError, "unfilled"):
            handoff.authenticate_source(self.repo, bad)


if __name__ == "__main__":
    unittest.main(verbosity=2)
