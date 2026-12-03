"""Replay the H0 reference metric and bind the evidence consumed by H1. Stdlib only."""
import hashlib
import json
import math
from pathlib import Path
import subprocess

OUT = Path(__file__).resolve().parent
ROOT = OUT.parents[2]
H0 = OUT.parent / "H0"
H0_RESULT = "86616230b109e830034618e60ef30c572815451e"
COORDINATOR = "e47d0b838ee455cb46db0e66f38486d0f426a38e"


def git_bytes(*args):
    return subprocess.check_output(["git", "-C", str(ROOT), *args])


def bound(path, revision):
    repo_path = path.relative_to(ROOT).as_posix()
    data = path.read_bytes()
    if git_bytes("show", f"{revision}:{repo_path}") != data:
        raise ValueError(f"{repo_path} differs from {revision}")
    return hashlib.sha256(data).hexdigest()


def load(path):
    return json.loads(path.read_bytes())


def check():
    baseline = load(H0 / "BASELINE_LOCK.json")
    reference = load(H0 / baseline["reference"])["cases"]
    raw = load(H0 / baseline["new_pilot"])
    old = load(H0 / baseline["analysis"])
    node = load(H0 / "RESULT.json")
    files = {"RESULT.json", "ASSET_MAP.json", "BASELINE_LOCK.json", "CORPUS_LOCK.json",
             baseline["reference"], baseline["new_pilot"], baseline["analysis"]}
    hashes = {name: bound(H0 / name, H0_RESULT) for name in sorted(files)}
    for name, port in node["ports"].items():
        assert hashes[name + ".json"] == port["sha256"]
    assets = load(H0 / "ASSET_MAP.json")
    sources = {key: assets[key]["source"] for key in ("dopri", "rodas", "imex_rosenbrock", "frg_imex_algebra")}
    used_sources = {path: bound(ROOT / path, baseline["source"]) for path in sources.values()}
    controls = {case["case_id"]: case for case in raw["cases"]}
    errors = []
    delta = 0.0
    for row, recorded in zip(raw["rows"], old["rows"], strict=True):
        key = ("case_id", "arm", "rtol", "rep")
        assert all(row[k] == recorded[k] for k in key)
        assert row["success"] and recorded["success"]
        cid = row["case_id"]
        ref = reference[cid]["reference"]
        assert len(row["y"]) == len(ref) == len(controls[cid]["times"])
        trajectory = []
        for state, reference_state in zip(row["y"], ref, strict=True):
            assert len(state) == len(reference_state) == controls[cid]["n"]
            relative = math.dist(state, reference_state) / max(math.hypot(*reference_state), 1e-30)
            trajectory.append(relative)
        for actual, expected in ((max(trajectory), recorded["dense_error"]), (trajectory[-1], recorded["endpoint_error"])):
            assert math.isclose(actual, expected, rel_tol=2e-14, abs_tol=1e-18)
            delta = max(delta, abs(actual - expected))
        errors.append((cid, row["arm"], max(trajectory)))
    cells = []
    for cid, ref in reference.items():
        proxy = ref["proxy"]
        arms = [[e for c, a, e in errors if c == cid and a == arm]
                for arm in ("ros_imex_ark43", "sparse_lu_sym_reuse")]
        for target in (1e-4, 1e-6, 1e-8):
            feasible = [(a,b) for a in arms[0] for b in arms[1]
                        if max(a,b)+proxy <= target and proxy <= target/100]
            strict = any(min(a,b)>proxy and (max(a,b)+proxy)/(min(a,b)-proxy)<=1.25 for a,b in feasible)
            cell = next(r for r in old["comparisons"] if r["case"] == cid and r["target"] == target)
            assert bool(cell["strict"]) == strict and bool(cell["ceiling"]) == bool(feasible)
            cells.append(dict(case=cid, target=target, strict=strict, joint_ceiling=bool(feasible)))
    return dict(predecessor=H0_RESULT, coordinator=COORDINATOR,
                authority_ssot_sha256=bound(ROOT / "RDI_SSOT.json", COORDINATOR),
                h0_sha256=hashes, pinned_native_seams=used_sources, control_source=baseline["source"],
                independent_metric="stdlib math.dist / hypot; all strictly paired times and dimensions",
                reference_shapes={c:[len(r["reference"]),len(r["reference"][0])] for c,r in reference.items()},
                reference_disagreement={c:r["proxy"] for c,r in reference.items()},
                rows=len(errors), max_abs_metric_replay_difference=delta, cells=cells,
                use="Past trajectories constrain performance interpretation. H1 tests one-step map identity.")


if __name__ == "__main__":
    print(json.dumps(check(), indent=2, allow_nan=False))
