#!/usr/bin/env python3
"""Bounded C/Fortran repair checks. No campaign; new output directory required.

Uses a clean-build receipt, its immutable source snapshot, and at most 13 selected
case/arm/rtol smoke cells. Each solve has an 8 s callback cap; each subprocess has
an external timeout and the entire script has a 600 s monotonic budget.
"""
from __future__ import annotations
import argparse,array,hashlib,json,math,os,pathlib,subprocess,time


def sha(p): return hashlib.sha256(pathlib.Path(p).read_bytes()).hexdigest()

def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--build-dir',type=pathlib.Path,required=True)
    ap.add_argument('--output-dir',type=pathlib.Path,required=True)
    ap.add_argument('--cpu',type=int,default=0)
    ap.add_argument('--only-repeat-policy',action='store_true',help='run embedded residual tests plus focused repeat-policy mutations only')
    a=ap.parse_args();build=a.build_dir.resolve();out=a.output_dir.resolve()
    if out.exists():ap.error('output-dir must be new')
    if 'repair_001' not in out.parts:ap.error('this repair writes only below repair_001')
    out.mkdir(parents=True)
    receipt=json.loads((build/'BUILD_RECEIPT.json').read_text())
    if receipt.get('status')!='PASS_CLEAN_BUILD_AND_FIXTURE_CALLBACK_VERIFICATION':raise RuntimeError('clean build required')
    started=time.monotonic();checks=[];env=dict(os.environ)
    for name in ('OMP_NUM_THREADS','OPENBLAS_NUM_THREADS','MKL_NUM_THREADS','RAYON_NUM_THREADS','NUMEXPR_NUM_THREADS'):env[name]='1'
    env.pop('LD_PRELOAD',None)
    fixtures=build/'fixtures';harness=pathlib.Path(__file__).resolve().parent
    result={'schema':'RDI-C-Fortran-repair-checks-v1','build_receipt_sha256':sha(build/'BUILD_RECEIPT.json'),'budget_seconds':600,'cpu':a.cpu,'checks':checks,'status':'RUNNING'}
    def save():
        result['elapsed_seconds']=time.monotonic()-started
        (out/'CHECKS.json').write_text(json.dumps(result,indent=2)+'\n')
    def run(label,cmd,expected=0,extra_env=None,timeout=50):
        left=600-(time.monotonic()-started)
        if left<=0:raise TimeoutError('600 s total budget exhausted')
        t=time.monotonic();e=dict(env);e.update(extra_env or {})
        full=['timeout',str(min(timeout,left)),'taskset','-c',str(a.cpu),*map(str,cmd)]
        p=subprocess.run(full,cwd=out,env=e,capture_output=True,text=True,timeout=min(timeout,left)+3)
        (out/(label+'.stdout')).write_text(p.stdout);(out/(label+'.stderr')).write_text(p.stderr)
        check={'label':label,'argv':full,'returncode':p.returncode,'expected_returncode':expected,'seconds':time.monotonic()-t,'pass':p.returncode==expected}
        checks.append(check);save()
        if p.returncode!=expected:raise RuntimeError(label+': '+p.stderr[-2000:])
        return p
    def values(path):
        v=array.array('d');v.frombytes(path.read_bytes());return v.tolist()
    def trajectory_errors(row):
        n=row['n'];reference=values(fixtures/(row['case']+'_y_ref.f64'))
        es=[]
        for k,ys in enumerate(row['requested_states']):
            rs=reference[k*n:(k+1)*n]
            es.append(math.sqrt(math.fsum((x-y)**2 for x,y in zip(ys,rs)))/max(math.sqrt(math.fsum(x*x for x in rs)),1e-30))
        return {'dense_error':max(es),'interior_dense_error':max(es[1:-1]),'endpoint_error':es[-1]}
    def check_row(path,expected='success'):
        rows=[json.loads(x) for x in path.read_text().splitlines() if x.strip()]
        assert len(rows)==1,(path,len(rows));r=rows[0]
        assert r['status']==expected,(path,r['status'],r.get('message'))
        assert r['measurement_schema']=='RDI-external-measurement-v2'
        assert r['cold_wall_seconds'] is None and r['timing_scope']=='solver_setup_integration_requested_output'
        assert r['complete'] and len(r['requested_times'])==12 and len(r['requested_states'])==12
        assert r['requested_times']==values(fixtures/(r['case']+'_t_eval.f64'))
        assert all(len(ys)==r['n'] and all(map(math.isfinite,ys)) for ys in r['requested_states'])
        assert r['requested_states'][0]==values(fixtures/(r['case']+'_y0.f64'))
        assert all(abs(t-q)<=32*2.220446049250313e-16*max(1,abs(q)) for t,q in zip(r['reached_times'],r['requested_times']))
        primary=trajectory_errors(r)
        for k,v in primary.items():assert math.isclose(v,r['primary_validation'][k],rel_tol=1e-9,abs_tol=1e-14),(path,k,v,r['primary_validation'][k])
        for variant in r['trajectory_variants']:
            vr={**r,**variant};errs=trajectory_errors(vr)
            evidence=r['warmup_validation'] if variant['role']=='warmup' else r['repeat_validation'][variant['repeat_index']]
            for k,v in errs.items():assert math.isclose(v,evidence[k],rel_tol=1e-9,abs_tol=1e-14)
        for k,v in primary.items():
            expected_max=max([r['primary_validation'][k],*[x[k] for x in r['repeat_validation'] if x['valid']]])
            assert r[k]==expected_max,(path,k,r[k],expected_max)
        valid=[x for x in r['repeat_validation'] if x['valid']]
        assert r['timed_samples']==[x['wall_seconds'] for x in valid]
        if expected=='success':
            assert r['timed_repeats_validated'] and len(valid)==len(r['repeat_validation'])>0
            assert all(x['status']=='success' and x['complete'] and x['clock_valid'] for x in valid)
            assert r['warm_wall_seconds'] is not None
        else:
            assert not r['timed_repeats_validated'] and r['warm_wall_seconds'] is None
        return r
    try:
        # The real embedded solve callback is exercised with live shifted residuals.
        run('c_shift',[build/'rdi_c_sundials_bench','--shift-self-test','--out',out/'c_shift.json'])
        assert json.loads((out/'c_shift.json').read_text())['all_pass']
        commands=[x['argv'] for x in receipt['commands']]
        ccmd=next(c for c in commands if c[0]=='gcc' and any(x.endswith('/rdi_c_sundials_bench.c') for x in c))
        csource=next(pathlib.Path(x) for x in ccmd if x.endswith('/rdi_c_sundials_bench.c'))
        def compile_c(label,source,macro=None):
            cmd=ccmd.copy();cmd[cmd.index(str(csource))]=str(source);cmd[cmd.index('-o')+1]=str(out/label)
            if macro:cmd.insert(1,'-D'+macro+'=1')
            run('build_'+label,cmd,timeout=60);return out/label
        stale=compile_c('c_stale_gamma_mutant',csource,'RDI_MUTATE_STALE_GAMMA')
        run('c_stale_gamma',[stale,'--shift-self-test','--out',out/'c_stale_gamma.json'],expected=2)
        assert not json.loads((out/'c_stale_gamma.json').read_text())['all_pass']
        for mutation in (False,True):
            name='bridge_stale_gamma' if mutation else 'bridge_current_gamma';exe=out/name
            cmd=['gcc','-O2','-I/usr/include/suitesparse',harness/'rdi_fortran_bridge_selftest.c','-o',exe,'-lsundials_arkode','-lsundials_nvecserial','-lsundials_sunmatrixsparse','-ldl','-lm']
            if mutation:cmd.insert(1,'-DRDI_MUTATE_STALE_GAMMA=1')
            run('build_'+name,cmd,timeout=60);p=run(name,[exe],expected=2 if mutation else 0)
            summary=json.loads(p.stdout.strip().splitlines()[-1]);assert summary['all_pass'] is (not mutation)
        smoke=[('c','H07','c_ark548_fftw'),('c','H01','c_ark548_klu'),('c','H01','c_ark436_klu'),('c','H01','c_ark436_spgmr'),('c','H01','c_cvode_bdf_klu'),('c','H01','c_cvode_bdf_spgmr'),('fortran','H07','farkode_ark548_fftw'),('fortran','H01','farkode_ark548_klu'),('fortran','H01','farkode_ark436_klu'),('fortran','H01','farkode_ark436_spgmr'),('fortran','H01','fortran_rodas'),('fortran','H07','fortran_pirock'),('fortran','H02','fortran_irkc')]
        if a.only_repeat_policy:smoke=[]
        for eco,case,arm in smoke:
            exe=build/('rdi_c_sundials_bench' if eco=='c' else 'rdi_fortran_bench');output=out/(arm+'.jsonl')
            run(arm,[exe,'--fixtures',fixtures,'--out',output,'--case',case,'--arm',arm,'--rtol','1e-3' if arm=='fortran_irkc' else '1e-6','--repeats','2','--wall-cap','8'])
            row=check_row(output);checks[-1]['row_error']=row['dense_error'];checks[-1]['reproducible']=row['trajectory_reproducible'];save()
        if not a.only_repeat_policy:
            cap_output=out/'fortran_irkc_expected_cap.jsonl'
            run('fortran_irkc_expected_cap',[build/'rdi_fortran_bench','--fixtures',fixtures,'--out',cap_output,'--case','H02','--arm','fortran_irkc','--rtol','1e-6','--repeats','1'])
            cap=json.loads(cap_output.read_text());assert cap['status']=='incomplete' and not cap['complete'] and cap['timed_samples']==[] and cap['warm_wall_seconds'] is None
            for eco,arm in [('c','c_ark548_klu'),('fortran','farkode_ark548_klu')]:
                exe=build/('rdi_c_sundials_bench' if eco=='c' else 'rdi_fortran_bench')
                for instrumented in (False,True):
                    label=eco+'_alloc_'+('preloaded' if instrumented else 'absent');output=out/(label+'.json')
                    run(label,[exe,'--fixtures',fixtures,'--out',output,'--alloc-audit','--case','H01','--arm',arm,'--rtol','1e-6'],extra_env={'LD_PRELOAD':str(build/'libmalloc_counter.so')} if instrumented else {})
                    doc=json.loads(output.read_text());assert doc['preload_active']==instrumented
                    if instrumented:
                        assert doc['positive_control_pass'] and all(x['hot_loop_alloc_calls']>=0 and x['hot_loop_alloc_bytes']>=0 for x in doc['rows'])
                    else:assert all(x['hot_loop_alloc_calls'] is None and x['hot_loop_alloc_bytes'] is None for x in doc['rows'])
        # Mutate only scratch copies to ensure failed repetitions cannot contaminate a median,
        # and numerically valid non-identical repetitions retain their exact output variants.
        fcmd=next(c for c in commands if c[0]=='gfortran' and '-c' in c and any(x.endswith('/rdi_fortran_bench.f90') for x in c))
        fsource=next(pathlib.Path(x) for x in fcmd if x.endswith('/rdi_fortran_bench.f90'))
        flink=next(c for c in commands if c[0]=='gfortran' and '-o' in c and c[c.index('-o')+1].endswith('/rdi_fortran_bench'))
        for eco in ('c','fortran'):
            for mode in ('failed_repeat','variant_repeat'):
                label=eco+'_'+mode;target=out/(label+('.c' if eco=='c' else '.f90'))
                if eco=='c':
                    source=csource.read_text();needle='runs[k]=solve_once(c,a->name,rtol,wall_cap,0);'
                    injection='if(k==0){runs[k].ok=0;runs[k].flag=-2001;}' if mode=='failed_repeat' else 'if(k==0){runs[k].traj[c->n]+=1e-3;runs[k].ok=compute_errs(c,runs[k].traj,&runs[k].dense_err,&runs[k].int_err,&runs[k].end_err);}'
                    assert source.count(needle)==1;target.write_text(source.replace(needle,needle+injection));exe=compile_c(label,target);arm='c_ark548_klu'
                else:
                    source=fsource.read_text();needle='runs(k)=dispatch_solve(cases(ci),ai,rtol,wall_cap,.false.)'
                    injection='if(k==1)then;runs(k)%ok=.false.;runs(k)%flag=-2001;end if' if mode=='failed_repeat' else 'if(k==1)then;runs(k)%traj(1,2)=runs(k)%traj(1,2)+1.0d-3;runs(k)%ok=compute_errs(cases(ci),runs(k)%traj,runs(k)%dense_err,runs(k)%int_err,runs(k)%end_err);end if'
                    assert source.count(needle)==1;target.write_text(source.replace(needle,needle+'\n              '+injection))
                    cmd=fcmd.copy();cmd[cmd.index(str(fsource))]=str(target);obj=out/(label+'.o');cmd[cmd.index('-o')+1]=str(obj)
                    mods=out/(label+'_modules');mods.mkdir();cmd=[('-J'+str(mods)) if x.startswith('-J') else x for x in cmd]
                    run('compile_'+label,cmd,timeout=60)
                    cmd=flink.copy();old=next(x for x in cmd if x.endswith('/rdi_fortran_bench.o'));cmd[cmd.index(old)]=str(obj);exe=out/label;cmd[cmd.index('-o')+1]=str(exe);run('link_'+label,cmd,timeout=60);arm='farkode_ark548_klu'
                output=out/(label+'.jsonl');run(label,[exe,'--fixtures',fixtures,'--out',output,'--case','H01','--arm',arm,'--rtol','1e-6','--repeats','2'])
                row=check_row(output,expected='repeat_invalid' if mode=='failed_repeat' else 'success')
                if mode=='failed_repeat':assert len(row['timed_samples'])==1 and row['repeat_validation'][0]['valid'] is False
                else:assert not row['trajectory_reproducible'] and len(row['trajectory_variants'])>=1 and row['dense_error']>row['primary_validation']['dense_error']
        result['status']='PASS_BOUNDED_C_FORTRAN_REPAIR_CHECKS'
    except Exception as exc:
        result['status']='FAILED';result['error']=repr(exc);raise
    finally:
        result['artifact_sha256']={str(p.relative_to(out)):sha(p) for p in out.rglob('*') if p.is_file() and p.name!='CHECKS.json'}
        save()
    print(json.dumps({'status':result['status'],'checks':len(checks),'seconds':result['elapsed_seconds'],'receipt':str(out/'CHECKS.json')}))
if __name__=='__main__':main()
