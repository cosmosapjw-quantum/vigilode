#!/usr/bin/env python3
"""Run the five fixed N01 characterization commands; record real output."""
from pathlib import Path
import argparse
import datetime
import hashlib
import json
import os
import re
import subprocess
import time

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    ap=argparse.ArgumentParser()
    ap.add_argument('--vendor-dir',required=True)
    ap.add_argument('--target-dir',required=True)
    ap.add_argument('--attempt-id',required=True,help='Unique evidence directory; existing attempts are never overwritten.')
    args=ap.parse_args()
    if not re.fullmatch(r'attempt[0-9]{2}_[a-z0-9_]+', args.attempt_id):
        ap.error('attempt-id must be attemptNN_description')
    commands=[
        ('bridge',['--test','frg_representation_bridge','--','--nocapture']),
        ('fatal_prefix',['--test','frontier_fatal_session_contracts','terminal_callbacks_stop_once_and_preserve_prefix_on_supported_routes','--','--exact','--nocapture']),
        ('compressed_jvp',['--test','release_sparse_jvp_failure','recoverable_color_then_fatal_is_charged','--','--exact','--nocapture']),
        ('malformed_rhs',['--test','production_rhs_contracts','incomplete_rhs_stops_once_on_dense_and_finite_difference_routes','--','--exact','--nocapture']),
        ('sparse_jacobian',['--test','production_rhs_contracts','sparse_jacobian_writes_remain_supported','--','--exact','--nocapture']),
    ]
    evidence=HERE/'evidence'/args.attempt_id;evidence.mkdir(parents=True,exist_ok=False)
    inputs=[ROOT/'crates/vigilode/tests/frg_representation_bridge.rs',HERE/'EXACT_BRIDGE_RESULTS.json',ROOT/'fixtures/rodas5p_coefficients_snapshot.json',ROOT/'Cargo.lock',ROOT/'rust-toolchain.toml',Path(__file__).resolve(),ROOT/'tools/cargo-offline.sh']
    inputs += [ROOT/'crates/vigilode/tests'/name for name in ['frontier_fatal_session_contracts.rs','release_sparse_jvp_failure.rs','production_rhs_contracts.rs']]
    before={str(p.relative_to(ROOT)):sha(p) for p in inputs}
    env=os.environ.copy();env['CARGO_TARGET_DIR']=args.target_dir
    manifest={'node':'V03-N01','started_at_utc':datetime.datetime.now(datetime.timezone.utc).isoformat(),'cwd':str(ROOT),'base_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=ROOT,text=True).strip(),'dirty_state_before':subprocess.check_output(['git','status','--porcelain'],cwd=ROOT,text=True),'input_sha256_before':before,'vendor_dir':str(Path(args.vendor_dir).resolve()),'target_dir':args.target_dir,'profile':'measurement','rustc':subprocess.check_output(['rustc','--version'],cwd=ROOT,text=True).strip(),'cargo':subprocess.check_output(['cargo','--version'],cwd=ROOT,text=True).strip(),'commands':[],'scope':'N01 finite representation and six callback modes; no convergence, benchmark or complete regression campaign.'}
    for label,tail in commands:
        argv=['bash','tools/cargo-offline.sh','--vendor-dir',args.vendor_dir,'test','--frozen','-p','vigilode','--profile','measurement','-j','2',*tail]
        start=time.perf_counter()
        try:
            run=subprocess.run(argv,cwd=ROOT,env=env,text=True,capture_output=True,timeout=600)
            code=run.returncode;stdout=run.stdout;stderr=run.stderr;status='completed' if code==0 else 'failed'
        except subprocess.TimeoutExpired as exc:
            code=None;stdout=exc.stdout or '';stderr=exc.stderr or '';status='resource-limit'
            if isinstance(stdout,bytes):stdout=stdout.decode(errors='replace')
            if isinstance(stderr,bytes):stderr=stderr.decode(errors='replace')
        out=evidence/(label+'.stdout');err=evidence/(label+'.stderr')
        out.write_text(stdout);err.write_text(stderr)
        counts=[{'passed':int(a),'failed':int(b),'ignored':int(c),'filtered':int(d)} for a,b,c,d in re.findall(r'test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored; \d+ measured; (\d+) filtered out',stdout)]
        record={'label':label,'argv':argv,'exit_code':code,'status':status,'seconds':time.perf_counter()-start,'stdout':str(out.relative_to(HERE)),'stderr':str(err.relative_to(HERE)),'stdout_sha256':sha(out),'stderr_sha256':sha(err),'test_summaries':counts}
        manifest['commands'].append(record)
        (HERE/'RUNTIME_VALIDATION.json').write_text(json.dumps(manifest,ensure_ascii=False,indent=2)+'\n')
        (evidence/'RUNTIME_VALIDATION.json').write_text(json.dumps(manifest,ensure_ascii=False,indent=2)+'\n')
        print(json.dumps(record),flush=True)
        if code!=0:break
    manifest['input_sha256_after']={str(p.relative_to(ROOT)):sha(p) for p in inputs}
    manifest['inputs_unchanged']=before==manifest['input_sha256_after']
    passed=sum(c['passed'] for r in manifest['commands'] for c in r['test_summaries'])
    failed=sum(c['failed'] for r in manifest['commands'] for c in r['test_summaries'])
    manifest['tests_passed']=passed;manifest['tests_failed']=failed
    manifest['status']='PASS' if len(manifest['commands'])==5 and all(r['exit_code']==0 for r in manifest['commands']) and passed==7 and failed==0 and manifest['inputs_unchanged'] else 'INCOMPLETE_OR_FAILED'
    manifest['finished_at_utc']=datetime.datetime.now(datetime.timezone.utc).isoformat()
    (HERE/'RUNTIME_VALIDATION.json').write_text(json.dumps(manifest,ensure_ascii=False,indent=2)+'\n')
    (evidence/'RUNTIME_VALIDATION.json').write_text(json.dumps(manifest,ensure_ascii=False,indent=2)+'\n')
    print(json.dumps({'status':manifest['status'],'tests_passed':passed,'tests_failed':failed,'inputs_unchanged':manifest['inputs_unchanged']}),flush=True)
    raise SystemExit(0 if manifest['status']=='PASS' else 1)


if __name__=='__main__':main()
