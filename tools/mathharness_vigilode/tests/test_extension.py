import copy,hashlib,json,math,tempfile,unittest
from pathlib import Path
from mathharness_vigilode.exact import screen
from mathharness_vigilode.search import mutate,mutate_tableau,recipe_id,select,pareto
from mathharness_vigilode.evidence import evaluate,append_record,read_ledger,match_curves,opportunity

# Small exact U-form scalar fixture: implicit midpoint, autonomous linear.
# Correct exact-J series through order 2; not an independent-W second order.
T={"gamma":"1/2","A":[["0"]],"C":[["0"]],"b_code":["2"]}
CTX={"scope":"synthetic-contract-only","case":"test","target":1e-5,"reference":"r","host":"h","profile":"measurement","threads":1,"output":"endpoint","baseline_id":"p2","metric":"cpu"}
SEED={"family":"gmres","parameters":{"restart":40,"coordinate":"right","depth":0}}
def arm(error=1e-6,peak=100,**kw):
    return {"status":"success","output_complete":True,"permission_ok":True,"semantics_ok":True,"comparison_context":copy.deepcopy(CTX),"error":error,"proxy":1e-10,"work":{"peak_bytes":peak,"jvp_calls":10},**kw}
def recipe(n):
    r=copy.deepcopy(SEED);r["parameters"]["restart"]=n
    return r
def candidate(n,gain):
    r=recipe(n)
    return {"recipe":r,"recipe_id":recipe_id(r),"implementation":"impl-"+str(n),"baseline_implementation":"base-v1","legality":"eligible","prior":{"log_gain":gain,"uncertainty":.2,"basis":"synthetic test hypothesis"}}
def rec(n=24,ratio=2.,split="train"):
    return {"context":copy.deepcopy(CTX),"split":split,"recipe_id":recipe_id(recipe(n)),"implementation":"impl-"+str(n),"baseline_implementation":"base-v1","source_commit":"a"*40,"binary_sha256":"b"*64,"evidence_path":"e.json","evidence_sha256":"c"*64,"candidate":arm(),"baseline":arm(),"paired_times":[{"candidate":1.,"baseline":ratio},{"candidate":2.,"baseline":2*ratio}]}
def observation(r,i):
    return {"observation_id":str(i),"record":r,"evaluation":evaluate(r)}

class Exact(unittest.TestCase):
    def test_scalar_order_and_independent_w(self):
        a=screen(T,2,"exact-J");self.assertTrue(a["exact_scalar_conditions"]);self.assertFalse(a["nonlinear_order_proven"])
        b=screen(T,2,"W");self.assertFalse(b["exact_scalar_conditions"]);self.assertEqual(b["critical_depth_all_stages"],1)
        self.assertIn({"z":1,"w":1,"coefficient":"1/2"},b["defects"])
    def test_invalid_shape_float(self):
        for change in [{"gamma":.5},{"A":[["1"]]}]:
            with self.assertRaises(ValueError):screen({**T,**change})
    def test_internal_tableau_mutation(self):
        out=mutate_tableau(T,12,"1/100",order=2,mode="exact-J")
        self.assertGreater(len(out),1);self.assertEqual(len({x["recipe_id"]for x in out}),len(out))
        self.assertTrue(all(x["tableau"]!=T and not x["screen"]["nonlinear_order_proven"]for x in out))

