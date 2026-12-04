#!/usr/bin/env python3
"""Finite cost-lane preflight/campaign. Raw failures remain in the denominator."""
import argparse, copy, gzip, hashlib, importlib.util, json, math, os, pathlib, platform, random, statistics, subprocess, time
ROOT=pathlib.Path(__file__).resolve().parents[4]
REF=ROOT/"research/vigilode_rdi/V2/REFERENCES.json"
OLD=ROOT/"research/vigilode_rdi/profile_policy_20261204/profile_campaign.py"
spec=importlib.util.spec_from_file_location("frozen_profile_metrics",OLD)
metrics=importlib.util.module_from_spec(spec);spec.loader.exec_module(metrics)
ARMS=["direct","checked-periodic"];LIVES=["fresh","reuse"];TARGET=1e-6
def dump(path,obj):path.write_text(json.dumps(obj,indent=2,allow_nan=False)+"\n")
def digest(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def validate_run(payload,ref):
    failures=[]
    def check(ok,s):
        if not ok:failures.append(s)
    native=payload.get("native",{});times=payload.get("actual_output_times",[]);states=payload.get("states",[])
    check(native.get("success") is True,"native_success")
    check(isinstance(times,list) and len(times)==12,"clock_shape")
    if len(times)==12:
        check(all(isinstance(x,(int,float)) and math.isfinite(x) for x in times),"finite_clocks")
        check(all(metrics.bits(x)==metrics.bits(y) for x,y in zip(times,ref["times"])),"exact_requested_clock")
    shape=isinstance(states,list) and len(states)==12 and all(isinstance(r,list) and len(r)==ref["n"] for r in states)
    check(shape,"state_shape");errors=None;vh=None
    if shape:
        finite=all(isinstance(x,(int,float)) and math.isfinite(x) for row in states for x in row)
        check(finite,"finite_states")
        if finite:
            check(all(metrics.bits(x)==metrics.bits(y) for x,y in zip(states[0],ref["initial"])),"exact_initial_state")
            errors=metrics.reference_error(states,ref["states"])
            vh=metrics.vector_hash(times,states) if len(times)==12 else None
    accepted=native.get("accepted");rejected=native.get("rejected");attempts=native.get("attempts")
    integer_counts=all(type(x) is int and x>=0 for x in [accepted,rejected,attempts])
    check(integer_counts,"integer_step_counts")
    if integer_counts:check(attempts==accepted+rejected and accepted>0,"step_count_partition")
    check(native.get("api_receipt",{}).get("driver")=="imex-ark43-6l2sa-v1","actual_driver")
    receipt=native.get("api_receipt",{})
    check(receipt.get("family")=="imex_ark43" and receipt.get("output")=="requested_samples","api_family_output")
    check(receipt.get("native_entry_point")=="ImexRosenbrockWorkspace::integrate_sampled_dense_observed","actual_sampled_entry")
    check(receipt.get("interior_error")=="off" and receipt.get("global_error_certified") is False,"interior_and_global_contract")
    check(receipt.get("permissions",{}).get("derivatives")=="forbidden","derivative_permission")
    check(native.get("output_clipped_steps")==0,"no_output_step_landing")
    check(native.get("defect_sweeps")==0,"no_defect_sweep")
    sampling=native.get("sampling",{})
    check(isinstance(sampling,dict) and sampling.get("retained_segments")==0 and sampling.get("emitted_samples")==12,"requested_only_storage")

    check(isinstance(native.get("work"),dict),"native_work_present")
    for phase in ["integration_api","post_output"]:
        x=payload.get("phases",{}).get(phase,{}).get("seconds")
        check(isinstance(x,(int,float)) and math.isfinite(x) and x>=0,"finite_"+phase)
    return {"valid":not failures,"failures":failures,"E":max(errors) if errors is not None else None,"point_errors":errors,"vector_sha256":vh,"work":native.get("work"),"accepted":accepted,"rejected":rejected}
def validate(doc,cfg,ref):
    failures=[]
    if not isinstance(doc,dict):return {"valid":False,"failures":["not_object"]}
    for k in ["case","arm","mode","lifecycle"]:
        if doc.get(k)!=cfg[k]:failures.append("identity_"+k)
    if doc.get("schema")!="vigilode-evo-cost-v1":failures.append("schema")
    if doc.get("n")!=ref["n"] or doc.get("T")!=ref["T"]:failures.append("model_shape")
    if doc.get("rtol")!=1e-8 or doc.get("atol")!=1e-10:failures.append("tolerance")
    if doc.get("declared_operator",{}).get("cells")!=[36,28] or doc.get("declared_operator",{}).get("rates")!=[32.4,19.6]:failures.append("declaration")
    measured=validate_run(doc.get("measured",{}),ref);failures+=measured["failures"]
    prime=None
    if cfg["lifecycle"]=="reuse":
        if doc.get("prime") is None:failures.append("prime_absent")
        else:
            prime=validate_run(doc["prime"],ref);failures+=["prime_"+x for x in prime["failures"]]
        if doc.get("same_backend_and_workspace") is not True:failures.append("not_actual_reuse")
    elif doc.get("prime") is not None:failures.append("unexpected_prime")
    p=doc.get("phases",{});setup=p.get("caller_setup",{}).get("seconds")
    cost=p.get("solver_seconds")
    if not all(isinstance(v,(int,float)) and math.isfinite(v) and v>=0 for v in [setup,cost]):failures.append("cost_not_finite")
    else:
        try:
            expected=(setup if cfg["lifecycle"]=="fresh" else 0)+sum(doc["measured"]["phases"][k]["seconds"] for k in ["integration_api","post_output"])
            if abs(expected-cost)>1e-12*max(1,expected):failures.append("cost_accounting")
        except (KeyError,TypeError):failures.append("missing_phase")
    if cfg["mode"]=="callbacks" and doc.get("measured",{}).get("callback_audit",{}).get("exclusive_accounting_valid") is not True:failures.append("callback_accounting")
    if cfg["mode"]=="allocation":
        if doc.get("allocation_binary") is not True:failures.append("wrong_allocator_binary")
        for ph in [p.get("caller_setup",{}),*doc.get("measured",{}).get("phases",{}).values()]:
            alloc=ph.get("rust_allocation")
            if not isinstance(alloc,dict) or alloc.get("allocation_failures")!=0:failures.append("allocation_audit")
    elif doc.get("allocation_binary") is not False:failures.append("instrumented_timing")
    return {**measured,"valid":not failures,"failures":failures,"prime":prime,"solver_seconds":cost}
def safe_validate(doc,cfg,ref):
    try:return validate(doc,cfg,ref)
    except (KeyError,TypeError,ValueError,OverflowError,AttributeError) as e:
        return {"valid":False,"failures":["malformed_native_schema"],"detail":type(e).__name__+": "+str(e)}
def validator_controls(doc,cfg,ref):
    controls=[]
    mutations=[
        ("truncated_requested_grid",lambda x:x["measured"]["states"].pop()),
        ("nan_state",lambda x:x["measured"]["states"][2].__setitem__(3,float("nan"))),
        ("wrong_clock",lambda x:x["measured"]["actual_output_times"].__setitem__(2,.123)),
        ("failed_native",lambda x:x["measured"]["native"].__setitem__("success",False)),
        ("wrong_cost",lambda x:x["phases"].__setitem__("solver_seconds",42.)),
        ("null_clock",lambda x:x["measured"]["actual_output_times"].__setitem__(2,None)),
        ("malformed_native",lambda x:x["measured"].__setitem__("native",[]))]
    for name,fn in mutations:
        x=copy.deepcopy(doc);fn(x);r=safe_validate(x,cfg,ref);assert not r["valid"],name
        controls.append({"control":name,"rejected":True,"failures":r["failures"]})
    return controls
def sources():
    paths=["Cargo.lock","Cargo.toml","crates/vigilode/src/imex_spatial.rs","crates/vigilode/src/spatial.rs","crates/vigilode/src/spatial/separable.rs","crates/vigilode/src/api_policy.rs","crates/rodas5p-integrators/src/imex_rosenbrock.rs","crates/rodas5p-core/src/sparse_direct.rs","crates/vigilode/examples/rdi_evo_cost.rs","crates/vigilode/examples/rdi_evo_cost_alloc.rs","crates/vigilode/examples/rdi_evo_cost/consumer.rs","crates/vigilode/examples/rdi_profile/models.rs","crates/vigilode/examples/rdi_profile/instrumentation.rs","research/vigilode_rdi/V2/REFERENCES.json","research/vigilode_rdi/V2/fixtures/H08.json","research/vigilode_rdi/profile_policy_20261204/profile_campaign.py","research/vigilode_evolution/20261204/cost/cost_campaign.py"]
    return {p:digest(ROOT/p) for p in paths}
def main():
    pa=argparse.ArgumentParser();pa.add_argument("--phase",choices=["preflight","campaign"],required=True);pa.add_argument("--output",required=True);pa.add_argument("--preflight");args=pa.parse_args()
    out=pathlib.Path(args.output).resolve();out.mkdir(parents=True,exist_ok=True);(out/"raw").mkdir(exist_ok=False)
    env=os.environ.copy();env.update({x:"1" for x in metrics.THREAD_VARS})
    ref=json.loads(REF.read_text())["cases"]["H08"];before=sources()
    bins={x:ROOT/f"target/measurement/examples/{x}" for x in ["rdi_evo_cost","rdi_evo_cost_alloc"]}
    binary_hash={x:digest(p) for x,p in bins.items()}
    meta={"source_sha256":before,"binary_sha256":binary_hash,"python":platform.python_version(),"rustc":subprocess.check_output(["rustc","--version"],cwd=ROOT,text=True).strip(),"cargo":subprocess.check_output(["cargo","--version"],cwd=ROOT,text=True).strip(),"phase":args.phase,"loadavg_before":os.getloadavg(),"host":platform.platform(),"cpuinfo":pathlib.Path("/proc/cpuinfo").read_text().splitlines()[:30],"affinity":sorted(os.sched_getaffinity(0)),"core":2,"smt_reserved":False,"shared_host":True,"started_unix":time.time()}
    dump(out/"INPUTS.json",meta);rows=[];seq=0;wall_start=time.monotonic();total_raw=0
    def launch(cfg,stage,block=None):
        nonlocal seq,total_raw
        if time.monotonic()-wall_start>300:raise RuntimeError("campaign total 300s wall cap")
        seq+=1;binary=bins["rdi_evo_cost_alloc" if cfg["mode"]=="allocation" else "rdi_evo_cost"]
        argv=[str(binary),"run",cfg["case"],cfg["arm"],cfg["mode"],cfg["lifecycle"],"36,28","32.4,19.6"]
        status,code,stdout,stderr,elapsed=metrics.launch(argv,env)
        stem=f"{seq:03d}_{stage}_{cfg['lifecycle']}_{cfg['arm']}_{cfg['mode']}"
        for suffix,data in [("stdout",stdout),("stderr",stderr)]:(out/"raw"/f"{stem}.{suffix}.gz").write_bytes(gzip.compress(data,mtime=0))
        total_raw+=len(stdout)+len(stderr)
        if total_raw>512*1024**2:raise RuntimeError("campaign raw output cap512MiB")
        doc=None
        try:doc=json.loads(stdout) if status=="completed" else None
        except (ValueError,UnicodeDecodeError):pass
        valid=safe_validate(doc,cfg,ref) if doc is not None else {"valid":False,"failures":["native_"+status+"_or_parse"]}
        row={"id":seq,"stage":stage,"block":block,"cfg":cfg,"argv":argv,"process_status":status,"exit_code":code,"outer_seconds":elapsed,"raw_stdout_sha256":hashlib.sha256(stdout).hexdigest(),"raw_stderr_sha256":hashlib.sha256(stderr).hexdigest(),"raw_stem":stem,"validation":valid}
        if isinstance(doc,dict) and isinstance(doc.get("measured"),dict):
            row["phases"]=doc.get("phases");row["native"]=doc["measured"].get("native");row["callbacks"]=doc["measured"].get("callback_audit");row["measured_phases"]=doc["measured"].get("phases")
        rows.append(row)
        with (out/"RUNS.jsonl").open("a") as f:f.write(json.dumps(row,allow_nan=False)+"\n")
        return row,doc
    def cfg(arm,life,mode="plain"):return {"case":"H08","arm":arm,"mode":mode,"lifecycle":life}
    results={"phase":args.phase,"target":TARGET,"reference_proxy":ref["reference_proxy"],"pairs":[]}
    if args.phase=="preflight":
        status,code,s,e,elapsed=metrics.launch([str(bins["rdi_evo_cost"]),"fixture","H08"],env)
        (out/"raw/fixture.stdout.gz").write_bytes(gzip.compress(s,mtime=0));(out/"raw/fixture.stderr.gz").write_bytes(gzip.compress(e,mtime=0))
        frozen=json.loads((ROOT/"research/vigilode_rdi/V2/fixtures/H08.json").read_text());frozen.pop("execution",None)
        actual=json.loads(s) if status=="completed" else None
        fixture_ok=metrics.canonical_bits(actual)==metrics.canonical_bits(frozen)
        dump(out/"FIXTURE_CHECK.json",{"valid":fixture_ok,"status":status,"exit_code":code,"stdout_sha256":hashlib.sha256(s).hexdigest()})
        assert fixture_ok,"frozen model identity"
        for life in LIVES:
            pair=[launch(cfg(arm,life),"preflight") for arm in ARMS]
            complete=all(row["validation"]["valid"] for row,_ in pair)
            gate=metrics.strict_gate([row["validation"]["E"] for row,_ in pair],ref["reference_proxy"],TARGET) if complete else {"eligible":False,"reason":"incomplete"}
            results["pairs"].append({"lifecycle":life,"complete":complete,"gate":gate})
            if complete:dump(out/f"VALIDATOR_CONTROLS_{life}.json",validator_controls(pair[0][1],cfg("direct",life),ref))
    else:
        if not args.preflight:raise ValueError("--preflight required")
        pre=pathlib.Path(args.preflight)
        pre_result=json.loads((pre/"RESULTS.json").read_text());pre_input=json.loads((pre/"INPUTS.json").read_text())
        assert pre_result["all_pairs_admitted"],"accuracy preflight did not admit both lifecycle pairs"
        assert pre_input["binary_sha256"]==binary_hash,"binary changed after accuracy preflight"
        assert pre_input["source_sha256"]==before,"source changed after accuracy preflight"
        for life in LIVES:
            for block in range(18):
                order=ARMS if block%2==0 else ARMS[::-1]
                for arm in order:launch(cfg(arm,life),"warmup" if block<3 else "timed",block-3)
        for life in LIVES:
            for mode in ["callbacks","allocation"]:
                for arm in ARMS:launch(cfg(arm,life,mode),"audit")
        for life in LIVES:
            selected=[r for r in rows if r["stage"]=="timed" and r["cfg"]["lifecycle"]==life]
            complete=len(selected)==30 and all(r["validation"]["valid"] for r in selected)
            gate=metrics.strict_gate([r["validation"]["E"] for r in selected],ref["reference_proxy"],TARGET) if complete else {"eligible":False}
            logs=[]
            if complete:
                for b in range(15):
                    arms={r["cfg"]["arm"]:r for r in selected if r["block"]==b}
                    logs.append(math.log(arms["direct"]["validation"]["solver_seconds"]/arms["checked-periodic"]["validation"]["solver_seconds"]))
            pair={"lifecycle":life,"complete":complete,"gate":gate,"paired_log_ratios":logs,"speed_ratio_direct_over_checked":math.exp(statistics.median(logs)) if logs else None,"ci95":metrics.bootstrap_logs(logs,random.Random(20261204)) if logs else None,"arm_medians":{}}
            for arm in ARMS:
                group=[r for r in selected if r["cfg"]["arm"]==arm and r["validation"]["valid"]]
                pair["arm_medians"][arm]={"seconds":statistics.median(r["validation"]["solver_seconds"] for r in group) if group else None,"E":group[0]["validation"]["E"] if group else None,"accepted":group[0]["validation"]["accepted"] if group else None,"work":group[0]["validation"]["work"] if group else None}
                if group:
                    for audit in [r for r in rows if r["stage"]=="audit" and r["cfg"]["lifecycle"]==life and r["cfg"]["arm"]==arm]:
                        audit["plain_numerical_parity"]=(audit["validation"]["valid"] and audit["validation"]["vector_sha256"]==group[0]["validation"]["vector_sha256"] and audit["validation"]["work"]==group[0]["validation"]["work"])
            results["pairs"].append(pair)
        results["audit_plain_parity"]=[{"id":r["id"],"passed":r.get("plain_numerical_parity",False)} for r in rows if r["stage"]=="audit"]
        results["audits"]=[r for r in rows if r["stage"]=="audit"]
    results.update({"all_pairs_admitted":all(x["complete"] and x["gate"]["eligible"] for x in results["pairs"]),"native_calls":len(rows),"valid_calls":sum(r["validation"]["valid"] for r in rows),"raw_bytes":total_raw,"wall_seconds":time.monotonic()-wall_start,"source_after_sha256":sources(),"inputs_unchanged":sources()==before,"loadavg_after":os.getloadavg()})
    results["all_calls_valid"]=results["native_calls"]==results["valid_calls"]
    results["all_audits_parity"]=all(x["passed"] for x in results.get("audit_plain_parity",[]))
    dump(out/"RESULTS.json",results)
    print(json.dumps({k:results[k] for k in ["phase","all_pairs_admitted","native_calls","valid_calls","inputs_unchanged","wall_seconds"]}))
    if not all(results[k] for k in ["all_pairs_admitted","inputs_unchanged","all_calls_valid","all_audits_parity"]):raise SystemExit(1)
if __name__=="__main__":main()
