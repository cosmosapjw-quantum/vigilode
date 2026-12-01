"""Consistency checks of the audit deliverables. Usage: check_audit.py <repo root> <audit dir> [--write-manifest]
Exit code 0 only if every check passes. Writes EVIDENCE_MANIFEST.json when asked."""
import hashlib, json, os, re, subprocess as S, sys
ROOT, AUD = sys.argv[1:3]; WRITE = "--write-manifest" in sys.argv
BASE = "6dc321626720806ff659edc54bd583ee52dae460"; REL = os.path.relpath(AUD, ROOT); fails = []; n = 0
def ok(c, msg):
    global n; n += 1
    if not c: fails.append(msg)
def sha(p): return hashlib.sha256(open(p, "rb").read()).hexdigest()
def git(*a): return S.run(["git", "-C", ROOT] + list(a), capture_output=True, text=True)
files = []
for dp, dn, fs in os.walk(AUD):
    dn[:] = [d for d in dn if d not in ("__pycache__", "target")]
    files += [os.path.relpath(os.path.join(dp, f), AUD) for f in fs]
files.sort()
# 1. JSON validity
for f in files:
    p = os.path.join(AUD, f)
    try:
        if f.endswith(".json"): json.load(open(p))
        if f.endswith(".jsonl"): [json.loads(l) for l in open(p) if l.strip()]
        ok(True, "")
    except Exception as e: ok(False, f"bad json {f}: {e}")
# 2. matrix citations and hashes
m = json.load(open(f"{AUD}/CLAIM_AND_EVIDENCE_MATRIX.json"))
norm = lambda t: re.sub(r"\s+", " ", re.sub(r"(?m)^\s*//[/!]?\s?", " ", t))
for c in m["claims"]: ok(c["evidence_state"] and all(s in m["evidence_state_vocabulary"] for s in c["evidence_state"]), f"{c['id']} bad evidence state")
for c in m["claims"] + [{"id": "owner-decision", "sources": d["sources"], "runs": []} for d in m["owner_decisions_needed"]]:
    for s in c["sources"]:
        if "commit" in s:
            r = S.run(["git", "-C", ROOT, "show", f"{s['commit']}:{s['path']}"], capture_output=True); ok(r.returncode == 0, f"missing blob {s['path']}")
            ok(hashlib.sha256(r.stdout).hexdigest() == s["blob_sha256"], f"blob sha mismatch {s['path']}"); L = r.stdout.decode(errors="replace").split("\n")
            a, z = [int(x) for x in (s["lines"].split("-") if "-" in s["lines"] else (s["lines"], s["lines"]))]
            ok(norm(s["quote"]) in norm("\n".join(L[a - 1:z])), f"quote not found {s['path']}:{s['lines']}")
        else:
            p = s["local_untracked_file"]; ok(os.path.exists(p) and sha(p) == s["file_sha256"], f"local file changed {p}")
    for r in c["runs"]:
        ok(sha(f"{AUD}/{r['file']}") == r["sha256"], f"{c['id']} evidence hash mismatch {r['file']}")
# 3. key numbers in the documents against the evidence
J = lambda f: json.load(open(f"{AUD}/evidence/{f}")); JL = lambda f: [json.loads(l) for l in open(f"{AUD}/evidence/{f}") if l.strip()]
docs = {f: open(f"{AUD}/{f}").read() for f in ("AUDIT_REPORT.md", "GATE_AND_OBJECTIVE_RECLASSIFICATION.md", "MATHHARNESS_AUDIT.md", "RELEASE_READINESS_DECISION.md", "REPRODUCE.md", "PREREGISTRATION.md")}
R_, G_, M_, L_, RP_ = "AUDIT_REPORT.md", "GATE_AND_OBJECTIVE_RECLASSIFICATION.md", "MATHHARNESS_AUDIT.md", "RELEASE_READINESS_DECISION.md", "REPRODUCE.md"
def has(doc, *texts):
    for t in texts: ok(t in docs[doc], f"{doc}: expected '{t}' not found")
def lacks(doc, *texts):
    for t in texts: ok(t not in docs[doc], f"{doc}: retracted text '{t}' still present")
