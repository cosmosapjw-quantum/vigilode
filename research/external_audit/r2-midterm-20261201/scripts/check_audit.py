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
for c in m["claims"]:
    ok(c["evidence_state"] and all(s in m["evidence_state_vocabulary"] for s in c["evidence_state"]), f"{c['id']} bad evidence state")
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
J = lambda f: json.load(open(f"{AUD}/evidence/{f}")); docs = {f: open(f"{AUD}/{f}").read() for f in ("AUDIT_REPORT.md", "GATE_AND_OBJECTIVE_RECLASSIFICATION.md", "MATHHARNESS_AUDIT.md", "RELEASE_READINESS_DECISION.md")}
E4L, E5L, R = J("e4/E4L_analysis.json"), J("e5/E5L_lowload.json"), J("s/REACHABILITY.json")
tbl = E4L["matched_error"]; allb = {g: [v["banded_over_sparse_cpu"]["median"] for v in tbl[g].values() if "banded_over_sparse_cpu" in v] for g in tbl}
def has(doc, text): ok(text in docs[doc], f"{doc}: expected '{text}' not found")
has("AUDIT_REPORT.md", f"{min(allb['64x128']):.1f}~{max(allb['64x128']):.1f}배"); has("AUDIT_REPORT.md", f"{min(allb['96x192']):.1f}~{max(allb['96x192']):.1f}배")
p2 = [v["p2sep_over_sparse_cpu"]["median"] for g in tbl.values() for v in g.values()]; ok(1.2 <= min(p2) < 1.3 and 1.8 <= max(p2) < 2.0, "p2sep range changed")
ok(E4L["bitwise"]["identical_to_first_campaign"] == 43 and E4L["rows_eligible"] == E4L["rows_total"] == 223, "E4L completeness")
has("AUDIT_REPORT.md", "43/43"); has("AUDIT_REPORT.md", "140배"); ok(139 < E4L["matrix_free_64x128"]["equal_achieved_error"]["mf_over_sparse_cpu"] < 141, "mf ratio")
ok(abs(E4L["matrix_free_64x128"]["cpu_s"] - 77.8) < 0.1 and E4L["matrix_free_64x128"]["rejected"] == 204, "mf cost")
q = {(r["nt"], r["kind"]): r["ratio_median"] for r in E5L["rows"]}; ok(abs((q[(64, "full")] - 1) * 100 - 5.5) < 0.1 and abs((q[(96, "full")] - 1) * 100 - 1.6) < 0.1, "E5L full ratios"); has("AUDIT_REPORT.md", "5.5%(64x128), 1.6%(96x192)")
ok(R["all"]["total_lines"] == 218264 and R["all"]["not-reached"]["share"] == 0.4448, "reachability"); has("AUDIT_REPORT.md", "218,264"); has("AUDIT_REPORT.md", "**44.5%**")
T = J("e9/tests_vigilode_full.json"); ok((T["passed"], T["failed"], T["ignored"], T["exit"]) == (717, 0, 7, 0), "test totals"); has("AUDIT_REPORT.md", "717 통과·0 실패·7 ignored")
B = J("e6/E6B_cluster.json"); ok([round(x, 2) for x in B["N03 native/B all"]["cluster_bootstrap_95"]] == [0.72, 1.65], "E6B"); has("AUDIT_REPORT.md", "[0.72, 1.65]")
E1 = J("e1/E1.json"); ok(abs(E1["64x128"]["jvp_checks"][0]["native_vs_matrix_rel"] - 7.5e-11) < 0.1e-11, "E1 64"); ok(abs(E1["96x192"]["rhs_check"]["native_vs_matrix_rel"] - 8.79e-10) < 0.01e-10, "E1 96")
E3 = J("e3/E3.json"); L = J("loc/LOC.json")["snapshots"]["base_r2"]; has("AUDIT_REPORT.md", f"{L['rust_src']:,}"); has("AUDIT_REPORT.md", f"{L['research_files']:,}개")
E12B = J("e12/E12B_spatial_orders.json"); ok(E12B["reproduced_bitwise"], "E12B"); E12C = J("e12/E12C_recompute.json"); ok(abs(E12C["V03-N11"]["sum_elapsed_ratio_policy1_over_0"] - 2.7883) < 1e-3 and abs(E12C["UC-W1"]["sizes"]["3D_24"]["tightest_bracket(used by the gate)"]["wall_ratio"] - 5.899) < 1e-2, "E12C")
MH = J("e7/E7B_alternative.json"); ok(MH["opportunity_rank_of_top_recorded_q_by_time"] == 5, "E7B rank")
ok(J("k_api/API_BREAK.json")["cargo_check_r2_exit"] != 0 and J("k1_rc2/RC2_REPRODUCTION.json")["total_passed"] == 19, "K1/API")
ok(len(m["claims"]) == 12 and [c["id"] for c in m["claims"]] == [f"C{i}" for i in range(1, 13)], "claims C1..C12")
# 4. relative links in markdown
for f in [x for x in files if x.endswith(".md")]:
    for l in re.findall(r"\]\((?!https?://|#|mailto:)([^)\s]+)\)", open(f"{AUD}/{f}").read()):
        ok(os.path.exists(os.path.normpath(os.path.join(AUD, os.path.dirname(f), l.split("#")[0]))), f"{f}: broken link {l}")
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
