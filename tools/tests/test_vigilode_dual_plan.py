"""Synthetic scheduling contract test: no actual research execution/state writes."""
import importlib.util,unittest,copy
from pathlib import Path
R=Path(__file__).resolve().parents[2]
spec=importlib.util.spec_from_file_location("dual",R/"tools/vigilode_dual.py")
dual=importlib.util.module_from_spec(spec);spec.loader.exec_module(dual)
def initial(d):
    return dual.derive_state({"schema":"VIGILODE-DUAL-state-v1","dag":d["id"],"nodes":{n["id"]:{"state":"PENDING","outcome":None,"evidence_commit":None,"ports":{}}for n in d["nodes"]}},d)
class Graph(unittest.TestCase):
    def test_initial_structure_and_bounded_parallelism(self):
        x=dual.validate_plan();self.assertEqual(x["stage_contracts"],200)
        ssot,d,actual=dual.read();orig=copy.deepcopy(actual)
        s=initial(d);self.assertEqual(s["ready_nodes"],["B0"])
        for wave in d["waves"]:
            self.assertEqual(set(s["ready_nodes"]),set(wave))
            for node in wave:
                n=next(z for z in d["nodes"]if z["id"]==node)
                s["nodes"][node]={"state":"TERMINAL","outcome":"COMPLETED_INCONCLUSIVE","evidence_commit":"a"*40,"ports":{p:{"availability":"unavailable","reason":"synthetic scheduling only"}for p in n["output_ports"]}}
                s=dual.derive_state(s,d)
        dual.validate_state(s,d);self.assertEqual(s["status"],"CLOSED");self.assertEqual(s["ready_nodes"],[])
        self.assertEqual(dual.read()[2],orig)
    def test_negative_releases_order_not_claim(self):
        _,d,_=dual.read();s=initial(d)
        n=next(z for z in d["nodes"]if z["id"]=="B0")
        result={"node":"B0","outcome":"BLOCKED_EXTERNAL","consumed_nodes":{},"scope":"synthetic","claim_status":"none","reason":"fixture","next_action":"record explicit unavailable evidence","actual_commands":[],"resource_limits":{},"stages":{k:{"status":"NOT_RUN","evidence":"synthetic","reason":"fixture"}for k in dual.STAGES},"ports":{k:{"availability":"unavailable","reason":"synthetic"}for k in n["output_ports"]}}
        r=dual.apply_result(s,d,"B0","b"*40,result,lambda *_:b"")
        self.assertEqual(set(r["ready_nodes"]),{"A1","G1"})
        self.assertEqual(r["nodes"]["B0"]["outcome"],"BLOCKED_EXTERNAL")
        with self.assertRaises(ValueError):dual.apply_result(s,d,"A1","b"*40,result,lambda *_:b"")
if __name__=="__main__":unittest.main()
