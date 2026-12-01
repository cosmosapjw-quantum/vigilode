"""E0: what does RLIMIT_CPU with soft = hard do to a busy process? (The N06 runner set soft = hard = 120 s.) Usage: e0_rlimit.py <out json>
A busy loop is run under RLIMIT_CPU (2, 2) and, as a control, under RLIMIT_CPU (2, 30) where the soft limit only raises SIGXCPU."""
import json, resource, subprocess as S, sys
CODE = "x=0\nwhile True: x+=1"
def run(soft, hard):
    p = S.run([sys.executable, "-c", CODE], preexec_fn=lambda: resource.setrlimit(resource.RLIMIT_CPU, (soft, hard)), capture_output=True, timeout=40)
    return {"limits": [soft, hard], "returncode": p.returncode}
out = {"soft_equals_hard": run(2, 2), "soft_below_hard": run(2, 30), "note": "returncode -9 is SIGKILL (hard limit), -24 is SIGXCPU (soft limit); N06 recorded -9 for four runs with soft = hard = 120 s"}
json.dump(out, open(sys.argv[1], "w"), indent=1); print(out)
