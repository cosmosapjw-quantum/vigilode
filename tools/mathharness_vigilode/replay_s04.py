"""Read actual archived S04 results and export historical scoped observations."""
from pathlib import Path
import argparse,json,hashlib,subprocess,statistics
from mathharness_vigilode.evidence import evaluate,identity,sha_file
from mathharness_vigilode.search import recipe_id

def main():
    p=argparse.ArgumentParser();p.add_argument("--root",default=".");p.add_argument("--output",required=True)
    a=p.parse_args();R=Path(a.root).resolve()
    source="8372918759297befd0143a8ce1f8e1d11d402ee4"
    rel="research/structured_routing/S04/actual01/RESULTS.json";f=R/rel
    raw=f.read_bytes();assert raw==subprocess.check_output(["git","show",source+":"+rel],cwd=R)
    d=json.loads(raw);assert d["groups"]["all"]["matched"]==8 and d["calls"]==576
    observations=[]
    for row in d["rows"]:
        for arm in ("dc1","dc2"):
            for base in ("p2","pc_reuse"):
                ctx={"scope":"S04/"+row["family"],"case":row["id"],"target":1e-6,"reference":"S04 archived DOP853/Radau","host":"cosmosapjw-S04-historical-single-CPU","profile":"measurement","threads":1,"output":"t=0,T","baseline_id":base,"metric":"cpu"}
                recipe={"family":"native_defect_correction","parameters":{"cap":int(arm[-1]),"residual_accounting":"reuse_confirmed"}}
                def entry(k):
                    v=row["work"][k].copy()
                    v["peak_bytes"]=None;v["allocation_count"]=None
                    return {"status":"success","error":row["matched_errors"][k],"proxy":row["reference"]["proxy"],"output_complete":True,"permission_ok":True,"semantics_ok":True,"comparison_context":ctx,"work":v}
                r={"context":ctx,"split":"historical","recipe_id":recipe_id(recipe),"implementation":source+":"+arm,"baseline_implementation":source+":"+base,"source_commit":source,"binary_sha256":d["binary_sha256"],"evidence_path":rel,"evidence_sha256":sha_file(f),"candidate":entry(arm),"baseline":entry(base),"paired_times":[{"candidate":b[arm],"baseline":b[base]}for b in row["blocks"]]}
                v=evaluate(r)
                assert v["status"]=="MATCHED" and not v["eligible_learning"]
                # exp(median(log(ratio))) agrees with an odd paired sample median.
                assert abs(v["median_speedup"]-row["paired_speedup"][arm][base])<1e-12
                observations.append({"recipe":recipe,"record":r,"evaluation":v})
    out={"status":"HISTORICAL_REPLAY_ONLY","source_commit":source,"source_sha256":sha_file(f),"actual_existing_records":len(observations),"new_native_solves":0,"new_learning_updates":0,"observations":observations}
    dst=Path(a.output)
    with dst.open("x")as h:json.dump(out,h,indent=2,allow_nan=False);h.write("\n")
    print("historical matched comparisons",len(observations),"new learning updates 0")
if __name__=="__main__":main()
