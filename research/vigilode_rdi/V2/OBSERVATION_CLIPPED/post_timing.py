#!/usr/bin/env python3
"""Bounded observation-repair evidence; never tune or reselect a candidate."""
import gzip,json,math,pathlib,time
import numpy as np
import run
D=run.SOURCE_DIR
pairs={p["id"]:p for p in json.loads((D/"PAIRS.json").read_text())["pairs"]}
plan=json.loads((D/"TIMING_REPLACEMENT_PLAN.json").read_text())
deadline=json.loads((D/"TIMING_BUDGET.json").read_text())["deadline_epoch"]
if time.time()>deadline:raise RuntimeError("original timing budget expired")
original=[json.loads(x) for x in (D/"TIMING.jsonl").read_text().splitlines()]
if len(original)!=9072:raise RuntimeError("main timing schedule not complete")
if run.digest(run.BIN)!=json.loads((D/"SOURCE_PINS.json").read_text())["binary_sha256"]:raise RuntimeError("native binary changed")
if run.digest(run.EXTERNAL_BIN)!=json.loads((D/"EXTERNAL_SOURCE_PINS.json").read_text())["binary_sha256"]:raise RuntimeError("C binary changed")
pair=pairs[plan["pair_id"]]
path=D/plan["replacement_log"]
if not path.exists():
    records=[]
    for pos,role in enumerate(plan["order"]):
        if time.time()>deadline:raise RuntimeError("timing budget expired")
        v=run.execute(pair[role],core=0,raw=True,prefix=f"interruption-replacement-{pair['id']}-{role}")
        v.update(pair_id=pair["id"],phase="timed",block=5,position=pos,role=role,target=pair["target"],pair_kind=pair["kind"],replacement_reason="explicit TIMING_REPLACEMENT_PLAN.json",calibration_trajectory_equal=v.get("trajectory_sha256")==pair[role+"_trajectory_sha256"])
        records.append(v)
    path.write_text("".join(json.dumps(v,separators=(",",":"))+"\n" for v in records))
replacement=[json.loads(x) for x in path.read_text().splitlines()]
assert len(replacement)==2
old=json.loads((D/"TIMING_OBSERVATION_REPAIR.json").read_text())
witnessfile=D/"FFTW_OBSERVATION_WITNESSES.json"
metrics={r["id"]:r for r in [json.loads(x) for x in (D/"METRICS.jsonl").read_text().splitlines()]}
if not witnessfile.exists():
    witnesses=[]
    for pid in old["pre_repair_pair_ids"]:
        if time.time()>deadline:raise RuntimeError("timing budget expired")
        p=pairs[pid];v=run.execute(p["control"],core=0,raw=True,prefix="fftw-witness-"+pid)
        record={"pair_id":pid,"observation":v,"status":"not_a_replacement","old_lost_vectors_reconstructed":False}
        if v.get("status")=="success":
            with gzip.open(run.ROOT/v["raw_path"],"rt") as f:fresh=json.load(f)
            prior=metrics[p["control"]["id"]]
            with gzip.open(run.ROOT/prior["raw_path"],"rt") as f:cal=json.load(f)
            a=np.asarray(fresh["states"]);b=np.asarray(cal["states"])
            record.update(max_absolute_difference_from_calibration=float(np.max(np.abs(a-b))),relative_l2_difference_from_calibration=float(np.max(np.linalg.norm(a-b,axis=1)/np.maximum(np.linalg.norm(b,axis=1),1e-30))),same_as_calibration=v["trajectory_sha256"]==p["control_trajectory_sha256"])
        witnesses.append(record)
    run.dump(witnessfile,{"count":len(witnesses),"purpose":"Fresh vectors quantify an observed repeatability mechanism; cannot recover old unretained vectors.","records":witnesses})
receipt=json.loads((D/"TIMING.receipt.json").read_text())
receipt.update(cumulative_phase_wall_including_pause=time.time()-json.loads((D/"TIMING_BUDGET.json").read_text())["started_epoch"],recorded_main_calls=9072,explicit_replacement_calls=2,separate_witness_calls=7,unrecorded_interrupted_calls=1,total_known_calls_including_observation_repairs=9082,original_deadline_preserved=True)
run.dump(D/"TIMING_COMPLETE_RECEIPT.json",receipt)
print(json.dumps({"main":len(original),"replacement":len(replacement),"witnesses":7,"unrecorded_interrupted":1}))
