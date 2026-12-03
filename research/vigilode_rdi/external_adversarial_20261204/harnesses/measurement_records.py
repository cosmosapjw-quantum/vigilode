#!/usr/bin/env python3
"""Validate and preserve finite RDI v2 measurements without inventing telemetry.

Trajectories are content-addressed by shape + little-endian float64 clocks/states.
The original JSONL bytes, primary trajectory, distinct repeat variants, sample
checks and independent error recomputation are all retained. No ranking is
inferred from a bounded repair subset.
"""
from __future__ import annotations

import argparse
import collections
import datetime
import gzip
import hashlib
import json
import math
import pathlib
import statistics
import struct
from typing import Any

SCHEMA = "RDI-external-measurement-v2"
TARGETS = (1e-4, 1e-6, 1e-8)
ERROR_KEYS = ("dense_error", "interior_dense_error", "endpoint_error")


def file_hash(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def read_rows(path: pathlib.Path):
    opener = gzip.open if path.suffix == ".gz" else open
    with opener(path, "rt", encoding="utf-8") as stream:
        for number, line in enumerate(stream, 1):
            if line.strip():
                yield number, json.loads(line)


def physical_hash(times: list[float], states: list[list[float]]) -> str:
    q, n = len(times), len(states[0])
    h = hashlib.sha256(b"RDI-physical-trajectory-f64le-v1\0")
    h.update(struct.pack("<QQ", q, n))
    for vector in [times, *states]:
        h.update(struct.pack("<" + "d" * len(vector), *vector))
    return h.hexdigest()


def independent_errors(times: list[float], states: list[list[float]], reference: dict[str, Any]) -> dict[str, float]:
    """Use Python's compensated norm, independently of adapter/library norms."""
    if times != reference["times"]:
        raise ValueError("actual requested clocks differ from the frozen reference")
    expected = reference["states"]
    if len(states) != len(times) or len(states) != len(expected):
        raise ValueError("trajectory time dimension mismatch")
    n = int(reference["n"])
    if any(len(y) != n or not all(isinstance(x, (int, float)) and math.isfinite(x) for x in y) for y in states):
        raise ValueError("trajectory state shape or finiteness mismatch")
    initial = max((abs(x - y) / (1 + abs(y)) for x, y in zip(states[0], expected[0])), default=0.0)
    if initial > 128 * math.ulp(1.0):
        raise ValueError("physical initial state is not the frozen initial condition")
    e = [math.hypot(*(x - y for x, y in zip(a, b))) / max(math.hypot(*b), 1e-30)
         for a, b in zip(states, expected)]
    return {"dense_error": max(e), "interior_dense_error": max(e[1:-1]) if len(e) > 2 else max(e),
            "endpoint_error": e[-1], "initial_state_error": initial}


def close_error(observed: Any, expected: float) -> bool:
    return (isinstance(observed, (int, float)) and math.isfinite(observed)
            and math.isclose(observed, expected, rel_tol=5e-9, abs_tol=5e-15))


def validate_row(row: dict[str, Any], refs: dict[str, Any]) -> dict[str, Any]:
    if row.get("measurement_schema") != SCHEMA:
        raise ValueError("legacy or missing measurement schema; immutable historical rows are not v2 measurements")
    cold = row.get('cold_wall_seconds')
    if cold is not None and (not isinstance(cold, (int, float)) or not math.isfinite(cold) or cold <= 0
                             or row.get('cold_timing_scope') != 'fresh_process_lifecycle'
                             or row.get('cold_measurement_status') != 'measured'):
        raise ValueError('cold latency needs a positive measured fresh-process lifecycle')
    if not row.get("timing_scope"):
        raise ValueError("missing explicit timing scope")
    if row.get("alloc_audit_source") == "VG-1_CountingAlloc_contract":
        raise ValueError("historical allocation contract cannot populate new measured zeroes")
    if str(row.get('allocation_scope', '')).startswith('not_measured') and any(row.get(k) is not None for k in ('alloc_calls', 'alloc_bytes', 'peak_traced_bytes')):
        raise ValueError('unmeasured allocations must remain null')
    ref = refs[row["case"]]
    proxy = row.get("reference_proxy")
    if not isinstance(proxy, (int, float)) or not math.isfinite(proxy) or proxy < 0 or proxy != ref["reference_proxy"]:
        raise ValueError("missing or changed reference proxy")
    if row.get("status") != "success":
        if row.get("warm_wall_seconds") is not None:
            raise ValueError("unsuccessful sample is included in warm timing")
        return {"status": "recorded_unsuccessful", "numerical_result_verified": False, "targets_attained": []}

    samples = row.get("timed_samples")
    checks = row.get("repeat_validation")
    if row.get("timed_repeats_validated") is not True or not isinstance(samples, list) or not samples:
        raise ValueError("successful timing requires validated timed samples")
    if not isinstance(checks, list):
        raise ValueError("missing per-repeat validation records")
    # Python/Julia record the primary solve as first_solve in the same list.
    first_checks = [c for c in checks if c.get('phase') == 'first_solve']
    primary_check = row.get('primary_validation')
    if primary_check is None and len(first_checks) == 1:
        primary_check = first_checks[0]
    if not isinstance(primary_check, dict):
        raise ValueError('missing unambiguous primary validation')
    timed = [c for c in checks if c.get('phase') not in ('warmup', 'first_solve') and c.get('role') != 'warmup']
    if len(timed) != len(samples):
        raise ValueError("sample count differs from per-repeat validation count")
    cap = row.get("wall_cap_seconds", 8.0)
    if not isinstance(cap, (int, float)) or not 0 < cap <= 8:
        raise ValueError("invalid solve cap")
    def check_contract(check: dict[str, Any], label: str) -> None:
        if check.get('status') != 'success' or check.get('complete') is not True:
            raise ValueError(label + ' lacks successful completion')
        if row.get('ecosystem') in ('python', 'julia'):
            flags = ('clock_matches_requested', 'initial_state_valid')
        elif row.get('ecosystem') in ('c', 'fortran', 'rust_vigilode'):
            flags = ('valid', 'clock_valid')
        else:
            raise ValueError('unknown ecosystem validation contract')
        if any(check.get(k) is not True for k in flags):
            raise ValueError(label + ' lacks affirmative numerical validation flags')
        duration = check.get('wall_seconds')
        if not isinstance(duration, (int, float)) or not math.isfinite(duration) or not 0 < duration <= cap:
            raise ValueError(label + ' has invalid or over-cap solve time')
        if row.get('ecosystem') in ('c', 'fortran') and (check.get('reached_count') != len(ref['times']) or check.get('final_t') != ref['times'][-1]):
            raise ValueError(label + ' completion clock/count mismatch')
    check_contract(primary_check, 'primary')
    if any(not isinstance(t, (int, float)) or not math.isfinite(t) or not 0 < t <= cap for t in samples):
        raise ValueError("invalid or over-cap timed sample")
    if not math.isclose(row.get("warm_wall_seconds", -1), statistics.median(samples), rel_tol=1e-12, abs_tol=1e-15):
        raise ValueError("warm median is not computed from validated samples")
    times, states = row.get("requested_times"), row.get("requested_states")
    if not isinstance(times, list) or not isinstance(states, list) or not states:
        raise ValueError("successful result lacks recomputable requested trajectory")
    primary = independent_errors(times, states, ref)
    primary_hash = physical_hash(times, states)
    variants = row.get("trajectory_variants") or []
    variant_errors: list[tuple[dict[str, Any], dict[str, float], str]] = []
    for variant in variants:
        ve = independent_errors(variant.get("requested_times", times), variant["requested_states"], ref)
        vh = physical_hash(variant.get("requested_times", times), variant["requested_states"])
        variant_errors.append((variant, ve, vh))
    envelope = {k: primary[k] for k in ERROR_KEYS}
    for k in ERROR_KEYS:
        pk = row.get("primary_" + k, primary_check.get(k))
        if not close_error(pk, primary[k]):
            raise ValueError(f"primary {k} does not reproduce from saved states")
    sample_reports = []
    for i, (check, duration) in enumerate(zip(timed, samples)):
        check_contract(check, f'timed sample {i}')
        if not math.isclose(check["wall_seconds"], duration, rel_tol=1e-12, abs_tol=1e-15):
            raise ValueError("recorded sample and validated duration differ")
        matches = check.get("trajectory_matches_primary")
        selected, phash = primary, primary_hash
        if matches is False:
            candidates = [(v, ve, vh) for v, ve, vh in variant_errors
                          if (check.get("trajectory_sha256") is not None and v.get("trajectory_sha256") == check["trajectory_sha256"])
                          or (v.get("role") == "timed" and v.get("repeat_index") == i)]
            if len(candidates) != 1:
                raise ValueError(f"timed sample {i} changed trajectory without one unambiguous preserved variant")
            _, selected, phash = candidates[0]
        elif matches is not True:
            raise ValueError(f"timed sample {i} has no primary/variant identity assertion")
        for k in ERROR_KEYS:
            if not close_error(check.get(k), selected[k]):
                raise ValueError(f"sample {i} {k} does not reproduce from saved states")
            envelope[k] = max(envelope[k], selected[k])
        sample_reports.append({"sample_index": i, "physical_trajectory_sha256": phash, **{k: selected[k] for k in ERROR_KEYS}})
    for k in ERROR_KEYS:
        if not close_error(row.get(k), envelope[k]):
            raise ValueError(f"row {k} is not the conservative primary/repeat error envelope")
    attained = [target for target in TARGETS if proxy <= target / 100 and envelope["dense_error"] + proxy <= target]
    return {"status": "verified", "numerical_result_verified": True, "physical_trajectory_sha256": primary_hash,
            "primary_recomputed": primary, "error_envelope_recomputed": envelope,
            "timed_samples_verified": len(timed), "sample_recomputation": sample_reports,
            "targets_attained": attained, "distinct_timed_trajectories": len({s["physical_trajectory_sha256"] for s in sample_reports})}


def preserve_trajectory(row: dict[str, Any], out: pathlib.Path) -> dict[str, Any]:
    # Canonical binary64 values make C JSON integers and Python/Julia floats
    # serialize identically when they represent the same physical bytes.
    times = [float(t) for t in row['requested_times']]
    states = [[float(x) for x in y] for y in row['requested_states']]
    phash = physical_hash(times, states)
    payload = json.dumps({"schema": "RDI-physical-trajectory-v1", "requested_times": times,
                          "requested_states": states}, separators=(",", ":"), allow_nan=False).encode()
    encoded = gzip.compress(payload, mtime=0)
    relative = pathlib.Path("trajectories") / (phash + ".json.gz")
    target = out / relative
    if target.exists():
        if target.read_bytes() != encoded:
            raise ValueError("content-addressed trajectory collision")
    else:
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(encoded)
    return {"path": relative.as_posix(), "sha256": hashlib.sha256(encoded).hexdigest(),
            "physical_trajectory_sha256": phash, "encoding": "gzip-json-f64", "shape": [len(times), len(states[0])]}


def verify_sidecar(descriptor: dict[str, Any], root: pathlib.Path) -> dict[str, Any]:
    path = (root / descriptor["path"]).resolve()
    if not path.is_relative_to(root.resolve()) or file_hash(path) != descriptor["sha256"]:
        raise ValueError("trajectory sidecar path/hash invalid")
    data = json.loads(gzip.decompress(path.read_bytes()))
    if descriptor.get('encoding') != 'gzip-json-f64' or data.get('schema') != 'RDI-physical-trajectory-v1':
        raise ValueError('trajectory sidecar encoding/schema invalid')
    actual_shape = [len(data['requested_times']), len(data['requested_states'][0])]
    if descriptor.get('shape') != actual_shape or len(data['requested_states']) != actual_shape[0] or any(len(y) != actual_shape[1] for y in data['requested_states']):
        raise ValueError('trajectory sidecar shape invalid')
    if physical_hash(data["requested_times"], data["requested_states"]) != descriptor["physical_trajectory_sha256"]:
        raise ValueError("physical trajectory hash invalid")
    return data


def archive(inputs: list[pathlib.Path], references: pathlib.Path, output: pathlib.Path) -> dict[str, Any]:
    if output.exists():
        raise ValueError("archive output must be fresh; historical packets are immutable")
    output.mkdir(parents=True)
    reference_bytes = references.read_bytes()
    refs_doc = json.loads(reference_bytes)
    refs = refs_doc["cases"]
    reference_sha = hashlib.sha256(reference_bytes).hexdigest()
    source_meta = []
    rows_out = []
    checks_out = []
    dispositions = collections.Counter()
    per_eco = collections.Counter()
    for path in inputs:
        before = file_hash(path)
        original = path.read_bytes()
        saved = gzip.compress(original, mtime=0)
        rel = pathlib.Path("sources") / (before[:16] + ".source.gz")
        (output / rel).parent.mkdir(parents=True, exist_ok=True)
        (output / rel).write_bytes(saved)
        for line_no, row in read_rows(path):
            if row.get('reference_sha256') is not None and row['reference_sha256'] != reference_sha:
                raise ValueError('row reference SHA does not identify the consumed frozen reference')
            audit = validate_row(row, refs)
            ident = {k: row.get(k) for k in ("ecosystem", "case", "arm", "level", "rtol", "steps")}
            checks_out.append({**ident, "source_file_sha256": before, "source_line": line_no, **audit})
            rec = dict(row)
            if rec.get("requested_states"):
                rec["trajectory_artifact"] = preserve_trajectory(rec, output)
                rec.pop("requested_times", None)
                rec.pop("requested_states", None)
            new_variants = []
            for variant in rec.get("trajectory_variants") or []:
                variant = dict(variant)
                variant.setdefault("requested_times", row["requested_times"])
                artifact = preserve_trajectory(variant, output)
                variant.pop("requested_times", None)
                variant.pop("requested_states", None)
                variant["trajectory_artifact"] = artifact
                new_variants.append(variant)
            rec["trajectory_variants"] = new_variants
            rec["independent_validation"] = audit
            rows_out.append(rec)
            dispositions[row["status"]] += 1
            per_eco[row["ecosystem"]] += 1
        after = file_hash(path)
        if before != after:
            raise ValueError("measurement input changed while archiving")
        source_meta.append({"source": str(path), "sha256_before": before, "sha256_after": after,
                            "preserved_path": rel.as_posix(), "preserved_sha256": file_hash(output / rel)})
    for filename, records in [("MEASUREMENTS.jsonl.gz", rows_out), ("RECOMPUTATION.jsonl.gz", checks_out)]:
        payload = "".join(json.dumps(r, separators=(",", ":"), allow_nan=False) + "\n" for r in records).encode()
        (output / filename).write_bytes(gzip.compress(payload, mtime=0))
    if file_hash(references) != reference_sha:
        raise ValueError('frozen reference changed during preservation')
    summary = {"schema": "RDI-measurement-preservation-v2", "generated_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
               "run_status": "completed", "assertion_tested": "Every successful row has recomputable physical trajectories and valid, conservatively aggregated timed repetitions",
               "rows": len(rows_out), "dispositions": dict(dispositions), "ecosystems": dict(per_eco),
               "successful_rows_verified": sum(c["numerical_result_verified"] for c in checks_out),
               "timed_samples_verified": sum(c.get("timed_samples_verified", 0) for c in checks_out),
               "reference_sha256": reference_sha, "reference_sha256_after": file_hash(references), "sources": source_meta,
               "ranking_status": "not_generated_from_bounded_repair_subset", "timing_authority": "diagnostic_only",
               "artifacts": {str(p.relative_to(output)): file_hash(p) for p in sorted(output.rglob("*")) if p.is_file()}}
    (output / "MANIFEST.json").write_text(json.dumps(summary, indent=2, allow_nan=False) + "\n")
    return summary


def verify_archive(root: pathlib.Path, references: pathlib.Path) -> dict[str, Any]:
    """Read only preserved bytes, rehydrate all trajectories, and rerun the gate."""
    manifest = json.loads((root / 'MANIFEST.json').read_text())
    if file_hash(references) != manifest['reference_sha256']:
        raise ValueError('reference identity changed after preservation')
    for relative, expected in manifest['artifacts'].items():
        path = (root / relative).resolve()
        if not path.is_relative_to(root.resolve()) or file_hash(path) != expected:
            raise ValueError('preserved artifact hash mismatch: ' + relative)
    for source in manifest['sources']:
        original = gzip.decompress((root / source['preserved_path']).read_bytes())
        if hashlib.sha256(original).hexdigest() != source['sha256_before'] or source['sha256_before'] != source['sha256_after']:
            raise ValueError('preserved original input bytes mismatch')
    refs = json.loads(references.read_text())['cases']
    count = samples = 0
    for _, row in read_rows(root / 'MEASUREMENTS.jsonl.gz'):
        previous = row.pop('independent_validation')
        if row.get('trajectory_artifact'):
            row.update(verify_sidecar(row.pop('trajectory_artifact'), root))
        for variant in row.get('trajectory_variants', []):
            variant.update(verify_sidecar(variant.pop('trajectory_artifact'), root))
        current = validate_row(row, refs)
        if current != previous:
            raise ValueError('archive roundtrip changes independent numerical result')
        count += 1
        samples += current.get('timed_samples_verified', 0)
    if count != manifest['rows'] or samples != manifest['timed_samples_verified']:
        raise ValueError('archive roundtrip count mismatch')
    return {'status': 'verified', 'rows': count, 'timed_samples': samples,
            'artifacts': len(manifest['artifacts'])}


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--input", type=pathlib.Path, action="append", required=True)
    ap.add_argument("--references", type=pathlib.Path, required=True)
    ap.add_argument("--out", type=pathlib.Path, required=True)
    args = ap.parse_args()
    summary = archive(args.input, args.references, args.out)
    print(json.dumps({k: summary[k] for k in ("run_status", "rows", "dispositions", "ecosystems", "timed_samples_verified")}))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
