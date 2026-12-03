#!/usr/bin/env python3
"""Independent RDI metric, strict matching and case/block hierarchical statistics."""
import argparse,collections,gzip,hashlib,json,math,pathlib,sys
import numpy as np
import run
S=run.SOURCE_DIR;D=S;ROOT=run.ROOT
PARAMS=("id","case","cohort","arm","rtol","steps","level")
def loadlines(path):return [json.loads(x) for x in path.read_text().splitlines()] if path.exists() else []
def params(v):return {k:v[k] for k in PARAMS if k in v}
def interval(v):
    e=v["error"];d=v["reference_proxy"];return e-d,e+d
def strict(c,p,target):
    if c.get("status")!="success" or p.get("status")!="success" or c.get("metric_status")!="verified" or p.get("metric_status")!="verified":return False
    lc,uc=interval(c);lp,up=interval(p)
    return max(uc,up)<=target and max(c["reference_proxy"],p["reference_proxy"])<=target/100 and min(lc,lp)>0 and max(uc,up)/min(lc,lp)<=1.25
def match(cs,ps,target):
    choices=[]
    for c in cs:
        for p in ps:
            if strict(c,p,target):
                lc,uc=interval(c);lp,up=interval(p)
                choices.append(((-min(lc,lp),max(uc,up)/min(lc,lp),c["level"],p["level"]),c,p))
    if not choices:return None
    _,c,p=min(choices,key=lambda x:x[0]);return c,p
def usable(v,target):
    return v.get("status")=="success" and v.get("metric_status")=="verified" and v["reference_proxy"]<=target/100 and v["error"]+v["reference_proxy"]<=target
def compact(v):
    return {k:v[k] for k in ("id","case","cohort","arm","rtol","steps","level","status","message","error","endpoint_error","reference_proxy","metric_status","wall_seconds","cpu_seconds","process_wall_seconds","process_cpu_seconds","input_seconds","complete_seconds","peak_rss_kib","work","extra","attempts","accepted","rejected","trajectory_sha256","raw_path","raw_sha256") if k in v}
