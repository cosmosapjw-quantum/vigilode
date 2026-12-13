import unittest
from copy import deepcopy
from track import State,N,A,PLAN,sha,encode,graph,DOC
def event(st,k,decision='PASS',severity='NONE'):
    e=st.form(k);e.update(actor='reviewer' if N[k]['mode']=='review' else 'worker',commit=sha(b'test')[:40],summary='synthetic test only',decision=decision,severity=severity)
    e['evidence']={z:sha((z+k).encode()) for z in (N[k]['artifact'],'review','raw_manifest','validation')}
    return e
def accept(st,k):
    e=event(st,k)
    if N[k]['mode'] in ('owner','manual'):st.trust.add(sha(encode(e)))
    st.take(e)
def until(k):
    st=State([])
    for key in N:
        if key==k:break
        accept(st,key)
    return st
class Ledger(unittest.TestCase):
    def test_complete(self):
        st=until(None)
        self.assertEqual(len(st.done),40)
        self.assertEqual(st.report()['release_authority'],'NONE_FROM_THIS_TOOL')
    def test_dependency(self):
        st=State([])
        with self.assertRaises(ValueError): st.take(dict(node='R10',decision='PASS'))
    def test_owner(self):
        for k in ('H00','J20','OQ6','R00','R10','R30'):
            s=until(k)
            with self.assertRaises(ValueError):s.take(event(s,k))
    def test_repair_limit(self):
        st=State([])
        for _ in range(3):st.take(event(st,'S00','REPAIR','MINOR'))
        self.assertFalse(st.ready())
    def test_other_lane(self):
        st=until('H00')
        self.assertIn('M00',st.ready());self.assertNotIn('H10',st.ready())
    def test_reopen(self):
        st=until('J40');st.take(event(st,'M10','REOPEN','MINOR'))
        self.assertNotIn('J30',st.done);self.assertIn('P20',st.done);self.assertIn('M10',st.ready())
    def test_new_review(self):
        st=until('V11');st.take(event(st,'S02','REOPEN','MINOR'))
        self.assertFalse(st.ready())
    def test_source(self):
        st=until('V11');e=event(st,'V11');e['commit']=sha(b'drift')[:40]
        with self.assertRaises(ValueError): st.take(e)
    def test_major(self):
        st=State([]);st.take(event(st,'S00','REPAIR','MAJOR'));self.assertFalse(st.ready())
    def test_actor(self):
        st=until('J10');e=event(st,'J10');e['actor']='worker'
        with self.assertRaises(ValueError):st.take(e)
    def test_replay(self):
        st=State([]);e=event(st,'S00');st.take(e)
        with self.assertRaises(ValueError):st.take(e)
    def test_chain(self):
        for key in ['plan','prev','dependencies','evidence']:
            st=until('M10');e=event(st,'M10');e[key]={}
            with self.assertRaises(ValueError):st.take(e)
    def test_cycle(self):
        d=deepcopy(DOC);d['nodes'][0]['deps']=['R30']
        with self.assertRaises(ValueError):graph(d)
    def test_cli_integrity(self):
        from tempfile import TemporaryDirectory
        import subprocess,sys
        from pathlib import Path
        with TemporaryDirectory() as tmp:
            root=Path(tmp)
            ledger=root/'records'
            ledger.mkdir()
            path=root/'next'
            st=State([])
            ev=event(st,'S00')
            path.write_bytes(encode(ev))
            cmd=[sys.executable,'-B',str(Path(__file__).with_name('track.py')),'--ledger',str(ledger)]
            action=cmd+['--head',PLAN,'--record',str(path)]
            def result(argv):
                return subprocess.run(argv,capture_output=True).returncode
            self.assertNotEqual(result(action),0)
            self.assertFalse(list(ledger.glob('*.json')))
            for role,h in ev['evidence'].items():
                blob=ledger/(h+'.blob')
                blob.write_bytes((role+'S00').encode())
            self.assertEqual(result(action),0)
            self.assertNotEqual(result(action),0)
            self.assertEqual(result(cmd+['--head',sha(encode(ev))]),0)
            blob.write_bytes(b'tampered')
            self.assertNotEqual(result(cmd),0)
    def test_malformed(self):
        from track import parse
        for b in [b'{"a":2,"a":3}',b'{"b":NaN}']:
            with self.assertRaises(ValueError):parse(b)
if __name__=='__main__':unittest.main()
