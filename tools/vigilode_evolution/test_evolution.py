"""Synthetic behavior tests. These rows are never research observations/rewards."""
import copy, importlib.util, json, pathlib, tempfile, unittest

SPEC=importlib.util.spec_from_file_location("evolution",pathlib.Path(__file__).with_name("evolution.py"))
e=importlib.util.module_from_spec(SPEC);SPEC.loader.exec_module(e)

class EvolutionContracts(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory();self.root=pathlib.Path(self.tmp.name)
        (self.root/"raw.json").write_text('{"synthetic_test":true}\n')
        self.ref={"path":"raw.json","sha256":e.digest(self.root/"raw.json")}
        for name in ("before.py","after.py"):(self.root/name).write_text(name)
        self.sources=[{"path":name,"sha256":e.digest(self.root/name)} for name in ("before.py","after.py")]
        self.contract={"case":"synthetic-test-only","target":1e-4,"reference":"synthetic-exact","host":"test","profile":"test","threads":1,"output":"requested-q12","baseline_id":"control","metric":"wall","equations":"yprime=-y","derivative_permission":"provided","interior_control":"off","cache_policy":"fresh","setup_policy":"charged","split":"train","norm":"relative-l2"}

    def tearDown(self):self.tmp.cleanup()

    def envelope(self):
        c=self.contract;ctx={k:c[k] for k in ("case","target","reference","host","profile","threads","output","baseline_id","metric")};ctx["scope"]="vigilode-evolution:"+e.identity(c)
        arm={"status":"success","error":5e-5,"proxy":1e-9,"work":{},"comparison_context":ctx,"output_complete":True,"permission_ok":True,"semantics_ok":True}
        r={"context":ctx,"split":c["split"],"recipe_id":"synthetic","implementation":"synthetic-v1","baseline_implementation":"synthetic-control","source_commit":"a"*40,"binary_sha256":"b"*64,"evidence_path":"raw.json","evidence_sha256":self.ref["sha256"],"candidate":copy.deepcopy(arm),"baseline":copy.deepcopy(arm),"paired_times":[{"candidate":1.,"baseline":2.}]}
        return {"comparison_contract":copy.deepcopy(c),"input_output_refs":[self.ref],"record":r,"arm_contracts":{"candidate":copy.deepcopy(c),"baseline":copy.deepcopy(c)}}

    def test_semantic_mismatch_rejected_even_when_legacy_flags_true(self):
        env=self.envelope();env["arm_contracts"]["candidate"]["interior_control"]="wfiltered"
        self.assertEqual(e.evaluate(env["record"])["status"],"MATCHED")
        with self.assertRaisesRegex(ValueError,"semantic"):e.bound_record(env,self.root)

    def test_bound_train_and_holdout_are_distinct(self):
        self.assertTrue(e.bound_record(self.envelope(),self.root)[1]["evaluation"]["eligible_learning"])
        self.contract["split"]="holdout"
        self.assertFalse(e.bound_record(self.envelope(),self.root)[1]["evaluation"]["eligible_learning"])

    def test_censored_failure_has_no_reward(self):
        env=self.envelope();env["record"]["candidate"]["status"]="timeout"
        out=e.bound_record(env,self.root)[1]["evaluation"]
        self.assertEqual(out["status"],"CENSORED");self.assertNotIn("median_speedup",out)

    def test_reference_bytes_changed_refused(self):
        env=self.envelope();(self.root/"raw.json").write_text("modified")
        with self.assertRaisesRegex(ValueError,"hash mismatch"):e.bound_record(env,self.root)

    def test_context_policy_not_silently_weakened(self):
        env=self.envelope();env["comparison_contract"]["cache_policy"]="reuse"
        with self.assertRaisesRegex(ValueError,"unbound"):e.bound_record(env,self.root)

    def test_primary_evidence_must_be_bound(self):
        env=self.envelope();env["record"]["evidence_path"]="other.json"
        with self.assertRaisesRegex(ValueError,"primary evidence"):e.bound_record(env,self.root)

    def test_outside_path_refused(self):
        with self.assertRaisesRegex(ValueError,"outside"):e.under(self.root,"../raw.json")

    def test_proposals_change_internal_parameters_not_method_label_only(self):
        g={"id":"a","seed":{"family":"mixed","parameters":{"coupling":"0","degree":2}},"axes":{"coupling":["1/4","1/2"],"degree":[3]},"equations":["K=h f+h W Gamma K"],"module_ports":["stage"],"obligations":["nonlinear order"]}
        config={"caps":{"waves":1,"proposals_per_wave":4},"waves":[{"grammars":["a"],"purpose":"test"}],"grammars":[g],"seed":7}
        a=e.proposals(config,1);b=e.proposals(config,1)
        self.assertEqual(a,b);self.assertEqual(len(a["proposals"]),4)
        self.assertTrue(all(r["recipe"]["parameters"]!=g["seed"]["parameters"] for r in a["proposals"]))
        self.assertTrue(all(r["native_implementation"] is None for r in a["proposals"]))
        self.assertFalse(a["actual_budgeted_choice"]);self.assertEqual(a["performance_updates"],0)
        with self.assertRaisesRegex(ValueError,"finite plan"):e.proposals(config,2)

    def witness(self):
        return {"split":"diagnostic","kind":"measurement","case":"test","assertion":"same interior policy","observed":"mismatch","implication":"refuse reward","source_identity":"test-v1","evidence":[self.ref]}

    def test_witness_dedup_and_holdout_refusal(self):
        w=self.witness();log=self.root/"w.jsonl";e.witness(w,self.root,log)
        w["observed"]="same witness with extra wording"
        with self.assertRaisesRegex(ValueError,"duplicate"):e.witness(w,self.root,log)
        w["split"]="holdout"
        with self.assertRaisesRegex(ValueError,"holdout"):e.witness(w,self.root,log)
        self.assertEqual(len(log.read_text().splitlines()),1)

    def event(self):
        rows=[]
        for case,expected in [("fault","REFUSE"),("normal","ACCEPT")]:
            row={"case":case,"split":"diagnostic","input":self.ref,"expected":expected}
            for i,side in enumerate(("before","after")):
                name=case+"_"+side+".json"
                (self.root/name).write_text(json.dumps({"input_sha256":self.ref["sha256"],"source_sha256":self.sources[i]["sha256"],"case":case,"outcome":"ACCEPT" if side=="before" else expected}))
                row[side+"_output"]={"path":name,"sha256":e.digest(self.root/name)}
            rows.append(row)
        return {"split":"diagnostic","harness":"research","before_version":"0","after_version":"1","before_source":self.sources[0]["sha256"],"after_source":self.sources[1]["sha256"],"evidence":[self.ref]+self.sources,"paired_panel":rows}

    def test_change_requires_same_panel_and_actual_improvement(self):
        event=self.event();out=e.change(event,self.root,self.root/"change.jsonl")
        self.assertEqual(out["disposition"],"ADOPTABLE_SCOPED")
        event=self.event();ref=event["paired_panel"][0]["after_output"];p=self.root/ref["path"];out=json.loads(p.read_text());out["input_sha256"]="b"*64;p.write_text(json.dumps(out));ref["sha256"]=e.digest(p)
        with self.assertRaisesRegex(ValueError,"input changed"):e.change(event,self.root,self.root/"other.jsonl")

    def test_regression_or_no_improvement_not_adoptable(self):
        event=self.event();ref=event["paired_panel"][1]["after_output"];p=self.root/ref["path"];out=json.loads(p.read_text());out["outcome"]="REFUSE";p.write_text(json.dumps(out));ref["sha256"]=e.digest(p)
        self.assertEqual(e.change(event,self.root,self.root/"bad.jsonl")["disposition"],"RETAIN_UNADOPTED")

    def test_reserved_event_id_cannot_disable_deduplication(self):
        event=self.witness();event["event_id"]="caller-supplied"
        with self.assertRaisesRegex(ValueError,"reserved"):e.witness(event,self.root,self.root/"w.jsonl")
        self.assertFalse((self.root/"w.jsonl").exists())

    def test_panel_without_normal_control_cannot_be_adopted(self):
        event=self.event();event["paired_panel"]=event["paired_panel"][:1]
        with self.assertRaisesRegex(ValueError,"normal control"):e.change(event,self.root,self.root/"c.jsonl")

    def test_zero_sweep_relaxation_is_not_an_active_mutation(self):
        g={"id":"residual","seed":{"family":"residual","parameters":{"sweeps":0,"relaxation":"1"}},"axes":{"relaxation":["1/2","3/4"]},"inactive_parameters":[{"when":{"sweeps":0},"ignore":["relaxation"]}],"equations":["K<-K+omega deltaK, repeated sweeps times"],"module_ports":[],"obligations":[]}
        config={"caps":{"waves":1,"proposals_per_wave":4},"waves":[{"grammars":["residual"],"purpose":"test"}],"grammars":[g],"seed":1}
        out=e.proposals(config,1);self.assertEqual(len(out["proposals"]),0);self.assertEqual(len(out["discarded_inactive_aliases"]),2)
        g["seed"]["parameters"]["sweeps"]=1
        self.assertEqual(len(e.proposals(config,1)["proposals"]),2)

    def test_no_semantic_version_or_holdout_update(self):
        event=self.event();event["before_version"]=event["after_version"]
        with self.assertRaisesRegex(ValueError,"version"):e.change(event,self.root,self.root/"bad.jsonl")
        event=self.event();event["split"]="holdout"
        with self.assertRaisesRegex(ValueError,"holdout"):e.change(event,self.root,self.root/"bad.jsonl")

if __name__=="__main__":unittest.main()