def calibration():
    rows=loadlines(D/"CALIBRATION.jsonl")+loadlines(D/"EXTERNAL_CALIBRATION.jsonl")
    processed=[];corrupt=[];refs=json.loads((S/"REFERENCES.json").read_text())["cases"]
    for v in rows:
        if v.get("raw_path"):
            path=ROOT/v["raw_path"]
            if run.digest(path)!=v["raw_sha256"]:raise RuntimeError("raw hash mismatch "+str(path))
            with gzip.open(path,"rt") as f:raw=json.load(f)
            if raw.get("status")=="success":
                run.metric(raw)
                for k in ("status","error","endpoint_error","reference_proxy","metric_status"):v[k]=raw.get(k)
                if v["metric_status"]!="verified":corrupt.append(v["id"])
            v["initial_exact"]=(raw.get("states",[None])[0]==refs[v["case"]]["initial"]) if raw.get("states") else None
        processed.append(compact(v))
    with (D/"METRICS.jsonl").open("w") as f:
        for v in processed:f.write(json.dumps(v,separators=(",",":"),allow_nan=False)+"\n")
    groups=collections.defaultdict(list)
    for v in processed:groups[v["case"],v["arm"]].append(v)
    plan=json.loads((S/"PLAN.json").read_text());ext=json.loads((S/"EXTERNAL_PLAN.json").read_text())
    arms=plan["arms"]+ext["arms"];comparators=[a for a in arms if a!="k1"]
    pairmap={};cells=[];frontier=[]
    for cohort,clist in (("new",plan["cases_new"]),("historical",plan["cases_historical"])):
        for cid in clist:
            for target in plan["targets"]:
                cs=groups[cid,"k1"]
                for arm in comparators:
                    ps=groups[cid,arm];selected=match(cs,ps,target)
                    row={"case":cid,"cohort":cohort,"target":target,"control":arm,"kind":"same_backend" if arm=="reset" else "external_cross_backend" if arm.startswith("sundials_") else "native_control"}
                    if selected:
                        c,p=selected;pid=f"{cid}__{arm}__{c['level']:02d}__{p['level']:02d}"
                        if pid not in pairmap:
                            pairmap[pid]={"id":pid,"case":cid,"cohort":cohort,"kind":row["kind"],"target":target,"targets":[],"candidate":params(c),"control":params(p),"candidate_trajectory_sha256":c["trajectory_sha256"],"control_trajectory_sha256":p["trajectory_sha256"],"candidate_error":c["error"],"control_error":p["error"],"reference_proxy":c["reference_proxy"]}
                        pairmap[pid]["targets"].append(target)
                        row.update(status="matched",pair_id=pid,candidate_id=c["id"],control_id=p["id"],candidate_error=c["error"],control_error=p["error"],reference_proxy=c["reference_proxy"],single_sample_ratio=c["wall_seconds"]/p["wall_seconds"],strict_interval_ratio=max(interval(c)[1],interval(p)[1])/min(interval(c)[0],interval(p)[0]))
                    else:
                        reason="no_strict_match"
                        if not any(v.get("status")=="success" for v in cs):reason="candidate_no_complete_row"
                        elif not any(v.get("status")=="success" for v in ps):reason="control_no_complete_row"
                        row.update(status=reason,candidate_dispositions=dict(collections.Counter(v["status"] for v in cs)),control_dispositions=dict(collections.Counter(v["status"] for v in ps)))
                    cells.append(row)
                best={}
                for arm in arms:
                    candidates=[v for v in groups[cid,arm] if usable(v,target)]
                    if candidates:best[arm]=compact(min(candidates,key=lambda v:(v["wall_seconds"],v["level"])))
                native=[v for arm,v in best.items() if arm in plan["arms"] and arm!="k1"]
                strongest=min(native,key=lambda v:v["wall_seconds"]) if native else None
                frontier.append({"case":cid,"cohort":cohort,"target":target,"arms":best,"strongest_native":strongest["arm"] if strongest else None,"k1_vs_strongest_single_sample_ratio":best["k1"]["wall_seconds"]/strongest["wall_seconds"] if "k1" in best and strongest else None})
    coverage=[]
    for cohort in ("new","historical"):
        for arm in comparators:
            subset=[r for r in cells if r["cohort"]==cohort and r["control"]==arm]
            coverage.append({"cohort":cohort,"control":arm,"matched":sum(r["status"]=="matched" for r in subset),"denominator":30,"statuses":dict(collections.Counter(r["status"] for r in subset))})
    candidatecoverage=[]
    for cohort,clist in (("new",plan["cases_new"]),("historical",plan["cases_historical"])):
        hit=sum(any(usable(v,target) for v in groups[cid,"k1"]) for cid in clist for target in plan["targets"])
        cr=[v for v in processed if v["arm"]=="k1" and v["cohort"]==cohort]
        candidatecoverage.append({"cohort":cohort,"ceiling_covered":hit,"denominator":30,"run_statuses":dict(collections.Counter(v["status"] for v in cr))})
    summary={"raw_rows":len(rows),"metric_verified":sum(v.get("metric_status")=="verified" for v in processed),"false_success_rows":corrupt,"dispositions":dict(collections.Counter(v["status"] for v in processed)),"pairs":len(pairmap),"strict_cells":sum(c["status"]=="matched" for c in cells),"comparison_cells_denominator":len(cells),"coverage":coverage,"candidate_coverage":candidatecoverage,"reference_sha256":run.digest(S/"REFERENCES.json"),"timing_authority":"calibration diagnostic only; pairs selected by errors, frontier by time explicitly separate"}
    run.dump(D/"PAIRS.json",{"schema":"RDI-V2-pairs-v1","selection":"largest min lower error, smallest interval ratio, deterministic levels; no time in strict selection","pairs":list(pairmap.values())})
    run.dump(D/"CELLS.json",{"cells":cells});run.dump(D/"FRONTIER.json",{"scope":"best-under-ceiling single-sample, not strict/error-matched timing", "cells":frontier});run.dump(D/"CALIBRATION_SUMMARY.json",summary)
    print(json.dumps(summary,indent=2))
