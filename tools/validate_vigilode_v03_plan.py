#!/usr/bin/env python3
"""Validate frozen-plan identity and optional execution references, not solver correctness."""
from pathlib import Path
import argparse
import copy
import hashlib
import json
import re
import subprocess
import sys
import zipfile

ROOT = Path(__file__).resolve().parents[1]
REL = Path('docs/ssot/vigilode-v0.3-frg-20261130')
P = ROOT / REL
IDS = [f'V03-N{i:02d}' for i in range(1, 15)]
EXECUTION_REL = Path('research/vigilode_v03/EXECUTION_STATE.json')
BASE = 'efcad405a62f8cdd6b4ca8afb84e2f3ea296cf76'
ZIP_SHA = '83dc2eb0062317e2e2b298c3c794da53007c4698e3bca65b8ef35cecada4e54e'
OFFLINE_SHA = '402734a46f4a323ac5e1d9a66f3321bd54e20319e52127f4f9cafa4a796ea751'
CONTRACTS = {
    'attempt_context': 'V03-N02', 'stage_enclosure': 'V03-N03',
    'adaptive_guard': 'V03-N04', 'signed_output': 'V03-N05',
    'typed_connection': 'V03-N06', 'algebraic_reduction': 'V03-N07',
    'discrete_global_goal': 'V03-N08', 'continuous_global_goal': 'V03-N09',
    'nonlinear_or_event_adapter': 'V03-N10',
}
SPATIAL = {'C1': 1.7849483342823311, 'C2': 1.489466984922203, 'C7': 1.3328077123911466}
G0 = {'median_depth_max': 8, 'median_depth_preferred': '<8',
      'p95_depth_target': 6, 'fallback_fraction_max': 0.1,
      'temporal_order_min': 4.8, 'speedup_min': 1.15,
      'accepted_step_ratio_max': 1.2, 'spatial_adjacent_order_min': 1.9,
      'status': 'NOT_REQUALIFIED'}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def graph_checks(dag):
    nodes = dag['nodes']
    require([n['id'] for n in nodes] == IDS, 'node universe must remain exactly N01..N14')
    require(dag['node_limit'] == 14 and dag['topology_locked'], 'finite topology lock absent')
    require(dag['allowed_node_ids'] == IDS, 'allowed IDs differ')
    by_id = {n['id']: n for n in nodes}
    ports = {}
    required_fields = ['objective', 'inputs', 'outputs', 'assumptions', 'non_goals',
                       'source_paths', 'proposed_paths', 'interfaces', 'acceptance',
                       'failure_modes', 'resource_limits', 'fallback', 'completion_contract',
                       'verification_commands', 'source_references']
    for n in nodes:
        for field in required_fields:
            require(bool(n.get(field)), f'{n["id"]}: missing contract {field}')
        require(n['execution_state'] == ('ready' if n['id'] == IDS[0] else 'planned'),
                f'{n["id"]}: frozen planning snapshot has unexpected execution state')
        require(n['outcome'] is None and n['evidence_status'] == 'planned_not_executed',
                f'{n["id"]}: planning cannot claim runtime result')
        for track, prefix in [('theory_sketch', 'R'), ('coding_sketch', 'C')]:
            steps = n[track]
            require([s['id'] for s in steps] == [f'{prefix}{i}' for i in range(1,11)],
                    f'{n["id"]}: exactly ten ordered {prefix} steps required')
            for step in steps:
                require(len(step['action'].strip()) >= 15 and bool(step['artifact'].strip()),
                        f'{n["id"]}/{step["id"]}: empty sketch')
                require(step['execution_status'] == 'NOT_RUN', 'unexecuted sketch relabelled')
        for p in n['outputs']:
            require(p['port'] not in ports, f'duplicate output port {p["port"]}')
            ports[p['port']] = n['id']
        require(len({a['id'] for a in n['acceptance']}) == len(n['acceptance']),
                'duplicate acceptance ID')
        for a in n['acceptance']:
            require(bool(a['criterion']) and bool(a['method']), 'empty acceptance contract')
        for f in n['failure_modes']:
            require(all(f.get(k) for k in ['class','condition','response']), 'untyped failure')
    children = {n: set() for n in IDS}
    indeg = {n: 0 for n in IDS}
    for n in nodes:
        union = sorted({e['node'] for e in n['required_inputs']} | set(n['decision_dependencies']))
        require(n['depends_on'] == union, 'view of dependencies is inconsistent')
        for e in n['required_inputs']:
            require(e['node'] in by_id, 'unknown producer')
            require(ports.get(e['port']) == e['node'], 'required input references absent/wrong-owner port')
            require(bool(e['admission']), 'missing evidence admission rule')
        for dep in union:
            require(dep in by_id and dep != n['id'], 'unknown or self dependency')
            children[dep].add(n['id'])
            indeg[n['id']] += 1
    queue = sorted(k for k,v in indeg.items() if v == 0)
    topo = []
    while queue:
        k = queue.pop(0)
        topo.append(k)
        for child in sorted(children[k]):
            indeg[child] -= 1
            if indeg[child] == 0:
                queue.append(child)
        queue.sort()
    require(len(topo) == 14, 'cycle detected')
    require([n['id'] for n in nodes if not n['depends_on']] == [IDS[0]], 'unexpected root')
    reachable = {IDS[0]}
    for n in topo:
        if n in reachable:
            reachable.update(children[n])
    require(reachable == set(IDS), 'unreachable node')
    for start in IDS:
        seen, todo = set(), [start]
        while todo:
            k = todo.pop()
            if k not in seen:
                seen.add(k)
                todo.extend(children[k])
        require(IDS[-1] in seen, f'{start}: no path to final join')
    require(dag['handoff_contract_owners'] == CONTRACTS, 'FRG contract owner mapping changed')
    for name, owner in CONTRACTS.items():
        require(name in by_id[owner]['handoff_contracts'], 'owner node omits FRG contract')
    require(dag['global_accounting']['routes_per_result'] == 1, 'global double accounting permitted')
    require(dag['global_accounting']['unique_defect_owner_required'], 'duplicate defect ownership permitted')
    require(dag['baseline']['commit'] == BASE and dag['baseline']['offline_sha256'] == OFFLINE_SHA,
            'RC2 identity changed')
    require(dag['baseline']['production'] == 'HOLD', 'inherited production state relabelled')
    require(dag['g0_targets'] == G0, 'original G0 targets changed')
    rows = dag['baseline']['historical_spatial_failures']
    require({r['id'] for r in rows} == set(SPATIAL), 'historical failures missing')
    for r in rows:
        require(r['min_order'] == SPATIAL[r['id']] and r['threshold'] == 1.9 and
                r['status'] == 'FAIL_PRESERVED', 'historical spatial failure relabelled')
    require(dag['attachment']['sha256'] == ZIP_SHA, 'attachment identity changed')
    require(not dag['support_policy']['publication_this_task'] and
            not dag['support_policy']['runtime_changes_this_task'], 'task scope changed')
    require(not dag['execution_policy']['implicit_node_creation'], 'node proliferation enabled')
    return {'nodes':14, 'theory_steps':140, 'coding_steps':140, 'ports':len(ports),
            'edges':sum(len(n['depends_on']) for n in nodes), 'topological_order':topo}


