#!/usr/bin/env python3
"""Finite VigilODE research/mutation handoff and evidence-bound coevolution.

This driver prepares real internal-parameter proposals, validates evidence and
records finite decisions. It never runs commands taken from an evidence file,
trains on holdout, changes a production default, or certifies mathematical order.
"""
from __future__ import annotations
import argparse, copy, fcntl, hashlib, json, os, pathlib, subprocess, sys

RESEARCH_VERSION = "1.0.0"
MUTATION_VERSION = "1.1.0"
ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/mathharness_vigilode"))
from mathharness_vigilode.evidence import canonical, identity, append_record, evaluate
from mathharness_vigilode.search import mutate

STAGES = {
 "R1":"Fix the calculable question, domain, physical units and comparison contract.",
 "R2":"Read pinned primary formulas and actual existing consumers; identify reusable evidence.",
 "R3":"Separate exact-J, independent-W, fixed-L, nonlinear and clock assumptions.",
 "R4":"Construct competing internal stage/evaluation/linear/dense equations, including ablations.",
 "R5":"Derive main/embedded/dense order conditions, residual transport and stability obligations.",
 "R6":"Independently check noncommuting, nonautonomous, singular, boundary and invariant witnesses.",
 "R7":"Run finite exact/interval/lightweight discriminating checks; preserve refuted candidates.",
 "R8":"Decide each claim by its actual scope; select at most the implementation budget.",
 "R9":"Bind equations to typed StageIR operations, concrete native consumer and testable outputs.",
 "R10":"Freeze theory result, recipe, input identity and remaining obligations before coding.",
 "C1":"Freeze baseline, output/reference/permission/error/cost contract and a meaningful red witness.",
 "C2":"Trace each equation to exact source, data and current runtime call.",
 "C3":"Derive discretization, roundoff/linear/dense error budgets and charged cost model.",
 "C4":"Allocate disjoint worktrees, finite caps, single-thread timings and one review pass.",
 "C5":"Implement the complete opt-in native consumer; execute actual selected recipes.",
 "C6":"Run focused tests, negative controls, cache/error/rollback and source regressions.",
 "C7":"Check original equations, IC/BC, conservation and independent exact/reference limits.",
 "C8":"Calibrate on train only, freeze parameters, measure matched-error paired costs and ablations.",
 "C9":"Review changed numerical and measurement surfaces once; fix concrete findings selectively.",
 "C10":"Preserve evidence, decide scoped adoption, normal push/readback, and stop at the wave boundary.",
}

def read(path):
    return json.loads(pathlib.Path(path).read_text())

def digest(path):
    return hashlib.sha256(pathlib.Path(path).read_bytes()).hexdigest()

def under(root, name):
    p = (root / name).resolve()
    if not p.is_relative_to(root.resolve()):
        raise ValueError("path outside project: " + str(name))
    return p

def verify_refs(root, refs):
    if not isinstance(refs,list) or not refs:
        raise ValueError("nonempty evidence/source references required")
    out=[]
    for ref in refs:
        p=under(root,ref["path"])
        if not p.is_file() or digest(p)!=ref["sha256"]:
            raise ValueError("evidence/source hash mismatch: " + ref["path"])
        out.append({"path":ref["path"],"sha256":ref["sha256"],"bytes":p.stat().st_size})
    return out

def preflight(config,root):
    if config.get("schema")!="vigilode-evolution-v1": raise ValueError("config schema")
    caps=config["caps"]
    for key,lo,hi in [("waves",1,6),("proposals_per_wave",1,24),("implementations_per_wave",1,3),("build_jobs",1,4),("native_seconds",1,300),("memory_gib",1,8)]:
        if type(caps.get(key)) is not int or not lo<=caps[key]<=hi:raise ValueError("finite cap: "+key)
    if caps.get("numerical_threads")!=1:raise ValueError("single numerical thread required")
    if config.get("production_promotion")!="owner_decision":raise ValueError("promotion authority")
    if config.get("holdout_learning") is not False:raise ValueError("holdout learning forbidden")
    pins=verify_refs(root,config["source_pins"])
    ids=[g["id"] for g in config["grammars"]]
    if not ids or len(ids)!=len(set(ids)):raise ValueError("distinct grammar ids")
    known=set(ids)
    for wave in config["waves"]:
        if not set(wave["grammars"])<=known:raise ValueError("unknown grammar")
    if len(config["waves"])!=caps["waves"]:raise ValueError("finite wave count")
    head=subprocess.check_output(["git","rev-parse","HEAD"],cwd=root,text=True).strip()
    anc=subprocess.run(["git","merge-base","--is-ancestor",config["baseline_commit"],head],cwd=root,capture_output=True)
    if anc.returncode:raise ValueError("baseline ancestry")
    return {"status":"PREFLIGHT_VERIFIED","config_id":identity(config),"head":head,
            "research_version":RESEARCH_VERSION,"mutation_version":MUTATION_VERSION,
            "source_pins":pins,"scientific_validation":"NOT_PERFORMED_BY_PREFLIGHT"}

