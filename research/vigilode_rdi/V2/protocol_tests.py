#!/usr/bin/env python3
"""Regression tests for actual observation overwrite and resume-budget findings."""
import json,pathlib,tempfile,types,unittest
from unittest.mock import patch
import run
class Protocol(unittest.TestCase):
    def test_stale_selection_fields_cannot_replace_fresh_measurements(self):
        row=dict(id="H01_k1_00",case="H01",cohort="new",arm="k1",rtol=.01,steps=0,level=0,
                 status="incomplete",wall_seconds=999.,work={"rhs_evaluations":999})
        result=types.SimpleNamespace(returncode=0,stdout=json.dumps({"status":"success","wall_seconds":.125,"work":{"rhs_evaluations":7},"states":[[1.]]}),stderr="")
        with patch.object(run.subprocess,"run",return_value=result),patch.object(run,"metric",lambda v:None):
            observed=run.execute(row,raw=False)
        self.assertEqual(observed["status"],"success")
        self.assertEqual(observed["wall_seconds"],.125)
        self.assertEqual(observed["work"]["rhs_evaluations"],7)
    def test_resume_cannot_extend_predeclared_deadline(self):
        with tempfile.TemporaryDirectory(prefix="rdi_v2_budget_") as tmp, patch.object(run,"DIR",pathlib.Path(tmp)):
            with patch.object(run.time,"time",return_value=1000.):first=run.budget("TIMING",2)
            with patch.object(run.time,"time",return_value=2000.):second=run.budget("TIMING",20)
            self.assertEqual(first,8200.)
            self.assertEqual(second,first)
    def test_scheduled_grid_retains_unsupported_rows(self):
        schedule=run.schedule()
        self.assertEqual(len(schedule),2320)
        self.assertEqual(sum(r["case"]=="H06" and r["arm"]=="k1" for r in schedule),15)
        self.assertEqual(sum(r["arm"]=="sbdf3" for r in schedule),220)
if __name__=="__main__":unittest.main(verbosity=2)
