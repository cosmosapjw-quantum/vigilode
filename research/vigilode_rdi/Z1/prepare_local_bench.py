#!/usr/bin/env python3
"""Prepare an exact-source local benchmark handoff; launch only with --launch.

No dependency installation, network operation, credential access, config change,
force checkout, or implicit agent execution is performed.  --launch may resume
only a matching preparation made by this script, never an arbitrary worktree.
"""
from __future__ import annotations

import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import subprocess
import sys
from typing import Any


FROZEN_PATH = "research/vigilode_rdi/H2/FROZEN_CANDIDATE.json"
H2_RESULT_PATH = "research/vigilode_rdi/H2/RESULT.json"
DECISION_PATH = "research/vigilode_rdi/Z1/FINAL_DECISION.json"
PROMPT_PATH = "research/vigilode_rdi/Z1/LOCAL_CODING_AGENT_PROMPT.md"
RUNTIME_REL = Path("research/vigilode_rdi/local_benchmark/runtime")
RECEIPT_NAME = "PREPARATION.json"
SCHEMA = "VIGILODE-RDI-local-agent-handoff-v1"


class HandoffError(RuntimeError):
    pass


def now() -> str:
    return datetime.now(timezone.utc).isoformat()


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def execute(argv: list[str], *, cwd: Path | None = None, timeout: int = 30,
            env: dict[str, str] | None = None) -> subprocess.CompletedProcess[bytes]:
    try:
        result = subprocess.run(argv, cwd=cwd, env=env, timeout=timeout,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                check=False)
    except (OSError, subprocess.TimeoutExpired) as exc:
        raise HandoffError(f"Command could not complete: {argv[0]}: {exc}") from exc
    if result.returncode:
        message = result.stderr.decode(errors="replace").strip()[:2000]
        raise HandoffError(f"Command failed (exit {result.returncode}): {argv!r}: {message}")
    return result


def git(repo: Path, *args: str) -> bytes:
    return execute(["git", "-C", str(repo), *args]).stdout


def show(repo: Path, commit: str, path: str) -> bytes:
    return git(repo, "show", f"{commit}:{path}")


def safe_relative(path: str) -> str:
    value = PurePosixPath(path)
    if (not path or value.is_absolute() or ".." in value.parts
            or "\x00" in path or "\n" in path or str(value) != path):
        raise HandoffError(f"Invalid pinned relative path: {path!r}")
    return path


def commit_value(value: str) -> str:
    if not re.fullmatch(r"[0-9a-fA-F]{40}", value):
        raise argparse.ArgumentTypeError("source commit must be a full 40-hex Git commit")
    return value.lower()


def nonnegative(value: str) -> int:
    try:
        number = int(value)
    except ValueError as exc:
        raise argparse.ArgumentTypeError("CPU must be a nonnegative integer") from exc
    if number < 0:
        raise argparse.ArgumentTypeError("CPU must be a nonnegative integer")
    return number


