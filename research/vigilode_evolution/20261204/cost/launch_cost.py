#!/usr/bin/env python3
"""Launch the preregistered finite cost check with the preserved Mathbox v2 runner."""
import argparse,json,os,pathlib,platform,re,subprocess,time
ROOT=pathlib.Path(__file__).resolve().parents[4]
BASE=pathlib.Path("research/vigilode_evolution/20261204/cost")
TOOLS=pathlib.Path("research/vigilode_rdi/profile_policy_20261204/mathbox_tools")
def main():
    p=argparse.ArgumentParser();p.add_argument("--phase",choices=["preflight","campaign"],required=True);p.add_argument("--name",required=True);p.add_argument("--preflight");a=p.parse_args()
    for value in [a.name,a.preflight]:
        if value is not None and re.fullmatch(r"[A-Za-z0-9_-]+",value) is None:raise ValueError("run names must be simple identifiers")
    if a.phase=="campaign" and not a.preflight:raise ValueError("--preflight required for campaign")
    output=BASE/a.name
    if (ROOT/output).exists():raise ValueError("fresh output directory required")
    listed=subprocess.check_output(["rg","--files","crates","-g","*.rs","-g","Cargo.toml"],cwd=ROOT,text=True).splitlines()
    inputs=sorted(set(listed+["Cargo.lock","Cargo.toml","rust-toolchain.toml",
        "research/vigilode_rdi/V2/REFERENCES.json","research/vigilode_rdi/V2/fixtures/H08.json",
        "research/vigilode_rdi/profile_policy_20261204/profile_campaign.py",
        str(BASE/"CONTRACT.json"),str(BASE/"THEORY_COST.md"),str(BASE/"cost_campaign.py"),str(BASE/"launch_cost.py"),
        str(TOOLS/"run_experiment.py"),str(TOOLS/"validate_manifest.py"),
        "target/measurement/examples/rdi_evo_cost","target/measurement/examples/rdi_evo_cost_alloc"]))
    if a.preflight:inputs += [str(BASE/a.preflight/"RESULTS.json"),str(BASE/a.preflight/"INPUTS.json")]
    contract={"claim_id":"VIGILODE-EVO-COST-"+a.phase,
      "mathematics":{"assertion_tested":"All returned q12 states/clocks and native work validate against frozen H08; exact requested-time reference norm; strict 1e-6 same-error admission. Campaign alone adds 3 warmup+15 alternating paired timing blocks per fresh/reuse and independent callback/allocator audits.",
      "coefficient_domain":"IEEE754 binary64 integration, exact f64 setup operator admission, integer work/allocation counters",
      "conventions":"Scalar constant periodic diffusion. Cells[36,28] axis0-fastest; rates[32.4,19.6]/time. Identity mass. ARK43, explicit Off interior, requested-only q12.",
      "inputs":["frozen H08 model/reference","checked native constructor/source-built plain and allocation binaries","preregistered CONTRACT.json"],
      "bounds":{"case":"H08","warmups":3,"timed_blocks":15,"primary_native_calls":72 if a.phase=="campaign" else 4,"audit_calls":8 if a.phase=="campaign" else 0,"fixture_calls":1 if a.phase=="preflight" else 0,"native_wall_seconds":120,"outer_wall_seconds":300,"raw_bytes":536870912,"bootstrap_draws":10000,"bootstrap_seed":20261204},
      "non_claims":["No original G0 pass, new order, global tolerance guarantee, universal solver ranking or fresh holdout","No bitwise sparse/FFT equality","No foreign allocator, peak-live or RSS measurement","Shared host; SMT sibling unreserved"]},
      "software":[{"name":"rustc","version":subprocess.check_output(["rustc","--version"],cwd=ROOT,text=True).strip()},{"name":"cargo","version":subprocess.check_output(["cargo","--version"],cwd=ROOT,text=True).strip()},{"name":"Python","version":platform.python_version()},{"name":"Mathbox runner/validator","version":"preserved v2"}],
      "random_seed":20261204,"execution_artifacts":inputs}
    contract_path=BASE/("MATHBOX_"+a.name+".json");inputs.append(str(contract_path));(ROOT/contract_path).write_text(json.dumps(contract,indent=2)+"\n")
    results=[str(output/x) for x in ["RESULTS.json","RUNS.jsonl","INPUTS.json"]]
    seq=0
    if a.phase=="preflight":
        results += [str(output/x) for x in ["FIXTURE_CHECK.json","VALIDATOR_CONTROLS_fresh.json","VALIDATOR_CONTROLS_reuse.json","raw/fixture.stdout.gz","raw/fixture.stderr.gz"]]
        calls=[("preflight",life,arm,"plain") for life in ["fresh","reuse"] for arm in ["direct","checked-periodic"]]
    else:
        calls=[]
        for life in ["fresh","reuse"]:
            for b in range(18):
                for arm in (["direct","checked-periodic"] if b%2==0 else ["checked-periodic","direct"]):calls.append(("warmup" if b<3 else "timed",life,arm,"plain"))
        calls += [("audit",life,arm,mode) for life in ["fresh","reuse"] for mode in ["callbacks","allocation"] for arm in ["direct","checked-periodic"]]
    for seq,(stage,life,arm,mode) in enumerate(calls,1):
        for suffix in ["stdout","stderr"]:results.append(str(output/"raw"/f"{seq:03d}_{stage}_{life}_{arm}_{mode}.{suffix}.gz"))
    argv=["python3",str(ROOT/TOOLS/"run_experiment.py"),"--root",str(ROOT),"--contract",str(ROOT/contract_path),"--output",str(output),
          "--timeout","300","--max-output-bytes","1048576","--max-memory-bytes","8589934592","--max-cpu-seconds","300","--max-cores","1","--max-threads","1"]
    for path in inputs:argv += ["--input",path]
    for path in results:argv += ["--result",path]
    argv += ["--","python3",str(ROOT/BASE/"cost_campaign.py"),"--phase",a.phase,"--output",str(ROOT/output)]
    if a.preflight:argv += ["--preflight",str(ROOT/BASE/a.preflight)]
    (ROOT/BASE/("COMMAND_"+a.name+".json")).write_text(json.dumps({"argv":argv,"launch_affinity":[2],"declared_results":len(results)},indent=2)+"\n")
    os.sched_setaffinity(0,{2});start=time.time()
    r=subprocess.run(argv,cwd=ROOT,capture_output=True,text=True)
    (ROOT/BASE/("LAUNCH_"+a.name+".log")).write_text(r.stdout+r.stderr)
    (ROOT/BASE/("LAUNCH_"+a.name+".json")).write_text(json.dumps({"exit_code":r.returncode,"wall_seconds":time.time()-start},indent=2)+"\n")
    print(r.stdout+r.stderr,end="")
    if r.returncode:raise SystemExit(r.returncode)
    v=subprocess.run(["python3",str(ROOT/TOOLS/"validate_manifest.py"),str(ROOT/output/"manifest.json"),"--root",str(ROOT)],cwd=ROOT,capture_output=True,text=True)
    (ROOT/BASE/("VALIDATE_"+a.name+".log")).write_text(v.stdout+v.stderr);print(v.stdout+v.stderr,end="")
    raise SystemExit(v.returncode)
if __name__=="__main__":main()
