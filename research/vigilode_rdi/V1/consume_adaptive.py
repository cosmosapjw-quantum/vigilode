#!/usr/bin/env python3
"""Independently validate shared native observations; copy all candidate raw rows.
This consumes shared raw experiments, not V2 conclusions or a V2 output port.
"""
import argparse, collections, gzip, hashlib, json, shutil, subprocess
from pathlib import Path
from models import HERE, ROOT, HIST_IDS, checksum
from checks import observe
def dump(p,d):p.write_text(json.dumps(d,indent=2,allow_nan=False)+"\n")
def consume(source):
    s=Path(source);schedule=json.loads((s/"SCHEDULE.json").read_text())
    expected=[r for r in schedule["rows"] if r["arm"]=="k1"]
    complete=[json.loads(x) for x in (s/"CALIBRATION.jsonl").read_text().splitlines()]
    meta={r["id"]:r for r in complete if r["arm"]=="k1"}
    refs=json.loads((HERE/"REFERENCES.json").read_text())["cases"]
    rows=[];rawdir=HERE/"adaptive_raw";rawdir.mkdir(exist_ok=True)
    for planned in expected:
        row=meta.get(planned["id"])
        if row is None:
            rows.append(dict(planned,science={"status":"NOT_RUN"},native_status="NOT_RUN"));continue
        copied=None
        if "raw_path" in row:
            path=s.parents[2]/row["raw_path"]
            if checksum(path)!=row["raw_sha256"]:raise ValueError("native raw bytes changed "+row["id"])
            dest=rawdir/path.name;shutil.copyfile(path,dest);copied=str(dest.relative_to(HERE))
            with gzip.open(dest,"rt") as f:native=json.load(f)
            science=observe(native,refs[planned["case"]])
            if "states" in native:
                h=hashlib.sha256(json.dumps(native["states"],separators=(",",":"),allow_nan=False).encode()).hexdigest()
                if h!=row["trajectory_sha256"]:raise ValueError("native trajectory bytes changed")
        else:
            native=row;science={"status":"INCOMPLETE_NATIVE","reason":row["status"]}
        result=dict(planned,science=science,native_status=row["status"],message=row.get("message"),raw_path=copied,raw_sha256=row.get("raw_sha256"),work=row.get("work"),accepted=row.get("accepted"),rejected=row.get("rejected"),attempts=row.get("attempts"),output_count=row.get("output_count"),shift_reuse=row.get("extra",{}).get("shift_reuse"),original_command=row.get("command"),actual_native_cap_seconds=120)
        rows.append(result)
    coverage=[];allcases=[f"H{i:02}" for i in range(1,11)]+HIST_IDS
    for cid in allcases:
        rr=[r for r in rows if r["case"]==cid];valid=[r for r in rr if r["science"]["status"]=="VERIFIED"]
        for target in [1e-4,1e-6,1e-8]:
            good=[r for r in valid if r["science"]["targets"][str(target)]]
            status="TARGET_ATTAINED" if good else ("UNSUPPORTED" if all(r["native_status"]=="unsupported" for r in rr) else "TARGET_NOT_ATTAINED")
            witness=min(good,key=lambda r:(r["science"]["E"],r["level"])) if good else None
            coverage.append({"case":cid,"cohort":"new" if cid.startswith("H") else "historical","target":target,"status":status,"completed_native":len(valid),"scheduled":len(rr),"witness_id":witness["id"] if witness else None,"witness_error":witness["science"]["E"] if witness else None,"minimum_completed_error":min((r["science"]["E"] for r in valid),default=None),"incomplete_status_counts":dict(collections.Counter(r["native_status"] for r in rr if r["science"]["status"]!="VERIFIED"))})
    out={"schema":"RDI-V1-adaptive-science-v1","shared_observation_policy":"same actual native batch as V2, independently verified equations/reference/error; not an independent native rerun or a dependency on V2 conclusions","source_candidate_commit":"b3522ac3fc9e72c213e883e52099519c9e662078","source_driver_commit":"6c6ee63b47c8da3a0dbb8fc492660a8f82d5862f","source_native_binary_sha256":"ccaf6e9feb278fd35b2161934fde8864176b8e7af116c9b69e4e6f5bda5de183","rows":rows,"scheduled":len(expected),"observed_rows":len(meta),"native_status_counts":dict(collections.Counter(r["native_status"] for r in rows)),"observer_status_counts":dict(collections.Counter(r["science"]["status"] for r in rows)),"coverage":coverage,"source_schedule_sha256":checksum(s/"SCHEDULE.json"),"source_reference_sha256":checksum(HERE/"REFERENCES.json")}
    dump(HERE/"ADAPTIVE_ANALYSIS.json",out)
    dump(HERE/"ADAPTIVE_SOURCE.json",{"native_driver_commit":out["source_driver_commit"],"source_schedule_sha256":out["source_schedule_sha256"],"scheduled_candidate_rows":expected,"source_raw_identity":[{"id":r["id"],"path":r["raw_path"],"sha256":r["raw_sha256"]} for r in rows if r.get("raw_path")],"candidate_source_commit":out["source_candidate_commit"],"source_driver_sha256":checksum(ROOT/"crates/vigilode/examples/rdi_validation.rs"),"binary_sha256":out["source_native_binary_sha256"],"native_batch_shared":True,"independent_scientific_evaluation":"V1 models.py references.py checks.py; all necessary raw observations copied into V1 commit"})
    print(json.dumps({k:out[k] for k in ["scheduled","observed_rows","native_status_counts","observer_status_counts"]},indent=2))
    for cohort in ["new","historical"]:
        cc=[r for r in coverage if r["cohort"]==cohort]
        print(cohort,collections.Counter(r["status"] for r in cc))
    if len(meta)!=len(expected):raise RuntimeError("native schedule still incomplete; checkpoint retained, do not close V1")
if __name__=="__main__":
    p=argparse.ArgumentParser();p.add_argument("--source",default="/home/cosmosapjw/worktrees/vigilode-rdi-v2-20261203/research/vigilode_rdi/V2");a=p.parse_args();consume(a.source)
