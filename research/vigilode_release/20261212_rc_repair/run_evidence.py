#!/usr/bin/env python3
"""Run one local development command with bounded time and content receipts."""
import hashlib
import json
import os
import subprocess
import sys
from pathlib import Path


def sha(path):
    with Path(path).open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def git(*args):
    return subprocess.check_output(["git", *args], text=True).strip()


def main():
    output, limit, *command = sys.argv[1:]
    dest = Path(output)
    dest.mkdir(parents=True, exist_ok=False)
    env = {key: value for key, value in os.environ.items()
           if key in {"PATH", "HOME", "LANG", "LC_ALL", "CARGO_HOME", "RUSTUP_HOME", "CARGO_TARGET_DIR"}}
    env.update({key: "1" for key in ("RUST_TEST_THREADS", "RAYON_NUM_THREADS",
                                      "OMP_NUM_THREADS", "OPENBLAS_NUM_THREADS", "MKL_NUM_THREADS")})
    env.update(CARGO_BUILD_JOBS="4", CARGO_INCREMENTAL="0", RUSTC_WRAPPER="", RUSTC_WORKSPACE_WRAPPER="")
    source_paths = set(git("ls-files", "--", "Cargo.toml", "Cargo.lock", "rust-toolchain.toml",
                           ".cargo", "crates").splitlines())
    source_paths.update(git("ls-files", "--others", "--exclude-standard", "--", "crates").splitlines())
    manifest = dest / "sources.sha256"
    manifest.write_text("".join(f"{sha(path)}  {path}\n" for path in sorted(source_paths)
                                if Path(path).is_file()))
    identity = {"cwd": str(Path.cwd()), "commit": git("rev-parse", "HEAD"),
                "tree": git("rev-parse", "HEAD^{tree}"), "crates_tree": git("rev-parse", "HEAD:crates"),
                "manifest_sha256": sha(manifest), "argv": command, "environment": env,
                "timeout_seconds": int(limit)}
    with (dest / "stdout").open("wb") as out, (dest / "stderr").open("wb") as err:
        code = subprocess.run(["/usr/bin/time", "-v", "-o", str(dest / "resources"),
                               "timeout", "--kill-after=5", limit, *command],
                              env=env, stdout=out, stderr=err, check=False).returncode
    artifacts = []
    if command[0] == "cargo":
        with (dest / "stdout").open() as stream:
            for row in stream:
                if not row.startswith("{"):
                    continue
                item = json.loads(row)
                if item.get("reason") != "compiler-artifact":
                    continue
                if not item["package_id"].startswith("path+file://"):
                    continue
                files = [p for p in item["filenames"] if p.endswith(".rlib") or p == item["executable"]]
                artifacts.append({"name": item["target"]["name"], "source": item["target"]["src_path"],
                                  "fresh": item["fresh"], "executable": item["executable"],
                                  "sha256": {p: sha(p) for p in files if Path(p).is_file()}})
    elif Path(command[0]).is_file():
        identity["executable_sha256"] = sha(command[0])
    identity.update(exit_code=code, classification="ok" if code == 0 else
                    ("timeout" if code in {124, 137} else "nonzero"),
                    stdout_sha256=sha(dest / "stdout"), stderr_sha256=sha(dest / "stderr"),
                    resources_sha256=sha(dest / "resources"), artifacts=artifacts)
    (dest / "receipt.json").write_text(json.dumps(identity, indent=2) + "\n")
    # Cargo's JSON stream is retained. Keep one source manifest per distinct hash in final evidence.
    return code


if __name__ == "__main__":
    sys.exit(main())
