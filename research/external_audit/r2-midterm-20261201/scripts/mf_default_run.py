"""Audit experiment (after the review): the default route for a JVP-only problem on the N06 sphere, Rodas5p::solve = MfStageSolvePolicy::Shipped.
The N06 RC2 and P1 arms, and arm "mf" of E4/E4L, use the opt-in ColumnTested policy instead. Counts and errors do not depend on the host load; CPU time is recorded, not used for conclusions.
Usage: mf_default_run.py <mf_default binary> <reference dir> <out jsonl> [core]"""
import json, os, subprocess as S, sys, hashlib
BIN, REF, OUT = sys.argv[1:4]; CORE = sys.argv[4] if len(sys.argv) > 4 else "11"
open(OUT, "w").write(json.dumps({"binary_sha256": hashlib.sha256(open(BIN, "rb").read()).hexdigest()}) + "\n")
for nt, np_, rt, pol in ((64, 128, "1e-6", "default"), (64, 128, "1e-6", "column"), (64, 128, "1e-4", "default")):
    pf = OUT + ".perf"; l0 = os.getloadavg()[0]
    try: p = S.run(["perf", "stat", "-e", "instructions:u", "-x", ",", "-o", pf, "taskset", "-c", CORE, BIN, str(nt), str(np_), rt, "1", f"{REF}/cv_{nt}_1e-13.bin", pol], capture_output=True, text=True, timeout=1500, env={**os.environ, "RAYON_NUM_THREADS": "1", "OMP_NUM_THREADS": "1"})
    except S.TimeoutExpired: open(OUT, "a").write(json.dumps({"nt": nt, "rtol": rt, "policy": pol, "timeout_s": 1500}) + "\n"); continue
    d = json.loads(p.stdout.strip().splitlines()[-1]) if p.returncode == 0 and p.stdout.strip() else {"exit": p.returncode, "stderr": p.stderr[-300:]}
    ins = [float(l.split(",")[0]) for l in open(pf) if "instructions" in l and l.split(",")[0].replace(".", "").isdigit()]; os.remove(pf)
    d.update({"requested_policy": pol, "instructions_u": ins[0] if ins else None, "load1_before": l0, "load1_after": os.getloadavg()[0]}); open(OUT, "a").write(json.dumps(d) + "\n"); print(json.dumps(d)[:300], flush=True)
