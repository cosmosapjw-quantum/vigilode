#!/usr/bin/env python3
"""Four selected IMEX-1 FFT probes, three verified timed repeats per cell.

This is a bounded adapter repair check, not a calibration campaign. It preserves
unsuccessful rows and does not infer solver adoption or performance superiority.
"""
import argparse,array,datetime,hashlib,json,math,os,pathlib,subprocess,time

def sha(p):return hashlib.sha256(pathlib.Path(p).read_bytes()).hexdigest()
def binary_values(p):
    x=array.array('d');x.frombytes(pathlib.Path(p).read_bytes());return x.tolist()
def errors(states,reference):
    es=[];n=len(states[0])
    for k,ys in enumerate(states):
        rr=reference[k*n:(k+1)*n]
        es.append(math.sqrt(math.fsum((a-b)**2 for a,b in zip(ys,rr)))/max(math.sqrt(math.fsum(y*y for y in rr)),1e-30))
    return dict(dense_error=max(es),interior_dense_error=max(es[1:-1]),endpoint_error=es[-1])
def main():
    ap=argparse.ArgumentParser(description=__doc__);ap.add_argument('--build-dir',type=pathlib.Path,required=True);ap.add_argument('--output-dir',type=pathlib.Path,required=True);a=ap.parse_args()
    build=a.build_dir.resolve();out=a.output_dir.resolve()
    if out.exists() or 'repair_001' not in out.parts:ap.error('new output directory below repair_001 required')
    out.mkdir(parents=True);start=time.monotonic();env=dict(os.environ)
    for key in ['OMP_NUM_THREADS','OPENBLAS_NUM_THREADS','MKL_NUM_THREADS','RAYON_NUM_THREADS','NUMEXPR_NUM_THREADS']:env[key]='1'
    env.pop('LD_PRELOAD',None);fixture=build/'fixtures';reference=binary_values(fixture/'IMEX-1_y_ref.f64');expected_times=binary_values(fixture/'IMEX-1_t_eval.f64');initial=binary_values(fixture/'IMEX-1_y0.f64')
    receipt={'schema':'RDI-C-Fortran-IMEX1-FFT-probe-v1','started_utc':datetime.datetime.now(datetime.timezone.utc).isoformat(),'build_receipt_sha256':sha(build/'BUILD_RECEIPT.json'),'solve_wall_cap_seconds':8,'subprocess_timeout_seconds':50,'overall_budget_seconds':240,'case':'IMEX-1','rtols':[1e-6,1e-9],'timed_repeats':3,'cpu':0,'thread_env':{k:env[k] for k in env if k.endswith('NUM_THREADS')},'rows':[],'status':'RUNNING'}
    def save():
        receipt['elapsed_seconds']=time.monotonic()-start;(out/'PROBE_RECEIPT.json').write_text(json.dumps(receipt,indent=2)+'\n')
    for eco,exe_name,arm in [('c','rdi_c_sundials_bench','c_ark548_fftw'),('fortran','rdi_fortran_bench','farkode_ark548_fftw')]:
        for tol in ['1e-6','1e-9']:
            label=eco+'_imex1_fft_'+tol;raw=out/(label+'.jsonl');left=240-(time.monotonic()-start)
            if left<=0:receipt['status']='BUDGET_EXHAUSTED';save();raise TimeoutError('240s probe budget')
            cmd=['timeout',str(min(50,left)),'taskset','-c','0',str(build/exe_name),'--fixtures',str(fixture),'--out',str(raw),'--case','IMEX-1','--arm',arm,'--rtol',tol,'--repeats','3','--wall-cap','8']
            p=subprocess.run(cmd,cwd=out,env=env,capture_output=True,text=True,timeout=min(50,left)+3)
            (out/(label+'.stdout')).write_text(p.stdout);(out/(label+'.stderr')).write_text(p.stderr)
            rec={'arm':arm,'rtol':float(tol),'argv':cmd,'returncode':p.returncode,'binary_sha256':sha(build/exe_name),'raw_file':str(raw),'validation_pass':False}
            if raw.exists():
                rec['raw_sha256']=sha(raw)
                try:
                    rows=[json.loads(x) for x in raw.read_text().splitlines() if x.strip()];assert len(rows)==1;row=rows[0]
                    rec.update(status=row['status'],message=row.get('message'),dense_error=row.get('dense_error'),endpoint_error=row.get('endpoint_error'),first_solve_wall_seconds=row.get('first_solve_wall_seconds'),warm_wall_seconds=row.get('warm_wall_seconds'))
                    if row['status']=='success':
                        assert row['complete'] and row['timed_repeats_validated'] and len(row['repeat_validation'])==3
                        assert row['requested_times']==expected_times and row['requested_states'][0]==initial
                        assert len(row['requested_states'])==12 and all(len(y)==len(initial) and all(map(math.isfinite,y)) for y in row['requested_states'])
                        actual=errors(row['requested_states'],reference);rec['independent_primary_errors']=actual
                        for key,val in actual.items():assert math.isclose(row['primary_validation'][key],val,rel_tol=1e-9,abs_tol=1e-14)
                        for variant in row['trajectory_variants']:
                            actual_variant=errors(variant['requested_states'],reference)
                            target=row['warmup_validation'] if variant['role']=='warmup' else row['repeat_validation'][variant['repeat_index']]
                            for key,val in actual_variant.items():assert math.isclose(target[key],val,rel_tol=1e-9,abs_tol=1e-14)
                        for key in actual:
                            assert row[key]==max([row['primary_validation'][key],*[x[key] for x in row['repeat_validation'] if x['valid']]])
                        assert row['timed_samples']==[x['wall_seconds'] for x in row['repeat_validation'] if x['valid']]
                        rec['trajectory_reproducible']=row['trajectory_reproducible'];rec['variants']=len(row['trajectory_variants'])
                    else:
                        assert row['warm_wall_seconds'] is None and not row['timed_repeats_validated']
                    rec['validation_pass']=True
                except Exception as exc:rec['validation_error']=repr(exc)
            receipt['rows'].append(rec);save();print(json.dumps({k:rec.get(k) for k in ['arm','rtol','status','dense_error','endpoint_error','validation_pass']}),flush=True)
    receipt['status']='COMPLETED_BOUNDED_PROBE' if all(x['validation_pass'] for x in receipt['rows']) else 'PROBE_VALIDATION_FAILURE'
    receipt['finished_utc']=datetime.datetime.now(datetime.timezone.utc).isoformat();save()
if __name__=='__main__':main()