class MatchAndLedger(unittest.TestCase):
    def test_matching(self):
        a=[{"id":"a","status":"success","error":2e-6,"proxy":1e-10}]
        b=[{"id":"b","status":"success","error":2.1e-6,"proxy":1e-10}]
        self.assertEqual(match_curves(a,b,1e-5)["status"],"MATCHED")
        b[0]["error"]=1e-7;self.assertEqual(match_curves(a,b,1e-5)["status"],"UNMATCHED")
    def test_allocation_not_gate(self):
        r=rec();r["candidate"]["work"]["peak_bytes"]=10**9
        self.assertTrue(evaluate(r)["eligible_learning"])
    def test_context_and_permission(self):
        r=rec();r["candidate"]["comparison_context"]["host"]="other"
        self.assertEqual(evaluate(r)["status"],"CONTEXT_MISMATCH")
        r=rec();r["candidate"]["permission_ok"]=False
        self.assertEqual(evaluate(r)["status"],"INVALID_CONTRACT")
    def test_censoring(self):
        r=rec();r["candidate"]["status"]="timeout"
        v=evaluate(r);self.assertEqual(v["status"],"CENSORED");self.assertFalse(v["eligible_learning"])
        r["candidate"]["status"]="numerical_failure"
        self.assertEqual(evaluate(r)["status"],"FAILURE")
    def test_holdout_no_feedback(self):
        self.assertFalse(evaluate(rec(split="holdout"))["eligible_learning"])
    def test_duplicate_no_split_relabel(self):
        with tempfile.TemporaryDirectory()as tmp:
            root=Path(tmp);p=root/"e.json";p.write_text("{}")
            r=rec();r["evidence_sha256"]=hashlib.sha256(p.read_bytes()).hexdigest()
            path=root/"observations.jsonl";append_record(path,r,root)
            self.assertEqual(len(read_ledger(path)),1)
            r["split"]="holdout"
            with self.assertRaises(ValueError):append_record(path,r,root)
    def test_evidence_refusal(self):
        with tempfile.TemporaryDirectory()as tmp:
            with self.assertRaises(ValueError):append_record(Path(tmp)/"j",rec(),tmp)
    def test_opportunity(self):
        q=opportunity({"actual":80,"setup":20})
        self.assertEqual(q["actual"]["ideal_fixed_remainder_speedup"],5)

class Search(unittest.TestCase):
    def test_mutations_change_internal_parameter(self):
        out=mutate(SEED,{"restart":[16,24],"coordinate":["physical"],"depth":[1,2]},6)
        self.assertEqual(len(out),6)
        self.assertTrue(all(x["recipe"]["parameters"]!=SEED["parameters"]for x in out))
        self.assertEqual(len({x["recipe_id"]for x in out}),6)
    def test_actual_budget_changes_selection_after_training(self):
        pool=[candidate(16,.2),candidate(24,.1),candidate(40,0)]
        a=select(pool,[],[CTX],1)
        self.assertTrue(a["actual_budgeted_choice"]);self.assertEqual(a["selected"][0]["recipe"]["parameters"]["restart"],16)
        b=select(pool,[observation(rec(24,ratio=4),1)],[CTX],1)
        self.assertEqual(b["selected"][0]["recipe"]["parameters"]["restart"],24)
        c=select(pool,[observation(rec(24,ratio=4,split="holdout"),2)],[CTX],1)
        self.assertEqual(c["selected"][0]["recipe"]["parameters"]["restart"],16)
    def test_no_family_penalty_and_no_cross_context(self):
        pool=[candidate(16,.2),candidate(24,.1),candidate(40,0)]
        r=rec(24,.01);r["context"]["host"]="other"
        r["candidate"]["comparison_context"]=copy.deepcopy(r["context"]);r["baseline"]["comparison_context"]=copy.deepcopy(r["context"])
        z=select(pool,[observation(r,1)],[CTX],1)
        self.assertEqual(z["selected"][0]["recipe"]["parameters"]["restart"],16)
        r=rec(16,.1)
        v=select(pool,[observation(r,2)],[CTX],1)
        self.assertEqual(v["selected"][0]["recipe"]["parameters"]["restart"],24)
        self.assertTrue(all(x["matched_training_contexts"]==0 for x in v["selected"]))
    def test_singleton_no_search_claim(self):
        self.assertFalse(select([candidate(16,.2)],[],[CTX],1)["actual_budgeted_choice"])
    def test_pareto_with_missing_data(self):
        a=rec(16,1);b=rec(24,2)
        a["candidate"]["work"]["peak_bytes"]=200
        p=pareto([observation(a,1),observation(b,2)],CTX)["frontier"]
        self.assertEqual(p[0]["dominated_by"],["2"])
        b["candidate"]["work"].pop("peak_bytes")
        p=pareto([observation(a,1),observation(b,2)],CTX)["frontier"]
        self.assertFalse(p[0]["dominated_by"])

if __name__=="__main__":unittest.main()
