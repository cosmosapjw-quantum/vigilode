# Reproduce N12
Use the final source commit and archived original failure records. From project root:
python3 research/vigilode_v03/N12/run_diagnostic.py reproduce_new
The runner records inputs before/after, output hashes, Python version, exit status, single-thread environment and bounded memory/CPU/time. Archived attempt01 had a diagnostic assertion failure; preserve original source snapshot and logs. Attempt02 is the successful independent diagnostic; not an original Rust test execution. The checkpoint is mutable metadata, so an exact archived rerun needs its original checkpoint bytes or a new run receipt. No temporal integration.