E4L, E5L, R, SP = J("e4/E4L_analysis.json"), J("e5/E5L_lowload.json"), J("s/REACHABILITY.json"), J("s/REACHABILITY_SPLIT.json"); tbl = E4L["matched_error"]
# E4L: banded/sparse and the bitwise/eligibility record
allb = {g: [v["banded_over_sparse_cpu"]["median"] for v in tbl[g].values() if "banded_over_sparse_cpu" in v] for g in tbl}; rg = lambda g: f"{min(allb[g]):.1f}~{max(allb[g]):.1f}배"
has(R_, rg("64x128"), rg("96x192")); has(L_, f"{min(allb['64x128']):.1f}~{max(allb['96x192']):.1f}배"); has(G_, f"{min(allb['64x128']):.1f}~{max(allb['96x192']):.1f}배")
p2 = [v["p2sep_over_sparse_cpu"]["median"] for g in tbl.values() for v in g.values()]; ok(1.2 <= min(p2) < 1.3 and 1.8 <= max(p2) < 2.0, "p2sep range changed"); has(R_, "1.2~1.9배"); has(L_, "1.2~1.9배")
ok(E4L["bitwise"]["identical_to_first_campaign"] == 43 and E4L["rows_eligible"] == E4L["rows_total"] == 223, "E4L completeness"); has(R_, "43/43", "140배"); ok(139 < E4L["matrix_free_64x128"]["equal_achieved_error"]["mf_over_sparse_cpu"] < 141, "mf ratio")
ok(abs(E4L["matrix_free_64x128"]["cpu_s"] - 77.8) < 0.1 and E4L["matrix_free_64x128"]["rejected"] == 204, "mf cost")
cv = {g: [v["cvode_klu_over_sparse_cpu"]["median"] for v in tbl[g].values() if "cvode_klu_over_sparse_cpu" in v] for g in tbl}; has(L_, f"{min(cv['64x128']):.1f}~{max(cv['64x128']):.1f}배", f"{min(cv['96x192']):.1f}~{max(cv['96x192']):.1f}배")
cr = {g: [x for v in tbl[g].values() if "cvode_klu_over_sparse_cpu" in v for x in v["cvode_klu_over_sparse_cpu"]["range"]] for g in tbl}; has(L_, f"라운드 {min(cr['64x128']):.1f}~{max(cr['64x128']):.1f}", f"라운드 {min(cr['96x192']):.1f}~{max(cr['96x192']):.1f}")
# RC2 declared-pattern experiment
D, DL = J("k1_rc2/RC2_DECLARED_PATTERN.json"), J("k1_rc2/RC2_DECLARED_PATTERN_lowload.json"); low = [x["rc2_over_head_sparse_cpu"]["median"] for x in DL["summary"]]
ok(all(r["success"] and r["E"] <= r["rtol"] for r in D["rows"]) and all(x["both_within_target"] and x["ratio_in_[0.8,1.25]"] for x in D["match_rule_check"]), "RC2 declared pattern: targets or ratio")
ok(max(abs(r["achieved_error_ratio_rc2_over_sparse"] - 1) for r in D["rows"]) < 1.6e-8, "RC2 error ratio"); has(R_, "1.000000", "1.5e-8")
ok(len(DL["rows"]) == 36 and sum(x["eligible"] for x in DL["rows"]) == 36 and min(x["load1_before"] for x in DL["rows"]) > 6.0 and max(x["load1_after"] for x in DL["rows"]) < 8.0, "RC2 low-load eligibility")
has(R_, f"1/{min(low):.1f}~1/{max(low):.1f}", f"{min(r['instructions_ratio_rc2_over_sparse'] for r in D['rows']):.1f}~{max(r['instructions_ratio_rc2_over_sparse'] for r in D['rows']):.1f}배"); has(L_, f"1/{min(low):.1f}~1/{max(low):.1f}"); has(G_, f"1/{min(low):.1f}~1/{max(low):.1f}")
hb = [r["instructions_ratio_rc2_over_head_banded"] for r in D["rows"]]; has(R_, f"{100 * (1 - max(hb)):.1f}~{100 * (1 - min(hb)):.1f}%"); has(G_, f"{100 * (1 - max(hb)):.1f}~{100 * (1 - min(hb)):.1f}%")
# E5L and first campaign
q = {(r["nt"], r["kind"]): r["ratio_median"] for r in E5L["rows"]}; ok(abs((q[(64, "full")] - 1) * 100 - 5.5) < 0.1 and abs((q[(96, "full")] - 1) * 100 - 1.6) < 0.1, "E5L full ratios"); has(R_, "5.5%[3.0, 9.4] (64x128)", "1.6%[−1.3, 9.2]"); has(G_, "5.5% [3.0, 9.4] (64x128)")
fb = J("e5/E5b_interleaved.json"); has(R_, "15.5%/7.1%", "26.6%/15.9%"); has(G_, "15.5%/7.1%", "26.6%/15.9%"); has(RP_, "E5 1.266/1.159, E5b 1.155/1.071")
# reachability
ok(R["all"]["total_lines"] == 218264 and R["all"]["not-reached"]["share"] == 0.4448 and SP["not_reached_lines"] == 97080, "reachability"); k = SP["split"]["compiled, no solve-type entry point links them"]; ok(k["lines"] == 66456, "split"); has(R_, "218,264", "**44.5%**", "66,456", f"{100 * k['lines'] / SP['total_library_lines']:.1f}%")
lacks(R_, "30.5%"); lacks(G_, "30.5%")
T = J("e9/tests_vigilode_full.json"); ok((T["passed"], T["failed"], T["ignored"], T["exit"]) == (717, 0, 7, 0), "test totals"); has(R_, "717 통과·0 실패·7 ignored"); has(L_, "717/0/7")
B = J("e6/E6B_cluster.json"); ok([round(x, 2) for x in B["N03 native/B all"]["cluster_bootstrap_95"]] == [0.72, 1.65], "E6B"); has(R_, "[0.72, 1.65]", "[3.38, 9.69]"); has(M_, "[3.38, 9.69]", "[0.203, 0.756]", "[0.721, 1.648]", "[1.017, 1.706]")
E6 = J("e6/E6.json")["N05"]["results"]; ok(round(E6["p2/old"]["median"], 3) == 1.848 and [round(E6["p2/old"]["lo95"], 3), round(E6["p2/old"]["hi95"], 3)] == [1.793, 1.946], "N05 p2/old"); has(R_, "1.848 [1.793, 1.946]"); has(G_, "1.848 [1.793, 1.946]")
E1 = J("e1/E1.json"); ok(abs(E1["64x128"]["jvp_checks"][0]["native_vs_matrix_rel"] - 7.5e-11) < 0.1e-11, "E1 64"); ok(abs(E1["96x192"]["rhs_check"]["native_vs_matrix_rel"] - 8.79e-10) < 0.01e-10, "E1 96")
L = J("loc/LOC.json")["snapshots"]["base_r2"]; has(R_, f"{L['rust_src']:,}", f"{L['research_files']:,}개")
E12B = J("e12/E12B_spatial_orders.json"); ok(E12B["reproduced_bitwise"], "E12B"); E12C = J("e12/E12C_recompute.json"); ok(abs(E12C["V03-N11"]["sum_elapsed_ratio_policy1_over_0"] - 2.7883) < 1e-3 and abs(E12C["UC-W1"]["sizes"]["3D_24"]["tightest_bracket(used by the gate)"]["wall_ratio"] - 5.899) < 1e-2, "E12C")
MH, E7C = J("e7/E7B_alternative.json"), J("e7/E7C_proposed_weights.json"); ok(MH["opportunity_rank_of_top_recorded_q_by_time"] == 5, "E7B rank"); t = {r["phase"]: r for r in E7C["opportunity_certified"]}; ok(abs(t["target_witness_context"]["recorded_observed_vector_N01"] - 0.5196) < 1e-9 and abs(t["actual_enclosure"]["recorded_q_after_N03"] - 0.3689) < 1e-3, "E7C"); has(M_, "0.520", "0.310", "0.369", "0.204", "0.068")
X = J("e8/E8_N04.json")["imag_axis_exact_g_8/25"]; ok(X["theta_checks"]["147/100"]["condition holds on the whole axis"] and not X["theta_checks"]["37/25"]["condition holds on the whole axis"], "imaginary axis"); has(R_, "1.47896")
mf = [x for x in JL("e4/MF_DEFAULT.jsonl") if "cpu_s" in x]; ok([(x["accepted"], x["rejected"], x["lin_fail"]) for x in mf] == [(205, 198, 198), (211, 204, 204), (325, 319, 319)], "MF_DEFAULT"); has(R_, "94초", "172초", "205 수락/198 거절"); has(L_, "94초", "172초")
PA = JL("e9/probe_accuracy.jsonl"); tu = [x["error_in_tolerance_units"] for x in PA if "not declared" in x["case"] or "tridiagonal declaration" in x["case"]]; ws = [x["error_in_tolerance_units"] for x in PA if "wrong sign" in x["case"]]; has(R_, f"{min(tu):.2f}~{max(tu):.2f}", f"{min(ws):.2f}~{max(ws):.2f}"); has(L_, f"{min(tu):.2f}~{max(tu):.2f}", f"{min(ws):.2f}~{max(ws):.2f}")
ok(J("k_api/API_BREAK.json")["cargo_check_r2_exit"] != 0 and J("k_api/API_BREAK.json")["cargo_check_rc2_exit"] == 0 and J("k1_rc2/RC2_REPRODUCTION.json")["total_passed"] == 19, "K1/API")
E0 = J("e0/E0.json"); ok(E0["soft_equals_hard"]["returncode"] == -9 and E0["soft_below_hard"]["returncode"] == -24, "E0")
ok(len(m["claims"]) == 12 and [c["id"] for c in m["claims"]] == [f"C{i}" for i in range(1, 13)], "claims C1..C12")
for k_ in ("K0", "K1", "K2", "K3", "K4", "K5", "K6", "K7", "K8", "K9", "K10", "K11", "K12", "K13", "K14", "K15"): has(L_, f"| {k_} |")
lit = {r["scope"].split(" ")[0]: r["literal"].split(" ")[0] for r in m["release_verdicts"] if r["scope"].startswith("K")}; row = {l.split("|")[1].strip(): l for l in docs[L_].split("\n") if re.match(r"\| K\d+ \|", l)}
for k_, v in lit.items():
    if k_ in row: ok(v in row[k_], f"release table {k_} literal verdict differs from the matrix ({v})")
