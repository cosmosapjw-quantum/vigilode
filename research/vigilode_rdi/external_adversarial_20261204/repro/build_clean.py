#!/usr/bin/env python3
"""Build C/Fortran adapters from preserved sources into a new directory.

No old /tmp binaries or objects are consumed. Installed system libraries remain
explicit, hash-recorded external dependencies. This is not a hermetic OS image.
"""
from __future__ import annotations
import argparse
import datetime
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import time

REPRO = Path(__file__).resolve().parent
BENCH = REPRO.parent
REPO = BENCH.parents[2]

def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()

def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--build-dir', required=True, type=Path)
    ap.add_argument('--bridge', type=Path, default=BENCH/'harnesses/rdi_fortran_bridge.c')
    ap.add_argument('--malloc-source', type=Path, default=BENCH/'harnesses/malloc_counter_preload.c')
    args = ap.parse_args()
    build = args.build_dir.resolve()
    if build.exists():
        ap.error('build directory must not exist; use a fresh path')
    harness = BENCH/'harnesses'
    vendor = REPRO/'vendor/fortran'
    paths = [harness/n for n in ['rdi_c_sundials_bench.c','rdi_fortran_cases.f90','rdi_fortran_bench.f90','pirock_guard.c']]
    paths += [args.bridge.resolve(), args.malloc_source.resolve()]
    paths += [p for p in sorted(vendor.rglob('*')) if p.is_file()]
    paths += [REPRO/'fixtures.tar.gz', REPRO/'FIXTURE_FILES.json', REPRO/'PRESERVED_INPUTS.json', REPRO/'UPSTREAM_SOURCES.json', Path(__file__).resolve()]
    for directory in ['arkode','cvode','sundials','nvector','sunlinsol','sunmatrix','suitesparse']:
        paths += [p for p in sorted((Path('/usr/include')/directory).rglob('*')) if p.is_file()]
    paths += [Path('/usr/include')/n for n in ['fftw3.h','fftw3.f03']]
    missing = [str(p) for p in paths if not p.is_file()]
    if missing:
        ap.error('missing build inputs: '+', '.join(missing))
    locked=json.loads((REPRO/'PRESERVED_INPUTS.json').read_text())['dependency_files']
    for relative,identity in locked.items():
        if digest(REPRO/relative)!=identity['sha256']:
            ap.error('preserved input hash mismatch: '+relative)
    before = {str(p):digest(p) for p in paths}
    build.mkdir(parents=True)
    env = os.environ.copy()
    for key in ['OMP_NUM_THREADS','OPENBLAS_NUM_THREADS','MKL_NUM_THREADS','RAYON_NUM_THREADS','NUMEXPR_NUM_THREADS','JULIA_NUM_THREADS']:
        env[key]='1'
    # Prevent inherited allocation instrumentation from contaminating compile tools.
    env.pop('LD_PRELOAD', None)
    commands=[]
    started_monotonic=time.monotonic()
    receipt={'schema':'RDI-external-clean-build-v1','started_utc':datetime.datetime.now(datetime.timezone.utc).isoformat(),'build_dir':str(build),'repository':str(REPO),'old_tmp_binaries_consumed':False,'resource_budget_seconds':900,'cpu_affinity':sorted(os.sched_getaffinity(0)),'status':'RUNNING','inputs_before':before,'commands':commands,'thread_env':{k:env[k] for k in env if k.endswith('NUM_THREADS')}}
    def save():
        (build/'BUILD_RECEIPT.json').write_text(json.dumps(receipt,indent=2)+'\n')
    def run(argv):
        argv=[str(a) for a in argv]
        remaining=900-(time.monotonic()-started_monotonic)
        if remaining<=0:
            raise TimeoutError('900-second clean-build budget exhausted')
        p=subprocess.run(argv,cwd=build,env=env,capture_output=True,text=True,timeout=min(180,remaining))
        commands.append({'argv':argv,'cwd':str(build),'returncode':p.returncode,'stdout':p.stdout,'stderr':p.stderr})
        save()
        if p.returncode:
            raise RuntimeError('command failed: '+repr(argv)+'\n'+p.stderr[-3000:])
        return p.stdout
    try:
        receipt['git_head']=run(['git','-C',REPO,'rev-parse','HEAD']).strip()
        receipt['git_dirty_state']=run(['git','-C',REPO,'status','--porcelain=v1'])
        receipt['git_diff_sha256']=hashlib.sha256(run(['git','-C',REPO,'diff','HEAD','--binary']).encode()).hexdigest()
        receipt['compilers']={c:run([c,'--version']) for c in ['gcc','gfortran']}
        receipt['toolchain_binaries']={}
        for name in ['gcc','gfortran','as','ld']:
            tool=Path(shutil.which(name)).resolve()
            receipt['toolchain_binaries'][name]={'path':str(tool),'sha256':digest(tool)}
        for compiler,component in [('gcc','cc1'),('gfortran','f951'),('gcc','collect2')]:
            tool=Path(run([compiler,'-print-prog-name='+component]).strip()).resolve()
            receipt['toolchain_binaries'][component]={'path':str(tool),'sha256':digest(tool)}
        receipt['platform']=run(['uname','-a'])
        receipt['cpu']=run(['lscpu'])
        receipt['system_package_versions']=run(['dpkg-query','-W','-f=${Package}\t${Version}\n','gcc','gfortran','libsundials-dev','libfftw3-dev','libblas-dev','liblapack-dev','libsuitesparse-dev'])
        snapshot=build/'source_snapshot';snapshot.mkdir()
        for source in paths:
            if source.is_relative_to(REPO):
                rel=source.relative_to(REPO)
            else:
                rel=Path('external')/source.relative_to('/')
            target=snapshot/rel;target.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(source,target)
        def snap(source):
            return snapshot/(source.relative_to(REPO) if source.is_relative_to(REPO) else Path('external')/source.relative_to('/'))
        sh=snap(harness/'rdi_c_sundials_bench.c').parent
        sv=snap(vendor/'irkc.f90').parent
        objs=build/'objects';objs.mkdir()
        mods=build/'sundials_modules'
        run(['dpkg-deb','-x',sv/'libsundials-fortran-dev_6.4.1+dfsg1-3build4_amd64.deb',mods])
        include=mods/'usr/include/sundials/fortran'
        fixtures=build/'fixtures';fixtures.mkdir()
        with tarfile.open(snap(REPRO/'fixtures.tar.gz'),'r:gz') as archive:
            archive.extractall(fixtures,filter='data')
        expected=json.loads((REPRO/'FIXTURE_FILES.json').read_text())
        actual={str(p.relative_to(fixtures)):digest(p) for p in fixtures.rglob('*') if p.is_file()}
        if actual!={k:v['sha256'] for k,v in expected.items()}:
            raise RuntimeError('preserved fixture extraction hash mismatch')
        receipt['fixture_files_verified']=len(actual)
        run(['gcc','-O3','-shared','-fPIC',snap(args.malloc_source.resolve()),'-o',build/'libmalloc_counter.so','-ldl'])
        cflags=['-O3','-march=native','-Wall','-Wextra','-I/usr/include/suitesparse']
        clibs=['-lsundials_arkode','-lsundials_cvode','-lsundials_nvecserial','-lsundials_sunmatrixsparse','-lsundials_sunlinsolklu','-lsundials_sunlinsolspgmr','-lklu','-lfftw3','-ldl','-lm']
        run(['gcc',*cflags,sh/'rdi_c_sundials_bench.c','-o',build/'rdi_c_sundials_bench',*clibs])
        fflags=['-O3','-march=native','-fstack-arrays','-ffree-line-length-none','-I'+str(include),'-I'+str(objs),'-I/usr/include','-J'+str(objs)]
        sources=[(sv/'irkc.f90',[]),(sv/'pirock_src/researchdata/pirock.f',['-std=legacy','-fallow-argument-mismatch','-I'+str(sv/'pirock_src/researchdata')]),(sv/'pirock_src/researchdata/decsol.f',['-std=legacy']),(sv/'rodas.f',['-std=legacy','-fallow-argument-mismatch']),(sv/'dc_lapack.f',['-std=legacy'])]
        object_paths=[]
        for source,extra in sources:
            obj=objs/(source.stem+'.o');run(['gfortran',*fflags,*extra,'-c',source,'-o',obj]);object_paths.append(obj)
        for source in [snap(args.bridge.resolve()),sh/'pirock_guard.c']:
            obj=objs/(source.stem+'.o');run(['gcc',*cflags,'-c',source,'-o',obj]);object_paths.append(obj)
        for name in ['rdi_fortran_cases','rdi_fortran_bench']:
            obj=objs/(name+'.o');run(['gfortran',*fflags,'-c',sh/(name+'.f90'),'-o',obj]);object_paths.append(obj)
        flibs=['-lsundials_farkode_mod','-lsundials_arkode','-lsundials_fnvecserial_mod','-lsundials_nvecserial','-lsundials_fsunmatrixsparse_mod','-lsundials_sunmatrixsparse','-lsundials_fsunlinsolklu_mod','-lsundials_sunlinsolklu','-lsundials_fsunlinsolspgmr_mod','-lsundials_sunlinsolspgmr','-lklu','-lfftw3','-llapack','-lblas','-ldl','-lm']
        run(['gfortran','-O3','-march=native',*object_paths,'-o',build/'rdi_fortran_bench',*flibs])
        artifacts={}
        for name in ['rdi_c_sundials_bench','rdi_fortran_bench','libmalloc_counter.so']:
            binary=build/name;ldd=run(['ldd',binary]);deps={}
            for line in ldd.splitlines():
                for word in line.split():
                    if word.startswith('/') and Path(word).is_file():
                        deps[word]={'resolved_path':str(Path(word).resolve()),'sha256':digest(word)}
            artifacts[name]={'path':str(binary),'sha256':digest(binary),'bytes':binary.stat().st_size,'ldd':ldd,'shared_dependencies':deps}
        receipt['artifacts']=artifacts
        # These commands evaluate fixture/callback parity only, not a campaign.
        parity={}
        for name in ['rdi_c_sundials_bench','rdi_fortran_bench']:
            verification_file=build/(name+'_verify.json')
            output=run([build/name,'--fixtures',fixtures,'--self-verify','--out',verification_file])
            verification=json.loads(verification_file.read_text())
            if verification.get('cases_checked')!=20 or len(verification.get('cases',[]))!=20 or not all(c.get('pass') is True for c in verification['cases']):
                raise RuntimeError('fixture callback verification did not pass all 20 cases: '+name)
            (build/(name+'_verify.stdout')).write_text(output)
            parity[name]={'stdout_sha256':hashlib.sha256(output.encode()).hexdigest(),'returncode':0,'result':verification,'result_sha256':digest(verification_file)}
        receipt['fixture_callback_verification']=parity
        receipt['git_head_after']=run(['git','-C',REPO,'rev-parse','HEAD']).strip()
        receipt['git_dirty_state_after']=run(['git','-C',REPO,'status','--porcelain=v1'])
        after={str(p):digest(p) for p in paths}
        receipt['inputs_after']=after
        receipt['inputs_unchanged']=before==after
        if before!=after:
            raise RuntimeError('source inputs changed during build; preserve receipt and rebuild after edits settle')
        receipt['status']='PASS_CLEAN_BUILD_AND_FIXTURE_CALLBACK_VERIFICATION'
    except Exception as exc:
        receipt['status']='FAILED_CLEAN_BUILD_OR_VERIFICATION';receipt['error']=repr(exc)
        raise
    finally:
        receipt['finished_utc']=datetime.datetime.now(datetime.timezone.utc).isoformat();save()
    print(json.dumps({'status':receipt['status'],'receipt':str(build/'BUILD_RECEIPT.json'),'fixture_files_verified':receipt['fixture_files_verified'],'inputs_unchanged':receipt['inputs_unchanged']}))
    return 0

if __name__=='__main__':
    raise SystemExit(main())
