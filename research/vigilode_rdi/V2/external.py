#!/usr/bin/env python3
import hashlib,json,pathlib,subprocess,time,os
import run
D=run.SOURCE_DIR
plan=json.loads((D/"EXTERNAL_PLAN.json").read_text())
base=json.loads((D/"PLAN.json").read_text())
ident={"source_commit":subprocess.check_output(["git","rev-parse","HEAD"],cwd=run.ROOT,text=True).strip(),
 "binary":str(run.EXTERNAL_BIN),"binary_sha256":run.digest(run.EXTERNAL_BIN),
 "adapter_sha256":run.digest(D/"sundials_single.c"),
 "included_source_sha256":run.digest(run.ROOT/"tools/benchmarks/imex_adversarial/sundials_arkode_bench.c"),
 "ldd":subprocess.check_output(["ldd",str(run.EXTERNAL_BIN)],text=True),
 "fixture_sha256":{p.name:run.digest(p) for p in (D/"fixtures").glob("*.json")},
 "reference_sha256":run.digest(D/"REFERENCES.json")}
run.dump(D/"EXTERNAL_SOURCE_PINS.json",ident)
rows=[]
for i,r in enumerate(plan["rtols"]):
 for case in base["cases_new"]+base["cases_historical"]:
  for arm in plan["arms"]:
   rows.append(dict(id=f"{case}_{arm}_{i:02d}",case=case,cohort="new" if case.startswith("H") else "historical",arm=arm,rtol=r,steps=0,level=i))
run.dump(D/"EXTERNAL_SCHEDULE.json",{"rows":rows,"count":len(rows),"missing_adapter_new":450,"historical_requested":450})
start=time.monotonic();deadline=run.budget("EXTERNAL",1)
path=D/"EXTERNAL_CALIBRATION.jsonl";done={json.loads(x)["id"] for x in path.read_text().splitlines()} if path.exists() else set()
with path.open("a") as f:
 for row in rows:
  if row["id"] in done:continue
  if row["cohort"]=="new":v=dict(row,status="not_run_adapter",message="existing C harness defines historical cases only; no claim of method-level unsupported")
  elif time.time()>deadline:v=dict(row,status="not_run_budget",message="1h finite external calibration budget")
  else:v=run.execute(row,core=1,raw=True,prefix="external")
  f.write(json.dumps(v,separators=(",",":"),allow_nan=False)+"\n");f.flush()
  if row["level"]>=0 and row["case"]=="ADV-4":print(json.dumps({"id":row["id"],"status":v["status"],"elapsed":time.monotonic()-start}),flush=True)
run.dump(D/"EXTERNAL_RECEIPT.json",{"schedule_rows":len(rows),"wall_seconds":time.monotonic()-start,"source":ident,"core":1})
