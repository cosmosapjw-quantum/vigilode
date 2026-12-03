#!/usr/bin/env python3
"""Focused H2 observer regression, without changing candidate or parameter grid."""
import argparse,gzip,json,pathlib
import run

def check(v):
    run.metric(v)
    assert v['status']=='success' and v['metric_status']=='verified'
    o=v['extra']['observation']
    assert v['case']=='H01' and v['arm']=='k1' and v['rtol']==1e-4
    assert o['integration_output_schedule']==[0.,2.]
    assert o['native_observed_times']==[0.,2.] and o['native_final_t']==2.
    assert o['dense_segments']>1 and o['interior_boundary_hits']==0
    assert v['extra']['output_clipped_steps']==0
    assert len(v['states'])==12 and v['extra']['actual_output_times']==v['times']
    return {'status':'PASS','native_output_schedule':o['integration_output_schedule'],'native_final_t':o['native_final_t'],'dense_segments':o['dense_segments'],'interior_boundary_hits':o['interior_boundary_hits'],'output_clipped_steps':v['extra']['output_clipped_steps'],'output_count':len(v['states']),'full_error':v['error'],'meaning':'Actual off-mesh H2 native cubic evaluation, exact initial/clock/terminal; no endpoint clipping at ten interior observation points.'}

if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('--raw');p.add_argument('--output-dir');p.add_argument('--core',type=int,default=0);a=p.parse_args()
    if a.raw:
        q=pathlib.Path(a.raw);v=json.load(gzip.open(q,'rt'))
        result=check(v);result['raw_sha256']=run.digest(q)
    else:
        if not a.output_dir:raise SystemExit('A fresh --output-dir is required for a live regression call.')
        run.DIR=pathlib.Path(a.output_dir).resolve();run.DIR.relative_to(run.ROOT);run.DIR.mkdir(parents=True,exist_ok=True)
        row=next(x for x in run.schedule() if x['id']=='H01_k1_04')
        compact=run.execute(row,a.core,prefix='observer-regression')
        q=run.ROOT/compact['raw_path'];v=json.load(gzip.open(q,'rt'))
        result=check(v);result.update(raw_path=compact['raw_path'],raw_sha256=compact['raw_sha256'],actual_source_identity=run.auth())
        run.dump(run.DIR/'OBSERVATION_CHECK.json',result)
    print(json.dumps(result,indent=2))
