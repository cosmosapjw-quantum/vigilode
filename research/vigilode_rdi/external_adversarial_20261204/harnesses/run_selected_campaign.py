#!/usr/bin/env python3
"""Run an explicit bounded selection, preserve failures, and archive v2 outputs.

The JSON selection is {"jobs": [{"ecosystem":"c", "case":"H01",
"arm":"c_ark548_klu", "rtol":1e-6, "repeats":3}]}.
Historical output paths and implicit /tmp dependency locations are never used.
"""
from __future__ import annotations
import argparse
import datetime
import hashlib
import json
import math
import os
import pathlib
import signal
import subprocess
import sys
import time
from measurement_records import file_hash
from build_identity import verify_build_identity

THREAD_ENV = {k: '1' for k in ('RAYON_NUM_THREADS', 'OMP_NUM_THREADS', 'OPENBLAS_NUM_THREADS',
    'MKL_NUM_THREADS', 'NUMEXPR_NUM_THREADS', 'JULIA_NUM_THREADS', 'VECLIB_MAXIMUM_THREADS')}
THREAD_ENV.update(PYTHONDONTWRITEBYTECODE='1', XLA_FLAGS='--xla_cpu_multi_thread_eigen=false intra_op_parallelism_threads=1')


def snapshot(paths):
    return {str(p.resolve()): file_hash(p) for p in sorted(set(paths))}


