#!/usr/bin/env python3
"""Freeze exact executed artifacts, then invoke the genuine Mathbox v2 runner."""
from pathlib import Path
import argparse
import hashlib
import json
import os
import subprocess
import sys
import time
from datetime import datetime, timezone

P = Path(__file__).resolve().parent
ROOT = P.parents[2]
parser = argparse.ArgumentParser()
parser.add_argument('--unit-deadline-utc', required=True, help='UTC deadline for the currently authorized bounded work unit')
parser.add_argument('--output-name', default='campaign_001')
args = parser.parse_args()
assert Path(args.output_name).name == args.output_name and args.output_name not in ('', '.', '..')
OUT = P / args.output_name
assert not OUT.exists(), 'fresh run directory required'
assert set(os.sched_getaffinity(0)) == {2}, 'invoke this launcher through taskset -c 2'
unit_deadline = datetime.fromisoformat(args.unit_deadline_utc.replace('Z', '+00:00')).timestamp()
campaign_timeout = min(1800, int(unit_deadline - time.time() - 900))
assert campaign_timeout > 0, 'unit deadline reached; preserve existing evidence and do not launch'
artifacts = set()
for name in ['Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml']:
    if (ROOT / name).is_file():
        artifacts.add(name)
for f in (ROOT / 'crates').rglob('*'):
    if f.is_file() and (f.suffix == '.rs' or f.name == 'Cargo.toml'):
        artifacts.add(str(f.relative_to(ROOT)))
for name in ['profile_campaign.py', 'launch_campaign.py', 'CONTRACT.json', 'THEORY_CONTRACT.md',
             'ENVIRONMENT.json', 'SYMBOLIC_COST_CHECK.json', 'INTEGER_COST_CHECK.json',
             'mathbox_tools/run_experiment.py', 'mathbox_tools/validate_manifest.py']:
    artifacts.add(str((P / name).relative_to(ROOT)))
artifacts.add('research/vigilode_rdi/V2/REFERENCES.json')
for c in ['H01', 'H04', 'H08', 'IMEX-1']:
    artifacts.add(f'research/vigilode_rdi/V2/fixtures/{c}.json')
for name in ['rdi_profile', 'rdi_profile_alloc']:
    artifacts.add(f'target/measurement/examples/{name}')
contract_path = P / 'MATHBOX_CONTRACT.json'
artifacts.add(str(contract_path.relative_to(ROOT)))
artifacts = sorted(artifacts)
for name in artifacts:
    assert ROOT / name == contract_path or (ROOT / name).is_file(), name
contract = {
    'claim_id': 'VIGILODE-PROFILE-POLICY-003-finite-campaign',
    'mathematics': {
        'assertion_tested': 'Exact frozen IVP identity; 612 primary calls on 17 predetermined API/backend pairs; raw requested-clock/state/work/API validation; 68 separate instrumentation audits; 70 actual-route diagnostics; fixed error-only admission then paired timing.',
        'coefficient_domain': 'IEEE754 binary64 native integration; Python binary64 reference norms; integer work/allocation counts; seeded bootstrap',
        'conventions': 'Identity mass, fixed declared L for IMEX; physical requested clock; q2 endpoints and q12 full clock separately; interior control Off explicitly. No changing numerical formulas or default method.',
        'inputs': ['frozen V2 references and four fixture descriptions', 'source-built native APIs and two separate profiling binaries', 'CONTRACT.json with preregistered protocol'],
        'bounds': {'cases': ['H01', 'H04', 'H08', 'IMEX-1'], 'rtol_primary': 1e-8,
                   'rtol_H04_k1_reset': 1e-6, 'q': [2, 12], 'lifecycles': ['fresh', 'reuse'],
                   'warmup_blocks': 3, 'timed_blocks': 15, 'primary_calls': 612,
                   'all_native_profile_calls': 750, 'fixture_calls': 4,
                   'native_wall_seconds': 120, 'raw_bytes': 2147483648,
                   'bootstrap_draws': 10000, 'bootstrap_seed': 20261203},
        'non_claims': ['No theorem or universal solver speed ranking', 'No production default change or original G0 pass',
                       'Reference proxy is empirical, not an enclosure', 'No foreign allocator/RSS/peak live bytes inference',
                       'Shared host with unreserved SMT sibling; no exclusive-host performance guarantee']},
    'software': [{'name': 'rustc', 'version': subprocess.check_output(['rustc', '--version'], text=True).strip()},
                 {'name': 'cargo', 'version': subprocess.check_output(['cargo', '--version'], text=True).strip()},
                 {'name': 'Python', 'version': sys.version.split()[0]},
                 {'name': 'Mathbox runner/validator', 'version': 'v2 byte-identical preserved tools from dense repair002'},
                 {'name': 'native build profile', 'version': 'measurement; offline; source/binary hashes pinned'}],
    'random_seed': 20261203,
    'execution_artifacts': artifacts,
    'result': 'Execution and finite independent checks only; see campaign RESULTS.json for scientific interpretation.'}
contract_path.write_text(json.dumps(contract, indent=2) + '\n')
freeze = {name: hashlib.sha256((ROOT / name).read_bytes()).hexdigest() for name in artifacts}
(P / 'EXECUTION_INPUTS.json').write_text(json.dumps({'created_utc': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()),
                                                  'artifact_sha256': freeze}, indent=2) + '\n')
argv = ['python3', str(P / 'mathbox_tools/run_experiment.py'), '--root', str(ROOT),
        '--contract', str(contract_path), '--output', str(OUT.relative_to(ROOT)),
        '--result', str((OUT / 'RESULTS.json').relative_to(ROOT)), '--timeout', str(campaign_timeout),
        '--max-output-bytes', '1048576', '--max-memory-bytes', '8589934592',
        '--max-cpu-seconds', '1200', '--max-cores', '1', '--max-threads', '1']
for name in artifacts:
    argv.extend(['--input', name])
argv.extend(['--', 'python3', str(P / 'profile_campaign.py'), '--root', str(ROOT), '--output', str(OUT)])
(P / 'CAMPAIGN_COMMAND.json').write_text(json.dumps({'argv': argv, 'launch_affinity': [2],
    'launcher_argv': sys.argv, 'unit_deadline_utc': args.unit_deadline_utc, 'reserved_closeout_seconds': 900}, indent=2) + '\n')
start = time.monotonic()
result = subprocess.run(argv, cwd=ROOT)
(P / 'CAMPAIGN_EXIT.json').write_text(json.dumps({'exit_code': result.returncode, 'wall_seconds': time.monotonic()-start}, indent=2) + '\n')
raise SystemExit(result.returncode)
