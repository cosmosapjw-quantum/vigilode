import unittest,importlib.util,copy,json
from pathlib import Path
import numpy as np
P=Path(__file__).resolve().parent
spec=importlib.util.spec_from_file_location('a',P/'analyze.py');a=importlib.util.module_from_spec(spec);spec.loader.exec_module(a)
class H0(unittest.TestCase):
 def test_match_and_ceiling_distinct(self):
  self.assertTrue(a.strict_match(1e-7,1.1e-7,1e-6,1e-10))
  self.assertFalse(a.strict_match(1e-7,1e-9,1e-6,1e-10))
  self.assertFalse(a.strict_match(1e-7,1e-7,1e-6,2e-8))
  self.assertFalse(a.strict_match(1e-7,1e-7,1e-7,1e-10))
 def test_output_shape(self):
  self.assertEqual(a.err([[1,2]],[[1,2]]),0)
  with self.assertRaises(AssertionError):a.err([[1,2]],[[1]])
 def test_commutator(self):
  A=np.array([[-2,1],[0,-3]]);B=np.array([[0,-1],[2,0]])
  np.testing.assert_array_equal(A@B-B@A,[[2,-1],[-2,-2]])
  np.testing.assert_array_equal((A@B-B@A)@np.array([1,2]),[0,-6])
 def test_raw_counts_and_deterministic_outputs(self):
  raw=a.rd(P/'PILOT_RAW.json');self.assertEqual(len(raw['rows']),34)
  seen={}
  for r in raw['rows']:
   self.assertTrue(r['success']);self.assertEqual(len(r['y']),11)
   k=(r['case_id'],r['arm'],r['rtol'])
   if k in seen:self.assertEqual(seen[k],r['y'])
   seen[k]=r['y']
 def test_graph(self):
  spec=importlib.util.spec_from_file_location('d',a.ROOT/'tools/vigilode_rdi.py');d=importlib.util.module_from_spec(spec);spec.loader.exec_module(d)
  s,g,st=d.inputs();d.validate(s,g,st)
  st=copy.deepcopy(st)
  for n in g['nodes']:st['nodes'][n['id']]={'state':'PENDING','outcome':None,'evidence_commit':None}
  st=d.derive(st,g)
  for wave in g['waves']:
   self.assertEqual(set(st['ready']),set(wave))
   for i in wave:st['nodes'][i]={'state':'TERMINAL','outcome':'COMPLETED_INCONCLUSIVE','evidence_commit':'a'*40}
   st=d.derive(st,g)
  self.assertEqual(st['status'],'CLOSED');self.assertEqual(st['ready'],[])
if __name__=='__main__':unittest.main()
