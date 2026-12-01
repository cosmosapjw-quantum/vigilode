"""Run the RC2 declared-pattern experiment and compare with the stored HEAD measurements.
Usage: run.py <rc2-declared-pattern binary> <reference dir with cv_<nt>_1e-13.bin> <E4L_rows.json> <out json> [core]"""
import hashlib, json, os, statistics as st, subprocess as S, sys
BIN, REF, E4L, OUT = sys.argv[1:5]; CORE = sys.argv[5] if len(sys.argv) > 5 else "7"
sha = lambda p: hashlib.sha256(open(p, "rb").read()).hexdigest()
head = json.load(open(E4L))["rows"]; rows = []
for nt, np_ in ((64, 128), (96, 192)):
    for rtol in ("1e-4", "1e-6"):
        pf = f"{OUT}.perf"; l0 = os.getloadavg()[0]
        p = S.run(["perf", "stat", "-e", "instructions:u", "-x", ",", "-o", pf, "taskset", "-c", CORE, BIN, str(nt), str(np_), rtol, "3", f"{REF}/cv_{nt}_1e-13.bin"], capture_output=True, text=True, timeout=900, env={**os.environ, "RAYON_NUM_THREADS": "1", "OMP_NUM_THREADS": "1"}); l1 = os.getloadavg()[0]
        if p.returncode != 0 or not p.stdout.strip(): rows.append({"nt": nt, "rtol": rtol, "exit": p.returncode, "stderr": p.stderr[-300:]}); continue
        d = json.loads(p.stdout.strip().splitlines()[-1]); ins = float(next(l for l in open(pf) if "instructions" in l).split(",")[0]) / 3; os.remove(pf)
        get = lambda arm: [r for r in head if r["nt"] == nt and r["arm"] == arm and abs(r["rtol"] - float(rtol)) < 1e-18 and r.get("eligible")]
        hs, hb = get("sparse"), get("banded")
        row = {**d, "instructions_u_per_run": ins, "load1_before": l0, "load1_after": l1, "cpu_s_median": st.median(d["cpu_s"]),
            "head_sparse": {"E": hs[0]["E"], "instructions_median": st.median(r["instructions_u_per_run"] for r in hs), "cpu_s_median(low load)": st.median(st.median(r["cpu_s"]) for r in hs)},
            "head_banded": {"E": hb[0]["E"], "instructions_median": st.median(r["instructions_u_per_run"] for r in hb), "cpu_s_median(low load)": st.median(st.median(r["cpu_s"]) for r in hb)}}
        row["achieved_error_ratio_rc2_over_sparse"] = d["E"] / row["head_sparse"]["E"]; row["instructions_ratio_rc2_over_sparse"] = ins / row["head_sparse"]["instructions_median"]; row["instructions_ratio_rc2_over_head_banded"] = ins / row["head_banded"]["instructions_median"]
        rows.append(row); print(nt, rtol, d["route"], "accepted", d["accepted"], "E", "%.4e" % d["E"], "E/E_sparse %.6f" % row["achieved_error_ratio_rc2_over_sparse"], "instr ratio %.3f" % row["instructions_ratio_rc2_over_sparse"], "cpu %.3f (load %.1f)" % (row["cpu_s_median"], l0), flush=True)
json.dump({"question": "what does the RC2 source do on N06's four rows when the sparsity pattern is declared (the route RC2 supports for this problem class)", "rc2_source_sha256": "3ec7c76ac91db5198d79ce676242542e9151f2da571984339c67db2292f96a4c (source archive inside the published RC2 package)", "binary_sha256": sha(BIN), "n06_match_rule": "both errors <= target, error ratio in [0.8, 1.25]", "rows": rows,
           "match_rule_check": [{"nt": r["nt"], "rtol": r["rtol"], "target": float(r["rtol"]), "both_within_target": r["E"] <= float(r["rtol"]) and r["head_sparse"]["E"] <= float(r["rtol"]), "ratio": r["achieved_error_ratio_rc2_over_sparse"], "ratio_in_[0.8,1.25]": 0.8 <= r["achieved_error_ratio_rc2_over_sparse"] <= 1.25} for r in rows if "E" in r]}, open(OUT, "w"), indent=1)