def stop_group(proc):
    try:
        os.killpg(proc.pid, signal.SIGTERM)
        proc.wait(timeout=1)
    except subprocess.TimeoutExpired:
        os.killpg(proc.pid, signal.SIGKILL)
        proc.wait(timeout=2)
    except ProcessLookupError:
        pass


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--selection', type=pathlib.Path, required=True)
    ap.add_argument('--out', type=pathlib.Path, required=True)
    ap.add_argument('--repo-root', type=pathlib.Path, default=pathlib.Path(__file__).resolve().parents[4])
    ap.add_argument('--build-dir', type=pathlib.Path)
    ap.add_argument('--fixtures', type=pathlib.Path, help='exported C/Fortran binary fixture directory')
    ap.add_argument('--rust-binary', type=pathlib.Path)
    ap.add_argument('--python-bin', type=pathlib.Path)
    ap.add_argument('--julia-bin', type=pathlib.Path)
    ap.add_argument('--julia-project', type=pathlib.Path)
    ap.add_argument('--core', type=int, default=0)
    ap.add_argument('--wall-budget', type=float, default=7200)
    args = ap.parse_args()
    args.repo_root = args.repo_root.resolve()
    args.out = args.out.resolve()
    if args.out.exists():
        ap.error('choose a fresh output directory; implicit append/resume is disabled')
    if not 0 < args.wall_budget <= 7200 or args.core not in os.sched_getaffinity(0):
        ap.error('require wall budget <= 7200 seconds and an available CPU core')
    selection_bytes = args.selection.read_bytes()
    jobs = json.loads(selection_bytes).get('jobs')
    if not isinstance(jobs, list) or not 1 <= len(jobs) <= 64:
        ap.error('selection must explicitly contain 1..64 jobs')
    base = args.repo_root / 'research/vigilode_rdi/external_adversarial_20261204'
    harness = base / 'harnesses'
    references = args.repo_root / 'research/vigilode_rdi/V2'
    cases = json.loads((references / 'REFERENCES.json').read_text())['cases']
    compiled = []
    checked_build = None
    for i, job in enumerate(jobs):
        eco, case, arm = job.get('ecosystem'), job.get('case'), job.get('arm')
        repeats = job.get('repeats', 3)
        if case not in cases or not isinstance(arm, str) or not isinstance(repeats, int) or not 1 <= repeats <= 15:
            ap.error('invalid case, arm, or repeat count in selection')
        jobdir = args.out / f'{i:03d}_{eco}'
        out = jobdir / 'measurements.jsonl'
        watchdog = jobdir / 'phase.json'
        common = ['--case', case, '--arm', arm, '--repeats', str(repeats), '--wall-cap', '8', '--out', str(out)]
        if eco == 'rust_vigilode' and job.get('steps'):
            if not isinstance(job['steps'], int) or job['steps'] <= 0:
                ap.error('positive integer steps required')
            common += ['--steps', str(job['steps'])]
        else:
            rtol = job.get('rtol')
            if not isinstance(rtol, (int, float)) or not math.isfinite(rtol) or rtol <= 0:
                ap.error('positive finite rtol required')
            common += ['--rtol', str(rtol)]
        paths = [references / 'REFERENCES.json', pathlib.Path(__file__).resolve(), harness / 'measurement_records.py', harness / 'aggregate_and_report.py', harness / 'build_identity.py']
        build_identity = None
        if eco in ('c', 'fortran'):
            if args.build_dir is None or args.fixtures is None:
                ap.error('--build-dir and --fixtures required for C/Fortran')
            if repeats > 8:
                ap.error('C/Fortran adapters support at most 8 timed repetitions')
            if checked_build is None:
                checked_build = verify_build_identity(args.build_dir, args.repo_root)
            build_identity = checked_build
            paths += [pathlib.Path(p) for p in checked_build['verified_paths']]
            binary = args.build_dir.resolve() / ('rdi_c_sundials_bench' if eco == 'c' else 'rdi_fortran_bench')
            source = harness / ('rdi_c_sundials_bench.c' if eco == 'c' else 'rdi_fortran_bench.f90')
            cmd = [str(binary), '--fixtures', str(args.fixtures.resolve()), *common]
            paths += [binary, source, *[p for p in args.fixtures.rglob('*') if p.is_file()]]
        elif eco == 'rust_vigilode':
            if args.rust_binary is None:
                ap.error('--rust-binary required')
            source = harness / 'run_rust_native_warm.py'
            cmd = [sys.executable, '-B', str(source), '--repo-root', str(args.repo_root), '--binary', str(args.rust_binary.resolve()), *common]
            paths += [args.rust_binary.resolve(), source, args.repo_root / 'research/vigilode_rdi/local_benchmark/runtime/results/calibration_001/METRICS.jsonl']
        elif eco in ('python', 'julia'):
            source = harness / ('rdi_python_bench.py' if eco == 'python' else 'rdi_julia_sciml_bench.jl')
            if eco == 'python':
                if args.python_bin is None:
                    ap.error('--python-bin required')
                # Keep the venv entrypoint path; resolving its symlink would
                # silently select the system interpreter/environment instead.
                cmd = [str(args.python_bin.absolute()), '-B', str(source)]
                paths += [args.python_bin.resolve()]
            else:
                if args.julia_bin is None or args.julia_project is None:
                    ap.error('--julia-bin and --julia-project required')
                cmd = [str(args.julia_bin.absolute()), '--project=' + str(args.julia_project.resolve()), str(source)]
                paths += [args.julia_bin.resolve(), args.julia_project / 'Project.toml', args.julia_project / 'Manifest.toml']
            cmd += ['--repo-root', str(args.repo_root), '--reference-dir', str(references),
                    '--fixtures', str(references / 'fixtures'), '--warmup-cap', '60', '--watchdog-state', str(watchdog), *common]
            paths += [source, references / 'fixtures' / (case + '.json')]
        else:
            ap.error('unknown ecosystem')
        for p in paths:
            if not p.is_file():
                ap.error('missing explicit input: ' + str(p))
        compiled.append((job, jobdir, out, watchdog, ['taskset', '-c', str(args.core), *cmd], paths, build_identity))
    args.out.mkdir(parents=True)
    (args.out / 'SELECTION.json').write_bytes(selection_bytes)
    env = dict(os.environ, **THREAD_ENV)
    campaign_start = time.monotonic()
    started = datetime.datetime.now(datetime.timezone.utc).isoformat()
    receipts, raw_inputs = [], []
    source_root = subprocess.check_output(['git', '-C', str(args.repo_root), 'rev-parse', 'HEAD'], text=True).strip()
    dirty = bool(subprocess.check_output(['git', '-C', str(args.repo_root), 'status', '--porcelain'], text=True))
    for job, directory, output, state, cmd, paths, build_identity in compiled:
        directory.mkdir()
        before = snapshot(paths)
        if build_identity is not None and any(before.get(p) != expected for p, expected in build_identity['verified_paths'].items()):
            (directory / 'PRELAUNCH_FAILURE.json').write_text(json.dumps({'status': 'inputs-changed',
                'reason': 'build identity changed after preflight', 'expected': build_identity['verified_paths'], 'actual': before}, indent=2) + '\n')
            return 1
        receipt = {'job': job, 'command': cmd, 'input_sha256_before': before, 'thread_env': THREAD_ENV,
                   'commit': source_root, 'dirty': dirty, 'started_utc': datetime.datetime.now(datetime.timezone.utc).isoformat(),
                   'solve_cap_seconds': 8, 'warmup_cap_seconds': 60, 'core': args.core, 'timing_authority': 'diagnostic_only'}
        if build_identity is not None:
            receipt['verified_build_identity'] = {k: v for k, v in build_identity.items() if k != 'verified_paths'}
        (directory / 'COMMAND.json').write_text(json.dumps(receipt, indent=2) + '\n')
        status, reason = 'completed', ''
        start = time.monotonic()
        # Imports may be expensive; phase deadlines become authoritative once a
        # solver/warmup starts. A separate hard process cap covers idle/import code.
        process_cap = 180 + 8 * (job.get('repeats', 3) + 3)
        with (directory / 'stdout.log').open('wb') as stdout, (directory / 'stderr.log').open('wb') as stderr:
            proc = subprocess.Popen(cmd, cwd=args.repo_root, env=env, stdout=stdout, stderr=stderr, start_new_session=True)
            while proc.poll() is None:
                now = time.monotonic()
                if now - campaign_start > args.wall_budget or now - start > process_cap:
                    status, reason = 'timeout', 'campaign_or_process_deadline'
                if state.exists():
                    try:
                        phase = json.loads(state.read_text())
                        deadline = phase.get('deadline_epoch')
                        if phase.get('phase') != 'idle' and isinstance(deadline, (int, float)) and time.time() > deadline + 0.1:
                            status, reason = 'timeout', 'phase_deadline:' + str(phase.get('phase'))
                    except (json.JSONDecodeError, OSError):
                        pass
                if sum(p.stat().st_size for p in args.out.rglob('*') if p.is_file()) > 2 * 1024**3:
                    status, reason = 'output-limit', '2_GiB_campaign_output_limit'
                if status != 'completed':
                    stop_group(proc)
                    break
                time.sleep(0.02)
        rc = proc.wait()
        after = snapshot(paths)
        if before != after:
            status, reason = 'inputs-changed', 'source_or_binary_or_fixture_changed'
        elif status == 'completed' and rc != 0:
            status, reason = 'failed', 'nonzero_process_exit'
        elif status == 'completed' and (not output.exists() or output.stat().st_size == 0):
            status, reason = 'result-missing', 'empty_measurement_file'
        if status == 'completed':
            try:
                records = [json.loads(line) for line in output.read_text().splitlines() if line.strip()]
                if len(records) != 1:
                    raise ValueError('selected job must emit exactly one row')
                row = records[0]
                if any(row.get(key) != job[key] for key in ('ecosystem', 'case', 'arm')):
                    raise ValueError('measurement identity differs from selected job')
                if job.get('steps'):
                    if row.get('steps') != job['steps']:
                        raise ValueError('step setting differs from selected job')
                elif not math.isclose(row.get('rtol', -1), job['rtol'], rel_tol=1e-12, abs_tol=0):
                    raise ValueError('rtol differs from selected job')
                if row.get('status') == 'success' and len(row.get('timed_samples', [])) != job.get('repeats', 3):
                    raise ValueError('validated repeat count differs from selection')
            except (ValueError, TypeError, KeyError) as exc:
                status, reason = 'result-invalid', str(exc)
        receipt.update(input_sha256_after=after, status=status, reason=reason,
                       exit_code=rc, wall_seconds=time.monotonic() - start,
                       output_sha256=file_hash(output) if output.exists() else None)
        (directory / 'RUN.json').write_text(json.dumps(receipt, indent=2) + '\n')
        receipts.append(receipt)
        if status == 'completed':
            raw_inputs.append(output)
        else:
            break
    summary = {'schema': 'RDI-bounded-campaign-v2', 'started_utc': started, 'runtime_seconds': time.monotonic() - campaign_start,
               'status': 'completed' if len(receipts) == len(jobs) and all(r['status'] == 'completed' for r in receipts) else 'incomplete',
               'jobs_requested': len(jobs), 'jobs_executed': len(receipts), 'jobs': receipts}
    (args.out / 'CAMPAIGN.json').write_text(json.dumps(summary, indent=2) + '\n')
    if summary['status'] != 'completed':
        print(json.dumps({'status': summary['status'], 'directory': str(args.out)}))
        return 1
    aggregate = [sys.executable, '-B', str(harness / 'aggregate_and_report.py'), '--references', str(references / 'REFERENCES.json'), '--out', str(args.out / 'archive')]
    for raw in raw_inputs:
        aggregate += ['--input', str(raw)]
    aggregation_start = time.monotonic()
    with (args.out / 'aggregate.stdout.log').open('wb') as stdout, (args.out / 'aggregate.stderr.log').open('wb') as stderr:
        result = subprocess.run(aggregate, timeout=120, check=False, stdout=stdout, stderr=stderr)
    (args.out / 'AGGREGATION_RUN.json').write_text(json.dumps({'command': aggregate, 'exit_code': result.returncode,
        'wall_seconds': time.monotonic() - aggregation_start, 'status': 'completed' if result.returncode == 0 else 'failed'}, indent=2) + '\n')
    return result.returncode


if __name__ == '__main__':
    raise SystemExit(main())
