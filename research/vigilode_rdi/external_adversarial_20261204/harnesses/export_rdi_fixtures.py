#!/usr/bin/env python3
"""Export all 20 RDI fixtures (H01..H10 + IMEX-1..6 + ADV-1..4) and REFERENCES.json into flat binary .f64/.i64 + manifest.json."""
from __future__ import annotations

import argparse
import hashlib
import json
import pathlib
import struct
import sys
import numpy as np


ROOT = pathlib.Path(__file__).resolve().parents[4]
V2_DIR = ROOT / "research/vigilode_rdi/V2"
FIX_IN = V2_DIR / "fixtures"
OUT_DIR = pathlib.Path(__file__).resolve().parents[1] / "repair_001" / "fixtures"

CASES_NEW = [f"H{i:02d}" for i in range(1, 11)]
CASES_HIST = [f"IMEX-{i}" for i in range(1, 7)] + [f"ADV-{i}" for i in range(1, 5)]
ALL_CASES = CASES_NEW + CASES_HIST


def write_f64(path: pathlib.Path, arr) -> None:
    a = np.asarray(arr, dtype="<f8").ravel(order="C")
    path.write_bytes(a.tobytes())


def write_i64(path: pathlib.Path, arr) -> None:
    a = np.asarray(arr, dtype="<i8").ravel(order="C")
    path.write_bytes(a.tobytes())


def main() -> int:
    global ROOT, V2_DIR, FIX_IN, OUT_DIR
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("output_positional", nargs="?", type=pathlib.Path)
    ap.add_argument("--repo", type=pathlib.Path, default=ROOT)
    ap.add_argument("--output", type=pathlib.Path)
    args = ap.parse_args()
    if args.output is not None and args.output_positional is not None:
        ap.error("use either positional output or --output, not both")
    ROOT = args.repo.resolve()
    V2_DIR = ROOT / "research/vigilode_rdi/V2"
    FIX_IN = V2_DIR / "fixtures"
    OUT_DIR = (args.output or args.output_positional or OUT_DIR).resolve()
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    refs_path = V2_DIR / "REFERENCES.json"
    refs = json.loads(refs_path.read_text())["cases"]
    ref_sha = hashlib.sha256(refs_path.read_bytes()).hexdigest()

    manifest_cases = []
    for cid in ALL_CASES:
        fpath = FIX_IN / f"{cid}.json"
        d = json.loads(fpath.read_text())
        r = refs[cid]
        assert r["status"] == "COMPLETE", f"Incomplete ref for {cid}"
        n = int(d["n"])
        times = d["times"]
        assert len(times) == 12
        assert times == r["times"], f"Clock mismatch for {cid}"
        assert float(d["T"]) == float(r["T"])

        write_f64(OUT_DIR / f"{cid}_y0.f64", d["y0"])
        write_f64(OUT_DIR / f"{cid}_l_y0.f64", d["G0"])
        write_f64(OUT_DIR / f"{cid}_n_y0.f64", d["F0"])
        write_f64(OUT_DIR / f"{cid}_t_eval.f64", times)
        # r["states"] has shape (12, n): row-major C layout == Fortran column-major (n, 12)
        y_ref = np.asarray(r["states"], dtype="<f8")
        assert y_ref.shape == (12, n), f"Bad ref shape {y_ref.shape} for {cid}"
        write_f64(OUT_DIR / f"{cid}_y_ref.f64", y_ref)

        lc = d["L_csc"]
        write_i64(OUT_DIR / f"{cid}_col_ptr.i64", lc["col_ptr"])
        write_i64(OUT_DIR / f"{cid}_row_idx.i64", lc["row_idx"])
        write_f64(OUT_DIR / f"{cid}_values.f64", lc["values"])

        extra = d.get("extra_f64") or []
        write_f64(OUT_DIR / f"{cid}_extra.f64", extra)

        diag = d["diagnostic"]
        write_f64(OUT_DIR / f"{cid}_diag_y.f64", diag["y"])
        write_f64(OUT_DIR / f"{cid}_diag_F.f64", diag["F"])
        write_f64(OUT_DIR / f"{cid}_diag_G.f64", diag["G"])

        manifest_cases.append(
            {
                "case": cid,
                "cohort": "new" if cid.startswith("H") else "historical",
                "n": n,
                "T": float(d["T"]),
                "times": times,
                "nnz": len(lc["values"]),
                "extra_len": len(extra),
                "diag_t": float(diag["t"]),
                "reference_proxy": float(r["reference_proxy"]),
                "supported_fixed_l": bool(d["supported"]),
                "fixture_sha256": hashlib.sha256(fpath.read_bytes()).hexdigest(),
            }
        )

    manifest = {
        "schema": "RDI-external-adversarial-fixtures-v1",
        "references_sha256": ref_sha,
        "cases": manifest_cases,
    }
    (OUT_DIR / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    tsv_lines = []
    for m in manifest_cases:
        tsv_lines.append(
            f"{m['case']} {m['cohort']} {m['n']} {m['T']:.17g} {m['nnz']} {m['extra_len']} {m['diag_t']:.17g} {m['reference_proxy']:.17g} {1 if m['supported_fixed_l'] else 0}"
        )
    (OUT_DIR / "manifest.tsv").write_text("\n".join(tsv_lines) + "\n")
    print(json.dumps({"exported_cases": len(manifest_cases), "out_dir": str(OUT_DIR), "references_sha256": ref_sha}))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
