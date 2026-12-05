"""Read-only provenance and selected-source identity checks; no legacy repinning."""
from pathlib import Path
import argparse, hashlib, json, subprocess, sys

def sha(data):
    return hashlib.sha256(data).hexdigest()

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo", required=True)
    ap.add_argument("--scope", choices=["provenance", "worktree"], default="worktree")
    ap.add_argument("--output")
    args = ap.parse_args()
    repo = Path(args.repo).resolve()
    here = Path(__file__).resolve().parent
    manifest = json.loads((here / "SELECTED_SOURCE_BASELINE.json").read_text())
    history = json.loads((here / "HISTORY_DISCOVERY.json").read_text())
    lib = json.loads((here / "LIB_ALLOWLIST_REVIEW.json").read_text())
    def git(*argv):
        return subprocess.check_output(["git", *argv], cwd=repo)
    selected = manifest["selected_source_commit"]
    selected_rows = []
    for item in manifest["files"]:
        tree_data = git("show", selected + ":" + item["path"])
        actual_blob = git("rev-parse", selected + ":" + item["path"]).decode().strip()
        current_path = repo / item["path"]
        current1 = current_path.read_bytes()
        current2 = current_path.read_bytes()
        selected_rows.append({"path": item["path"], "expected_sha256": item["sha256"],
            "selected_blob_matches": actual_blob == item["git_blob"],
            "selected_tree_matches": sha(tree_data) == item["sha256"],
            "worktree_sha256": sha(current2), "worktree_matches": sha(current2) == item["sha256"],
            "worktree_read_stable": current1 == current2})
    original_tests = []
    for path, data in history["original_tests"].items():
        preserved = (here / data["snapshot"]).read_bytes()
        original_tests.append({"path": path, "preserved_snapshot_matches": sha(preserved) == data["sha256"],
            "legacy_native_test_unchanged": sha((repo / path).read_bytes()) == data["sha256"]})
    legacy_blob_rows = []
    for item in history["pins"]:
        if not item["changed"]:
            continue
        matches = item["legacy_matches"]
        assert matches, item["path"]
        for match in matches:
            data = git("cat-file", "blob", match["blob"])
            ancestor = subprocess.run(["git", "merge-base", "--is-ancestor", match["commit"], selected], cwd=repo).returncode == 0
            snapshot = here / "legacy_blobs" / (Path(item["path"]).name + "." + match["blob"][:12])
            legacy_blob_rows.append({"path": item["path"], "old_blob": match["blob"], "old_commit": match["commit"],
                "old_hash_matches": sha(data) == item["legacy_sha256"],
                "preserved_blob_matches": snapshot.read_bytes() == data,
                "old_commit_is_ancestor": ancestor})
    old_lib = git("cat-file", "blob", lib["legacy_blob"])
    assert (here / "legacy_blobs/lib.rs.legacy_allowlist_input").read_bytes() == old_lib
    def stripped(data):
        text = data.decode()
        for marker in lib["old_allowlist"]:
            assert text.count(marker) <= 1
            text = text.replace(marker, "")
        return text.encode()
    old_lib_matches = sha(stripped(old_lib)) == lib["legacy_expected_stripped_sha256"]
    selected_lib = git("show", selected + ":crates/rodas5p-integrators/src/lib.rs")
    selected_legacy_mismatches = [item["path"] for item in history["pins"]
        if sha(git("show", selected + ":" + item["path"])) != item["legacy_sha256"]]
    provenance_ok = all(x["selected_blob_matches"] and x["selected_tree_matches"] for x in selected_rows)
    provenance_ok &= all(x["preserved_snapshot_matches"] and x["legacy_native_test_unchanged"] for x in original_tests)
    provenance_ok &= all(x["old_hash_matches"] and x["preserved_blob_matches"] and x["old_commit_is_ancestor"] for x in legacy_blob_rows)
    provenance_ok &= old_lib_matches
    current_ok = all(x["worktree_matches"] and x["worktree_read_stable"] for x in selected_rows)
    result = {"scope": args.scope, "selected_source_commit": selected, "provenance_checks_satisfied": bool(provenance_ok),
        "worktree_identity_checks_satisfied": current_ok, "selected_files": selected_rows,
        "legacy_original_tests": original_tests, "legacy_blob_matches": legacy_blob_rows,
        "legacy_lib_allowlist_historical_hash_reproduced": old_lib_matches,
        "legacy_lib_allowlist_still_fails_on_selected_baseline": sha(stripped(selected_lib)) != lib["legacy_expected_stripped_sha256"],
        "legacy_regular_pin_mismatches_on_selected_baseline": selected_legacy_mismatches,
        "legacy_gate_status": "FAIL_PRESERVED", "native_tests_executed": False, "source_mutations": False,
        "semantic_equivalence_claim": False, "policy_transition": "UNRESOLVED_NOT_APPLIED"}
    text = json.dumps(result, indent=2) + "\n"
    if args.output:
        Path(args.output).write_text(text)
    print(text)
    return 0 if provenance_ok and (args.scope == "provenance" or current_ok) else 1

if __name__ == "__main__":
    sys.exit(main())