def summarize():
    pairs={x["id"]:x for x in json.loads(((D/"PAIRS.json") if (D/"PAIRS.json").exists() else (S/"PAIRS.json")).read_text())["pairs"]}
    cells=json.loads(((D/"CELLS.json") if (D/"CELLS.json").exists() else (S/"CELLS.json")).read_text())["cells"]
    original_rows=loadlines(D/"TIMING.jsonl")
    index={}
    for r in original_rows:
        key=(r["pair_id"],r["phase"],r["block"],r["role"])
        if key in index:raise RuntimeError("duplicate original timing key")
        index[key]=r
    replacements=loadlines(D/"TIMING_REPLACEMENT.jsonl");superseded=[]
    if replacements:
        replacement_plan=json.loads((D/"TIMING_REPLACEMENT_PLAN.json").read_text())
        if len(replacements)!=2:raise RuntimeError("replacement requires exactly two calls")
        allowed={(replacement_plan["pair_id"],replacement_plan["phase"],replacement_plan["block"],role) for role in replacement_plan["order"]}
        if {(r["pair_id"],r["phase"],r["block"],r["role"]) for r in replacements}!=allowed:raise RuntimeError("replacement exceeds explicit allowlist")
        for r in replacements:
            key=(r["pair_id"],r["phase"],r["block"],r["role"])
            if key not in index:raise RuntimeError("replacement missing original observation")
            superseded.append({"key":list(key),"original_status":index[key]["status"],"original_wall_seconds":index[key].get("wall_seconds"),"replacement_wall_seconds":r.get("wall_seconds"),"reason":replacement_plan["reason"]})
            index[key]=r
    rows=original_rows+replacements
    pairdata={};invalid=[]
    for pid,pair in pairs.items():
        logs=[];works=[];why=[]
        for b in range(15):
            c=index.get((pid,"timed",b,"candidate"));p=index.get((pid,"timed",b,"control"))
            if c is None or p is None:why.append(f"block{b}:missing");continue
            if not all(strict(c,p,t) for t in pair["targets"]):why.append(f"block{b}:status_or_actual_error_match");continue
            if min(c.get("wall_seconds",0),p.get("wall_seconds",0))<=0:why.append(f"block{b}:timing");continue
            logs.append(math.log(c["wall_seconds"]/p["wall_seconds"]))
            works.append({"candidate":c.get("work"),"control":p.get("work")})
        warmups=sum((pid,"warmup",b,r) in index and index[pid,"warmup",b,r].get("status")=="success" for b in range(3) for r in ("candidate","control"))
        if len(logs)==15 and warmups==6:
            pairdata[pid]={"status":"complete","log_ratios":logs,"median_ratio":float(np.exp(np.median(logs))),"work_example":works[0],"warmup_calls":warmups}
        else:
            pairdata[pid]={"status":"incomplete","valid_blocks":len(logs),"warmup_calls":warmups,"reasons":why};invalid.append(pid)
    rng=np.random.default_rng(20261203);stats=[]
    for cohort in ("new","historical"):
        controls=sorted({x["control"] for x in cells})
        for arm in controls:
            matched=[c for c in cells if c["cohort"]==cohort and c["control"]==arm and c.get("pair_id") in pairdata and pairdata[c["pair_id"]]["status"]=="complete"]
            bycase=collections.defaultdict(list)
            for c in matched:bycase[c["case"]].append(c)
            if not matched:
                stats.append({"cohort":cohort,"control":arm,"cells":0,"denominator":30,"status":"no_complete_strict_timing"});continue
            case_est=[];cellratios=[]
            case_ids=sorted(bycase)
            for cid in case_ids:
                est=[np.median(pairdata[c["pair_id"]]["log_ratios"]) for c in bycase[cid]]
                case_est.append(float(np.mean(est)));cellratios.extend(float(np.exp(e)) for e in est)
            # Each repeated occurrence of a resampled case gets an independent
            # block resample; target aliases of a pair remain correlated inside it.
            draws=rng.integers(0,len(case_ids),size=(10000,len(case_ids)))
            boot_logs=np.zeros(10000)
            for slot in range(len(case_ids)):
                for k,cid in enumerate(case_ids):
                    selected=np.flatnonzero(draws[:,slot]==k)
                    if not len(selected):continue
                    weights=collections.Counter(c["pair_id"] for c in bycase[cid])
                    occurrence=np.zeros(len(selected))
                    for pid,w in sorted(weights.items()):
                        z=np.array(pairdata[pid]["log_ratios"])
                        samples=rng.integers(0,len(z),size=(len(selected),len(z)))
                        occurrence+=w*np.median(z[samples],axis=1)/len(bycase[cid])
                    boot_logs[selected]+=occurrence/len(case_ids)
            boot=np.exp(boot_logs)
            case_medians=[]
            for cid in case_ids:
                ratios=[pairdata[c["pair_id"]]["median_ratio"] for c in bycase[cid]]
                case_medians.append({"case":cid,"matched_target_cells":len(ratios),"target_denominator":3,"median_ratio":float(np.median(ratios)),"worst_target_ratio":max(ratios),"targets":[c["target"] for c in bycase[cid]]})
            q=np.quantile(boot,[.025,.975]);estimate=float(np.exp(np.mean(case_est)))
            stats.append({"cohort":cohort,"control":arm,"cells":len(matched),"denominator":30,"cases":len(bycase),"case_denominator":10,"case_weighted_geomean_ratio":estimate,"case_medians":case_medians,"median_of_case_median_ratios":float(np.median([x["median_ratio"] for x in case_medians])),"hierarchical_bootstrap_95_ci":[float(x) for x in q],"median_cell_ratio":float(np.median(cellratios)),"worst_harm":max(cellratios),"best_ratio":min(cellratios),"wins":sum(x<1 for x in cellratios),"losses":sum(x>1 for x in cellratios),"candidate_faster_10pct":sum(x<.9 for x in cellratios),"candidate_slower_10pct":sum(x>1.1 for x in cellratios),"authority":"diagnostic on busy host; finite matched cohort conditional; no original G0 claim"})
    run.dump(D/"TIMING_SUMMARY.json",{"schema":"RDI-V2-timing-v1","warmups":3,"blocks":15,"bootstrap_samples":10000,"seed":20261203,"ratio":"candidate/control; >1 slower","case_weighted":True,"rows":len(rows),"original_schedule_rows":len(original_rows),"replacement_rows":len(replacements),"superseded_original_rows":superseded,"trajectory_audit":{"retained_full_raw":sum("raw_path" in r for r in rows),"exact_hash_reconstructible":sum(r.get("calibration_trajectory_equal") is True and "raw_path" not in r for r in rows),"inline_only_unretained":sum(r.get("calibration_trajectory_equal") is False and "raw_path" not in r for r in rows)},"dispositions":dict(collections.Counter(r["status"] for r in rows)),"trajectory_equal_counts":dict(collections.Counter(str(r.get("calibration_trajectory_equal")) for r in rows)),"pair_results":pairdata,"incomplete_pairs":invalid,"statistics":stats,"timing_authority":"diagnostic_only_host_not_exclusively_isolated"})
    print(json.dumps(stats,indent=2))