# statements that the claim review showed to be wrong must not come back
lacks(R_, "판정이 측정보다 먼저 코드에 있었다", "종결 코드는 qualification=False 고정"); lacks(M_, "승격 문턱을 1.15로 두면서"); lacks(G_, "쓰지 않은 예외\"라고 비판했다")
# 4. relative links in markdown
for f in [x for x in files if x.endswith(".md")]:
    for l in re.findall(r"\]\((?!https?://|#|mailto:)([^)\s]+)\)", open(f"{AUD}/{f}").read()):
        ok(os.path.exists(os.path.normpath(os.path.join(AUD, os.path.dirname(f), l.split("#")[0]))), f"{f}: broken link {l}")
for f in [x for x in files if x.endswith(".md") and "/" not in x]:
    for t_ in re.findall(r"\]\(([^)]*)\)", open(f"{AUD}/{f}").read()): ok(bool(re.match(r"^(https?://\S+|[A-Za-z0-9_./-]+\.(md|json|jsonl))$", t_)), f"{f}: accidental markdown link ({t_[:40]})")
# 5. only the audit directory changed
chg = git("diff", "--name-only", BASE).stdout.split() + [l[3:] for l in git("status", "--porcelain", "-uall").stdout.splitlines() if l.startswith("??")]
ok(all(x.startswith(REL + "/") for x in chg), "changes outside the audit directory: " + ", ".join(x for x in chg if not x.startswith(REL + "/"))[:300])
ok(git("diff", "--quiet", BASE, "--", "crates", "Cargo.toml", "Cargo.lock", "docs", "tools").returncode == 0, "solver, docs or tools changed")
# 6. secrets and personal data
pat = re.compile(r"(AKIA[0-9A-Z]{16}|ghp_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|sk-[A-Za-z0-9]{20,}|-----BEGIN [A-Z ]*PRIVATE KEY|xox[baprs]-[A-Za-z0-9-]{10,})")
mail = re.compile(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}")
for f in files:
    if f.endswith((".npz", ".bin")): continue
    t = open(os.path.join(AUD, f), errors="replace").read(); ok(not pat.search(t), f"secret-like pattern in {f}"); ms = [x for x in mail.findall(t) if x != "noreply@anthropic.com"]; ok(not ms, f"email-like text in {f}: {ms[:2]}")
# 7. size
tot = sum(os.path.getsize(os.path.join(AUD, f)) for f in files); ok(tot < 20 * 2 ** 20, "size"); ok(all(os.path.getsize(os.path.join(AUD, f)) < 5 * 2 ** 20 for f in files), "single file too large")
# 8. manifest
man = {f: sha(os.path.join(AUD, f)) for f in files if f != "EVIDENCE_MANIFEST.json"}
if WRITE: json.dump({"base": BASE, "files": man, "total_bytes": sum(os.path.getsize(os.path.join(AUD, f)) for f in man)}, open(f"{AUD}/EVIDENCE_MANIFEST.json", "w"), indent=1)
elif os.path.exists(f"{AUD}/EVIDENCE_MANIFEST.json"):
    k = json.load(open(f"{AUD}/EVIDENCE_MANIFEST.json"))["files"]; ok(k == man, "manifest differs from files: " + ", ".join(sorted(set(k.items()) ^ set(man.items()))[i][0] for i in range(min(4, len(set(k.items()) ^ set(man.items()))))))
print(json.dumps({"checks": n, "failed": len(fails), "bytes": tot, "files": len(files)})); [print("FAIL", x) for x in fails]
sys.exit(1 if fails else 0)
