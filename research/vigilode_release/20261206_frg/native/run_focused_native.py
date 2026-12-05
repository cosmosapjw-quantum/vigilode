#!/usr/bin/env python3
"""One serial Cargo owner; fixed focused tests and bounded legacy probes."""
import pathlib,subprocess,json,hashlib,os
ROOT=pathlib.Path(__file__).resolve().parents[4];os.chdir(ROOT)
NATIVE=pathlib.Path(__file__).resolve().parent
RUNNER=NATIVE/"run_command.py"
records=[];binaries={}
hist=[
"research/production_audit_20261018/evidence/continuation_a01_lcert/oracle_stdout.json",
"research/production_audit_20261018/evidence/continuation_a01_unequal_reference/oracle_stdout.json",
"research/py01_laguerre_component_export_20261011/COMPONENTS.json",
"research/py02_laguerre_adjoint_bound_20261011/PLANS.json"]
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
before={p:sha(ROOT/p) for p in hist}
def run(label,cmd,budget=300,extra=()):
 a=["python3",str(RUNNER),"--budget",str(budget)]
 for value in extra:a+=["--extra-env",value]
 r=subprocess.run(a+[label,"--",*cmd],cwd=ROOT)
 records.append(dict(label=label,exit_code=r.returncode))
 (NATIVE/"FOCUSED_PHASE.json").write_text(json.dumps(dict(commands=records,binaries=binaries),indent=2)+"\n")
 return r.returncode
groups=[
 ("vigilode",[
  ("evo_wave06_contracts",[],300),
  ("evo_wave06_alloc_contracts",[],300),
  ("release_prep_native_contracts",[],300),
  ("prepared_sparse_interior_contracts",[],300),
  ("imex_frg_router_contracts",["--exact","d_a2_frg_pencil_selects_s04_dc1_on_mild_periodic_2d_and_supports_dense_output"],300),
  ("low_rank_endpoint_contracts",[],300),
  ("explicit_contracts",[],300),
  ("spatial_adjoint_contracts",[],300),
  ("r2_preview_sphere_regression",[],180)]),
 ("rodas5p-core",[
  ("frg_connection",[],300),
  ("residual_gain_contract",[],300),
  ("frg_shifted_gain_transport",[],300),
  ("laguerre_component_export",["--ignored","--exact","export_components"],300),
  ("laguerre_adjoint_holdout",["--ignored","--exact","plan_only"],300)]),
 ("rodas5p-integrators",[
  ("production_audit_packet_local_certificate",[],300),
  ("production_audit_packet_unequal_reference",[],300),
  ("ppsw1_linear_backend_contracts",["--ignored","--exact","c7_single_arm_process_metrics"],30)])
]
for package,cases in groups:
 label="FOCUSED_BUILD_"+package.replace("-","_")
 cmd=["cargo","test","--profile","measurement","--locked","-p",package,"--no-run","--message-format=json"]
 for name,_,_ in cases:cmd+=["--test",name]
 if run(label,cmd,1200)!=0:continue
 for line in (NATIVE/"logs"/(label+".stdout.log")).read_text().splitlines():
  try:row=json.loads(line)
  except json.JSONDecodeError:continue
  if row.get("reason")=="compiler-artifact" and row.get("executable"):
   name=row["target"]["name"];exe=pathlib.Path(row["executable"])
   binaries[name]=dict(path=str(exe),sha256=sha(exe),bytes=exe.stat().st_size)
 for name,filters,budget in cases:
  if name=="ppsw1_linear_backend_contracts":
   for arm in ["dense","mf_independent_seq","mf_block"]:
    run("LEGACY_C7_N25_"+arm,[binaries[name]["path"],*filters,"--nocapture","--test-threads=1"],budget,["U04_N=25","U04_ARM="+arm])
  else:
   run("FOCUSED_"+name,["env","-u","PY01_COMPONENTS","-u","PY02_PLANS",binaries[name]["path"],*filters,"--nocapture","--test-threads=1"],budget)
after={p:sha(ROOT/p) for p in hist}
pres=dict(before=before,after=after,all_historical_bytes_preserved=before==after)
(NATIVE/"HISTORICAL_OUTPUT_PRESERVATION.json").write_text(json.dumps(pres,indent=2)+"\n")
print("FOCUSED_PHASE_COMPLETE",json.dumps(dict(commands=records,history_preserved=before==after)),flush=True)
