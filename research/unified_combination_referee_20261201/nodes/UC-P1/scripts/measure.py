"""Node UC-P1, owner decision OD-7: both numeric paths of the sparse LU on the
pattern families, kernel level and end to end. Arms are interleaved; every row
carries the one-minute load average of the host. Wall times and cycles are
diagnostic (the host was not idle); instructions are of the process in user
mode, minus those of the `none` arm of the same problem.

Usage: python3 -I measure.py <directory with the two examples> <output directory> [kernel|e2e]
"""
import json
import os
import subprocess
import sys

KERNEL = [
    ("2", [6, 8, 12, 16, 24, 32, 48, 64, 80, 96, 160]), ("3", [3, 4, 6, 8, 12, 16, 20]),
    ("sphere", [4, 6, 8, 12, 16, 24, 32, 48, 64, 96]),
    ("band", [50, 200, 1000, 5000, 20000]), ("hires", [1, 16, 128, 1024]),
    ("orego", [1, 16, 256, 2048]), ("random", [16, 32, 48, 64, 96, 128, 256, 512, 1024]),
]
E2E = [
    ("grid2", [8, 12, 24, 48, 80, 96]), ("grid3", [4, 6, 8, 12, 16]),
    ("sphere", [6, 8, 16, 32, 48, 64]), ("band", [50, 1000, 10000]),
    ("hires", [1, 16, 256]), ("orego", [1, 16, 256]), ("random", [32, 64, 128, 256, 512]),
]


def load():
    return round(os.getloadavg()[0], 2)


def kernel(binary, out):
    with open(out, "w") as sink:
        for run in (1, 2):
            for kind, sizes in KERNEL:
                for size in sizes:
                    text = subprocess.run([binary, kind, str(size)], check=True, capture_output=True, text=True).stdout
                    for line in text.splitlines():
                        row = json.loads(line)
                        row.update(run=run, load=load())
                        sink.write(json.dumps(row, sort_keys=True) + "\n")
                    sink.flush()


def counted(binary, args):
    done = subprocess.run(["perf", "stat", "-x,", "-e", "instructions:u,cycles:u", "--", binary, *args],
                          check=True, capture_output=True, text=True)
    events = {}
    for line in done.stderr.splitlines():
        cells = line.split(",")
        if len(cells) > 2 and cells[2] in ("instructions:u", "cycles:u"):
            events[cells[2][:-2]] = int(cells[0])
    return json.loads(done.stdout.strip()), events


def end_to_end(binary, out):
    with open(out, "w") as sink:
        for kind, sizes in E2E:
            for size in sizes:
                for rtol in ("1e-4", "1e-6"):
                    base = [kind, str(size), rtol]
                    check, overhead = counted(binary, [*base, "none"])
                    for run in (1, 2, 3):
                        arms = ["default", "simplicial", "supernodal"]
                        for arm in arms[run - 1:] + arms[:run - 1]:
                            row, events = counted(binary, [*base, arm])
                            for name in ("instructions", "cycles"):
                                row[name] = events[name] - overhead[name]
                            row.update(run=run, load=load(), jvp_defect=check["jvp_defect"])
                            sink.write(json.dumps(row, sort_keys=True) + "\n")
                    sink.flush()


def kernel_extra(binary, out):
    """The end-to-end sizes that KERNEL lacks (found missing by the summary)."""
    have = {(k, s) for k, sizes in KERNEL for s in sizes}
    with open(out, "a") as sink:
        for run in (1, 2):
            for kind, sizes in E2E:
                kind = {"grid2": "2", "grid3": "3"}.get(kind, kind)
                for size in sizes:
                    if (kind, size) in have:
                        continue
                    text = subprocess.run([binary, kind, str(size)], check=True, capture_output=True, text=True).stdout
                    for line in text.splitlines():
                        row = json.loads(line)
                        row.update(run=run, load=load())
                        sink.write(json.dumps(row, sort_keys=True) + "\n")


if __name__ == "__main__":
    where, out = sys.argv[1:3]
    which = sys.argv[3] if len(sys.argv) > 3 else "both"
    if which in ("both", "kernel"):
        kernel(f"{where}/uc_sparse_lu_paths", f"{out}/UC_P1_LU_KERNEL.jsonl")
    if which in ("both", "e2e"):
        end_to_end(f"{where}/uc_sparse_path_families", f"{out}/UC_P1_LU_END_TO_END.jsonl")
    if which in ("both", "kernel-extra"):
        kernel_extra(f"{where}/uc_sparse_lu_paths", f"{out}/UC_P1_LU_KERNEL.jsonl")
