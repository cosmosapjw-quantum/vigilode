"""Synthetic counterexamples only. Never reads the VR1-B corpus or runs a campaign."""
import ast, hashlib, importlib.util, json, math, struct, subprocess, sys
from pathlib import Path
from unittest.mock import patch

if not __debug__:
    raise RuntimeError("assertions required")
root=Path.cwd()
E=Path("research/epoch_v3_mass_fast_20261209")
D=E/"gate_receipts"
code="fee280a7973f8f8ea3caad246bc9ad737cca5b6a"
base="f12b5338fe144094b38b0c3e61014d5ce5b2cb57"
spec=importlib.util.spec_from_file_location("verifier",E/"verify_epoch_v3_gates.py")
v=importlib.util.module_from_spec(spec)
spec.loader.exec_module(v)
get=v.load_receipt_by_label

def bound(label, rcpt, argv):
    if rcpt["label"]!=label or rcpt["argv"]!=argv or rcpt["exit_code"]!=0 or rcpt["timed_out"] is not False:
        return False
    for kind in ["stdout","stderr"]:
        path=D/"logs"/(label+"."+kind+".log")
        if rcpt[kind+"_path"]!=str(path):return False
        b=path.read_bytes()
        if len(b)!=rcpt[kind+"_bytes"] or hashlib.sha256(b).hexdigest()!=rcpt[kind+"_sha256"]:return False
    return True

def audit_receipts():
    commands={}
    for package,test,_,_ in v.REQUIRED_G_E3_3_BINARIES:
        opt=["--nocapture"] if test=="epoch_v2_constructor_delta_contracts" else []
        commands["G_E3_3_"+test]=["cargo","test","--locked","--release","-p",package,"--test",test,"--","--test-threads=1"]+opt
    for spec in v.REQUIRED_G_E3_4_BUILDS:
        name=spec["id"]
        suffix=name.removeprefix("rodas5p_integrators_")
        if spec["crate"]=="vigilode":
            opts=["--all-targets"]+([] if name=="vigilode_all_targets" else ["--features","polynomial-events,structured"])
        elif suffix in ("no_default_features","all_features"):
            opts=["--"+suffix.replace("_","-")]
        else:
            opts=["--features",suffix.replace("_","-")]
        commands["G_E3_4_"+name]=["cargo","check","--locked","-p",spec["crate"],*opts]
    mismatches=[k for k,a in commands.items() if not bound(k,get(D,k)[1],a)]
    out={}
    for gate,expected,substitute in [(3,"G_E3_3_epoch_v3_mass_default_witness","G_E3_3_core_contracts"),(4,"G_E3_4_vigilode_all_targets","G_E3_4_rodas5p_integrators_no_default_features")]:
        def substitution(d,k):
            return get(d,substitute if k==expected else k)
        with patch.object(v,"load_receipt_by_label",substitution):
            x=v.verify_g_e3_3(root,code,D) if gate==3 else v.verify_g_e3_4(root,code,D,v.load_ast_module(root))
        out[expected]=dict(replaced_by=substitute,legacy=x["status"],binding_check=bound(expected,get(D,substitute)[1],commands[expected]))
        assert x["status"]=="PASS" and not out[expected]["binding_check"]
    return dict(tests_and_builds=len(commands),binding_mismatches=mismatches,source_attestation="not supplied by old receipt",substitutions=out)

def bits(x):return struct.pack(">d",x).hex()

def state_negative():
    # The numeric error of both [1,0] and [1,1/2] relative to [0,0] is 1.
    # Inject only source-defined scalar totals using invented keys and state vectors.
    def synthetic(i):
        return dict(case="toy"+str(i),rtol=1e-6,arm="S",record="run",ok=True,status="Success",n=2,error=1.,
            accepted=1,rejected=0,rhs=1,jvp=v.EXPECTED_VR1B_S_JVPS if i==0 else 0,
            jacobian_builds=0,linear_solves=1,linear_iterations=v.EXPECTED_VR1B_S_COLUMNS if i==0 else 0,
            driver_id="toy",entry_point="toy",t_bits=bits(1.),state_bits=[bits(1.),bits(0.)])
    frozen=[synthetic(i) for i in range(32)]
    def lines(rows):return "\n".join(map(json.dumps,rows))
    def fake_git(repo,cmd,key):
        assert cmd=="show" and key in [code+":"+v.G_MF_6_AUDIT_REL,code+":"+v.FROZEN_VR1B_BASELINE_REL]
        return lines(frozen) if key.endswith(".jsonl") else json.dumps({"pass":True,"non_declared_changed_key_count":0})
    def check(rows):
        # Minimal state/cell check on top of a separately validated reference.
        def index(seq):
            idx={}
            for r in seq:
                key=(r["case"],bits(r["rtol"]))
                state=r.get("state_bits",[])
                if key in idx or r["n"]!=len(state) or not r.get("ok") or not r.get("t_bits"):return None
                idx[key]=r
            return idx
        return index(rows)==index(frozen)
    out={}
    for name,rows in {
        "positive":frozen,
        "different_state_same_error":[dict(frozen[0],state_bits=[bits(1.),bits(0.5)]),*frozen[1:]],
        "duplicate":[frozen[0],*frozen],
        "no_state":[{k:t for k,t in r.items() if k!="state_bits"} for r in frozen],
        "counter_changed":[dict(frozen[0],rhs=2),*frozen[1:]],
    }.items():
        fake=dict(exit_code=0,argv=["--locked"],env=dict(CARGO_NET_OFFLINE="true",CARGO_BUILD_JOBS="2",RUST_TEST_THREADS="1",RAYON_NUM_THREADS="1"))
        with patch.object(v,"git_text",fake_git),patch.object(v,"load_receipt_by_label",return_value=(None,fake)),patch.object(v,"resolve_log_text",return_value=(lines(rows),None)):
            r=v.verify_g_e3_6(root,code,D)
        out[name]=[r["status"],check(rows)]
        assert out[name]==["FAIL" if name=="counter_changed" else "PASS",name=="positive"]
    return out

def trajectory_negative():
    p="research/referee_exec_fix_20261208/AF-3/run_af3_quiet_blocks.py"
    src=subprocess.check_output(["git","show",base+":"+p],text=True)
    node=next(f for f in ast.parse(src).body if isinstance(f,ast.FunctionDef) and f.name=="max_rel_err_states")
    ns={}
    exec(compile(ast.Module(body=[node],type_ignores=[]),p,"exec"),ns)
    legacy=ns["max_rel_err_states"]
    ref=[[0.,0.],[100.,20.],[1.,1.]]
    def same_shape_finite(y):
        return len(y)==len(ref) and all(len(a)==len(b) and all(map(math.isfinite,a)) for a,b in zip(y,ref))
    out={}
    cases={"positive":ref,"last_only":[[1.,1.000001]],"missing_component":[[0.],[100.0001],[1.]],"nonfinite":[ref[0],[100.,math.nan],[1.,1.0001]]}
    for name,y in cases.items():
        out[name]=dict(legacy=legacy(y,ref),shape_finite=same_shape_finite(y))
        assert math.isfinite(out[name]["legacy"]) and same_shape_finite(y)==(name=="positive")
    return out

print(json.dumps(dict(receipts=audit_receipts(),synthetic_G_E3_6=state_negative(),synthetic_AF3=trajectory_negative()),indent=2,allow_nan=False))