def checks():
    def v(e,d=0,status="success",level=0,t=1):return {"status":status,"metric_status":"verified","error":e,"reference_proxy":d,"level":level,"wall_seconds":t}
    assert strict(v(1e-5),v(1.2e-5),1e-4)
    assert not strict(v(1e-5),v(1.251e-5),1e-4)
    assert not strict(v(1e-5,1e-5),v(1e-5),1e-4)
    assert not strict(v(1e-4,1e-9),v(1e-4),1e-4)
    assert not strict(v(1e-8,2e-6),v(1e-8),1e-4)
    cs=[v(1e-5,level=0,t=1000),v(1e-6,level=1,t=1)];ps=[v(1.1e-5,level=0,t=1),v(1.1e-6,level=1,t=.1)]
    assert match(cs,ps,1e-4)[0]["level"]==0
    assert match([v(1e-6)],[v(1e-6,status="timeout")],1e-4) is None
    assert math.isclose(np.linalg.norm(np.array([2e-15])-np.array([1e-15]))/max(np.linalg.norm([1e-15]),1e-30),1)
    run.dump(D/"ANALYSIS_CHECKS.json",{"checks":8,"status":"pass","semantics":["strict interval boundaries","positive lower bound","ceiling includes proxy","proxy gate","selection independent of time","failed controls retained","norm 1e-30 floor"]})
    print("8 independent selection/metric contract checks PASS")
if __name__=="__main__":
    p=argparse.ArgumentParser();p.add_argument("phase",choices=["calibration","timing","checks"]);p.add_argument("--data-dir");a=p.parse_args();phase=a.phase
    if a.data_dir:D=pathlib.Path(a.data_dir).resolve();D.relative_to(ROOT);D.mkdir(parents=True,exist_ok=True)
    if phase=="calibration":calibration()
    elif phase=="timing":summarize()
    elif phase=="checks":checks()
    else:raise SystemExit("phase calibration|timing|checks")
