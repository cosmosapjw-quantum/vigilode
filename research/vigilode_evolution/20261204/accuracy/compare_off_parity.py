#!/usr/bin/env python3
"""Compare old/new native Off output; exclude predeclared timing fields only."""
import argparse,json,pathlib,struct
p=argparse.ArgumentParser();p.add_argument("--directory",required=True);p.add_argument("--output",default="COMPARISON_CORRECTED.json");a=p.parse_args()
root=pathlib.Path(a.directory);old=json.loads((root/"old.stdout.json").read_text());new=json.loads((root/"new.stdout.json").read_text())
keys=["states","actual_output_times","requested_output_times","work","accepted","attempts","rejected","api_receipt","status","message","final_t","native_final_t","extra","storage","reference_projection","validation","accuracy_computation","reuse_receipt"]
excluded={"reuse_receipt/measured_started_seconds","reuse_receipt/measured_finished_seconds","reuse_receipt/cache/cache_prepare_ns"}
differences=[];counts={"float":0,"scalar":0}
def compare(x,y,path):
    if path in excluded:return
    if type(x)!=type(y):
        differences.append({"path":path,"reason":"type","old":str(type(x)),"new":str(type(y))});return
    if isinstance(x,float):
        counts["float"]+=1
        if struct.pack(">d",x)!=struct.pack(">d",y):differences.append({"path":path,"old":x,"new":y})
    elif isinstance(x,dict):
        if x.keys()!=y.keys():differences.append({"path":path,"reason":"keys"})
        for k in sorted(x.keys()&y.keys()):compare(x[k],y[k],path+"/"+k)
    elif isinstance(x,list):
        if len(x)!=len(y):differences.append({"path":path,"reason":"length"})
        for i,(xx,yy) in enumerate(zip(x,y)):compare(xx,yy,path+"/"+str(i))
    else:
        counts["scalar"]+=1
        if x!=y:differences.append({"path":path,"old":x,"new":y})
for k in keys:compare(old[k],new[k],k)
result={"case":"H01","arm":"rodas-prepared-full","rtol":1e-8,"q":12,"mode":"plain","lifecycle":"fresh",
        "compared_fields":keys,"excluded_nested_timing_fields":sorted(excluded),"compared_values":counts,
        "differences":differences,"bitwise_and_work_parity":not differences,
        "scope":"Single old-binary/new-binary Off witness; every returned trajectory float and requested/actual clock float is compared by f64 bits. Work and route are equal. Timers/process/toolchain/serialization metadata are excluded. No performance claim."}
out=root/a.output
if out.exists():raise SystemExit("refusing to overwrite comparison record")
out.write_text(json.dumps(result,indent=2)+"\n");print(json.dumps(result,indent=2))
raise SystemExit(0 if not differences else 1)