def effective_recipe_id(recipe,rules):
    """Only declared, justified inactive-parameter identities; no generic proof."""
    normalized=copy.deepcopy(recipe)
    original=recipe["parameters"]
    for rule in rules:
        if not set(rule["when"])<=set(original) or not set(rule["ignore"])<=set(original):
            raise ValueError("unknown inactive parameter")
        if all(original[k]==v for k,v in rule["when"].items()):
            for k in rule["ignore"]:normalized["parameters"].pop(k,None)
    return identity(normalized)

def proposals(config,wave_number):
    if type(wave_number) is not int or not 1<=wave_number<=config["caps"]["waves"]:raise ValueError("wave outside finite plan")
    wave=config["waves"][wave_number-1]
    selected=[g for g in config["grammars"] if g["id"] in wave["grammars"]]
    rows=[]
    budget=config["caps"]["proposals_per_wave"]
    buckets=[];aliases=[]
    for g in selected:
        rr=mutate(g["seed"],g["axes"],budget,config["seed"]+wave_number)
        rules=g.get("inactive_parameters",[])
        seen={effective_recipe_id(g["seed"],rules)};active=[]
        for x in rr:
            sid=effective_recipe_id(x["recipe"],rules)
            if sid in seen:
                aliases.append({"grammar":g["id"],"recipe":x["recipe"],"recipe_id":x["recipe_id"],"semantic_recipe_id":sid,"reason":"declared inactive-parameter alias"});continue
            seen.add(sid);x["semantic_recipe_id"]=sid
            x.update(grammar=g["id"],equations=g["equations"],module_ports=g["module_ports"],
                     obligations=g["obligations"],native_implementation=None,
                     status="PROPOSED_UNBUILT",claim="No order, legality, accuracy or speed admission")
            active.append(x)
        buckets.append(active)
    for n in range(budget):
        for bucket in buckets:
            if n<len(bucket): rows.append(bucket[n])
            if len(rows)==budget:break
        if len(rows)==budget:break
    if len({r["recipe_id"] for r in rows})!=len(rows):raise ValueError("duplicate recipes across grammars")
    return {"wave":wave_number,"purpose":wave["purpose"],"proposals":rows,
            "discarded_inactive_aliases":aliases,
            "native_trials":0,"performance_updates":0,"actual_budgeted_choice":False,
            "meaning":"Bounded construction proposals. Selection and actual native trials are later R8/C5 events."}

def write_new(path,data):
    with path.open("x") as f:json.dump(data,f,indent=2,ensure_ascii=False,allow_nan=False);f.write("\n")

def prepare(config,root,wave,out):
    pf=preflight(config,root);pop=proposals(config,wave)
    out=under(root,out)
    if out.exists():raise ValueError("refuse overwrite of wave directory")
    out.mkdir(parents=True)
    write_new(out/"PREFLIGHT.json",pf);write_new(out/"PROPOSALS.json",pop)
    tasks={"wave":wave,"config_id":identity(config),"next_stage":"R1","status":"PREPARED_NOT_EXECUTED",
           "implementation_budget":config["caps"]["implementations_per_wave"],"stages":STAGES,
           "required_separate_ledgers":["performance.jsonl","witnesses.jsonl","harness_changes.jsonl"],
           "stop":"Complete selected R1-R10 then C1-C10 once; checkpoint and stop before next wave."}
    write_new(out/"TASKS.json",tasks)
    return {"status":"PREPARED_NOT_EXECUTED","directory":str(out),"candidates":len(pop["proposals"]),"next":"R1","native_trials":0}

CONTRACT_KEYS={"case","target","reference","host","profile","threads","output","baseline_id","metric",
               "equations","derivative_permission","interior_control","cache_policy","setup_policy","split","norm"}

def bound_record(envelope,root):
    c=envelope["comparison_contract"]
    if set(c)!=CONTRACT_KEYS:raise ValueError("explicit comparison contract fields")
    if c["split"] not in ("train","holdout","historical","diagnostic"):raise ValueError("split")
    refs=verify_refs(root,envelope["input_output_refs"])
    record=copy.deepcopy(envelope["record"])
    context={k:c[k] for k in ("case","target","reference","host","profile","threads","output","baseline_id","metric")}
    context["scope"]="vigilode-evolution:"+identity(c)
    if record["context"]!=context or record["split"]!=c["split"]:raise ValueError("unbound comparison context")
    # Both arm contracts come from the native adapter receipt, not inferred from a name.
    for arm in ("candidate","baseline"):
        if envelope["arm_contracts"].get(arm)!=c:raise ValueError("native arm semantic contract mismatch")
    if not any(r["path"]==record["evidence_path"] and r["sha256"]==record["evidence_sha256"] for r in refs):raise ValueError("primary evidence absent")
    value=evaluate(record)
    return record,{"contract_id":identity(c),"evaluation":value,"verified_refs":refs,
                   "limits":"Hashes and declared native metadata validated; this does not certify untrusted metadata or mathematical truth."}

