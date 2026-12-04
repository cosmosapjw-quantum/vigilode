#!/usr/bin/env python3
"""Enumerate every tracked Rust source, with explicitly lexical consumer hints."""
import argparse, collections, hashlib, json, pathlib, re, subprocess

GROUPS = [
    ("events_dae", r"event|dae|conservative_remap|invariant_module"),
    ("goal_adjoint", r"adjoint|discrete_goal|reconstruction_goal|stage_dual|goal_budget"),
    ("spatial_structured", r"spatial|mol|modal|fourier|gray_scott|graph_schur|bordered|structured"),
    ("exponential_polynomial", r"exponential|leja|laguerre|taylor_phi|polynomial|matrix_functions|lawson|quotient_flow|damped_moments"),
    ("krylov_transport", r"krylov|resolvent_transport|shared_shift|complex_shift|preconditioner|current_w"),
    ("stage_algebra", r"rdi_|imex|low_depth_row|raw_stage|stage_target|stage_chart|frg_imex_algebra|coefficient|w5_frozen"),
    ("nonlinear_coupled", r"homotopy|nonlinear|coupled|fixed_point|quadratic|collective"),
    ("temporal_retrospective", r"retro_|packet|causal|trajectory|warp|splice"),
    ("certificates_error", r"certificate|certif|bound|enclosure|nonnormal|directed|residual|physical_error|norms|budget|frg_"),
    ("method_drivers", r"dopri|rodas5p_fast|matrix_free|radau|bdf|sequential|adaptive|integrate|sabr|stage_batch"),
    ("routing_api", r"vigilode/src/|vigilode-hybrid/"),
    ("measurement_tools", r"bench|fair-ab|cli|corpus|scientific|audit|gate"),
]

def group(path):
    return next((name for name, pat in GROUPS if re.search(pat, path)), "core_support")

def generate(root):
    files = subprocess.check_output(["git", "ls-files", "-z"], cwd=root).decode().split("\0")
    rust = [p for p in files if p.startswith("crates/") and p.endswith(".rs")]
    sources = [p for p in rust if "/src/" in p]
    texts = {p: (root/p).read_text(errors="replace") for p in rust}
    entries = []
    for p in sources:
        txt=texts[p]
        syms=list(dict.fromkeys(re.findall(r"pub(?:\([^)]*\))?\s+(?:async\s+)?(?:struct|enum|trait|fn|type|const)\s+(\w+)",txt)))
        syms=[s for s in syms if len(s)>=7 and s not in {"default","new_with"}]
        entries.append({"path":p,"sha256":hashlib.sha256((root/p).read_bytes()).hexdigest(),
                        "bytes":(root/p).stat().st_size,"group":group(p),"symbols":syms,
                        "module_doc":"\n".join(x[3:].strip() for x in txt.splitlines()[:65] if x.startswith("//!")),
                        "activation_status":"LEXICAL_ONLY_NOT_RUNTIME_VERIFIED"})
    wanted={s for e in entries for s in e["symbols"]}
    index=collections.defaultdict(set)
    for p,txt in texts.items():
        for s in set(re.findall(r"\b[A-Za-z_]\w*\b",txt)) & wanted:index[s].add(p)
    for e in entries:
        refs=set().union(*(index[s] for s in e["symbols"])) if e["symbols"] else set()
        refs.discard(e["path"])
        e["lexical_references"]=sorted(refs)
        e["test_example_reference_candidates"]=[p for p in sorted(refs) if "/tests/" in p or "/examples/" in p]
        e["ablation_obligation"]="Name an executed call and mathematical output, compare module-on/off with identical target/residual/permissions/output; lexical references alone do not discharge this obligation."
    head=subprocess.check_output(["git","rev-parse","HEAD"],cwd=root,text=True).strip()
    changed=subprocess.check_output(["git","diff","--name-only","-z","HEAD","--","crates"],cwd=root).decode().split("\0")
    source_changes=sorted(set(changed)&set(sources))
    return {"schema":"vigilode-source-inventory-v1","source_commit":None if source_changes else head,
            "git_head_anchor":head,"source_paths_changed_from_head":source_changes,
            "identity_basis":"Current working-tree bytes of each entry; git_head_anchor is ancestry, not a claim those bytes equal HEAD. Newly added files must be staged before enumeration.",
            "scope":"ALL git-tracked crates/*/src/**/*.rs at inventory time; includes support/disabled/historical modules; no claim every source is advanced math or active",
            "source_count":len(entries),"rust_reference_population":len(rust),"groups":dict(collections.Counter(e["group"] for e in entries)),"entries":entries}

if __name__=="__main__":
    p=argparse.ArgumentParser();p.add_argument("--root",type=pathlib.Path,required=True);p.add_argument("--out",type=pathlib.Path,required=True);a=p.parse_args()
    data=generate(a.root.resolve());a.out.parent.mkdir(parents=True,exist_ok=True);a.out.write_text(json.dumps(data,indent=2,ensure_ascii=False)+"\n")
    print(json.dumps({k:v for k,v in data.items() if k!="entries"},ensure_ascii=False))
