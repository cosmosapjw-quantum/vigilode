import unittest
from copy import deepcopy
from tempfile import TemporaryDirectory
from pathlib import Path
import advisor as a
import catalog as c


class Checks(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.m, cls.r = c.catalog()
        cls.expected = {r['id']: r for r in c.records()}

    def test_malformed_and_lying_status(self):
        for changes in [{'status':'PASS','final_status':'PENDING'},
                        {'final_status':'PENDING'}, {'status':'PASS'},
                        {'final_status':'PASS'}, {'evidence_summary':{}},
                        {'modules':['M01']}, {'id':'unknown'}]:
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                c.verify_masks([{**self.m[0], **changes}]+self.m[1:], self.expected)
        v=dict(self.m[0])
        del v['final_status']
        with self.assertRaises(ValueError):
            c.verify_masks([v]+self.m[1:], self.expected)

    def test_repeat_and_drop(self):
        for r in ([self.m[1]]+self.m[1:], self.m[:-1]):
            with self.assertRaises(ValueError):
                c.verify_masks(r, self.expected)

    def test_paged_shards(self):
        for mode in ('typed','powerset'):
            n=c.size(self.m,self.r,mode)
            self.assertEqual(sum(len(range(k,n,257)) for k in range(257)), n)
            for k in (0, 14, 256):
                r=range(k,n,257)
                page=c.indices(n,k,257,len(r)-2,9)
                self.assertEqual(list(page), list(r[-2:]))
            self.assertEqual(len(c.at(self.m,self.r,n-1,mode)['job']),64)
            with self.assertRaises(ValueError):
                c.at(self.m,self.r,n,mode)
        self.assertEqual(len(c.at(self.m,self.r,n-1,'powerset')['modules']),26)
        self.assertEqual(len(c.at(self.m,self.r,0,'powerset')['modules']),6)

    def test_all_masks_over_one_axis(self):
        m={c.at(self.m,self.r,i*2823,'typed')['mask_id'] for i in range(7315)}
        self.assertEqual(m,set(self.expected))
        self.assertEqual(len({c.at(self.m,self.r,i,'typed')['job'] for i in range(2823)}),2823)

    def test_geometry(self):
        r=c.g7()[c.ARM]
        self.assertAlmostEqual(r['historical_max_geomean'],1.1693547703020353)
        self.assertAlmostEqual(r['max_grid_point'][0],2.3298322664651243)
        self.assertEqual(r['exceeded'],6)
        self.assertTrue(c.geometric_mean([1]*8+[2.33])<1.2<2.33)
        with self.assertRaises(ValueError):
            c.interpolate([(1,10),(2,8)],0.5)

    def test_exact_error(self):
        self.assertAlmostEqual(c.fixtures()['wrms'],4.129530487142016)

    def test_graph(self):
        self.assertEqual(len(a.ORDER),59)
        for k in ('H20','J00','J10','J40','R00'):
            doc=deepcopy(a.EXT)
            del doc['additional_dependencies'][k]
            with self.assertRaises(ValueError):
                a.graph(doc)
        doc=deepcopy(a.EXT)
        doc['extra'][0]['deps']=['R30']
        with self.assertRaises(ValueError):
            a.graph(doc)

    def test_native(self):
        z=a.sha(b'input')
        r=dict(job=z,final_status='NATIVE_TESTED',outcome='SUCCESS',consumer='solver',
               active_calls=1,source=z[:40],build_source=z[:40],
               **{s:a.sha(s.encode()) for s in ['binary','raw','ablation','counters']})
        self.assertEqual(len(a.native(r)),4)
        for change in [dict(consumer=None),dict(consumer='UNBOUND'),dict(active_calls=0),
                       dict(active_calls=True),dict(build_source=a.sha(b'other')[:40]),
                       dict(final_status='PENDING')]:
            with self.assertRaises(ValueError):
                a.native({**r,**change})

    def test_blob(self):
        with TemporaryDirectory() as d:
            h=a.sha(b'data')
            f=Path(d)/(h+'.blob')
            f.write_bytes(b'data')
            a.evidence(Path(d),[h])
            f.write_bytes(b'wrong')
            with self.assertRaises(ValueError):
                a.evidence(Path(d),[h])

    def test_readonly_replay(self):
        # In-memory synthetic history and external temporary test files only.
        import test_track as fixture
        from unittest.mock import patch
        with TemporaryDirectory() as d:
            ledger,side=Path(d)/'ledger', Path(d)/'side'
            ledger.mkdir()
            side.mkdir()
            s=a.State([])
            for k in 'S00 S01 S02 H40 M00 P10 P11 P12 Q10 Q30 P20 M10 M20 M21 M22 M23 Q20 M30 M40 H00 H10'.split():
                ev=fixture.event(s,k)
                if k=='H00':
                    s.trust.add(a.sha(a.encode(ev)))
                for role,h in ev['evidence'].items():
                    (ledger/(h+'.blob')).write_bytes((role+k).encode())
                (ledger/f'{s.n:05d}.json').write_bytes(a.encode(ev))
                s.take(ev)
            refs={k:a.sha(k.encode()) for k in ('snapshot','review','validation','raw_manifest')}
            for k,h in refs.items():
                (side/(h+'.blob')).write_bytes(k.encode())
            ev=dict(node='B00',base_head=s.prev,extension=a.REV,previous=a.REV,
                    actor='a',reviewer='b',severity='NONE',decision='PASS',
                    commit=a.sha(b'test')[:40],evidence=refs)
            b=a.encode(ev)
            with patch.dict(a.EXT,{'records':s.n,'checkpoint':s.prev}):
                def run(head):
                    return a.replay(ledger,s.prev,s.trust,side,head)
                self.assertEqual(run(a.REV)['ready_research'],['B00'])
                (side/'00000.json').write_bytes(b)
                with self.assertRaises(ValueError):
                    run(a.REV)
                self.assertIn('B02',run(a.sha(b))['ready_research'])
                self.assertNotIn('H20',run(a.sha(b))['ready_research'])
                ev['reviewer']='a'
                b=a.encode(ev)
                (side/'00000.json').write_bytes(b)
                with self.assertRaises(ValueError):
                    run(a.sha(b))


if __name__=='__main__':
    unittest.main()