def append_event(path,body,key):
    if "event_id" in body:raise ValueError("reserved generated event_id")
    path.parent.mkdir(parents=True,exist_ok=True)
    with path.open("a+",encoding="utf-8") as f:
        fcntl.flock(f,fcntl.LOCK_EX);f.seek(0)
        rows=[json.loads(line) for line in f if line.strip()]
        if any(r["event_id"]==key for r in rows):raise ValueError("duplicate event")
        f.seek(0,2);f.write(canonical({**body,"event_id":key}).decode()+"\n");f.flush();os.fsync(f.fileno())
    return {"event_id":key,"status":"RECORDED","performance_reward":None}

def witness(event,root,ledger):
    if event["split"] not in ("train","diagnostic","historical"):raise ValueError("holdout cannot update witness training ledger")
    if event["kind"] not in ("equation","numerical","implementation","measurement","environment","capability"):raise ValueError("witness kind")
    for k in ("case","assertion","observed","implication","source_identity"):
        if not event.get(k):raise ValueError("missing witness "+k)
    verify_refs(root,event["evidence"])
    key=identity({k:event[k] for k in ("kind","case","assertion","source_identity")})
    return append_event(ledger,event,key)

def change(event,root,ledger):
    if event["split"] not in ("train","diagnostic","historical"):raise ValueError("holdout cannot drive harness change")
    if event["harness"] not in ("research","mutation"):raise ValueError("harness")
    if event["before_version"]==event["after_version"]:raise ValueError("semantic change needs version identity")
    if event["before_source"]==event["after_source"]:raise ValueError("no actual source change")
    refs=verify_refs(root,event["evidence"])
    hashes={r["sha256"] for r in refs}
    if event["before_source"] not in hashes or event["after_source"] not in hashes:
        raise ValueError("both evaluator source versions must be preserved evidence")
    panel=event["paired_panel"]
    if not panel or len({x["case"] for x in panel})!=len(panel):raise ValueError("distinct fixed panel")
    if {x["expected"] for x in panel}!={"ACCEPT","REFUSE"}:raise ValueError("fault and normal control required")
    results=[]
    for x in panel:
        if x["split"] not in ("train","diagnostic","historical"):raise ValueError("holdout/unknown panel updates forbidden")
        verify_refs(root,[x["input"],x["before_output"],x["after_output"]])
        outcomes={}
        for side in ("before","after"):
            output=read(under(root,x[side+"_output"]["path"]))
            if output["input_sha256"]!=x["input"]["sha256"]:raise ValueError("panel input changed")
            if output["source_sha256"]!=event[side+"_source"] or output["case"]!=x["case"]:raise ValueError("panel output identity")
            if output["outcome"] not in ("ACCEPT","REFUSE"):raise ValueError("panel outcome")
            outcomes[side]=output["outcome"]==x["expected"]
        results.append({"case":x["case"],"expected":x["expected"],"before_correct":outcomes["before"],"after_correct":outcomes["after"]})
    improved=any(not x["before_correct"] and x["after_correct"] for x in results)
    all_correct=all(x["after_correct"] for x in results)
    disposition="ADOPTABLE_SCOPED" if improved and all_correct else "RETAIN_UNADOPTED"
    # Adoption is a recorded checkpoint decision; a command cannot rewrite evaluator code.
    body={**event,"checked_panel":results,"disposition":disposition,"holdout_updates":0,"algorithm_speedup_claim":None}
    return {**append_event(ledger,body,identity({k:event[k] for k in ("harness","before_version","after_version","before_source","after_source")})),"disposition":disposition}

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument("--root",type=pathlib.Path,default=ROOT)
    sub=parser.add_subparsers(dest="command",required=True)
    for name in ("preflight","propose","prepare"):
        p=sub.add_parser(name);p.add_argument("config");
        if name!="preflight":p.add_argument("--wave",type=int,required=True)
        if name=="prepare":p.add_argument("--out",required=True)
    for name in ("evaluate","record","witness","change"):
        p=sub.add_parser(name);p.add_argument("input")
        if name!="evaluate":p.add_argument("--ledger",required=True)
    a=parser.parse_args();root=a.root.resolve()
    try:
        if a.command=="preflight":result=preflight(read(a.config),root)
        elif a.command=="propose":
            config=read(a.config);preflight(config,root);result=proposals(config,a.wave)
        elif a.command=="prepare":result=prepare(read(a.config),root,a.wave,a.out)
        elif a.command in ("evaluate","record"):
            record,result=bound_record(read(a.input),root)
            if a.command=="record":result["append"]=append_record(under(root,a.ledger),record,root)
        elif a.command=="witness":result=witness(read(a.input),root,under(root,a.ledger))
        else:result=change(read(a.input),root,under(root,a.ledger))
        print(json.dumps(result,indent=2,ensure_ascii=False,allow_nan=False))
    except (ValueError,KeyError,TypeError,OSError,subprocess.CalledProcessError) as exc:
        print(json.dumps({"status":"REFUSED","reason":str(exc)},ensure_ascii=False),file=sys.stderr);return 2
    return 0

if __name__=="__main__":raise SystemExit(main())