def arguments(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", required=True, type=Path)
    parser.add_argument("--source-commit", required=True, type=commit_value)
    parser.add_argument("--worktree", required=True, type=Path)
    parser.add_argument("--branch", required=True)
    parser.add_argument("--cpu", type=nonnegative, default=0)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--prepare", action="store_true", help="prepare only (the default)")
    mode.add_argument("--launch", action="store_true", help="explicitly launch the local agent")
    return parser.parse_args(argv)


def authenticate_source(repo: Path, source: str) -> dict[str, Any]:
    actual = git(repo, "rev-parse", "--verify", f"{source}^{{commit}}").decode().strip()
    if actual != source:
        raise HandoffError("Source did not resolve to the requested exact commit")
    freeze_bytes = show(repo, source, FROZEN_PATH)
    freeze = json.loads(freeze_bytes)
    h2_result = json.loads(show(repo, source, H2_RESULT_PATH))
    frozen_port = h2_result["ports"]["FROZEN_CANDIDATE"]
    if frozen_port.get("path") != FROZEN_PATH or frozen_port.get("sha256") != digest(freeze_bytes):
        raise HandoffError("H2's frozen-candidate port does not authenticate its file")
    frozen_commit = commit_value(freeze["source_commit"])
    frozen_tree = git(repo, "rev-parse", f"{frozen_commit}^{{tree}}").decode().strip()
    if freeze.get("source_tree") != frozen_tree:
        raise HandoffError("Frozen source tree mismatch")
    pins = freeze.get("candidate_source_pins")
    if not isinstance(pins, list) or not pins:
        raise HandoffError("Frozen candidate has no source pins")
    observed_pins: list[dict[str, str | bool]] = []
    training_driver = freeze.get("actual_training_driver")
    for pin in pins:
        path = safe_relative(pin["path"])
        frozen_bytes = show(repo, frozen_commit, path)
        sha = digest(frozen_bytes)
        blob = git(repo, "rev-parse", f"{frozen_commit}:{path}").decode().strip()
        if sha != pin["sha256"] or blob != pin["git_blob"]:
            raise HandoffError(f"Frozen source pin mismatch: {path}")
        # The H2 training example acquired test-only changes after measurement.
        # Authenticate its measurement bytes at frozen_commit, not at H2's
        # terminal commit. Production candidate files must still match in the
        # selected published integration source.
        compare_integration = path != training_driver
        integration_sha = digest(show(repo, source, path))
        if compare_integration and integration_sha != sha:
            raise HandoffError(f"Selected integration changes a frozen candidate file: {path}")
        observed_pins.append({"path": path, "frozen_sha256": sha,
                              "frozen_git_blob": blob,
                              "integration_sha256": integration_sha,
                              "require_integration_identity": compare_integration})
    decision_bytes = show(repo, source, DECISION_PATH)
    decision = json.loads(decision_bytes)
    if not isinstance(decision, dict) or not decision:
        raise HandoffError("Final decision must be a nonempty JSON object")
    if decision.get("node", "Z1") != "Z1":
        raise HandoffError("Final decision is not a Z1 decision")
    if decision.get("next") is not None:
        raise HandoffError("Final decision does not close the finite DAG")
    prompt = show(repo, source, PROMPT_PATH).decode("utf-8")
    if not prompt.strip() or "__FILL_" in prompt or "<V2_REPRODUCE_COMMAND>" in prompt:
        raise HandoffError("The published agent prompt still contains an unfilled command placeholder")
    return {"source_commit": source,
            "source_tree": git(repo, "rev-parse", f"{source}^{{tree}}").decode().strip(),
            "frozen_candidate_sha256": digest(freeze_bytes),
            "frozen_candidate_id": freeze["candidate_id"],
            "frozen_source_commit": frozen_commit,
            "frozen_source_tree": frozen_tree, "source_pins": observed_pins,
            "final_decision_sha256": digest(decision_bytes),
            "prompt_sha256": digest(prompt.encode()), "prompt": prompt}


def preflight(cpu: int) -> dict[str, Any]:
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1")
    affinity = sorted(os.sched_getaffinity(0)) if hasattr(os, "sched_getaffinity") else None
    if affinity is not None and cpu not in affinity:
        raise HandoffError(f"Requested CPU {cpu} is outside allowed affinity {affinity}")
    rustup = shutil.which("rustup")
    if rustup is None:
        raise HandoffError("rustup is unavailable; install or select the already approved toolchain manually")
    # 'rustup run' without --install cannot install a missing toolchain.
    rust = execute([rustup, "run", "1.94.1", "rustc", "--version"], env=env).stdout.decode().strip()
    cargo = execute([rustup, "run", "1.94.1", "cargo", "--version"], env=env).stdout.decode().strip()
    if not re.match(r"rustc 1\.94\.1(?:\s|$)", rust):
        raise HandoffError(f"Rust toolchain mismatch: {rust}")
    versions = execute([sys.executable, "-c",
                        "import json,sys,numpy,scipy; "
                        "print(json.dumps({'python':sys.version,'numpy':numpy.__version__,"
                        "'scipy':scipy.__version__}))"], env=env).stdout
    codex = shutil.which("codex")
    if codex is None:
        raise HandoffError("codex executable unavailable; no agent was launched")
    codex_version = execute([codex, "--version"], env=env).stdout.decode().strip()
    siblings = Path(f"/sys/devices/system/cpu/cpu{cpu}/topology/thread_siblings_list")
    return {"checked_at_utc": now(), "cpu": cpu, "allowed_affinity": affinity,
            "smt_siblings": siblings.read_text().strip() if siblings.exists() else None,
            "load_average": list(os.getloadavg()) if hasattr(os, "getloadavg") else None,
            "rustc": rust, "cargo": cargo, "python_libraries": json.loads(versions),
            "codex_path": codex, "codex_version": codex_version,
            "timing_authority": "preflight_only; recheck busy host before timing",
            "credentials_checked": False, "dependencies_installed": False}


def command(codex: str, worktree: Path, runtime: Path) -> list[str]:
    return [codex, "exec", "-C", str(worktree), "--sandbox", "workspace-write",
            "--json", "-o", str(runtime / "AGENT_FINAL.md"), "-"]


def write_new(path: Path, value: str) -> None:
    with path.open("x", encoding="utf-8") as handle:
        handle.write(value)


def json_text(value: Any) -> str:
    return json.dumps(value, indent=2, ensure_ascii=False) + "\n"


def update_receipt(path: Path, value: dict[str, Any]) -> None:
    temporary = path.with_suffix(".json.tmp")
    write_new(temporary, json_text(value))
    os.replace(temporary, path)


def verify_prepared(worktree: Path, branch: str, identity: dict[str, Any],
                    cpu: int) -> dict[str, Any]:
    runtime = worktree / RUNTIME_REL
    receipt_path = runtime / RECEIPT_NAME
    if not receipt_path.is_file():
        raise HandoffError("Existing worktree is not a preparation owned by this helper; refusing overwrite")
    receipt = json.loads(receipt_path.read_text())
    expected = {"schema": SCHEMA, "worktree": str(worktree), "branch": branch,
                "source_commit": identity["source_commit"], "cpu": cpu,
                "prompt_sha256": identity["prompt_sha256"], "launched": False}
    for key, value in expected.items():
        if receipt.get(key) != value:
            raise HandoffError(f"Existing preparation identity/state mismatch: {key}")
    if git(worktree, "rev-parse", "HEAD").decode().strip() != identity["source_commit"]:
        raise HandoffError("Prepared worktree HEAD changed")
    if git(worktree, "symbolic-ref", "--short", "HEAD").decode().strip() != branch:
        raise HandoffError("Prepared worktree branch changed")
    source_status = git(worktree, "status", "--porcelain=v1", "-z", "--untracked-files=all")
    allowed_prefixes = (str(RUNTIME_REL) + "/", "target/rdi-local-benchmark/")
    for entry in source_status.split(b"\0"):
        if not entry:
            continue
        path = entry[3:].decode("utf-8")
        if not path.startswith(allowed_prefixes):
            raise HandoffError(f"Prepared source has an unexpected change: {path}")
    combined = (runtime / "AGENT_INPUT.md").read_bytes()
    if digest(combined) != receipt.get("agent_input_sha256"):
        raise HandoffError("Prepared agent input has changed")
    for filename in ["AGENT_EVENTS.jsonl", "AGENT_STDERR.log", "AGENT_FINAL.md"]:
        if (runtime / filename).exists():
            raise HandoffError(f"Refusing to overwrite a previous agent output: {filename}")
    return receipt


def prepare(args: argparse.Namespace) -> tuple[Path, dict[str, Any]]:
    repo = args.repo.expanduser().resolve(strict=True)
    repo = Path(git(repo, "rev-parse", "--show-toplevel").decode().strip()).resolve()
    worktree = args.worktree.expanduser().resolve()
    if worktree == repo or repo in worktree.parents:
        raise HandoffError("Use a separate sibling worktree, not a directory inside the source checkout")
    branch = args.branch
    if not branch.startswith("research/"):
        raise HandoffError("Use a new research/ branch; production branches are not accepted")
    git(repo, "check-ref-format", "--branch", branch)
    identity = authenticate_source(repo, args.source_commit)
    if worktree.exists() and not args.launch:
        raise HandoffError("Worktree already exists; --prepare never overwrites an existing path")
    if worktree.exists():
        receipt = verify_prepared(worktree, branch, identity, args.cpu)
        receipt["launch_preflight"] = preflight(args.cpu)
        return worktree, receipt
    # Verify branch absence before creating anything. A pre-existing research
    # branch is preserved; there is no checkout/reset/force mode.
    exists = subprocess.run(["git", "-C", str(repo), "show-ref", "--verify", "--quiet",
                             f"refs/heads/{branch}"], check=False).returncode
    if exists == 0:
        raise HandoffError("Requested branch already exists; choose a new branch")
    if exists != 1:
        raise HandoffError(f"Could not check branch absence (exit {exists})")
    environment = preflight(args.cpu)
    worktree.parent.mkdir(parents=True, exist_ok=True)
    git(repo, "worktree", "add", "-b", branch, str(worktree), args.source_commit)
    if git(worktree, "rev-parse", "HEAD").decode().strip() != args.source_commit:
        raise HandoffError("New worktree HEAD mismatch; preserve and inspect this worktree")
    runtime = worktree / RUNTIME_REL
    runtime.mkdir(parents=True, exist_ok=False)
    result_dir = runtime / "results"
    result_dir.mkdir()
    target = worktree / "target/rdi-local-benchmark"
    context = {"source_commit": args.source_commit, "source_tree": identity["source_tree"],
               "source_repo": str(repo), "worktree": str(worktree), "branch": branch,
               "runtime_dir": str(runtime), "results_dir": str(result_dir),
               "cargo_target_dir": str(target), "timing_cpu": args.cpu,
               "frozen_source_commit": identity["frozen_source_commit"],
               "candidate_id": identity["frozen_candidate_id"],
               "coordinator_identity": "optional; source decision is authoritative for this handoff",
               "execution": "No agent has been launched by --prepare.",
               "permissions": "Normal workspace-write; no approval bypass or config/rules changes."}
    combined = identity.pop("prompt") + "\n\n## Invocation-bound runtime context\n\n```json\n" + json_text(context) + "```\n"
    write_new(runtime / "AGENT_INPUT.md", combined)
    write_new(runtime / "RUNTIME_CONTEXT.json", json_text(context))
    write_new(runtime / "SOURCE_IDENTITY.json", json_text(identity))
    write_new(runtime / "PREFLIGHT.json", json_text(environment))
    receipt = {"schema": SCHEMA, "prepared_at_utc": now(), "worktree": str(worktree),
               "branch": branch, "source_commit": args.source_commit, "cpu": args.cpu,
               "prompt_sha256": identity["prompt_sha256"],
               "agent_input_sha256": digest(combined.encode()),
               "status": "PREPARED_NOT_LAUNCHED", "launched": False, "pid": None,
               "exit_code": None, "codex_command": command(environment["codex_path"], worktree, runtime),
               "preflight": environment,
               "launch_instruction": "Repeat the same helper arguments with --launch instead of --prepare."}
    write_new(runtime / RECEIPT_NAME, json_text(receipt))
    return worktree, receipt


def launch(worktree: Path, receipt: dict[str, Any]) -> int:
    runtime = worktree / RUNTIME_REL
    environment = dict(os.environ)
    environment.update({"CARGO_TARGET_DIR": str(worktree / "target/rdi-local-benchmark"),
                        "PYTHONDONTWRITEBYTECODE": "1", "RAYON_NUM_THREADS": "1",
                        "OPENBLAS_NUM_THREADS": "1", "OMP_NUM_THREADS": "1",
                        "MKL_NUM_THREADS": "1"})
    # Reconstruct from authenticated paths; do not execute a command stored in
    # an editable receipt. An argv list avoids shell interpretation of inputs.
    codex = receipt.get("launch_preflight", receipt["preflight"])["codex_path"]
    argv = command(codex, worktree, runtime)
    with (runtime / "AGENT_INPUT.md").open("rb") as prompt, \
            (runtime / "AGENT_EVENTS.jsonl").open("xb") as stdout, \
            (runtime / "AGENT_STDERR.log").open("xb") as stderr:
        try:
            process = subprocess.Popen(argv, cwd=worktree, env=environment,
                                       stdin=prompt, stdout=stdout, stderr=stderr)
        except OSError as exc:
            receipt.update(status="LAUNCH_FAILED", launched=False, error=str(exc))
            update_receipt(runtime / RECEIPT_NAME, receipt)
            raise HandoffError(f"Agent process did not start: {exc}") from exc
        receipt.update(status="RUNNING", launched=True, pid=process.pid,
                       launched_at_utc=now(), codex_command=argv)
        update_receipt(runtime / RECEIPT_NAME, receipt)
        print(json_text({"status": "RUNNING", "pid": process.pid,
                         "receipt": str(runtime / RECEIPT_NAME)}), flush=True)
        code = process.wait()
    receipt.update(status="PROCESS_COMPLETED" if code == 0 else "PROCESS_FAILED",
                   exit_code=code, completed_at_utc=now(),
                   scientific_acceptance="not inferred from process exit")
    update_receipt(runtime / RECEIPT_NAME, receipt)
    return code


def main(argv: list[str] | None = None) -> int:
    args = arguments(argv)
    try:
        worktree, receipt = prepare(args)
        if args.launch:
            return launch(worktree, receipt)
        print(json_text({"status": receipt["status"], "launched": False,
                         "worktree": str(worktree), "source_commit": args.source_commit,
                         "receipt": str(worktree / RUNTIME_REL / RECEIPT_NAME),
                         "agent_input": str(worktree / RUNTIME_REL / "AGENT_INPUT.md")}))
        return 0
    except (HandoffError, OSError, ValueError, KeyError) as exc:
        print(f"Handoff refused: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