def negative_probes(dag):
    changes = {
        'cycle': lambda d: (d['nodes'][0]['decision_dependencies'].append(IDS[-1]),
                            d['nodes'][0]['depends_on'].append(IDS[-1])),
        'missing_port': lambda d: d['nodes'][2]['required_inputs'][0].update(port='absent_port'),
        'missing_R10': lambda d: d['nodes'][5]['theory_sketch'].pop(),
        'historical_failure_to_PASS': lambda d: d['baseline']['historical_spatial_failures'][0].update(status='PASS'),
    }
    results = []
    for name, mutate in changes.items():
        d = copy.deepcopy(dag)
        mutate(d)
        try:
            graph_checks(d)
        except (ValueError, KeyError) as exc:
            results.append({'case':name, 'rejected':True, 'reason':str(exc)})
        else:
            raise ValueError(f'negative probe escaped: {name}')
    return results


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def execution_checks(dag, pointer, root=ROOT):
    """Read recorded progress without rewriting or scientifically certifying the plan."""
    declared = pointer.get('execution_state', EXECUTION_REL.as_posix())
    require(declared == EXECUTION_REL.as_posix(), 'wrong execution-state pointer')
    path = root / EXECUTION_REL
    if not path.exists():
        require(pointer['node_execution'] == 'NOT_STARTED' and pointer['next_node'] == IDS[0],
                'execution record absent but SSOT claims progress')
        return {'present': False, 'node_execution': 'NOT_STARTED', 'next_node': IDS[0],
                'ready_nodes': [IDS[0]], 'closeout_claims': []}

    require(pointer.get('execution_state') == EXECUTION_REL.as_posix(),
            'installed execution record is not declared by SSOT')
    state = json.loads(path.read_text())
    require(state['schema_version'] == '1.0.0' and state['status'] == 'ACTIVE',
            'execution record is not an active supported schema')
    require(state['plan_id'] == dag['plan_id'] and state['plan_version'] == dag['plan_version'],
            'execution record belongs to another plan')
    require(state['plan_graph'] == (REL/'DAG.json').as_posix() and
            state['plan_graph_sha256'] == sha(root/REL/'DAG.json'),
            'execution record does not bind the frozen graph bytes')
    require(state['canonical_branch'] == pointer['canonical_branch'],
            'execution branch differs from SSOT')
    require(pointer['node_execution'] == state['node_execution'] == 'RECORDED',
            'SSOT execution status disagrees with installed record')
    require([n['id'] for n in state['nodes']] == IDS,
            'execution overlay must contain exactly the frozen 14 node IDs')
    nodes = {n['id']: n for n in state['nodes']}
    planned = {n['id']: n for n in dag['nodes']}
    terminal = {'completed', 'blocked'}
    states = {'planned', 'ready', 'running'} | terminal
    outcomes = {'achieved', 'qualified_limited', 'refuted_within_scope',
                'inconclusive', 'not_selected'}
    claims = []

    def artifact_file(relative, owner):
        require(isinstance(relative, str) and bool(relative), 'missing execution artifact path')
        subtree = root/'research/vigilode_v03'/owner.replace('V03-', '')
        target = root/relative
        require(not Path(relative).is_absolute() and
                target.resolve().is_relative_to(subtree.resolve()),
                f'{owner}: artifact path escapes its node record')
        require(target.is_file(), f'{owner}: execution artifact absent: {relative}')
        return target

    for node_id, row in nodes.items():
        require(row['execution_state'] in states, f'{node_id}: unknown execution state')
        is_terminal = row['execution_state'] in terminal
        if row['execution_state'] == 'completed':
            require(row['outcome'] in outcomes, f'{node_id}: completed node lacks disposition')
        else:
            require(row.get('outcome') is None, f'{node_id}: unfinished node claims an outcome')
        ports = row.get('outputs', {})
        require(isinstance(ports, dict), f'{node_id}: outputs must be a named-port object')
        expected = {p['port'] for p in planned[node_id]['outputs']}
        require(set(ports) <= expected, f'{node_id}: unknown output port')
        if row['execution_state'] == 'completed':
            require(set(ports) == expected, f'{node_id}: completed node omits an output disposition')
        for name, port in ports.items():
            require(port['owner'] == node_id, f'{node_id}/{name}: wrong port owner')
            require(port['availability'] in {'available', 'unavailable'},
                    f'{node_id}/{name}: unknown port availability')
            require(bool(port['evidence_status']), f'{node_id}/{name}: missing evidence classification')
            artifact = artifact_file(port['path'], node_id)
            if 'sha256' in port:
                require(sha(artifact) == port['sha256'], f'{node_id}/{name}: artifact hash mismatch')
        if is_terminal:
            record_path = artifact_file(row['record'], node_id)
            require(record_path.suffix == '.json', f'{node_id}: closeout must be a JSON record')
            record = json.loads(record_path.read_text())
            require(record.get('node_id', record.get('node')) == node_id,
                    f'{node_id}: closeout record belongs to another node')
            require(record['execution_state'] == row['execution_state'] and
                    record.get('outcome') == row.get('outcome'),
                    f'{node_id}: closeout and overlay disposition disagree')
            claims.append({'node': node_id, 'record': row['record'],
                           'execution_state': record['execution_state'],
                           'outcome': record.get('outcome'),
                           'interpretation': 'Claim read from node closeout; not established by this structural check.'})
        elif row.get('record') is not None:
            artifact_file(row['record'], node_id)

    for node_id, row in nodes.items():
        if row['execution_state'] not in {'ready', 'running', 'completed'}:
            continue
        for required in planned[node_id]['required_inputs']:
            producer = nodes[required['node']]
            require(producer['execution_state'] == 'completed',
                    f'{node_id}: required producer {required["node"]} is not completed')
            port = producer.get('outputs', {}).get(required['port'])
            require(port is not None and port['availability'] == 'available',
                    f'{node_id}: required port {required["port"]} is unavailable')
        for predecessor in planned[node_id]['decision_dependencies']:
            require(nodes[predecessor]['execution_state'] in terminal,
                    f'{node_id}: decision dependency {predecessor} is not terminal')

    ready = [n['id'] for n in state['nodes'] if n['execution_state'] == 'ready']
    require(state['ready_nodes'] == ready, 'ready-node list disagrees with node records')
    require(pointer['next_node'] == state['next_node'], 'SSOT next node disagrees with execution record')
    if state['next_node'] is None:
        require(not ready, 'ready node exists but next-node pointer is empty')
    else:
        require(state['next_node'] in ready, 'next node is not ready')
    return {'present': True, 'path': EXECUTION_REL.as_posix(), 'node_execution': 'RECORDED',
            'next_node': state['next_node'], 'ready_nodes': ready, 'closeout_claims': claims,
            'admission_scope': 'Dependency and artifact availability only; consumers must check each scientific admission condition.'}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--require-repo', action='store_true', help='also inspect actual original source files')
    parser.add_argument('--output', type=Path, help='optional result JSON outside immutable inputs')
    args = parser.parse_args()
    dag = json.loads((P/'DAG.json').read_text())
    result = graph_checks(dag)
    result['negative_probes'] = negative_probes(dag)
    pointer = json.loads((ROOT/'SSOT.json').read_text())
    require(pointer['graph'] == (REL/'DAG.json').as_posix(), 'wrong active graph pointer')
    require(pointer['canonical_branch'] == dag['canonical_branch'], 'canonical branch disagreement')
    require(pointer['plan_id'] == dag['plan_id'] and pointer['plan_version'] == dag['plan_version'],
            'plan identity disagreement')
    result['execution_overlay'] = execution_checks(dag, pointer)
    for f in ['SSOT.md','AGENTS.md','CLAUDE.md','README.md']:
        require('SSOT' in (ROOT/f).read_text(), f'{f}: active discovery pointer absent')
    archive = P/'inputs/FRG_HANDOFF.zip'
    require(sha(archive) == ZIP_SHA, 'original ZIP changed')
    with zipfile.ZipFile(archive) as z:
        require(len(z.infolist()) == 55, 'unexpected archive inventory')
        for entry in z.infolist():
            dest = P/'inputs/FRG_HANDOFF'/entry.filename
            require(dest.resolve().is_relative_to((P/'inputs/FRG_HANDOFF').resolve()), 'unsafe archive path')
            require(dest.read_bytes() == z.read(entry), f'extracted source changed: {entry.filename}')
    count = 0
    input_root = P/'inputs/FRG_HANDOFF'
    for line in (input_root/'MANIFEST.sha256').read_text().splitlines():
        digest, path = line.split(maxsplit=1)
        require(sha(input_root/path.lstrip('*')) == digest, 'input manifest mismatch')
        count += 1
    require(count == 54, 'input manifest count changed')
    result['input_manifest_items'] = count
    exact = json.loads((P/'evidence/exact/REPRODUCTION_RESULT.json').read_text())
    require(exact['all_pass'] and exact['assertions'] == [31,22,114], 'exact fixture reproduction missing')
    require(all(x['exit_code'] == 0 for x in exact['runs']), 'exact command did not complete')
    audit = json.loads((P/'evidence/BASELINE_AUDIT.json').read_text())
    require(audit['head'] == BASE and audit['attachment_commit_is_ancestor'], 'source bridge mismatch')
    require(len(audit['core_source_files']) == 13 and all(x['byte_identical'] for x in audit['core_source_files']),
            'source-identity evidence missing')
    result['source_check_mode'] = 'planning_payload_only'
    if args.require_repo:
        require((ROOT/'Cargo.toml').exists(), 'full repo required but absent')
        for n in dag['nodes']:
            for path in n['source_paths']:
                require((ROOT/path).exists(), f'observed source path absent: {path}')
        for f in audit['core_source_files']:
            require(sha(ROOT/f['path']) == f['sha256'], f'core source changed: {f["path"]}')
        result['source_check_mode'] = 'actual_repository_sources_checked'
    for n in dag['nodes']:
        require((P/n['node_contract_file']).exists(), 'node view missing')
        for path in n['source_references']:
            require((P/path).exists(), 'missing node source reference')
    render = subprocess.run([sys.executable,str(ROOT/'tools/render_vigilode_v03_plan.py'),'--check'],
                            capture_output=True,text=True)
    require(render.returncode == 0, 'generated views stale: '+render.stdout+render.stderr)
    result['generated_views'] = 'current'
    lock = json.loads((P/'TOPOLOGY_LOCK.json').read_text())
    topology = [{'id':n['id'],'depends_on':n['depends_on']} for n in dag['nodes']]
    digest = hashlib.sha256(json.dumps(topology,sort_keys=True,separators=(',',':')).encode()).hexdigest()
    require(lock['sha256'] == digest and lock['node_ids'] == IDS, 'locked topology changed')
    result['topology_sha256'] = digest
    manifest = json.loads((P/'PLAN_MANIFEST.json').read_text())
    for record in manifest['files']:
        require(sha(ROOT/record['path']) == record['sha256'], 'plan content hash mismatch: '+record['path'])
    result['manifest_files'] = len(manifest['files'])
    # Check authored Markdown local links, excluding immutable upstream/history notes.
    docs = [P/x for x in ['README.md','RESEARCH_PLAN_KO.md','DEVELOPMENT_PLAN_KO.md',
                         'COMMON_CONTRACTS.md','INTERFACES.md','VALIDATION_PROTOCOL.md','ADOPTION_MATRIX.md']]
    docs += [ROOT/'SSOT.md']
    for doc in docs:
        body = re.sub(r'\\\[.*?\\\]', '', doc.read_text(), flags=re.S)
        body = re.sub(r'```.*?```', '', body, flags=re.S)
        for dest in re.findall(r'\]\(([^\s)]+)\)', body):
            if '://' in dest or dest.startswith('#'):
                continue
            dest = dest.split('#')[0]
            require((doc.parent/dest).resolve().exists(), f'broken local link in {doc.name}: {dest}')
    result.update(status='PASS',scope='Frozen-plan structure/input identity and execution-reference consistency only; node scientific claims are read from their closeouts, not established by this validator.',
                  rust_solver_tests_this_task='NOT_RUN_BY_THIS_VALIDATOR',
                  new_node_execution=result['execution_overlay']['node_execution'])
    text = json.dumps(result,ensure_ascii=False,indent=2)+'\n'
    if args.output:
        args.output.parent.mkdir(parents=True,exist_ok=True)
        args.output.write_text(text)
    print(text,end='')


if __name__ == '__main__':
    try:
        main()
    except (ValueError,KeyError,OSError,AssertionError) as exc:
        print(json.dumps({'status':'FAIL','error':str(exc),'scope':'plan validation'},ensure_ascii=False))
        sys.exit(1)
